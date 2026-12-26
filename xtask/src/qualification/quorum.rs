//! Disposable three-member control store. One controller, two or three fixed-capacity
//! QEMU slots, one workload. The controller alone can reach the QMP sockets.
//! Store transactions serialize intent. wait(2) is the actual local fence.
use super::*;
use std::net::TcpListener;

/// Only the supervisor holding the child from grant through wait(2) may
/// report a cancelled dispatch. Never reconstruct this from persisted state.
#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
pub(super) enum PausedGrant {
    BeforeIntent(u32),
    ReapedBeforeResume(u32),
}

#[cfg(target_os = "linux")]
mod capacity;
#[cfg(all(test, target_os = "linux"))]
mod cm5;
pub(super) mod commit;
pub(super) mod decision;
pub(super) mod membership;
#[cfg(target_os = "linux")]
pub(super) mod notifications;
#[cfg(target_os = "linux")]
pub(super) mod persist;
#[cfg(target_os = "linux")]
pub(super) mod reconcile;
#[cfg(target_os = "linux")]
pub(super) mod remote;
pub(super) mod roles;
#[cfg(target_os = "linux")]
mod rpc;
pub(super) mod supervisor;
mod transport;
pub(super) mod txn_wait;
mod voter_ports;
pub use decision::controller;
pub(super) use decision::Trial;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum PairRecovery {
    Normal,
    InventoryRace,
    ExpireLive,
    ExpireRestored,
    ReplaceCooldown,
}

pub(super) struct Cluster {
    members: Vec<Process>,
    commands: Vec<Command>,
    initial_status: Value,
    endpoints: Vec<String>,
    #[cfg(target_os = "linux")]
    peer_endpoints: Vec<String>,
    index: usize,
    seq: u32,
    storage_required: bool,
    discard_volume_commit: bool,
    #[cfg(target_os = "linux")]
    capacity: Option<capacity::Pin>,
    pub(super) instance: String,
    spare: bool,
    barrier: Option<supervisor::Phase>,
    #[cfg(target_os = "linux")]
    admission_socket: Option<PathBuf>,
    // Drop private keys after the last server has been reaped.
    private: tempfile::TempDir,
}

fn command(name: &str) -> Command {
    let mut cmd = Command::new(name);
    // In particular, never inherit an operator's ETCDCTL_* or proxy settings.
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap_or_default());
    cmd
}

fn client(endpoint: &str, credentials: &Path, role: &str) -> Command {
    let mut cmd = command("etcdctl");
    cmd.args([
        "--insecure-transport=false",
        "--command-timeout=5s",
        "--endpoints",
        endpoint,
        "--cacert",
    ])
    .arg(credentials.join("member.crt"))
    .arg("--cert")
    .arg(credentials.join(format!("{role}.crt")))
    .arg("--key")
    .arg(credentials.join(format!("{role}.key")));
    cmd
}

pub(super) fn credentials(run: &Run, p: &Path, role: &str) -> Result<()> {
    let key = p.join(format!("{role}.key"));
    let cert = p.join(format!("{role}.crt"));
    run.step(
        role,
        command("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj",
            ])
            .arg(format!("/CN={role}"))
            .args([
                "-addext",
                "basicConstraints=critical,CA:FALSE",
                "-addext",
                "subjectAltName=IP:127.0.0.1",
                "-keyout",
            ])
            .arg(key)
            .arg("-out")
            .arg(cert),
        20,
    )
}

fn member_command(
    i: usize,
    id: &str,
    clients: &[String],
    peers: &[String],
    p: &Path,
    data: &Path,
    client_ca: &Path,
) -> Command {
    let initial = peers
        .iter()
        .enumerate()
        .map(|(i, url)| format!("n{i}={url}"))
        .collect::<Vec<_>>()
        .join(",");
    let name = format!("n{i}");
    let mut cmd = command("etcd");
    cmd.args([
        "--name",
        &name,
        "--initial-cluster",
        &initial,
        "--initial-cluster-token",
        id,
        "--listen-client-urls",
        &clients[i],
        "--advertise-client-urls",
        &clients[i],
        "--listen-peer-urls",
        &peers[i],
        "--initial-advertise-peer-urls",
        &peers[i],
        "--client-cert-auth",
        "--peer-client-cert-auth",
        "--enable-grpc-gateway=false",
        "--logger",
        "zap",
        "--data-dir",
    ])
    .arg(data.join(&name));
    for (prefix, role) in [("", "api"), ("peer-", "peer")] {
        cmd.arg(format!("--{prefix}cert-file"))
            .arg(p.join(format!("{role}-{i}.crt")))
            .arg(format!("--{prefix}key-file"))
            .arg(p.join(format!("{role}-{i}.key")));
    }
    cmd.arg("--trusted-ca-file")
        .arg(client_ca)
        .arg("--peer-trusted-ca-file")
        .arg(p.join("peers.pem"));

    cmd
}

impl Cluster {
    pub(super) fn start(run: &Run, id: &str, spare: bool) -> Result<Self> {
        let mut this = Self::bootstrap(run, id, spare, &[])?;
        this.admission(run)?;
        Ok(this)
    }
    fn bootstrap(run: &Run, id: &str, spare: bool, principals: &[&str]) -> Result<Self> {
        Self::bootstrap_with(run, id, spare, principals, Run::launch)
    }
    fn bootstrap_with(
        run: &Run,
        id: &str,
        spare: bool,
        principals: &[&str],
        launch: fn(&Run, &mut Command, &str) -> Result<Process>,
    ) -> Result<Self> {
        let private = private_dir().tempdir()?;
        let p = private.path();
        run.event(json!({"etcd":output(command("etcd").arg("--version"))?}))?;
        credentials(run, p, "controller")?;
        transport::issue(run, p)?;
        let mut client_ca = p.join("controller.crt");
        if !principals.is_empty() {
            client_ca = roles::trust_bundle(run, p, principals)?;
        }
        let listeners = voter_ports::reserve()?;
        let urls = listeners
            .iter()
            .map(|s| Ok(format!("https://{}", s.local_addr()?)))
            .collect::<std::io::Result<Vec<_>>>()?;
        let (clients, peers) = urls.split_at(3);
        drop(listeners);
        let mut members = Vec::new();
        let mut commands = Vec::new();
        for i in 0..3 {
            let name = format!("n{i}");
            let mut cmd = member_command(i, id, clients, peers, p, p, &client_ca);
            members.push(launch(run, &mut cmd, &name)?);
            commands.push(cmd);
        }
        let mut this = Self {
            members,
            commands,
            initial_status: Value::Null,
            endpoints: clients.to_vec(),
            #[cfg(target_os = "linux")]
            peer_endpoints: peers.to_vec(),
            index: 0,
            seq: 0,
            storage_required: false,
            discard_volume_commit: false,
            #[cfg(target_os = "linux")]
            capacity: None,
            instance: id.to_owned(),
            spare,
            barrier: None,
            #[cfg(target_os = "linux")]
            admission_socket: None,
            private,
        };
        this.initial_status = this.status(run, "startup")?;
        #[cfg(target_os = "linux")]
        transport::observe(run, &this, transport::Phase::Startup)?;
        // A peer certificate alone cannot administer the client API.
        let server = run.dir.join("n0.log");
        let offset = fs::metadata(&server)?.len() as usize;
        let mut unauthorized = this.ctl("peer-0");
        let mut rejected = run.launch(
            unauthorized.args(["put", "owner", "invalid"]),
            "unauthorized",
        )?;
        ensure!(
            rejected.finish(8).is_err() && rejected.0.try_wait()?.is_some(),
            "peer authorized or hung"
        );
        // gRPC may report a broken pipe instead of the TLS alert. Require
        // the verifier's typed client-endpoint rejection during this probe.
        let server_log = fs::read(server)?;
        let window = server_log.get(offset..).context("member log truncated")?;
        ensure!(
            window.split(|b| *b == b'\n').any(rejected_issuer),
            "no server evidence of rejected issuer"
        );
        Ok(this)
    }
    fn admission(&mut self, run: &Run) -> Result<()> {
        let this = self;
        this.cas(run, None, Some("source-1"), true)?;
        this.cas(run, None, Some("duplicate"), false)?;
        // --cluster may order rows by member ID, independently of the
        // process vector. Resolve the actual endpoint just before killing.
        let status = this.status(run, "before-loss")?;
        let (leader, retired, term) = leader_index(&status, &this.endpoints)?;
        this.members[leader].0.kill()?;
        this.members[leader].0.wait()?;
        this.index = (leader + 1) % 3;
        run.event(
            json!({"leader_reaped":leader,"member_id":retired,"term":term,
                "endpoint":this.endpoints[leader],"denied":"member-client","slot_mib":2048,"slots":if this.spare {3} else {2}}),
        )?;
        this.confirm(run, "source-1")?;
        let after: Value = serde_json::from_str(&output(
            this.ctl("controller")
                .args(["endpoint", "status", "-w", "json"]),
        )?)?;
        let elected = after[0]["Status"]["leader"]
            .as_u64()
            .context("no replacement leader")?;
        let new_term = after[0]["Status"]["raftTerm"]
            .as_u64()
            .context("no replacement term")?;
        ensure!(
            new_term > term
                && elected != retired
                && status
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|r| r["Status"]["header"]["member_id"] == elected),
            "no proven election after loss"
        );
        run.event(json!({"replacement_leader":elected,"term":new_term}))?;
        this.cas(run, Some("source-1"), Some("running-1"), true)?;
        // Lose quorum. A timed out write may yet commit, so issue a
        // linearizable read and require unavailability before recovery.
        this.minority_read(run, "minority", "running-1")?;
        this.cas(run, Some("running-1"), Some("admitted-1"), true)?;
        Ok(())
    }

    pub(super) fn minority_read(&mut self, run: &Run, label: &str, owner: &str) -> Result<()> {
        let other = &mut self.members[(self.index + 1) % 3];
        ensure!(other.0.try_wait()?.is_none(), "second member down");
        let pid = other.0.id() as i32;
        ensure!(
            unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
            "stop member"
        );
        let probe = run
            .launch(
                self.ctl("controller")
                    .args(["get", "owner", "--consistency=l"]),
                label,
            )
            .and_then(|mut minority| {
                Ok(minority.finish(9).is_err() && minority.0.try_wait()?.is_some())
            });
        ensure!(
            unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
            "resume member"
        );
        ensure!(
            probe?
                && fs::read_to_string(run.dir.join(format!("{label}.log")))?
                    .contains("deadline exceeded"),
            "minority read did not time out"
        );
        run.event(json!({"minority_read_refused":label,"owner":owner}))?;
        self.confirm(run, owner)
    }

    // Allow elections to settle using reads only. Never replay a write
    // with an ambiguous outcome, even if the controller thinks it failed.
    fn confirm(&self, run: &Run, phase: &str) -> Result<()> {
        for i in 0..3 {
            let name = format!("confirm-{phase}-{i}");
            let mut read = run.launch_query(
                self.ctl("controller").args([
                    "get",
                    "owner",
                    "--consistency=l",
                    "--print-value-only",
                ]),
                &name,
            )?;
            if txn_wait::finish(&mut read, 9).is_ok() {
                let observed = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
                ensure!(
                    observed == format!("{}-{phase}\n", self.instance),
                    "ownership changed after election"
                );
                return Ok(());
            }
        }
        bail!("ownership unavailable after election")
    }
    fn ctl(&self, role: &str) -> Command {
        client(&self.endpoints[self.index], self.private.path(), role)
    }
    fn status(&self, run: &Run, phase: &str) -> Result<Value> {
        for i in 0..4 {
            let name = format!("membership-{phase}-{i}");
            let mut child = run.launch_query(
                self.ctl("controller")
                    .args(["endpoint", "status", "--cluster", "-w", "json"]),
                &name,
            )?;
            if child.finish(9).is_ok() {
                let bytes = fs::read(run.dir.join(format!("{name}.log")))?;
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    if leader_index(&v, &self.endpoints).is_ok() {
                        return Ok(v);
                    }
                }
            }
            sleep(Duration::from_millis(400));
        }
        bail!("no healthy quorum")
    }
    fn cas(
        &mut self,
        run: &Run,
        old: Option<&str>,
        new: Option<&str>,
        expected: bool,
    ) -> Result<()> {
        self.cas_volume(run, old, new, expected, None)
    }
    fn cas_volume(
        &mut self,
        run: &Run,
        old: Option<&str>,
        new: Option<&str>,
        expected: bool,
        volume: Option<&str>,
    ) -> Result<()> {
        self.guarded_volume(run, old, new, expected, volume, None)
    }

    fn guarded_volume(
        &mut self,
        run: &Run,
        old: Option<&str>,
        new: Option<&str>,
        expected: bool,
        volume: Option<&str>,
        admission: Option<(u64, u64)>,
    ) -> Result<()> {
        let id = &self.instance;
        let mut compare = match old {
            None => "version(\"owner\") = \"0\"".to_owned(),
            Some(s) => format!("value(\"owner\") = \"{id}-{s}\""),
        };
        if let Some((epoch, slot)) = admission {
            ensure!(
                old == Some("reloading-1") && new == Some("target-2") && self.spare,
                "invalid replacement"
            );
            compare.push_str(&format!(
                r#"
mod("owner") = "{epoch}"
mod("slots/3") = "{slot}"
mod("audit/{id}/supervisor-fenced") = "{epoch}"
mod("audit/{id}/reloading-1") = "{epoch}""#
            ));
        }
        let mut op = new.map_or_else(|| "del owner".to_owned(), |s| format!("put owner {id}-{s}"));
        if new == Some("staged-1") || matches!(old, Some("staged-1" | "reloading-1")) {
            let digest = volume.context("missing independent cut digest")?;
            ensure!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid cut digest"
            );
            let fence = format!("fence/{id}/source-1");
            // A controller that loses its local policy cannot match a
            // staged NBD cut using the ordinary raw-disk promotion path.
            let prefix = if self.storage_required { "nbd-v1-" } else { "" };
            if self.storage_required && new == Some("target-2") {
                compare.push_str(&format!("\nvalue(\"fence/{id}/storage-1\") = \"{digest}\""));
            }
            if new == Some("staged-1") {
                ensure!(old == Some("reserved-1"), "wrong source epoch");
                compare.push_str(&format!("\nversion(\"{fence}\") = \"0\""));
                op.push_str(&format!("\nput {fence} {prefix}{digest}"));
            } else {
                if new == Some("reloading-1") {
                    ensure!(old == Some("staged-1") && self.spare, "invalid reload");
                    compare.push_str(&format!(
                        "\nversion(\"audit/{id}/target-2\") = \"0\"\nvalue(\"audit/{id}/staged-1\") = \"reserved-1\""
                    ));
                } else {
                    ensure!(new == Some("target-2"), "invalid staged transition");
                    if old == Some("reloading-1") {
                        self.require_spare()?;
                        compare.push_str(&format!(
                            "\nvalue(\"audit/{id}/reloading-1\") = \"staged-1\""
                        ));
                    }
                }
                compare.push_str(&format!("\nvalue(\"{fence}\") = \"{prefix}{digest}\""));
            }
        }
        if matches!(new, Some("fenced-2" | "recovered-3")) {
            let digest = volume.context("missing recovery volume")?;
            ensure!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "bad volume digest"
            );
            let fence = format!("fence/{id}/target-2");
            if new == Some("fenced-2") {
                ensure!(old == Some("target-2"), "wrong fence epoch");
                compare.push_str(&format!("\nversion(\"{fence}\") = \"0\""));
                op.push_str(&format!("\nput {fence} {digest}"));
            } else {
                ensure!(old == Some("fenced-2"), "wrong recovery epoch");
                compare.push_str(&format!("\nvalue(\"{fence}\") = \"{digest}\""));
            }
        }
        let cooldown = format!("cooldown/{id}");
        if matches!(new, Some("reserved-1" | "reverse-3" | "target-2")) {
            compare.push_str(&format!("\nversion(\"{cooldown}\") = \"0\""));
        }
        // Attach only the cooldown to a lease. Expiry must never make an
        // ownerless workload runnable, even if the controller disappears.
        if new == Some("target-2") {
            let label = format!("lease-{}", self.seq);
            let mut grant = run.launch_input(
                self.ctl("controller")
                    .args(["lease", "grant", "330", "-w", "json"]),
                &label,
                Stdio::null(),
                true,
            )?;
            txn_wait::finish(&mut grant, 9)?;
            let lease: Value =
                serde_json::from_slice(&fs::read(run.dir.join(format!("{label}.log")))?)?;
            let key = lease["ID"].as_u64().context("missing lease ID")?;
            ensure!(key != 0 && lease["TTL"] == 330, "bad cooldown lease");
            op.push_str(&format!("\nput {cooldown} target-2 --lease={key:x}"));
        }
        // The extra receiver is a capacity reservation only. It has no
        // activation right or lease and stays charged until target exit.
        if self.spare {
            if new == Some("reserved-1") {
                compare.push_str("\nversion(\"slots/3\") = \"0\"");
                op.push_str(&format!("\nput slots/3 {id}"));
            } else if matches!(
                old,
                Some(
                    "reserved-1"
                        | "cancelled-1"
                        | "staged-1"
                        | "reloading-1"
                        | "target-2"
                        | "fenced-2"
                        | "recovered-3"
                )
            ) {
                compare.push_str(&format!("\nvalue(\"slots/3\") = \"{id}\""));
                if new.is_none() {
                    op.push_str("\ndel slots/3");
                }
            }
        }
        // One durable record per transition. A failed CAS cannot append.
        let record = format!("audit/{id}/{}", new.unwrap_or("released"));
        compare.push_str(&format!("\nversion(\"{record}\") = \"0\""));
        op.push_str(&format!("\nput {record} {}", old.unwrap_or("none")));
        #[cfg(target_os = "linux")]
        if self.capacity.is_some() {
            return self.capacity_transition(
                run,
                old.context("missing prior owner")?,
                new.unwrap_or("released"),
                expected,
                compare,
                op,
            );
        }
        self.transition(run, old, new, expected, &compare, &op)
    }

    // Only the original supervisor may use this after reaping the paused
    // receiver and proving revocation at the NBD provider. Retain the
    // grant as evidence, so the older no-grant path can never accept it.
    #[cfg(target_os = "linux")]
    pub(super) fn admit_retired_grant(
        &mut self,
        run: &Run,
        cut: &str,
        disk: &str,
        grant: PausedGrant,
    ) -> Result<()> {
        let (pid, cancel) = match grant {
            PausedGrant::BeforeIntent(pid) => (pid, false),
            PausedGrant::ReapedBeforeResume(pid) => (pid, true),
        };
        ensure!(self.storage_required && pid != 0, "missing grant identity");
        self.minority_read(run, "retirement-minority", "target-2")?;
        let id = self.instance.clone();
        let mut op = format!(
            "put fence/{id}/retired-2 {cut}\n\
             put fence/{id}/target-2 {disk}\n\
             put owner {id}-recovered-3\n\
             put audit/{id}/recovered-3 target-2"
        );
        let guard = |cut: &str, receiver: u32, intent: u32| {
            self.recovery_guard(cut, disk, Some(receiver), cancel.then_some(intent))
        };
        let exact = guard(cut, pid, pid)?;
        let mut stale = cut.to_owned();
        stale.replace_range(0..1, if cut.starts_with('0') { "1" } else { "0" });
        let mismatches = [guard(cut, pid ^ 1, pid)?, guard(&stale, pid, pid)?];
        if cancel {
            op.push_str(&format!("\nput fence/{id}/cancelled-2 {pid}-{cut}"));
            // Same owner, grant and disks. Change only the activation identity.
            self.transition(
                run,
                Some("target-2"),
                Some("intent-mismatch"),
                false,
                &guard(cut, pid, pid ^ 1)?,
                "get owner",
            )?;
        }
        for compare in mismatches {
            self.transition(
                run,
                Some("target-2"),
                Some("grant-mismatch"),
                false,
                &compare,
                "get owner",
            )?;
        }
        for expected in [true, false] {
            self.transition(
                run,
                Some("target-2"),
                Some("recovered-3"),
                expected,
                &exact,
                &op,
            )?;
        }
        self.confirm(run, "recovered-3")
    }

    pub(super) fn admit_frozen(&mut self, run: &Run, cut: &str, disk: &str) -> Result<()> {
        self.minority_read(run, "frozen-minority", "target-2")?;
        self.undispatched(run, &"0".repeat(64), disk, false)?;
        self.undispatched(run, cut, disk, true)?;
        self.undispatched(run, cut, disk, false)?;
        self.confirm(run, "recovered-3")
    }

    // Only the live controller that held QMP paused and reaped both
    // children can use this. A missing claim alone cannot prove non-use.
    pub(super) fn undispatched(
        &mut self,
        run: &Run,
        cut: &str,
        disk: &str,
        expected: bool,
    ) -> Result<()> {
        let compare = self.frozen_guard(cut, disk, None)?;
        let id = &self.instance;
        let op = format!(
            "put owner {id}-recovered-3\n\
            put fence/{id}/target-2 {disk}\n\
            put audit/{id}/recovered-3 target-2"
        );
        self.transition(
            run,
            Some("target-2"),
            Some("recovered-3"),
            expected,
            &compare,
            &op,
        )
    }

    fn frozen_guard(&self, cut: &str, disk: &str, granted: Option<u32>) -> Result<String> {
        self.recovery_guard(cut, disk, granted, None)
    }

    fn recovery_guard(
        &self,
        cut: &str,
        disk: &str,
        granted: Option<u32>,
        cancelled: Option<u32>,
    ) -> Result<String> {
        ensure!(
            !self.spare
                && [cut, disk]
                    .iter()
                    .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())),
            "invalid frozen admission"
        );
        let id = &self.instance;
        let prefix = if self.storage_required { "nbd-v1-" } else { "" };
        let activation = if let Some(pid) = cancelled {
            ensure!(
                self.storage_required && granted.is_some(),
                "missing cancelled grant"
            );
            format!(
                "value(\"activation/{id}/target-2\") = \"{pid}-{cut}\"\n\
                 version(\"activation/{id}/target-2\") = \"1\"\n\
                 version(\"fence/{id}/cancelled-2\") = \"0\""
            )
        } else {
            format!("version(\"activation/{id}/target-2\") = \"0\"")
        };
        let mut compare = format!(
            "value(\"owner\") = \"{id}-target-2\"\n\
            value(\"fence/{id}/source-1\") = \"{prefix}{cut}\"\n\
            value(\"audit/{id}/target-2\") = \"staged-1\"\n\
            {activation}\n\
            version(\"fence/{id}/target-2\") = \"0\"\n\
            version(\"audit/{id}/recovered-3\") = \"0\""
        );
        if self.storage_required {
            let grant = match granted {
                Some(pid) => format!(
                    "value(\"fence/{id}/destination-2\") = \"{pid}-{cut}\"\n\
                     version(\"fence/{id}/destination-2\") = \"1\""
                ),
                None => format!("version(\"fence/{id}/destination-2\") = \"0\""),
            };
            // The transfer fence binds both records to one cut. Refuse
            // even a granted-but-undispatched destination in this path.
            compare.push_str(&format!(
                "\nvalue(\"fence/{id}/storage-1\") = \"{cut}\"\n\
                 {grant}\n\
                 version(\"fence/{id}/retired-2\") = \"0\""
            ));
        }
        Ok(compare)
    }

    #[cfg(target_os = "linux")]
    pub(super) fn check_grant_only(
        &mut self,
        run: &Run,
        cut: &str,
        disk: &str,
        pid: u32,
        expected: bool,
    ) -> Result<()> {
        ensure!(self.storage_required && pid > 0, "missing storage grant");
        let present = self.frozen_guard(cut, disk, Some(pid))?;
        self.transition(
            run,
            Some("target-2"),
            Some("grant-only"),
            expected,
            &present,
            "get owner",
        )
    }

    pub(super) fn transition(
        &mut self,
        run: &Run,
        old: Option<&str>,
        new: Option<&str>,
        expected: bool,
        compare: &str,
        op: &str,
    ) -> Result<()> {
        self.transition_as(
            run,
            ("controller", self.ctl("controller")),
            old,
            new,
            expected,
            (compare, op),
        )
    }
    fn transition_as(
        &mut self,
        run: &Run,
        actor: (&str, Command),
        old: Option<&str>,
        new: Option<&str>,
        expected: bool,
        transaction: (&str, &str),
    ) -> Result<()> {
        let (compare, op) = transaction;
        let (principal, mut command) = actor;
        let id = &self.instance;
        self.seq += 1;
        let name = format!("txn-{}", self.seq);
        let path = run.dir.join(format!("{name}.in"));
        fs::write(&path, format!("{compare}\n\n{op}\n\nget owner\n\n"))?;
        let launched = Instant::now();
        let mut child =
            run.launch_input(command.arg("txn"), &name, File::open(path)?.into(), true)?;
        let wait = txn_wait::finish(&mut child, 9)?;
        let launch_to_reap_us = launched.elapsed().as_micros();
        if self.discard_volume_commit
            && expected
            && old == Some("staged-1")
            && new == Some("target-2")
        {
            // The transport process exited. Discard its transaction reply
            // unread. The caller must confirm decision and audit by quorum.
            self.discard_volume_commit = false;
            fs::remove_file(run.dir.join(format!("{name}.log")))?;
            return run.event(json!({"discarded_commit_reply":name,"instance":id,
                "wait":wait,"launch_to_reap_us":launch_to_reap_us}));
        }
        let response = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        let result = response
            .lines()
            .find(|l| matches!(*l, "SUCCESS" | "FAILURE"))
            .context("no transaction result")?;
        run.event(json!({"transaction":name,"from":old,"to":new,"instance":id,
            "result":result,"actor":principal,"wait":wait,"launch_to_reap_us":launch_to_reap_us}))?;
        ensure!(
            (result == "SUCCESS") == expected,
            "unexpected {name} outcome: {response}"
        );
        Ok(())
    }
    // Exercise contention using the lab controller identity. Only try
    // acquiring an empty third slot or releasing its own reservation.
    fn contend(&self, run: &Run, label: &str, release: bool) -> Result<String> {
        let path = run.dir.join(format!("{label}.in"));
        let txn = if release {
            "value(\"slots/3\") = \"competitor\"\n\ndel slots/3\n\nget slots/3\n\n"
        } else {
            "version(\"slots/3\") = \"0\"\n\nput slots/3 competitor\n\nget slots/3\n\n"
        };
        fs::write(&path, txn)?;
        let mut child = run.launch_input(
            self.ctl("controller").arg("txn"),
            label,
            File::open(path)?.into(),
            true,
        )?;
        child.finish(9)?;
        Ok(fs::read_to_string(run.dir.join(format!("{label}.log")))?)
    }
    pub(super) fn reserve(&mut self, run: &Run) -> Result<()> {
        #[cfg(target_os = "linux")]
        if self.delegated_reserve()? {
            return Ok(());
        }
        if self.spare {
            ensure!(
                self.contend(run, "occupy-slot", false)?.lines().next() == Some("SUCCESS"),
                "could not occupy spare slot"
            );
            self.cas(run, Some("admitted-1"), Some("reserved-1"), false)?;
            self.confirm(run, "admitted-1")?;
            ensure!(
                self.contend(run, "free-slot", true)?.lines().next() == Some("SUCCESS"),
                "competing reservation changed"
            );
            run.event(json!({"slot":3,"busy_admission_denied":true,"owner":"admitted-1"}))?;
        }
        self.cas(run, Some("admitted-1"), Some("reserved-1"), true)?;
        self.cas(run, Some("admitted-1"), Some("reserved-1"), false)?;
        if self.spare {
            for (name, release) in [("competing-slot", false), ("stale-release", true)] {
                let reply = self.contend(run, name, release)?;
                ensure!(
                    reply
                        .lines()
                        .eq(["FAILURE", "", "slots/3", self.instance.as_str()]),
                    "unexpected spare admission reply: {reply}"
                );
            }
            run.event(
                json!({"slot":3,"instance":self.instance,"competing_claim_denied":true,
                      "stale_release_denied":true}),
            )?;
        }
        Ok(())
    }
    pub(super) fn cancel_standby(&mut self, run: &Run) -> Result<()> {
        #[cfg(target_os = "linux")]
        if self.delegated_cancel(false)? {
            return Ok(());
        }
        self.cas(run, Some("reserved-1"), Some("cancelled-1"), true)?;
        self.cas(run, Some("reserved-1"), Some("target-2"), false)?;
        self.confirm(run, "cancelled-1")
    }
    pub(super) fn release_cancelled(&mut self, run: &Run) -> Result<()> {
        #[cfg(target_os = "linux")]
        if self.delegated_cancel(true)? {
            return Ok(());
        }
        self.cas(run, Some("cancelled-1"), None, true)?;
        self.verify_spare_release(run)
    }
    pub(super) fn commit(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("reserved-1"), Some("target-2"), true)?;
        self.cas(run, Some("reserved-1"), Some("target-2"), false)?;
        self.verify_commit(run, "reserved-1").map(|_| ())
    }
    pub(super) fn stage_cut(&mut self, run: &Run, digest: &str) -> Result<()> {
        self.cas_volume(
            run,
            Some("reserved-1"),
            Some("staged-1"),
            true,
            Some(digest),
        )?;
        self.confirm(run, "staged-1")
    }
    #[cfg(target_os = "linux")]
    pub(super) fn stage_storage(&mut self, run: &Run, digest: &str, mode: &str) -> Result<()> {
        if self.delegated_stage(digest, mode)? {
            return run.event(json!({"phase":"storage-ack","cut":digest,"observer":true}));
        }
        self.storage_required = true;
        self.stage_cut(run, digest)?;
        self.storage_required = false;
        self.cas_volume(run, Some("staged-1"), Some("target-2"), false, Some(digest))?;
        self.storage_required = true;
        self.cas_volume(run, Some("staged-1"), Some("target-2"), false, Some(digest))?;
        if mode == "missing" {
            return run.event(json!({"phase":"storage-ack-omitted"}));
        }
        let id = &self.instance;
        let key = format!("fence/{id}/storage-1");
        let compare=format!(
            "value(\"owner\") = \"{id}-staged-1\"\nvalue(\"fence/{id}/source-1\") = \"nbd-v1-{digest}\"\nversion(\"{key}\") = \"0\""
        );
        let mut value = digest.to_owned();
        if mode == "mismatch" {
            value.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
        }
        let op = format!("put {key} {value}");
        for expected in [true, false] {
            self.transition(
                run,
                Some("staged-1"),
                Some("storage-fenced"),
                expected,
                &compare,
                &op,
            )?;
        }
        run.event(json!({"phase":"storage-ack","cut":value}))
    }
    pub(super) fn require_staged(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("reserved-1"), Some("rollback-1"), false)?;
        self.confirm(run, "staged-1")
    }
    pub(super) fn require_spare(&self) -> Result<()> {
        ensure!(self.spare, "no third slot reserved");
        Ok(())
    }

    // A single read-only transaction prevents combining an older fence
    // with a later owner or capacity reservation across a leadership change.
    pub(super) fn check_fp_fence(&mut self, run: &Run, cut: &str) -> Result<()> {
        ensure!(
            cut.len() == 64 && cut.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad FP cut"
        );
        #[cfg(target_os = "linux")]
        if self.delegated_seal(cut)? {
            return run.event(json!({"phase":"fp-fence-verified","cut":cut,"observer":true}));
        }
        self.require_staged(run)?;
        let id = &self.instance;
        let prefix = if self.storage_required { "nbd-v1-" } else { "" };
        let mut compare = format!(
            "value(\"owner\") = \"{id}-staged-1\"\nvalue(\"fence/{id}/source-1\") = \"{prefix}{cut}\"\nversion(\"audit/{id}/target-2\") = \"0\""
        );
        if self.storage_required {
            compare.push_str(&format!("\nvalue(\"fence/{id}/storage-1\") = \"{cut}\""));
        }
        if self.spare {
            compare.push_str(&format!("\nvalue(\"slots/3\") = \"{id}\""));
        }
        self.transition(
            run,
            Some("staged-1"),
            Some("staged-1"),
            true,
            &compare,
            "get owner",
        )?;
        run.event(json!({"phase":"fp-fence-verified","cut":cut,"spare_reserved":self.spare}))
    }
    pub(super) fn reject_partial_cut(&mut self, run: &Run) -> Result<()> {
        self.cas_volume(
            run,
            Some("staged-1"),
            Some("target-2"),
            false,
            Some(&"0".repeat(64)),
        )?;
        self.confirm(run, "reserved-1")?;
        let key = format!("fence/{}/source-1", self.instance);
        let reply: Value = serde_json::from_str(&output(self.ctl("controller").args([
            "get",
            &key,
            "--consistency=l",
            "-w",
            "json",
        ]))?)?;
        ensure!(
            reply["header"]["revision"].is_number()
                && reply.get("kvs").is_none()
                && reply.get("count").is_none_or(|count| count == 0),
            "unexpected source fence"
        );
        Ok(())
    }
    pub(super) fn admit_reload(&mut self, run: &Run, digest: &str) -> Result<()> {
        self.require_spare()?;
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad reload digest"
        );
        let mut wrong = digest.to_owned();
        wrong.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
        for (value, expected) in [(wrong.as_str(), false), (digest, true), (digest, false)] {
            self.cas_volume(
                run,
                Some("staged-1"),
                Some("reloading-1"),
                expected,
                Some(value),
            )?;
        }
        // Even an otherwise valid commit from the old receiver must fail.
        self.cas_volume(run, Some("staged-1"), Some("target-2"), false, Some(digest))?;
        self.confirm(run, "reloading-1")
    }

    #[cfg(target_os = "linux")]
    pub(super) fn commit_volume(&mut self, run: &Run, pin: &str) -> Result<()> {
        self.minority_read(run, "volume-minority", "staged-1")?;
        self.commit_volume_worker(run, pin)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn commit_volume_worker(&mut self, run: &Run, pin: &str) -> Result<()> {
        self.discard_volume_commit = true;
        self.commit_cut(run, pin, false, None)?;
        ensure!(!self.discard_volume_commit, "commit reply fault missed");
        let id = &self.instance;
        let compare = format!(
            r#"value("owner") = "{id}-target-2"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "{pin}""#
        );
        self.transition(
            run,
            Some("target-2"),
            Some("target-2"),
            true,
            &compare,
            "get owner",
        )
    }

    pub(super) fn commit_cut(
        &mut self,
        run: &Run,
        digest: &str,
        reload: bool,
        admission: Option<(u64, u64)>,
    ) -> Result<()> {
        #[cfg(target_os = "linux")]
        if self.delegated_commit(digest, reload, admission)? {
            return Ok(());
        }
        if let Some((epoch, slot)) = admission {
            ensure!(epoch > 0 && slot > 0, "missing admission revisions");
            for stale in [(epoch - 1, slot), (epoch, slot - 1)] {
                self.guarded_volume(
                    run,
                    Some("reloading-1"),
                    Some("target-2"),
                    false,
                    Some(digest),
                    Some(stale),
                )?;
            }
        }
        let mut wrong = digest.to_owned();
        wrong.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
        for (value, expected) in [(wrong.as_str(), false), (digest, true), (digest, false)] {
            self.guarded_volume(
                run,
                Some(if reload { "reloading-1" } else { "staged-1" }),
                Some("target-2"),
                expected,
                Some(value),
                admission,
            )?;
        }
        self.verify_commit(run, if reload { "reloading-1" } else { "staged-1" })
            .map(|_| ())
    }
    fn verify_commit(&mut self, run: &Run, from: &str) -> Result<u64> {
        // A fresh etcdctl process has no in-memory placement policy. It
        // presents the current epoch and a previously unused operation.
        self.cas(run, Some("target-2"), Some("reverse-3"), false)?;
        self.readback_commit(run, from)
    }
    fn readback_commit(&self, run: &Run, from: &str) -> Result<u64> {
        let (snapshot, revision, lease) = commit::read(self, run, from)?;
        let ttl: Value = serde_json::from_str(&output(self.ctl("controller").args([
            "lease",
            "timetolive",
            &format!("{lease:x}"),
            "-w",
            "json",
        ]))?)?;
        ensure!(
            ttl["id"] == lease && ttl["ttl"].as_u64().unwrap_or_default() >= 300,
            "short cooldown"
        );
        run.event(json!({"commit_revision":revision,"commit_snapshot":snapshot,"from":from,"cooldown_remaining_s":ttl["ttl"],"reverse_cas":false}))?;
        Ok(revision)
    }
    pub(super) fn require_fenced(&mut self, run: &Run) -> Result<()> {
        // A stale source must fail even though the committed owner died.
        self.cas(run, Some("reserved-1"), Some("rollback-1"), false)?;
        self.confirm(run, "target-2")
    }
    pub(super) fn release(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("target-2"), None, true)?;
        self.verify_spare_release(run)
    }
    fn verify_spare_release(&self, run: &Run) -> Result<()> {
        if self.spare {
            let reply: Value = serde_json::from_str(&output(self.ctl("controller").args([
                "get",
                "slots/3",
                "--consistency=l",
                "-w",
                "json",
            ]))?)?;
            ensure!(
                reply["header"]["revision"].is_number() && reply.get("kvs").is_none(),
                "spare slot remains reserved"
            );
            run.event(json!({"slot":3,"released":true,"revision":reply["header"]["revision"]}))?;
        }
        Ok(())
    }

    fn pair_inventory(&self) -> bool {
        #[cfg(target_os = "linux")]
        return self.capacity.is_some();
        #[cfg(not(target_os = "linux"))]
        false
    }
    fn records(&self, run: &Run, label: &str, volume: bool) -> Result<Value> {
        let mut read = run.launch_query(
            self.ctl(if volume { "root" } else { "controller" }).args([
                "get",
                "",
                "--prefix",
                "--consistency=l",
                "-w",
                "json",
            ]),
            label,
        )?;
        read.finish(9)?;
        let mut response: Value =
            serde_json::from_slice(&fs::read(run.dir.join(format!("{label}.log")))?)?;
        // A durable volume adds staged audit, source fence and four move keys.
        let keys = response["kvs"]
            .as_array()
            .context("missing store records")?;
        let leased = keys
            .iter()
            .filter(|k| k["lease"].as_u64().unwrap_or(0) > 0)
            .count();
        let expired = self.pair_inventory() && self.pair_lock_absent(keys)?;
        // A retired pair has three extra records. The cooldown is the
        // only leased key, and may already have expired in this profile.
        let expected = if volume {
            13
        } else if self.pair_inventory() {
            10
        } else {
            7
        };
        ensure!(
            keys.len() + usize::from(expired) == expected && leased == usize::from(!expired),
            "unexpected store contents"
        );
        Ok(response["kvs"].take())
    }

    fn pair_lock_absent(&self, keys: &[Value]) -> Result<bool> {
        #[cfg(target_os = "linux")]
        {
            let name =
                openssl::base64::encode_block(format!("cooldown/{}", self.instance).as_bytes());
            Ok(!keys.iter().any(|k| k["key"] == name))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = keys;
            bail!("pair inventory requires Linux")
        }
    }

    pub(super) fn crash_store(&mut self, run: &Run) -> Result<Value> {
        self.stop_voters(run, false)
    }
    fn stop_voters(&mut self, run: &Run, volume: bool) -> Result<Value> {
        let before = self.records(run, "pre-crash", volume)?;
        let mut killed = 0;
        for member in &mut self.members {
            if member.0.try_wait()?.is_none() {
                member.0.kill()?;
                member.0.wait()?;
                killed += 1;
            }
        }
        ensure!(killed == 2, "unexpected running quorum");
        let mut probe = run.launch_query(
            self.ctl("controller")
                .args(["get", "owner", "--consistency=l"]),
            "store-down",
        )?;
        ensure!(
            probe.finish(9).is_err()
                && probe.0.try_wait()?.is_some()
                && fs::read_to_string(run.dir.join("store-down.stderr"))?
                    .contains("deadline exceeded"),
            "missing failed quorum read"
        );
        run.event(json!({"phase":"store-down","members_running":0}))?;
        Ok(before)
    }

    pub(super) fn restart_store(&mut self, run: &Run, before: Value) -> Result<()> {
        self.restore_voters(run, before, false)
    }
    #[cfg(target_os = "linux")]
    pub(super) fn restart_volume(&mut self, run: &Run) -> Result<()> {
        let snapshot = self.stop_voters(run, true)?;
        if std::env::var("AOS_VOTER_MODE").as_deref() == Ok("park") {
            persist::capture_previous(self)?;
        }
        self.restore_voters(run, snapshot, true)
    }
    fn restore_voters(&mut self, run: &Run, before: Value, volume: bool) -> Result<()> {
        for (i, cmd) in self.commands.iter_mut().enumerate() {
            self.members[i] = run.launch(cmd, &format!("restart-n{i}"))?;
        }
        let restored = self.status(run, "restart")?;
        #[cfg(target_os = "linux")]
        transport::observe(run, self, transport::Phase::Restart)?;
        let (_, _, term) = leader_index(&restored, &self.endpoints)?;
        let previous: Value = serde_json::from_slice(&fs::read(run.dir.join("pre-crash.log"))?)?;
        ensure!(
            term > previous["header"]["raft_term"]
                .as_u64()
                .context("no prior term")?,
            "no fresh election"
        );
        for row in restored.as_array().context("missing restarted members")? {
            let prior = self
                .initial_status
                .as_array()
                .context("missing initial status")?
                .iter()
                .find(|r| r["Endpoint"] == row["Endpoint"])
                .context("member changed")?;
            for key in ["cluster_id", "member_id"] {
                let id = row["Status"]["header"][key]
                    .as_u64()
                    .context("missing durable identity")?;
                ensure!(id != 0 && prior["Status"]["header"][key] == id, "new {key}");
            }
        }
        ensure!(
            self.records(run, "post-crash", volume)? == before,
            "store changed after restart"
        );
        if self.pair_inventory() {
            // Only the independent reconciler can consume a certified exit.
            self.confirm(run, "target-2")?;
        } else {
            self.require_fenced(run)?;
            self.cas(run, Some("target-2"), Some("reverse-3"), false)?;
        }
        ensure!(
            self.records(run, "post-replay", volume)? == before,
            "replay changed store"
        );
        run.event(json!({"phase":"store-restored","term":term,"unchanged_keys":before.as_array().unwrap().len()}))
    }

    // Observe a real expiry without granting the workload a time-based lease.
    pub(super) fn cooldown(&mut self, run: &Run) -> Result<u128> {
        let start = Instant::now();
        let key = format!("cooldown/{}", self.instance);
        let audit = format!("audit/{}/target-2", self.instance);
        let read = |cluster: &Self, name: &str| -> Result<Value> {
            let raw = output(cluster.ctl("controller").args([
                "get",
                name,
                "--consistency=l",
                "-w",
                "json",
            ]))?;
            let value: Value = serde_json::from_str(&raw)?;
            ensure!(
                value["header"]["revision"].as_u64().is_some(),
                "missing store revision"
            );
            Ok(value)
        };
        let owner = read(self, "owner")?;
        let revision = owner["kvs"][0]["mod_revision"]
            .as_u64()
            .context("no durable owner")?;
        let present = |cluster: &Self| -> Result<bool> {
            let lock = read(cluster, &key)?;
            if lock.get("kvs").is_none() && lock.get("count").is_none_or(|n| n == 0) {
                return Ok(false);
            }
            ensure!(
                lock["count"] == 1 && lock["kvs"][0]["mod_revision"] == revision,
                "cooldown key replaced"
            );
            Ok(true)
        };
        ensure!(present(self)?, "cooldown already absent");
        run.event(json!({"phase":"cooldown-start","owner_revision":revision}))?;
        sleep(Duration::from_secs(300));
        ensure!(present(self)?, "cooldown expired early");
        self.cas(run, Some("target-2"), Some("reverse-3"), false)?;
        while present(self)? {
            ensure!(
                start.elapsed() < Duration::from_secs(360),
                "cooldown failed to expire"
            );
            sleep(Duration::from_secs(1));
        }
        let elapsed = start.elapsed().as_millis();
        self.confirm(run, "target-2")?;
        for name in ["owner", &audit] {
            let value = read(self, name)?;
            ensure!(
                value["kvs"][0]["mod_revision"] == revision,
                "ownership or audit changed"
            );
        }
        run.event(
            json!({"phase":"cooldown-expired","owner_revision":revision,"observed_ms":elapsed}),
        )?;
        Ok(elapsed)
    }

    pub(super) fn release_after_expiry(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("reserved-1"), Some("rollback-1"), false)?;
        self.cas(run, Some("target-2"), Some("reverse-3"), true)?;
        self.cas(run, Some("target-2"), None, false)?;
        self.cas(run, Some("reverse-3"), None, true)
    }

    pub(super) fn recover_volume(&mut self, run: &Run, stale: &str, current: &str) -> Result<()> {
        ensure!(stale != current, "no durable post-transfer change");
        self.cas_volume(
            run,
            Some("fenced-2"),
            Some("recovered-3"),
            false,
            Some(current),
        )?;
        self.cas_volume(run, Some("target-2"), Some("fenced-2"), true, Some(current))?;
        self.admit_fenced(run, stale, current)
    }

    pub(super) fn admit_fenced(&mut self, run: &Run, stale: &str, current: &str) -> Result<()> {
        ensure!(stale != current, "no durable post-transfer change");
        self.cas_volume(
            run,
            Some("fenced-2"),
            Some("recovered-3"),
            false,
            Some(stale),
        )?;
        self.cas_volume(
            run,
            Some("fenced-2"),
            Some("recovered-3"),
            true,
            Some(current),
        )?;
        self.cas_volume(
            run,
            Some("fenced-2"),
            Some("recovered-3"),
            false,
            Some(current),
        )?;
        self.cas(run, Some("target-2"), None, false)?;
        self.confirm(run, "recovered-3")
    }

    pub(super) fn release_recovery(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("recovered-3"), None, true)
    }
}

fn leader_index(status: &Value, endpoints: &[String]) -> Result<(usize, u64, u64)> {
    let rows = status.as_array().context("no members")?;
    ensure!(
        rows.len() == 3 && endpoints.len() == 3,
        "incomplete cluster"
    );
    let leader = rows[0]["Status"]["leader"]
        .as_u64()
        .context("missing leader")?;
    let term = rows[0]["Status"]["raftTerm"]
        .as_u64()
        .context("missing term")?;
    let mut ids = std::collections::HashSet::new();
    let mut selected = None;
    for (i, url) in endpoints.iter().enumerate() {
        let row = rows
            .iter()
            .find(|r| r["Endpoint"] == *url)
            .context("unknown endpoint")?;
        let id = row["Status"]["header"]["member_id"]
            .as_u64()
            .context("missing member")?;
        ensure!(
            id != 0
                && ids.insert(id)
                && term > 0
                && row["Status"]["leader"] == leader
                && row["Status"]["raftTerm"] == term,
            "inconsistent election"
        );
        if id == leader {
            selected = Some(i);
        }
    }
    Ok((selected.context("unidentified leader")?, leader, term))
}

fn rejected_issuer(line: &[u8]) -> bool {
    serde_json::from_slice::<Value>(line).is_ok_and(|v| {
        v["msg"] == "rejected connection on client endpoint"
            && v["error"]
                .as_str()
                .is_some_and(|e| e.contains("x509: certificate signed by unknown authority"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resolve_election_by_endpoint() {
        let urls = ["n0".into(), "n1".into(), "n2".into()];
        let row = |url: &str, id: u64| json!({"Endpoint":url,"Status":{"header":{"member_id":id},"leader":7,"raftTerm":3}});
        let mut rows = json!([row("n2", 7), row("n0", 9), row("n1", 8)]);
        assert_eq!(leader_index(&rows, &urls).unwrap(), (2, 7, 3));
        rows[1]["Status"]["leader"] = json!(9);
        assert!(leader_index(&rows, &urls).is_err());
        rows[1] = row("n0", 7);
        assert!(leader_index(&rows, &urls).is_err());
        rows[1] = row("other", 9);
        assert!(leader_index(&rows, &urls).is_err());
    }
    #[test]
    fn require_client_side_of_membership_boundary() {
        assert!(rejected_issuer(br#"{"msg":"rejected connection on client endpoint","error":"tls: failed to verify certificate: x509: certificate signed by unknown authority"}"#));
        assert!(!rejected_issuer(br#"{"msg":"rejected connection on peer endpoint","error":"x509: certificate signed by unknown authority"}"#));
        assert!(!rejected_issuer(
            br#"{"msg":"rejected connection on client endpoint","error":"broken pipe"}"#
        ));
    }
}

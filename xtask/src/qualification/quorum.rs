//! Disposable three-member control store. One controller, two fixed-capacity
//! QEMU slots, one workload. The controller alone can reach the QMP sockets.
//! Store transactions serialize intent. wait(2) is the actual local fence.
use super::*;
use std::net::TcpListener;

pub(super) struct Cluster {
    members: Vec<Process>,
    endpoints: Vec<String>,
    index: usize,
    seq: u32,
    instance: String,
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

fn credentials(run: &Run, p: &Path, role: &str) -> Result<()> {
    let key = p.join(format!("{role}.key"));
    let cert = p.join(format!("{role}.crt"));
    run.step(
        role,
        command("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj",
            ])
            .arg(format!("/CN={role}"))
            .args(["-addext", "subjectAltName=IP:127.0.0.1", "-keyout"])
            .arg(key)
            .arg("-out")
            .arg(cert),
        20,
    )
}

impl Cluster {
    pub(super) fn start(run: &Run, id: &str) -> Result<Self> {
        let private = private_dir().tempdir()?;
        let p = private.path();
        run.event(json!({"etcd":output(command("etcd").arg("--version"))?}))?;
        // Two isolated trust bundles. Members share a lab-only peer identity.
        for role in ["member", "controller"] {
            credentials(run, p, role)?;
        }
        let listeners = (0..6)
            .map(|_| TcpListener::bind(("127.0.0.1", 0)))
            .collect::<std::io::Result<Vec<_>>>()?;
        let urls = listeners
            .iter()
            .map(|s| Ok(format!("https://{}", s.local_addr()?)))
            .collect::<std::io::Result<Vec<_>>>()?;
        let (clients, peers) = urls.split_at(3);
        let initial = peers
            .iter()
            .enumerate()
            .map(|(i, url)| format!("n{i}={url}"))
            .collect::<Vec<_>>()
            .join(",");
        drop(listeners);
        let mut members = Vec::new();
        for i in 0..3 {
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
            .arg(p.join(&name));
            for prefix in ["", "peer-"] {
                cmd.arg(format!("--{prefix}cert-file"))
                    .arg(p.join("member.crt"))
                    .arg(format!("--{prefix}key-file"))
                    .arg(p.join("member.key"));
            }
            cmd.arg("--trusted-ca-file")
                .arg(p.join("controller.crt"))
                .arg("--peer-trusted-ca-file")
                .arg(p.join("member.crt"));
            members.push(run.launch(&mut cmd, &name)?);
        }
        let mut this = Self {
            members,
            endpoints: clients.to_vec(),
            index: 0,
            seq: 0,
            instance: id.to_owned(),
            private,
        };
        let status = this.status(run)?;
        let rows = status.as_array().context("no members")?;
        ensure!(rows.len() == 3, "incomplete cluster");
        let leader = rows
            .iter()
            .position(|s| {
                s["Status"]["leader"].as_u64().is_some_and(|leader| {
                    leader != 0 && Some(leader) == s["Status"]["header"]["member_id"].as_u64()
                })
            })
            .context("missing leader")?;
        // A peer certificate alone cannot administer the client API.
        let server = run.dir.join("n0.log");
        let offset = fs::metadata(&server)?.len() as usize;
        let mut unauthorized = this.ctl("member");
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
        this.cas(run, None, Some("source-1"), true)?;
        this.cas(run, None, Some("duplicate"), false)?;
        this.members[leader].0.kill()?;
        this.members[leader].0.wait()?;
        this.index = (leader + 1) % 3;
        run.event(
            json!({"leader_reaped":leader,"denied":"member-client","slot_mib":2048,"slots":2}),
        )?;
        this.confirm(run, "source-1")?;
        this.cas(run, Some("source-1"), Some("running-1"), true)?;
        // Lose quorum. A timed out write may yet commit, so issue a
        // linearizable read and require unavailability before recovery.
        let other = &mut this.members[(leader + 2) % 3];
        ensure!(other.0.try_wait()?.is_none(), "second member down");
        let pid = other.0.id() as i32;
        ensure!(
            unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
            "stop member"
        );
        let mut minority = run.launch(
            this.ctl("controller")
                .args(["get", "owner", "--consistency=l"]),
            "minority",
        )?;
        let unavailable = minority.finish(9).is_err() && minority.0.try_wait()?.is_some();
        ensure!(
            unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
            "resume member"
        );
        ensure!(
            unavailable
                && fs::read_to_string(run.dir.join("minority.log"))?.contains("deadline exceeded"),
            "minority read did not time out"
        );
        this.confirm(run, "running-1")?;
        this.cas(run, Some("running-1"), Some("admitted-1"), true)?;
        Ok(this)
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
            if read.finish(9).is_ok() {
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
        let mut cmd = command("etcdctl");
        cmd.args([
            "--insecure-transport=false",
            "--command-timeout=5s",
            "--endpoints",
            &self.endpoints[self.index],
            "--cacert",
        ])
        .arg(self.private.path().join("member.crt"))
        .arg("--cert")
        .arg(self.private.path().join(format!("{role}.crt")))
        .arg("--key")
        .arg(self.private.path().join(format!("{role}.key")));
        cmd
    }
    fn status(&self, run: &Run) -> Result<Value> {
        for i in 0..4 {
            let name = format!("membership-{i}");
            let mut child = run.launch_query(
                self.ctl("controller")
                    .args(["endpoint", "status", "--cluster", "-w", "json"]),
                &name,
            )?;
            if child.finish(9).is_ok() {
                let bytes = fs::read(run.dir.join(format!("{name}.log")))?;
                if let Ok(v) = serde_json::from_slice::<Value>(&bytes) {
                    if v.as_array().is_some_and(|rows| {
                        rows.len() == 3
                            && rows
                                .iter()
                                .all(|s| s["Status"]["leader"].as_u64().unwrap_or(0) > 0)
                    }) {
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
        let id = &self.instance;
        let mut compare = match old {
            None => "version(\"owner\") = \"0\"".to_owned(),
            Some(s) => format!("value(\"owner\") = \"{id}-{s}\""),
        };
        let mut op = new.map_or_else(|| "del owner".to_owned(), |s| format!("put owner {id}-{s}"));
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
            grant.finish(9)?;
            let lease: Value =
                serde_json::from_slice(&fs::read(run.dir.join(format!("{label}.log")))?)?;
            let key = lease["ID"].as_u64().context("missing lease ID")?;
            ensure!(key != 0 && lease["TTL"] == 330, "bad cooldown lease");
            op.push_str(&format!("\nput {cooldown} target-2 --lease={key:x}"));
        }
        // One durable record per transition. A failed CAS cannot append.
        let record = format!("audit/{id}/{}", new.unwrap_or("released"));
        compare.push_str(&format!("\nversion(\"{record}\") = \"0\""));
        op.push_str(&format!("\nput {record} {}", old.unwrap_or("none")));
        self.seq += 1;
        let name = format!("txn-{}", self.seq);
        let path = run.dir.join(format!("{name}.in"));
        fs::write(&path, format!("{compare}\n\n{op}\n\nget owner\n\n"))?;
        let mut child = run.launch_input(
            self.ctl("controller").arg("txn"),
            &name,
            File::open(path)?.into(),
            true,
        )?;
        child.finish(9)?;
        let response = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        let result = response
            .lines()
            .find(|l| matches!(*l, "SUCCESS" | "FAILURE"))
            .context("no transaction result")?;
        ensure!(
            (result == "SUCCESS") == expected,
            "unexpected {name} outcome: {response}"
        );
        run.event(json!({"transaction":name,"from":old,"to":new,"instance":id,"result":result}))
    }
    pub(super) fn reserve(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("admitted-1"), Some("reserved-1"), true)?;
        self.cas(run, Some("admitted-1"), Some("reserved-1"), false)
    }
    pub(super) fn commit(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("reserved-1"), Some("target-2"), true)?;
        self.cas(run, Some("reserved-1"), Some("target-2"), false)?;
        // A fresh etcdctl process has no in-memory placement policy. It
        // presents the current epoch and a previously unused operation.
        self.cas(run, Some("target-2"), Some("reverse-3"), false)?;
        self.confirm(run, "target-2")?;
        let key = format!("cooldown/{}", self.instance);
        let read = |key: &str| -> Result<Value> {
            let raw = output(self.ctl("controller").args(["get", key, "-w", "json"]))?;
            Ok(serde_json::from_str(&raw)?)
        };
        let owner = read("owner")?;
        let lock = read(&key)?;
        let revision = owner["kvs"][0]["mod_revision"]
            .as_u64()
            .context("missing owner")?;
        let audit = read(&format!("audit/{}/target-2", self.instance))?;
        ensure!(
            lock["kvs"][0]["mod_revision"] == revision
                && audit["kvs"][0]["mod_revision"] == revision
                && owner["kvs"][0].get("lease").is_none_or(|v| v == 0),
            "owner, cooldown and audit revision mismatch"
        );
        let lease = lock["kvs"][0]["lease"]
            .as_u64()
            .context("unleased cooldown")?;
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
        run.event(json!({"commit_revision":revision,"cooldown_remaining_s":ttl["ttl"],"reverse_cas":false}))
    }
    pub(super) fn require_fenced(&mut self, run: &Run) -> Result<()> {
        // A stale source must fail even though the committed owner died.
        self.cas(run, Some("reserved-1"), Some("rollback-1"), false)?;
        self.confirm(run, "target-2")
    }
    pub(super) fn release(&mut self, run: &Run) -> Result<()> {
        self.cas(run, Some("target-2"), None, true)
    }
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
    fn require_client_side_of_membership_boundary() {
        assert!(rejected_issuer(br#"{"msg":"rejected connection on client endpoint","error":"tls: failed to verify certificate: x509: certificate signed by unknown authority"}"#));
        assert!(!rejected_issuer(br#"{"msg":"rejected connection on peer endpoint","error":"x509: certificate signed by unknown authority"}"#));
        assert!(!rejected_issuer(
            br#"{"msg":"rejected connection on client endpoint","error":"broken pipe"}"#
        ));
    }
}

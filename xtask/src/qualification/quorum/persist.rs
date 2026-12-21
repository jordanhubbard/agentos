//! One clean handoff of local etcd data across complete lab teardown.
//! The independently supplied receipt pins every file before any launch.
use super::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Voters {
    clients: Vec<String>,
    peers: Vec<String>,
    status: Value,
    records: Vec<Value>,
    files: BTreeMap<String, String>,
    version: String,
}

const PROBES: [&str; 10] = [
    "member.crt",
    "peers.pem",
    "controller.crt",
    "controller.key",
    "peer-0.crt",
    "peer-0.key",
    "peer-1.crt",
    "peer-1.key",
    "peer-2.crt",
    "peer-2.key",
];

fn inventory(root: &Path, copy: Option<&Path>) -> Result<BTreeMap<String, String>> {
    fn visit(
        path: &Path,
        base: &str,
        out: Option<&Path>,
        files: &mut BTreeMap<String, String>,
        total: &mut u64,
    ) -> Result<()> {
        ensure!(
            base.matches('/').count() < 6,
            "unexpected voter directory depth"
        );
        for item in fs::read_dir(path)? {
            let item = item?;
            let name = item
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("non-UTF8 voter entry"))?;
            let key = format!("{base}/{name}");
            let dest = out.map(|p| p.join(&name));
            let meta = fs::symlink_metadata(item.path())?;
            ensure!(
                meta.uid() == unsafe { libc::geteuid() } && files.len() < 256,
                "unsafe voter entry"
            );
            if meta.is_dir() {
                if let Some(p) = &dest {
                    fs::DirBuilder::new().mode(0o700).create(p)?;
                }
                files.insert(key.clone(), "directory".into());
                visit(&item.path(), &key, dest.as_deref(), files, total)?;
            } else {
                ensure!(
                    meta.is_file() && meta.nlink() == 1 && meta.len() <= 256 << 20,
                    "unsafe voter file"
                );
                *total += meta.len();
                ensure!(*total <= 1 << 30, "oversized voter set");
                let mut file = File::options()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(item.path())?;
                let mut digest = sha2::Sha256::default();
                if let Some(p) = dest {
                    let mut target = File::options()
                        .create_new(true)
                        .write(true)
                        .mode(0o600)
                        .open(&p)?;
                    ensure!(
                        std::io::copy(&mut file, &mut target)? == meta.len(),
                        "short voter copy"
                    );
                    target.sync_all()?;
                    files.insert(key, sha256_file(&p)?);
                } else {
                    use sha2::Digest;
                    ensure!(
                        std::io::copy(&mut file, &mut digest)? == meta.len(),
                        "short voter read"
                    );
                    files.insert(key, format!("{:x}", digest.finalize()));
                }
            }
        }
        if let Some(dir) = out {
            File::open(dir)?.sync_all()?;
        }
        Ok(())
    }
    let mut files = BTreeMap::new();
    let mut total = 0;
    for i in 0..3 {
        let name = format!("n{i}");
        let src = root.join(&name);
        ensure!(
            fs::symlink_metadata(&src)?.is_dir(),
            "missing voter directory"
        );
        let dest = copy.map(|p| p.join(&name));
        if let Some(dir) = &dest {
            fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        visit(&src, &name, dest.as_deref(), &mut files, &mut total)?;
        ensure!(
            files.contains_key(&format!("{name}/member/snap/db"))
                && files
                    .keys()
                    .any(|k| k.starts_with(&format!("{name}/member/wal/")) && k.ends_with(".wal")),
            "incomplete voter data"
        );
    }
    // Only retired material for negative probes, never administrative keys.
    for name in PROBES {
        let src = root.join(name);
        let meta = fs::symlink_metadata(&src)?;
        ensure!(
            meta.is_file() && meta.len() < 65536 && meta.nlink() == 1,
            "invalid retired credentials"
        );
        let hash = sha256_file(&src)?;
        if let Some(dir) = copy {
            let dst = dir.join(name);
            fs::copy(src, &dst)?;
            File::open(&dst)?.sync_all()?;
        }
        files.insert(name.to_owned(), hash);
    }
    if let Some(dir) = copy {
        File::open(dir)?.sync_all()?;
    }
    Ok(files)
}

fn history(cluster: &Cluster) -> Result<Vec<Value>> {
    let data =
        output(
            cluster
                .ctl("root")
                .args(["get", "", "--prefix", "--consistency=l", "-w", "json"]),
        )?;
    let mut records = serde_json::from_str::<Value>(&data)?["kvs"]
        .as_array()
        .context("missing records")?
        .clone();
    // The sole leased key is the cooldown. Its expiry never grants ownership.
    let cooldown =
        openssl::base64::encode_block(format!("cooldown/{}", cluster.instance).as_bytes());
    for entry in &records {
        if let Some(lease) = entry.get("lease") {
            ensure!(
                lease.as_i64().context("invalid voter lease")? == 0 || entry["key"] == cooldown,
                "unexpected leased voter record"
            );
        }
    }
    records.retain(|v| v["lease"].as_i64().unwrap_or(0) == 0);
    Ok(records)
}

pub(in super::super) fn stop(cluster: &mut Cluster) -> Result<()> {
    for p in &mut cluster.members {
        ensure!(p.0.try_wait()?.is_none(), "voter exited early");
        p.0.kill()?;
        p.0.wait()?;
    }
    Ok(())
}

// This earlier stopped set remains in guardian scratch. Never move its
// old keys or WAL into the evidence directory.
pub(super) fn capture_previous(cluster: &Cluster) -> Result<()> {
    let p = cluster.private.path();
    let previous = p.join("previous");
    fs::DirBuilder::new().mode(0o700).create(&previous)?;
    inventory(p, Some(&previous))?;
    Ok(())
}

pub(in super::super) fn park(run: &Run, cluster: &mut Cluster, path: &Path) -> Result<Voters> {
    let status = cluster.status(run, "park")?;
    let records = history(cluster)?;
    ensure!(records.len() == 13, "unexpected parked record count");
    stop(cluster)?;
    fs::DirBuilder::new().mode(0o700).create(path)?;
    let files = inventory(cluster.private.path(), Some(path))?;
    ensure!(inventory(path, None)? == files, "voter copy mismatch");
    run.event(json!({"voters_stopped":3,"files":files.len(),"persistent_keys":records.len()}))?;
    let receipt = Voters {
        clients: cluster.endpoints.clone(),
        peers: cluster.peer_endpoints.clone(),
        status,
        records,
        files,
        version: output(command("etcd").arg("--version"))?,
    };
    let old = cluster.private.path().join("previous");
    let previous = inventory(&old, None)?;
    ensure!(
        previous
            .iter()
            .any(|(key, digest)| key.contains("/member/wal/")
                && key.ends_with(".wal")
                && receipt.files.get(key) != Some(digest)),
        "no earlier WAL"
    );
    ensure!(
        receipt
            .verify(&old)
            .is_err_and(|e| e.to_string() == "voter contents changed"),
        "prior voter files admitted"
    );
    run.event(json!({"prior_wal_rejected":true}))?;
    Ok(receipt)
}

pub(in super::super) fn released(run: &Run, cluster: &mut Cluster, path: &Path) -> Result<Voters> {
    let status = cluster.status(run, "released")?;
    let records = history(cluster)?;
    ensure!(
        records.len() == 16,
        "unexpected released record count: {}",
        records.len()
    );
    stop(cluster)?;
    retire(cluster, path)?;
    Ok(Voters {
        clients: cluster.endpoints.clone(),
        peers: cluster.peer_endpoints.clone(),
        status,
        records,
        files: inventory(path, None)?,
        version: output(command("etcd").arg("--version"))?,
    })
}

fn retire(cluster: &Cluster, path: &Path) -> Result<()> {
    for name in PROBES {
        let dst = path.join(name);
        let mut output = File::options()
            .write(true)
            .truncate(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&dst)?;
        std::io::copy(
            &mut File::open(cluster.private.path().join(name))?,
            &mut output,
        )?;
        output.sync_all()?;
    }
    File::open(path)?.sync_all()?;
    Ok(())
}

impl Voters {
    pub(in super::super) fn audit(
        self,
        run: &Run,
        id: &str,
        path: &Path,
        head: &str,
    ) -> Result<()> {
        self.verify(path)?;
        let copy = private_dir().tempdir()?;
        let files = inventory(path, Some(copy.path()))?;
        ensure!(
            files == self.files && inventory(copy.path(), None)? == files,
            "audit copy changed"
        );
        let mut cluster = self.reopen(run, id, copy.path())?;
        let query = format!(
            r#"version("owner") = "0"
value("audit/{id}/released") = "target-2"
value("move/{id}/done") = "{head}""#
        );
        cluster.transition(run, None, Some("release-proof"), true, &query, "get owner")?;
        stop(&mut cluster)?;
        ensure!(inventory(path, None)? == files, "audit changed voter data");
        run.event(json!({"release_verified":head,"voter_files_unchanged":true}))
    }

    pub(in super::super) fn verify(&self, path: &Path) -> Result<()> {
        ensure!(
            fs::symlink_metadata(path)?.is_dir() && inventory(path, None)? == self.files,
            "voter contents changed"
        );
        ensure!(
            self.version == output(command("etcd").arg("--version"))?,
            "different etcd build"
        );
        ensure!(
            self.clients.len() == 3 && self.peers.len() == 3,
            "incomplete endpoints"
        );
        for (i, url) in self.clients.iter().chain(&self.peers).enumerate() {
            let addr: std::net::SocketAddr = url
                .strip_prefix("https://")
                .context("expected TLS")?
                .parse()?;
            ensure!(
                addr.ip() == transport::address(i) && addr.port() != 0,
                "invalid persisted endpoint"
            );
            TcpListener::bind(addr).context("voter address occupied")?;
        }
        Ok(())
    }

    pub(in super::super) fn reopen(self, run: &Run, id: &str, path: &Path) -> Result<Cluster> {
        let private = private_dir().tempdir()?;
        let p = private.path();
        let retired = p.join("retired");
        fs::create_dir(&retired)?;
        for name in self.files.keys().filter(|k| !k.contains('/')) {
            fs::copy(path.join(name), retired.join(name))?;
        }
        credentials(run, p, "controller")?;
        transport::issue(run, p)?;
        let ca = roles::trust_bundle(
            run,
            p,
            &[
                "controller",
                "root",
                &format!("volume-first-{id}"),
                &format!("volume-next-{id}"),
            ],
        )?;
        let mut commands = Vec::new();
        let mut members = Vec::new();
        for i in 0..3 {
            let mut cmd = member_command(i, id, &self.clients, &self.peers, p, path, &ca);
            cmd.arg("--initial-cluster-state=existing");
            members.push(run.launch(&mut cmd, &format!("restart-{i}"))?);
            commands.push(cmd);
        }
        let old_term = leader_index(&self.status, &self.clients)?.2;
        let cluster = Cluster {
            members,
            commands,
            initial_status: self.status,
            endpoints: self.clients,
            peer_endpoints: self.peers,
            index: 0,
            seq: 0,
            storage_required: false,
            discard_volume_commit: false,
            capacity: None,
            instance: id.to_owned(),
            spare: false,
            barrier: None,
            admission_socket: None,
            private,
        };
        let now = cluster.status(run, "reopened")?;
        let term = leader_index(&now, &cluster.endpoints)?.2;
        ensure!(term > old_term, "no new election");
        for row in now.as_array().unwrap() {
            let old = cluster
                .initial_status
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["Endpoint"] == row["Endpoint"])
                .context("new endpoint")?;
            for k in ["cluster_id", "member_id"] {
                let v = row["Status"]["header"][k].as_u64().context("no identity")?;
                ensure!(
                    v != 0 && old["Status"]["header"][k] == v,
                    "changed voter identity"
                );
            }
        }
        transport::observe(run, &cluster, transport::Phase::Rotated)?;
        let log = run.dir.join("restart-0.log");
        let offset = fs::metadata(&log)?.len() as usize;
        let mut stale = run.launch(
            cluster.ctl("retired/controller").args(["get", "owner"]),
            "stale-controller",
        )?;
        ensure!(
            stale.finish(9).is_err()
                && stale.0.try_wait()?.is_some()
                && fs::read(log)?[offset..]
                    .split(|b| *b == b'\n')
                    .any(rejected_issuer),
            "no stale controller rejection"
        );
        ensure!(
            history(&cluster)? == self.records,
            "persisted quorum history changed"
        );
        run.event(json!({"voters_reopened":3,"term":term,"previous_term":old_term,"records":self.records.len(),"stale_controller_denied":true}))?;
        Ok(cluster)
    }
}

#[test]
fn rejects_indirect_voter_state() -> Result<()> {
    use std::os::unix::fs::symlink;
    let root = private_dir().tempdir()?;
    let path = root.path().join("n0");
    fs::create_dir(&path)?;
    let file = path.join("state");
    fs::write(&file, b"state")?;
    let alias = path.join("alias");
    symlink(&file, &alias)?;
    assert!(inventory(root.path(), None).is_err_and(|e| e.to_string() == "unsafe voter file"));
    fs::remove_file(&alias)?;
    fs::hard_link(&file, &alias)?;
    assert!(inventory(root.path(), None).is_err_and(|e| e.to_string() == "unsafe voter file"));
    Ok(())
}

// Staged by the trusted lab controller. The bytes alone carry no restart
// authority. Only the subreaper can witness the stop and collect the PIDs.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Witness {
    run: String,
    worker: u32,
    voters: Vec<i32>,
    park: String,
    head: String,
    state: Voters,
}

fn voter_root() -> Result<PathBuf> {
    let dest = PathBuf::from(std::env::var_os("AOS_VOLUME_DEST").context("missing destination")?);
    Ok(dest.parent().context("missing parent")?.join("voters"))
}

pub(in super::super) fn pause_opened(
    run: &Run,
    cluster: &Cluster,
    path: &Path,
    fault: &str,
) -> Result<()> {
    let records = history(cluster)?;
    let status = cluster.status(run, "before-claim-loss")?;
    let mut voters: Vec<_> = cluster.members.iter().map(|m| m.0.id() as i32).collect();
    voters.sort();
    // Preserve these probes only on a path which will never resume here.
    retire(cluster, path)?;
    let stage = Witness {
        run: run.dir.file_name().unwrap().to_string_lossy().into_owned(),
        worker: std::process::id(),
        voters,
        park: std::env::var("AOS_VOTER_PIN")?,
        head: std::env::var("AOS_VOLUME_PIN")?,
        state: Voters {
            clients: cluster.endpoints.clone(),
            peers: cluster.peer_endpoints.clone(),
            status,
            records,
            files: BTreeMap::new(),
            version: output(command("etcd").arg("--version"))?,
        },
    };
    let f = File::create_new(voter_root()?.join("stopped.json"))?;
    serde_json::to_writer(&f, &stage)?;
    f.sync_all()?;
    let _extra = if fault == "orphan" {
        Some(run.launch(command("sleep").arg("90"), "extra-child")?)
    } else {
        None
    };
    run.event(json!({"awaiting_guardian":fault,"voters":stage.voters}))?;
    unsafe {
        libc::raise(libc::SIGSTOP);
    }
    bail!("unexpected continuation after witness stop")
}

fn read_stage(path: &Path) -> Result<Vec<u8>> {
    use std::io::Read;
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    ensure!(
        file.metadata()?.is_file() && file.metadata()?.len() <= 65536,
        "invalid witness file"
    );
    let mut bytes = Vec::new();
    file.take(65537).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 65536, "oversized witness");
    Ok(bytes)
}

pub(in super::super) fn observe_stop(run: &Run, worker: u32) -> Result<Witness> {
    let stage: Witness = serde_json::from_slice(&read_stage(&voter_root()?.join("stopped.json"))?)?;
    ensure!(
        stage.worker == worker
            && run.dir.file_name().unwrap() == std::ffi::OsStr::new(&stage.run)
            && stage.voters.len() == 3
            && stage.park == std::env::var("AOS_VOTER_PIN")?
            && stage.head == std::env::var("AOS_VOLUME_PIN")?,
        "different stop phase"
    );
    // Check the actual transaction, independent of the requested fault label.
    use sha2::Digest;
    let bytes = read_stage(&voter_root()?.join("park.json"))?;
    ensure!(
        format!("{:x}", sha2::Sha256::digest(&bytes)) == stage.park,
        "park changed at stop"
    );
    let mut parked: Value = serde_json::from_slice(&bytes)?;
    let voters: Voters = serde_json::from_value(parked["voters"].take())?;
    let id = parked["source"]["volume"]["instance"]
        .as_str()
        .context("no parked workload")?;
    ensure!(parked["head"] == stage.head, "wrong stopped head");
    voters.check_opened(&stage.state, id, &stage.head)?;
    let mut children = fs::read_to_string(format!("/proc/{worker}/task/{worker}/children"))?
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    children.sort();
    ensure!(children == stage.voters, "unexpected descendants at stop");
    Ok(stage)
}

pub(in super::super) fn witness(
    run: &Run,
    worker: u32,
    mut stage: Witness,
    reaped: &[i32],
) -> Result<Value> {
    let mut ids = reaped.to_vec();
    ids.sort();
    ensure!(
        ids == stage.voters && ids.len() == 3,
        "incomplete voter cleanup"
    );
    let root = voter_root()?;

    ensure!(
        stage.worker == worker
            && stage.voters == ids
            && stage.run == run.dir.file_name().unwrap().to_string_lossy(),
        "changed stopped controller"
    );
    stage.state.files = inventory(&root.join("data"), None)?;
    let path = root.join("witness.json");
    let f = File::create_new(&path)?;
    serde_json::to_writer(&f, &stage)?;
    f.sync_all()?;
    File::open(root)?.sync_all()?;
    Ok(
        json!({"phase":"opened","worker":worker,"reaped_voters":ids,"pin":sha256_file(&path)?,"park":stage.park,"head":stage.head}),
    )
}

impl Voters {
    pub(in super::super) fn witnessed(self, root: &Path, id: &str, head: &str) -> Result<Self> {
        let file = root.join("witness.json");
        let bytes = read_stage(&file)?;
        use sha2::Digest;
        ensure!(
            bytes.len() <= 65536
                && format!("{:x}", sha2::Sha256::digest(&bytes))
                    == std::env::var("AOS_WITNESS_PIN")?,
            "untrusted guardian witness"
        );
        let proof: Witness = serde_json::from_slice(&bytes)?;
        let state = proof.state;
        ensure!(
            proof.park == std::env::var("AOS_VOTER_PIN")?
                && proof.head == head
                && proof.voters.len() == 3
                && self.clients == state.clients
                && self.peers == state.peers
                && self.version == state.version,
            "different witnessed park"
        );
        for row in self.status.as_array().context("no parked voters")? {
            let new = state
                .status
                .as_array()
                .context("no witnessed voters")?
                .iter()
                .find(|v| v["Endpoint"] == row["Endpoint"])
                .context("different voter")?;
            for field in ["cluster_id", "member_id"] {
                ensure!(
                    new["Status"]["header"][field] == row["Status"]["header"][field],
                    "different witnessed member"
                );
            }
        }
        self.check_opened(&state, id, head)?;
        Ok(state)
    }

    fn check_opened(&self, state: &Self, id: &str, head: &str) -> Result<()> {
        let key = openssl::base64::encode_block(format!("move/{id}/opened").as_bytes());
        let value = openssl::base64::encode_block(head.as_bytes());
        let unchanged = state
            .records
            .iter()
            .filter(|r| !(r["key"] == key && r["value"] == value && r["version"] == 1));
        ensure!(
            state.records.len() == 14
                && self.records.len() == 13
                && unchanged.eq(self.records.iter()),
            "unexpected dispatch or modified history"
        );
        Ok(())
    }
}

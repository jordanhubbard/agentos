//! Disposable ownership process. The board supervisor retains QMP and
//! physical process custody while this process makes the quorum decision.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};
use std::os::unix::process::ExitStatusExt;

#[derive(Clone, Copy)]
pub(in super::super) enum Trial {
    Restart,
    LostPermit,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    endpoint: String,
    credentials: PathBuf,
    instance: String,
    digest: String,
    crash: Option<String>,
}

impl Request {
    fn validate(&self) -> Result<()> {
        let address: std::net::SocketAddr = self
            .endpoint
            .strip_prefix("https://")
            .context("expected HTTPS")?
            .parse()?;
        ensure!(
            address.ip() == std::net::Ipv4Addr::LOCALHOST && address.port() != 0,
            "expected local lab endpoint"
        );
        for (token, size) in [(&self.instance, 16), (&self.digest, 64)] {
            ensure!(
                token.len() == size && token.bytes().all(|c| c.is_ascii_hexdigit()),
                "invalid operation identity"
            );
        }
        ensure!(
            self.credentials.is_absolute()
                && matches!(
                    self.crash.as_deref(),
                    None | Some("staged" | "committed" | "claimed")
                ),
            "invalid controller request"
        );
        Ok(())
    }

    fn ctl(&self) -> Command {
        client(&self.endpoint, &self.credentials, "controller")
    }

    fn transaction(&self, compare: &str, action: &str) -> Result<bool> {
        // No caller-controlled commands. Values interpolated below are
        // fixed strings, validated hex fields and a numeric lease ID.
        let mut input = tempfile::tempfile()?;
        writeln!(input, "{compare}\n\n{action}\n\nget owner\n")?;
        input.rewind()?;
        let reply = output(self.ctl().arg("txn").stdin(input))?;
        match reply.lines().next() {
            Some("SUCCESS") => Ok(true),
            Some("FAILURE") => Ok(false),
            _ => bail!("unrecognized quorum decision"),
        }
    }

    fn fault(&self, phase: &str) -> Result<()> {
        if self.crash.as_deref() == Some(phase) {
            eprintln!("fault at {phase}");
            // All etcdctl children have returned. No response has been
            // delivered to the supervisor. Drop handlers will not run.
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("controller survived SIGKILL");
        }
        Ok(())
    }

    fn decide(&self) -> Result<bool> {
        self.validate()?;
        let id = &self.instance;
        let cut = &self.digest;
        let common = format!(
            "value(\"fence/{id}/source-1\") = \"{cut}\"\n\
            value(\"audit/{id}/staged-1\") = \"reserved-1\"\n\
            version(\"activation/{id}/target-2\") = \"0\""
        );
        let staged = format!(
            "{common}\nvalue(\"owner\") = \"{id}-staged-1\"\n\
            version(\"audit/{id}/target-2\") = \"0\"\nversion(\"cooldown/{id}\") = \"0\""
        );
        if self.transaction(&staged, "get owner")? {
            self.fault("staged")?;
            let grant: Value = serde_json::from_str(&output(
                self.ctl().args(["lease", "grant", "330", "-w", "json"]),
            )?)?;
            let lease = grant["ID"].as_u64().context("missing lease")?;
            ensure!(lease != 0 && grant["TTL"] == 330, "invalid lease");
            let promote = format!(
                "put owner {id}-target-2\n\
                put cooldown/{id} target-2 --lease={lease:x}\n\
                put audit/{id}/target-2 staged-1"
            );
            if self.transaction(&staged, &promote)? {
                self.fault("committed")?;
            }
        }
        // The claim may be made by a replacement after a lost commit
        // response. It is never leased, erased or reissued on timeout.
        let committed = format!(
            "{common}\nvalue(\"owner\") = \"{id}-target-2\"\n\
            value(\"audit/{id}/target-2\") = \"staged-1\"\n\
            value(\"cooldown/{id}\") = \"target-2\""
        );
        let permit = self.transaction(
            &committed,
            &format!("put activation/{id}/target-2 {cut}-{}", std::process::id()),
        )?;
        if permit {
            self.fault("claimed")?;
        }
        Ok(permit)
    }
}

fn request(input: impl Read) -> Result<Request> {
    // Reject trailing bytes beyond the bound even when the prefix parses.
    let mut bytes = Vec::new();
    input.take(4097).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4096, "oversize controller request");
    Ok(serde_json::from_slice(&bytes)?)
}

pub fn controller() -> Result<()> {
    let req = request(std::io::stdin().lock())?;
    let granted = req.decide()?;
    println!(
        "{}",
        json!({"instance":req.instance,"digest":req.digest,"granted":granted})
    );
    Ok(())
}

impl Cluster {
    fn launch_decision(
        &self,
        run: &Run,
        digest: &str,
        name: &str,
        crash: Option<&str>,
    ) -> Result<Process> {
        let req = Request {
            endpoint: self.endpoints[self.index].clone(),
            credentials: self.private.path().into(),
            instance: self.instance.clone(),
            digest: digest.into(),
            crash: crash.map(str::to_owned),
        };
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&input, &req)?;
        input.rewind()?;
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .arg("qualification-controller");
        run.launch_input(&mut cmd, name, input.into(), true)
    }

    fn decision(
        &self,
        run: &Run,
        digest: &str,
        name: &str,
        crash: Option<&str>,
    ) -> Result<Option<bool>> {
        let child = self.launch_decision(run, digest, name, crash)?;
        self.collect(run, digest, name, crash, child)
    }

    fn collect(
        &self,
        run: &Run,
        digest: &str,
        name: &str,
        crash: Option<&str>,
        mut child: Process,
    ) -> Result<Option<bool>> {
        let pid = child.0.id();
        let started = Instant::now();
        let status = loop {
            if let Some(status) = child.0.try_wait()? {
                break status;
            }
            ensure!(
                started.elapsed() < Duration::from_secs(24),
                "controller deadline"
            );
            sleep(Duration::from_millis(5));
        };
        let bytes = fs::read(run.dir.join(format!("{name}.log")))?;
        let decision = if let Some(phase) = crash {
            ensure!(
                status.signal() == Some(libc::SIGKILL)
                    && bytes.is_empty()
                    && fs::read_to_string(run.dir.join(format!("{name}.stderr")))?
                        == format!("fault at {phase}\n"),
                "wrong fault outcome for {name}"
            );
            None
        } else {
            ensure!(status.success(), "controller failed: {name}");
            let response: Value = serde_json::from_slice(&bytes)?;
            ensure!(
                response["instance"] == self.instance && response["digest"] == digest,
                "misbound decision"
            );
            Some(response["granted"].as_bool().context("missing decision")?)
        };
        run.event(
            json!({"controller":name,"pid":pid,"signal":status.signal(),"decision":decision,
            "cut":digest,"instance":self.instance}),
        )?;
        Ok(decision)
    }

    fn minority_decision(&self, run: &Run, digest: &str) -> Result<()> {
        // Startup killed one member. Pause the other live peer while
        // preserving the controller's own endpoint and the committed WAL.
        let other = &self.members[(self.index + 1) % 3];
        let pid = other.0.id() as i32;
        ensure!(unsafe { libc::kill(pid, libc::SIGSTOP) } == 0, "pause peer");
        let result = (|| -> Result<String> {
            let mut process = self.launch_decision(run, digest, "no-quorum", None)?;
            let status = process.finish(12);
            ensure!(
                status.is_err()
                    && process.0.try_wait()?.is_some_and(|s| s.code() == Some(1))
                    && fs::metadata(run.dir.join("no-quorum.log"))?.len() == 0,
                "missing minority rejection"
            );
            let error = fs::read_to_string(run.dir.join("no-quorum.stderr"))?;
            Ok(quorum_timeout(&error)?.to_owned())
        })();
        ensure!(
            unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
            "resume peer"
        );
        let rejection = result?;
        self.confirm(run, "target-2")?;
        run.event(json!({"minority_decision":rejection,"reply_bytes":0}))
    }

    pub(in super::super) fn replace_controller(
        &mut self,
        run: &Run,
        digest: &str,
        trial: Trial,
    ) -> Result<Value> {
        let mut wrong = digest.to_string();
        wrong.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
        ensure!(
            self.decision(run, &wrong, "wrong-staged", None)? == Some(false),
            "wrong cut admitted"
        );
        self.decision(run, digest, "before-commit", Some("staged"))?;
        self.require_staged(run)?;
        self.decision(run, digest, "after-commit", Some("committed"))?;
        self.verify_commit(run)?;
        let revision = || -> Result<u64> {
            let data: Value = serde_json::from_str(&output(
                self.ctl("controller").args(["get", "owner", "-w", "json"]),
            )?)?;
            data["kvs"][0]["mod_revision"]
                .as_u64()
                .context("missing owner revision")
        };
        let committed = revision()?;
        ensure!(
            self.decision(run, &wrong, "wrong-committed", None)? == Some(false),
            "foreign claim"
        );
        let (granted, claimant) = match trial {
            Trial::Restart => {
                let a = self.launch_decision(run, digest, "replacement-a", None)?;
                let b = self.launch_decision(run, digest, "replacement-b", None)?;
                let pids = (a.0.id(), b.0.id());
                let first = self.collect(run, digest, "replacement-a", None, a)?;
                let second = self.collect(run, digest, "replacement-b", None, b)?;
                let pid = match (first, second) {
                    (Some(true), Some(false)) => pids.0,
                    (Some(false), Some(true)) => pids.1,
                    _ => bail!("expected exactly one permit"),
                };
                (true, pid)
            }
            Trial::LostPermit => {
                self.minority_decision(run, digest)?;
                let child = self.launch_decision(run, digest, "lost-permit", Some("claimed"))?;
                let pid = child.0.id();
                self.collect(run, digest, "lost-permit", Some("claimed"), child)?;
                (false, pid)
            }
        };
        ensure!(
            self.decision(run, digest, "duplicate", None)? == Some(false),
            "duplicate grant"
        );
        let key = format!("activation/{}/target-2", self.instance);
        let val = output(
            self.ctl("controller")
                .args(["get", &key, "--print-value-only"]),
        )?;
        let claim: Value = serde_json::from_str(&output(
            self.ctl("controller").args(["get", &key, "-w", "json"]),
        )?)?;
        let record = &claim["kvs"][0];
        let created = record["create_revision"]
            .as_u64()
            .context("missing claim")?;
        ensure!(
            val == format!("{digest}-{claimant}")
                && created > committed
                && record["version"] == 1
                && record["mod_revision"] == created
                && record.get("lease").is_none_or(|n| n == 0)
                && revision()? == committed,
            "claim or owner mutated"
        );
        self.confirm(run, "target-2")?;
        Ok(json!({"owner_revision":committed,"claim_revision":created,
            "claimant_pid":claimant,"permit_received":granted,"duplicate_denied":true,"wrong_cut_denied":true}))
    }
}

pub(super) fn quorum_timeout(error: &str) -> Result<&str> {
    match error.trim_end().lines().last() {
        Some(
            line @ ("Error: context deadline exceeded" | "Error: etcdserver: request timed out"),
        ) => Ok(line),
        _ => bail!("unexpected minority failure"),
    }
}

#[test]
fn require_terminal_quorum_timeout() {
    assert!(quorum_timeout("Error: context deadline exceeded\n").is_ok());
    assert!(quorum_timeout("warning\nError: etcdserver: request timed out\n\n").is_ok());
    assert!(
        quorum_timeout("Error: context deadline exceeded\nError: invalid certificate").is_err()
    );
    assert!(quorum_timeout("deadline exceeded").is_err());
}

#[test]
fn validate_controller_input() {
    let mut r = Request {
        endpoint: "https://127.0.0.1:2345".into(),
        credentials: "/tmp/private".into(),
        instance: "ab".repeat(8),
        digest: "cd".repeat(32),
        crash: None,
    };
    assert!(r.validate().is_ok());
    let mut bytes = serde_json::to_vec(&r).unwrap();
    assert!(request(bytes.as_slice()).is_ok());
    bytes.resize(4096, b' ');
    bytes.push(b'x');
    assert!(request(bytes.as_slice()).is_err());
    r.endpoint = "https://192.0.2.1:1234".into();
    assert!(r.validate().is_err());
    r.endpoint = "https://127.0.0.1:2345".into();
    r.digest.replace_range(..1, "\n");
    assert!(r.validate().is_err());
    r.digest = "ab".repeat(32);
    r.instance.replace_range(..1, "\"");
    assert!(r.validate().is_err());
}

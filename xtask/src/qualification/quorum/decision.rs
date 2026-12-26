//! Disposable ownership process. The board supervisor retains QMP and
//! physical process custody while this process makes the quorum decision.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};
use std::os::unix::process::ExitStatusExt;

#[derive(Clone, Copy)]
pub(in super::super) enum Trial {
    Restart,
    ReadbackOutage,
    ClaimTimeout,
    LostPermit,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    endpoint: String,
    credentials: PathBuf,
    instance: String,
    digest: String,
    claim_revision: Option<u64>,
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
            transport::is_api(address.ip()) && address.port() != 0,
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
                && self
                    .claim_revision
                    .is_none_or(|r| r > 0 && r <= i64::MAX as u64)
                && matches!(
                    (self.claim_revision, self.crash.as_deref()),
                    (_, None) | (None, Some("staged" | "committed")) | (Some(_), Some("claimed"))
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
        if self.claim_revision.is_none() && self.transaction(&staged, "get owner")? {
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
        let Some(revision) = self.claim_revision else {
            return Ok(false);
        };
        // The claim may be made by a replacement after a lost commit
        // response. It is never leased, erased or reissued on timeout.
        let committed = format!(
            "{common}\nvalue(\"owner\") = \"{id}-target-2\"\n\
            value(\"audit/{id}/target-2\") = \"staged-1\"\n\
            value(\"cooldown/{id}\") = \"target-2\"\n\
            mod(\"owner\") = \"{revision}\"\n\
            mod(\"audit/{id}/target-2\") = \"{revision}\"\n\
            mod(\"cooldown/{id}\") = \"{revision}\""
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
        claim_revision: Option<u64>,
    ) -> Result<Process> {
        let req = Request {
            endpoint: self.endpoints[self.index].clone(),
            credentials: self.private.path().into(),
            instance: self.instance.clone(),
            digest: digest.into(),
            claim_revision,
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
        claim_revision: Option<u64>,
    ) -> Result<Option<bool>> {
        let child = self.launch_decision(run, digest, name, crash, claim_revision)?;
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

    fn minority_decision(&self, run: &Run, digest: &str, committed: Option<u64>) -> Result<u32> {
        // Startup killed one member. Pause the other live peer while
        // preserving the controller's own endpoint and the committed WAL.
        let other = &self.members[(self.index + 1) % 3];
        let pid = other.0.id() as i32;
        ensure!(unsafe { libc::kill(pid, libc::SIGSTOP) } == 0, "pause peer");
        let result = (|| -> Result<(String, u32)> {
            let mut process = self.launch_decision(run, digest, "no-quorum", None, committed)?;
            let status = process.finish(12);
            ensure!(
                status.is_err()
                    && process.0.try_wait()?.is_some_and(|s| s.code() == Some(1))
                    && fs::metadata(run.dir.join("no-quorum.log"))?.len() == 0,
                "missing minority rejection"
            );
            let error = fs::read_to_string(run.dir.join("no-quorum.stderr"))?;
            Ok((quorum_timeout(&error)?.to_owned(), process.0.id()))
        })();
        ensure!(
            unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
            "resume peer"
        );
        let (rejection, pid) = result?;
        self.confirm(run, "target-2")?;
        run.event(
            json!({"minority_decision":rejection,"reply_bytes":0,"claim_at":committed,"pid":pid}),
        )?;
        Ok(pid)
    }

    // A timed-out proposal can still win. Never grant on the strength
    // of a later read. Consume a vacant claim with a non-PID value.
    fn retire_claim(&self, digest: &str, revision: u64) -> Result<bool> {
        let req = Request {
            endpoint: self.endpoints[self.index].clone(),
            credentials: self.private.path().into(),
            instance: self.instance.clone(),
            digest: digest.into(),
            claim_revision: Some(revision),
            crash: None,
        };
        req.validate()?;
        let id = &self.instance;
        req.transaction(
            &format!(
                "value(\"fence/{id}/source-1\") = \"{digest}\"\n\
             value(\"owner\") = \"{id}-target-2\"\n\
             mod(\"owner\") = \"{revision}\"\n\
             version(\"activation/{id}/target-2\") = \"0\""
            ),
            &format!("put activation/{id}/target-2 {digest}-retired"),
        )
    }

    pub(super) fn consume_activation(&self, run: &Run, digest: &str, retire: bool) -> Result<()> {
        let revision = self.readback_commit(&run.child("before-stop")?, "staged-1")?;
        let suffix = if retire {
            ensure!(self.retire_claim(digest, revision)?, "slot already taken");
            "retired".to_owned()
        } else {
            let child =
                self.launch_decision(run, digest, "lost-permit", Some("claimed"), Some(revision))?;
            let pid = child.0.id();
            self.collect(run, digest, "lost-permit", Some("claimed"), child)?;
            pid.to_string()
        };
        ensure!(
            self.decision(run, digest, "duplicate", None, Some(revision))? == Some(false),
            "second permit"
        );
        let key = format!("activation/{}/target-2", self.instance);
        ensure!(
            output(
                self.ctl("controller")
                    .args(["get", &key, "--print-value-only"])
            )? == format!("{digest}-{suffix}"),
            "wrong activation"
        );
        run.event(json!({"consumed":suffix,"owner_revision":revision,"duplicate_denied":true,"cut":digest}))
    }

    fn interrupt_readback(&self, run: &Run, probe: impl FnOnce() -> Result<()>) -> Result<u64> {
        let fault = run.child("readback-outage")?;
        let peer = &self.members[(self.index + 1) % 3];
        let pid = peer.0.id() as i32;
        let start = Instant::now();
        ensure!(
            unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
            "pause readback peer"
        );
        let result = (|| -> Result<()> {
            let error = self
                .readback_commit(&fault, "staged-1")
                .err()
                .context("minority supplied a commit snapshot")?;
            ensure!(
                error.to_string() == "commit snapshot unavailable",
                "unexpected readback error: {error}"
            );
            for i in 0..3 {
                let name = format!("commit-check-{}-{i}", self.seq);
                let stderr = fs::read_to_string(fault.dir.join(format!("{name}.stderr")))?;
                ensure!(
                    fs::metadata(fault.dir.join(format!("{name}.log")))?.len() == 0,
                    "minority returned bytes"
                );
                run.event(json!({"readback_attempt": i+1, "rejection":quorum_timeout(&stderr)?, "reply_bytes":0}))?;
            }
            probe()
        })();
        ensure!(
            unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
            "resume readback peer"
        );
        result?;
        run.event(json!({"readback_peer_resumed":pid,"outage_us":start.elapsed().as_micros()}))?;
        let committed = self.readback_commit(run, "staged-1")?;
        let key = format!("activation/{}/target-2", self.instance);
        let before: Value = serde_json::from_str(&output(
            self.ctl("controller").args(["get", &key, "-w", "json"]),
        )?)?;
        ensure!(
            before["header"]["revision"]
                .as_u64()
                .is_some_and(|r| r >= committed)
                && before
                    .get("kvs")
                    .is_none_or(|a| a.as_array().is_some_and(Vec::is_empty))
                && before.get("count").is_none_or(|n| n == 0),
            "claim during readback outage"
        );
        run.event(
            json!({"claim_absent_at":before["header"]["revision"],"owner_revision":committed}),
        )?;
        Ok(committed)
    }

    pub(in super::super) fn replace_controller(
        &mut self,
        run: &Run,
        digest: &str,
        trial: Trial,
        probe: impl FnOnce() -> Result<()>,
    ) -> Result<Value> {
        let mut wrong = digest.to_string();
        wrong.replace_range(..1, if digest.starts_with('0') { "1" } else { "0" });
        ensure!(
            self.decision(run, &wrong, "wrong-staged", None, None)? == Some(false),
            "wrong cut admitted"
        );
        self.decision(run, digest, "before-commit", Some("staged"), None)?;
        self.require_staged(run)?;
        self.decision(run, digest, "after-commit", Some("committed"), None)?;
        let restored = if matches!(trial, Trial::ReadbackOutage) {
            self.cas(run, Some("target-2"), Some("reverse-3"), false)?;
            self.interrupt_readback(run, probe)?
        } else {
            self.verify_commit(run, "staged-1")?
        };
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
            restored == committed && committed > 1,
            "owner changed after readback"
        );
        ensure!(
            self.decision(run, &wrong, "wrong-committed", None, Some(committed))? == Some(false),
            "foreign claim"
        );
        ensure!(
            self.decision(run, digest, "unpinned", None, None)? == Some(false),
            "unpinned claim"
        );
        ensure!(
            self.decision(run, digest, "stale", None, Some(committed - 1))? == Some(false),
            "stale claim"
        );
        let mut retired = false;
        let (granted, claimant) = match trial {
            Trial::Restart | Trial::ReadbackOutage => {
                let a =
                    self.launch_decision(run, digest, "replacement-a", None, Some(committed))?;
                let b =
                    self.launch_decision(run, digest, "replacement-b", None, Some(committed))?;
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
            Trial::ClaimTimeout => {
                let pid = self.minority_decision(run, digest, Some(committed))?;
                retired = self.retire_claim(digest, committed)?;
                ensure!(!self.retire_claim(digest, committed)?, "retired twice");
                (false, pid)
            }
            Trial::LostPermit => {
                // Keep this minority probe read-only on the committed cut.
                self.minority_decision(run, digest, None)?;
                let child = self.launch_decision(
                    run,
                    digest,
                    "lost-permit",
                    Some("claimed"),
                    Some(committed),
                )?;
                let pid = child.0.id();
                self.collect(run, digest, "lost-permit", Some("claimed"), child)?;
                (false, pid)
            }
        };
        ensure!(
            self.decision(run, digest, "duplicate", None, Some(committed))? == Some(false),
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
        let expected = if retired {
            format!("{digest}-retired")
        } else {
            format!("{digest}-{claimant}")
        };
        ensure!(
            val == expected
                && record["value"] == openssl::base64::encode_block(expected.as_bytes())
                && created > committed
                && record["version"] == 1
                && record["mod_revision"] == created
                && record.get("lease").is_none_or(|n| n == 0)
                && revision()? == committed,
            "claim or owner mutated"
        );
        self.confirm(run, "target-2")?;
        if matches!(trial, Trial::ClaimTimeout) {
            run.event(
                json!({"claim_timeout_pid":claimant,"retired":retired,"claim_revision":created,
                "owner_revision":committed,"duplicate_denied":true,"permit_received":false}),
            )?;
        }
        Ok(json!({"owner_revision":committed,"claim_revision":created,
            "claimant_pid":(!retired).then_some(claimant),"retired":retired,"permit_received":granted,"duplicate_denied":true,"wrong_cut_denied":true}))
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
        claim_revision: None,
        crash: None,
    };
    assert!(r.validate().is_ok());
    for bad in [0, u64::MAX] {
        r.claim_revision = Some(bad);
        assert!(r.validate().is_err());
    }
    r.claim_revision = Some(7);
    r.crash = Some("committed".into());
    assert!(r.validate().is_err());
    r.crash = Some("claimed".into());
    assert!(r.validate().is_ok());
    r.claim_revision = None;
    assert!(r.validate().is_err());
    r.crash = None;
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

// Only disposable local stores. Exercise each comparison independently
// while leaving the cut, values and lease unchanged.
pub(in super::super) fn claim_revision_test(run: &Run) -> Result<Value> {
    let mut denied = Vec::new();
    for (i, case) in ["owner", "cooldown", "audit"].into_iter().enumerate() {
        let sub = run.child(case)?;
        let id = format!("{i:016x}");
        let cut = "dc".repeat(32);
        let mut cluster = Cluster::start(&sub, &id, false)?;
        cluster.reserve(&sub)?;
        cluster.stage_cut(&sub, &cut)?;
        ensure!(
            cluster.decision(&sub, &cut, "promote", None, None)? == Some(false),
            "promotion granted a permit"
        );
        let revision = cluster.verify_commit(&sub, "staged-1")?;
        let key = match case {
            "owner" => "owner".to_owned(),
            "cooldown" => format!("cooldown/{id}"),
            _ => format!("audit/{id}/target-2"),
        };
        let read = |key: &str| -> Result<Value> {
            Ok(serde_json::from_str(&output(
                cluster.ctl("controller").args(["get", key, "-w", "json"]),
            )?)?)
        };
        let before = read(&key)?;
        let old = &before["kvs"][0];
        ensure!(
            old["mod_revision"] == revision,
            "unexpected initial revision"
        );
        output(
            cluster
                .ctl("controller")
                .args(["put", &key, "--ignore-value", "--ignore-lease"]),
        )?;
        let after = read(&key)?;
        let new = &after["kvs"][0];
        let changed = new["mod_revision"].as_u64().context("missing rewrite")?;
        ensure!(
            changed > revision
                && old["value"] == new["value"]
                && old["lease"] == new["lease"]
                && old["create_revision"] == new["create_revision"],
            "rewrite altered identity, value or lease"
        );
        ensure!(
            cluster.decision(&sub, &cut, "stale", None, Some(revision))? == Some(false),
            "rewritten {case} admitted"
        );
        let claim = read(&format!("activation/{id}/target-2"))?;
        ensure!(
            claim["header"]["revision"] == changed
                && claim.get("kvs").is_none()
                && claim.get("count").is_none_or(|n| n == 0),
            "unexpected claim after rewrite"
        );
        let evidence = json!({"rewritten":case,"verified_revision":revision,"new_revision":changed,"permit":false,"value_and_lease_preserved":true});
        run.event(evidence.clone())?;
        denied.push(evidence);
    }
    let sub = run.child("vacant")?;
    let id = "ffffffffffffffff";
    let cut = "ea".repeat(32);
    let mut cluster = Cluster::start(&sub, id, false)?;
    cluster.reserve(&sub)?;
    cluster.stage_cut(&sub, &cut)?;
    ensure!(
        cluster.decision(&sub, &cut, "promote", None, None)? == Some(false),
        "unexpected permit"
    );
    let revision = cluster.verify_commit(&sub, "staged-1")?;
    ensure!(
        revision > 1
            && !cluster.retire_claim(&"bb".repeat(32), revision)?
            && !cluster.retire_claim(&cut, revision - 1)?
            && cluster.retire_claim(&cut, revision)?
            && !cluster.retire_claim(&cut, revision)?,
        "retirement fence failed"
    );
    ensure!(
        cluster.decision(&sub, &cut, "late", None, Some(revision))? == Some(false),
        "late claimant bypassed retirement"
    );
    let key = format!("activation/{id}/target-2");
    let response: Value = serde_json::from_str(&output(
        cluster.ctl("controller").args(["get", &key, "-w", "json"]),
    )?)?;
    let record = &response["kvs"][0];
    ensure!(
        record["value"] == openssl::base64::encode_block(format!("{cut}-retired").as_bytes())
            && record["version"] == 1
            && record.get("lease").is_none_or(|n| n == 0)
            && record["create_revision"]
                .as_u64()
                .is_some_and(|r| r > revision && record["mod_revision"] == r),
        "missing durable retirement"
    );
    Ok(json!({"denied":denied,"vacant_retired_at":record["mod_revision"],"late_denied":true}))
}

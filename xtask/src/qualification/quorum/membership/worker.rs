// Single disposable board and store. The host alone holds the UART.
use super::*;

const STATE: &str = "nodes/armvirt/state";
const PROPOSAL: &str = "nodes/armvirt/proposal";

pub(crate) struct Slot {
    store: Cluster,
    digest: String,
    previous: Option<String>,
    boot: u64,
}

enum Outcome {
    Applied,
    Refused,
    Unknown,
}

pub(crate) enum Decision {
    Granted(Permit),
    Rejected,
    Unknown,
}

// Intentionally neither Clone nor Copy.
pub(crate) struct Permit(u8);
impl Permit {
    pub(crate) fn consume(self) -> u8 {
        self.0
    }
}

impl Slot {
    pub(crate) fn new(run: &Run, digest: String) -> Result<Self> {
        Ok(Self {
            store: authority(run)?,
            digest,
            previous: None,
            boot: 1,
        })
    }

    fn token(&self, worker: u8) -> String {
        let boot = if self.boot > 1 {
            format!("-boot-{}", self.boot)
        } else {
            String::new()
        };
        format!(
            "armvirt-{}{boot}-worker-{worker}-epoch-{worker}",
            self.digest
        )
    }

    pub(crate) fn propose(&self, worker: u8) -> Result<()> {
        ensure!(
            output(
                self.store
                    .ctl(ARM)
                    .args(["put", PROPOSAL, &self.token(worker)])
            )? == "OK",
            "proposal failed"
        );
        Ok(())
    }

    fn request(&self, worker: u8) -> Result<String> {
        let token = self.token(worker);
        let state = match worker {
            1 => match &self.previous {
                Some(old) => format!(
                    r#"value("{STATE}") = "exited-{old}"
value("nodes/exited/{old}") = "waited""#
                ),
                None => format!(r#"version("{STATE}") = "0""#),
            },
            2 => format!(r#"value("{STATE}") = "retired-{}""#, self.token(1)),
            _ => bail!("invalid worker"),
        };
        Ok(format!(
            r#"value("{PROPOSAL}") = "{token}"
{state}
version("nodes/issued/{token}") = "0"
version("nodes/canceled/{token}") = "0"

put {STATE} {token}
put nodes/issued/{token} granted
del {PROPOSAL}

get {STATE}

"#
        ))
    }

    fn transact(
        &mut self,
        run: &Run,
        token: &str,
        action: &str,
        input: &str,
        discard: bool,
    ) -> Result<Outcome> {
        self.store.seq += 1;
        let label = format!("{action}-{}", self.store.seq);
        let path = run.dir.join(format!("{label}.in"));
        fs::write(&path, input)?;
        let mut txn = run.launch_input(
            self.store.ctl("controller").arg("txn"),
            &label,
            File::open(path)?.into(),
            true,
        )?;
        let result = txn.finish(9);
        if discard {
            result?;
            fs::remove_file(run.dir.join(format!("{label}.log")))?;
            run.event(json!({"decision":label,"token":token,"outcome":"discarded unread"}))?;
            return Ok(Outcome::Unknown);
        }
        let reply = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
        let outcome = match (result, reply.lines().next()) {
            (Ok(()), Some("SUCCESS")) => Outcome::Applied,
            (Ok(()), Some("FAILURE")) => Outcome::Refused,
            (Err(_), None)
                if decision_timeout(&fs::read_to_string(
                    run.dir.join(format!("{label}.stderr")),
                )?) =>
            {
                Outcome::Unknown
            }
            _ => bail!("unrecognized decision {label}"),
        };
        let status = match &outcome {
            Outcome::Applied => "applied",
            Outcome::Refused => "rejected",
            Outcome::Unknown => "unknown",
        };
        run.event(json!({"decision":label,"token":token,"outcome":status}))?;
        Ok(outcome)
    }

    fn claim(&mut self, run: &Run, worker: u8, discard: bool) -> Result<Decision> {
        let token = self.token(worker);
        let input = format!(
            r#"value("{STATE}") = "{token}"
value("nodes/issued/{token}") = "granted"
version("nodes/dispatched/{token}") = "0"

put nodes/dispatched/{token} claimed

get {STATE}

"#
        );
        Ok(
            match self.transact(run, &token, "dispatch", &input, discard)? {
                Outcome::Applied => Decision::Granted(Permit(worker)),
                Outcome::Refused => Decision::Rejected,
                Outcome::Unknown => Decision::Unknown,
            },
        )
    }

    pub(crate) fn decide(&mut self, run: &Run, worker: u8) -> Result<Decision> {
        match self.transact(
            run,
            &self.token(worker),
            "issue",
            &self.request(worker)?,
            false,
        )? {
            Outcome::Applied => self.claim(run, worker, false),
            Outcome::Refused => Ok(Decision::Rejected),
            Outcome::Unknown => Ok(Decision::Unknown),
        }
    }

    pub(crate) fn interrupt(&mut self, run: &Run, discard: bool) -> Result<()> {
        if !discard {
            self.lose_majority(run)?;
        }
        ensure!(
            matches!(
                self.transact(run, &self.token(2), "issue", &self.request(2)?, discard)?,
                Outcome::Unknown
            ),
            "expected ambiguity"
        );
        self.restart(run)
    }

    pub(crate) fn discard_claim(&mut self, run: &Run) -> Result<()> {
        ensure!(
            matches!(
                self.transact(run, &self.token(2), "issue", &self.request(2)?, false)?,
                Outcome::Applied
            ),
            "no durable issuance"
        );
        ensure!(
            matches!(self.claim(run, 2, true)?, Decision::Unknown),
            "claim not lost"
        );
        self.restart(run)
    }

    pub(crate) fn restart_pending(&mut self, run: &Run) -> Result<()> {
        fs::write(run.dir.join("delayed.in"), self.request(2)?)?;
        run.event(json!({"decision":"delayed","outcome":"not submitted"}))?;
        self.restart(run)
    }

    fn restart(&mut self, run: &Run) -> Result<()> {
        let successor = self.token(2);
        let store = &mut self.store;
        for member in &mut store.members {
            if member.0.try_wait()?.is_none() {
                member.0.kill()?;
                member.0.wait()?;
            }
        }
        run.event(json!({"voters_running":0}))?;
        for (i, cmd) in store.commands.iter_mut().enumerate() {
            store.members[i] = run.launch(cmd, &format!("restart-n{i}"))?;
        }
        let restored = store.status(run, "arm-restart")?;
        let (_, _, previous) = leader_index(&store.initial_status, &store.endpoints)?;
        let (_, _, term) = leader_index(&restored, &store.endpoints)?;
        ensure!(term > previous, "no new term");
        for row in restored.as_array().context("members")? {
            let prior = store
                .initial_status
                .as_array()
                .context("initial members")?
                .iter()
                .find(|r| r["Endpoint"] == row["Endpoint"])
                .context("changed endpoint")?;
            for key in ["cluster_id", "member_id"] {
                let value = row["Status"]["header"][key]
                    .as_u64()
                    .context("missing id")?;
                ensure!(
                    value != 0 && prior["Status"]["header"][key] == value,
                    "replaced {key}"
                );
            }
        }
        #[cfg(target_os = "linux")]
        transport::observe(run, store, transport::Phase::Restart)?;
        roles::deny(run, store, ARM, &["put", STATE, "forced"])?;
        for record in ["issued", "canceled", "dispatched"] {
            let key = format!("nodes/{record}/{successor}");
            roles::deny(run, store, ARM, &["put", &key, "forged"])?;
            roles::deny(run, store, ARM, &["del", &key])?;
        }
        // The next restart must advance from this election, even after a
        // second loss of all voters in the same workload lifetime.
        store.initial_status = restored;
        run.event(json!({"voters_restored":3,"term":term,"initial_term":previous}))
    }

    // No caller-supplied outcome. The cancellation and a delayed original
    // issue compete on the same proposal, predecessor and issuance key.
    pub(crate) fn reconcile(&mut self, run: &Run) -> Result<(Option<Permit>, bool)> {
        let token = self.token(2);
        let prior = self.token(1);
        let cancel = format!(
            r#"value("{STATE}") = "retired-{prior}"
value("{PROPOSAL}") = "{token}"
version("nodes/issued/{token}") = "0"
version("nodes/dispatched/{token}") = "0"
version("nodes/canceled/{token}") = "0"

put nodes/canceled/{token} fenced
del {PROPOSAL}

get {STATE}

"#
        );
        let canceled = match self.transact(run, &token, "cancel", &cancel, false)? {
            Outcome::Unknown => bail!("ambiguous cancellation"),
            Outcome::Refused => false,
            Outcome::Applied => true,
        };
        if canceled {
            // Restore the exact old proposal as a hostile node could.
            self.propose(2)?;
            ensure!(
                matches!(self.decide(run, 2)?, Decision::Rejected),
                "late grant"
            );
            let fresh = format!("retry-{token}");
            ensure!(
                output(self.store.ctl(ARM).args(["put", PROPOSAL, &fresh]))? == "OK",
                "new proposal"
            );
            let retry = format!(
                r#"value("{STATE}") = "retired-{prior}"
value("{PROPOSAL}") = "{fresh}"
value("nodes/canceled/{token}") = "fenced"
version("nodes/issued/{token}") = "0"
version("nodes/dispatched/{token}") = "0"

put {STATE} {token}
put nodes/issued/{token} granted
del {PROPOSAL}

get {STATE}

"#
            );
            ensure!(
                matches!(
                    self.transact(run, &token, "retry", &retry, false)?,
                    Outcome::Applied
                ),
                "retry denied"
            );
        }
        let permit = match self.claim(run, 2, false)? {
            Decision::Granted(permit) => Some(permit),
            Decision::Unknown => bail!("uncertain dispatch"),
            Decision::Rejected => {
                let verify = format!(
                    r#"value("{STATE}") = "{token}"
value("nodes/issued/{token}") = "granted"
value("nodes/dispatched/{token}") = "claimed"

get {STATE}

get {STATE}

"#
                );
                ensure!(
                    !canceled
                        && matches!(
                            self.transact(run, &token, "verify", &verify, false)?,
                            Outcome::Applied
                        ),
                    "inconsistent claimed state"
                );
                None
            }
        };
        ensure!(
            matches!(self.decide(run, 2)?, Decision::Rejected),
            "duplicate issue"
        );
        ensure!(
            matches!(self.claim(run, 2, false)?, Decision::Rejected),
            "duplicate dispatch"
        );
        run.event(json!({"canceled_pending":canceled,"new_permit":permit.is_some()}))?;
        Ok((permit, canceled))
    }

    pub(crate) fn retire(&mut self, run: &Run, worker: u8) -> Result<()> {
        let token = self.token(worker);
        self.store.transition(
            run,
            Some(&token),
            Some("retired"),
            true,
            &format!(
                r#"value("{STATE}") = "{token}"
value("nodes/dispatched/{token}") = "claimed""#
            ),
            &format!("put {STATE} retired-{token}\ndel {PROPOSAL}"),
        )
    }

    pub(crate) fn lose_majority(&mut self, run: &Run) -> Result<()> {
        for (i, member) in self.store.members.iter_mut().enumerate() {
            if i != self.store.index {
                member.0.kill()?;
                member.0.wait()?;
                run.event(json!({"voter_reaped":i}))?;
            }
        }
        Ok(())
    }
}

// Hold the original Child across the transport
// failure. No PID supplied by a client can certify process death.
pub(crate) struct Source {
    slot: Slot,
    child: Process,
    token: String,
}

impl Source {
    pub(crate) fn admit(run: &Run, mut slot: Slot, child: Process) -> Result<(Self, Permit)> {
        ensure!(slot.previous.is_none(), "already replaced");
        slot.propose(1)?;
        let Decision::Granted(permit) = slot.decide(run, 1)? else {
            bail!("source grant")
        };
        let token = slot.token(1);
        run.event(json!({"bound_pid":child.0.id(),"source":token}))?;
        Ok((Self { slot, child, token }, permit))
    }

    fn exit_txn(&self) -> String {
        let token = &self.token;
        format!(
            r#"value("{STATE}") = "{token}"
value("nodes/dispatched/{token}") = "claimed"
version("nodes/exited/{token}") = "0"

put {STATE} exited-{token}
put nodes/exited/{token} waited
del {PROPOSAL}

get {STATE}

"#
        )
    }

    fn publish_exit(&mut self, run: &Run, crash: bool) -> Result<bool> {
        let Some(status) = self.child.0.try_wait()? else {
            return Ok(false);
        };
        use std::os::unix::process::ExitStatusExt;
        ensure!(
            if crash {
                status.signal() == Some(libc::SIGKILL)
            } else {
                status.success()
            },
            "unexpected exit"
        );
        run.event(json!({"waited_pid":self.child.0.id(),"exit":status.to_string()}))?;
        let token = &self.token;
        match self
            .slot
            .transact(run, token, "exit", &self.exit_txn(), crash)?
        {
            Outcome::Applied => ensure!(!crash, "expected lost exit reply"),
            Outcome::Refused => bail!("exit not recorded"),
            Outcome::Unknown => {
                let verify = format!(
                    r#"value("{STATE}") = "exited-{token}"
value("nodes/exited/{token}") = "waited"
value("nodes/dispatched/{token}") = "claimed"
version("{PROPOSAL}") = "0"

get {STATE}

get {STATE}

"#
                );
                ensure!(
                    matches!(
                        self.slot
                            .transact(run, token, "verify-exit", &verify, false)?,
                        Outcome::Applied
                    ),
                    "uncertain exit"
                );
            }
        }
        Ok(true)
    }

    pub(crate) fn recover(
        mut self,
        run: &Run,
        monitor: Option<&mut Monitor>,
    ) -> Result<Replacement> {
        let pid = self.child.0.id();
        let mut monitor = monitor;
        if let Some(monitor) = monitor.as_deref_mut() {
            ensure!(
                monitor.call("query-status", json!({}))?["running"] == true,
                "source not running"
            );
            monitor.call("stop", json!({}))?;
            ensure!(
                monitor.call("query-status", json!({}))?["status"] == "paused",
                "source not paused"
            );
        } else {
            self.child.0.kill()?;
            run.event(json!({"killed_pid":pid}))?;
        }
        self.slot.restart(run)?;
        ensure!(
            matches!(self.slot.claim(run, 1, false)?, Decision::Rejected),
            "old dispatch reusable"
        );
        roles::deny(
            run,
            &self.slot.store,
            ARM,
            &["put", &format!("nodes/exited/{}", self.token), "waited"],
        )?;
        if monitor.is_some() {
            ensure!(
                !self.publish_exit(run, false)?,
                "paused child reported dead"
            );
        }
        self.slot.boot = self
            .slot
            .boot
            .checked_add(1)
            .context("boot generation exhausted")?;
        self.slot.previous = Some(self.token.clone());
        self.slot.propose(1)?;
        ensure!(
            matches!(self.slot.decide(run, 1)?, Decision::Rejected),
            "unfenced takeover"
        );
        let exit = self.exit_txn();
        let crash = monitor.is_none();
        if let Some(monitor) = monitor {
            ensure!(
                self.child.0.try_wait()?.is_none(),
                "child died before fencing"
            );
            run.event(json!({"paused_pid":pid,"takeover_denied":true}))?;
            monitor.quit(&mut self.child)?;
        } else {
            run.event(json!({"unpublished_pid":pid,"takeover_denied":true}))?;
            self.child.0.wait()?;
        }
        ensure!(self.publish_exit(run, crash)?, "missing exit");
        // Exit must invalidate the proposal submitted while paused.
        ensure!(
            matches!(self.slot.decide(run, 1)?, Decision::Rejected),
            "proposal survived exit"
        );
        Ok(Replacement {
            slot: self.slot,
            old: self.token,
            exit,
        })
    }
}

pub(crate) struct Replacement {
    slot: Slot,
    old: String,
    exit: String,
}
impl Replacement {
    pub(crate) fn admit(mut self, run: &Run, child: Process) -> Result<(Source, Permit)> {
        ensure!(
            output(self.slot.store.ctl(ARM).args(["put", PROPOSAL, &self.old]))? == "OK",
            "replay proposal"
        );
        ensure!(
            matches!(self.slot.decide(run, 1)?, Decision::Rejected),
            "stale proposal accepted"
        );
        self.slot.propose(1)?;
        let Decision::Granted(permit) = self.slot.decide(run, 1)? else {
            bail!("no replacement grant")
        };
        ensure!(
            matches!(
                self.slot
                    .transact(run, &self.old, "stale-exit", &self.exit, false)?,
                Outcome::Refused
            ),
            "stale exit"
        );
        ensure!(
            matches!(self.slot.claim(run, 1, false)?, Decision::Rejected),
            "replacement claimed twice"
        );
        let token = self.slot.token(1);
        run.event(json!({"bound_pid":child.0.id(),"source":token,"generation":self.slot.boot}))?;
        Ok((
            Source {
                slot: self.slot,
                child,
                token,
            },
            permit,
        ))
    }
}

impl Source {
    pub(crate) fn finish(mut self, run: &Run, monitor: &mut Monitor) -> Result<()> {
        self.slot.retire(run, 1)?;
        monitor.quit(&mut self.child)
    }
}

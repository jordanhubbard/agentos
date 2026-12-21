// Single disposable board and store. The host alone holds the UART.
use super::*;

const STATE: &str = "nodes/armvirt/state";
const PROPOSAL: &str = "nodes/armvirt/proposal";

pub(crate) struct Slot {
    store: Cluster,
    digest: String,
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
        })
    }

    fn token(&self, worker: u8) -> String {
        format!("armvirt-{}-worker-{worker}-epoch-{worker}", self.digest)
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

    pub(crate) fn decide(&mut self, run: &Run, worker: u8) -> Result<Decision> {
        let token = self.token(worker);
        let state = match worker {
            1 => format!(r#"version("{STATE}") = "0""#),
            2 => format!(r#"value("{STATE}") = "retired-{}""#, self.token(1)),
            _ => bail!("invalid worker"),
        };
        self.store.seq += 1;
        let label = format!("issue-{}", self.store.seq);
        let path = run.dir.join(format!("{label}.in"));
        fs::write(
            &path,
            format!(
                r#"value("{PROPOSAL}") = "{token}"
{state}
version("nodes/issued/{token}") = "0"

put {STATE} {token}
put nodes/issued/{token} granted
del {PROPOSAL}

get {STATE}

"#
            ),
        )?;
        let mut txn = run.launch_input(
            self.store.ctl("controller").arg("txn"),
            &label,
            File::open(path)?.into(),
            true,
        )?;
        let result = txn.finish(9);
        let reply = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
        let outcome = match (result, reply.lines().next()) {
            (Ok(()), Some("SUCCESS")) => Decision::Granted(Permit(worker)),
            (Ok(()), Some("FAILURE")) => Decision::Rejected,
            (Err(_), None)
                if decision_timeout(&fs::read_to_string(
                    run.dir.join(format!("{label}.stderr")),
                )?) =>
            {
                Decision::Unknown
            }
            _ => bail!("unrecognized decision {label}"),
        };
        let status = match &outcome {
            Decision::Granted(_) => "granted",
            Decision::Rejected => "rejected",
            Decision::Unknown => "unknown",
        };
        run.event(json!({"decision":label,"token":token,"outcome":status}))?;
        Ok(outcome)
    }

    pub(crate) fn retire(&mut self, run: &Run, worker: u8) -> Result<()> {
        let token = self.token(worker);
        self.store.transition(
            run,
            Some(&token),
            Some("retired"),
            true,
            &format!(r#"value("{STATE}") = "{token}""#),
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

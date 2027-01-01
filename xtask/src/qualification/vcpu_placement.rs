// SPDX-License-Identifier: BSD-2-Clause
//! Fixed Linux TCG lab placements shared by launch and receipt replay.
use super::*;

pub(super) struct Plan {
    pinned: bool,
    pub(super) check_siblings: bool,
}

impl Plan {
    pub(super) fn parse(mode: &str) -> Result<Self> {
        let (pinned, check_siblings) = match mode {
            "inherit" => (false, false),
            "8,10" => (true, false),
            "8,10-no-siblings" => (true, true),
            _ => bail!("unknown vCPU pair"),
        };
        Ok(Self {
            pinned,
            check_siblings,
        })
    }

    pub(super) fn core(&self, board: &str) -> Result<Option<usize>> {
        let cpu = match board {
            "source" => 8,
            "target" => 10,
            _ => bail!("unknown vCPU board"),
        };
        Ok(self.pinned.then_some(cpu))
    }

    pub(super) fn verify_pool(&self, event: &Value) -> Result<()> {
        if self.check_siblings {
            ensure!(
                event["before"] == "0-8,10,12-15"
                    && event["siblings"] == json!(["8-9", "8-9", "10-11", "10-11"]),
                "unexpected vCPU pool or SMT topology"
            );
        } else {
            ensure!(
                event["before"] == "0-15" && event.get("siblings").is_none(),
                "unexpected default vCPU pool"
            );
        }
        Ok(())
    }
}

#[test]
fn refuse_unverified_pool() -> Result<()> {
    let plan = Plan::parse("8,10-no-siblings")?;
    let mut sample = json!({"before":"0-8,10,12-15","siblings":["8-9","8-9","10-11","10-11"]});
    plan.verify_pool(&sample)?;
    assert!(Plan::parse("8,10")?.verify_pool(&sample).is_err());
    assert!(Plan::parse("8,11-no-siblings").is_err());
    assert!(plan.core("controller").is_err());
    for cpu in 0..4 {
        let mut wrong = sample.clone();
        wrong["siblings"][cpu] = json!("8-11");
        assert!(plan.verify_pool(&wrong).is_err());
    }
    sample["before"] = json!("0-15");
    assert!(plan.verify_pool(&sample).is_err());
    sample.as_object_mut().unwrap().remove("siblings");
    assert!(plan.verify_pool(&sample).is_err());
    Plan::parse("inherit")?.verify_pool(&sample)
}

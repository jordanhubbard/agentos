// Reconstruct each direct transfer's suspension and resume sequence.
// Keep the expected waits independent of the controller implementation.
use super::*;

#[derive(Default)]
pub(super) struct Trace {
    started: bool,
    refused: Option<String>,
    cut: bool,
    resumed: bool,
    accepted: bool,
    attempts: u64,
    earliest: u64,
    shortened: u64,
    waits: u64,
}

impl Trace {
    pub fn observe(&mut self, phase: &str, v: &Value) -> Result<()> {
        let next = self.attempts + 1;
        if matches!(
            phase,
            "export-refusal" | "fp-cut" | "busy-source-resumed" | "fp-retry"
        ) {
            ensure!(
                self.started && !self.accepted && v["attempt"] == next && next <= 12,
                "out of sequence context attempt"
            );
        }
        match phase {
            "source-storage" => ensure!(v["mode"] == "transfer", "unexpected context storage"),
            "context-backoff" => {
                ensure!(!self.started && v["limit"] == 12, "invalid context policy");
                self.started = true;
            }
            "export-refusal" => {
                let reason = v["reason"].as_str().context("missing refusal reason")?;
                ensure!(
                    self.refused.is_none()
                        && !self.cut
                        && matches!(reason, "block-busy" | "virtual-timer" | "fp-context"),
                    "unexpected context refusal"
                );
                self.refused = Some(reason.to_owned());
            }
            "fp-cut" => {
                let mode = v["mode"]
                    .as_u64()
                    .filter(|m| *m <= 31)
                    .context("invalid mode")?;
                let aligned = v["pc"].as_u64().context("missing PC")? & 3 == 0;
                let occupied = v["occupied"]
                    .as_u64()
                    .filter(|n| *n <= 4)
                    .context("invalid interrupt count")?;
                let timer = v["timer_asserted"].as_bool().context("no timer status")?;
                let user = mode == 0 && aligned;
                ensure!(
                    !self.cut && v["eligible"] == user,
                    "inconsistent EL0 observation"
                );
                let valid = match self.refused.as_deref() {
                    Some("fp-context") => v["state"] == 11 && (!user || occupied > 0),
                    Some("virtual-timer") => v["state"] == 11 && user && occupied == 0 && timer,
                    None => v["state"] == 1 && user && occupied == 0 && !timer,
                    _ => false,
                };
                ensure!(valid, "wrong cut reason");
                self.cut = true;
                self.accepted = self.refused.is_none();
            }
            "busy-source-resumed" => {
                ensure!(
                    self.refused.as_deref() == Some("block-busy") && !self.resumed,
                    "unexpected busy resume"
                );
                self.resumed = true;
            }
            "fp-retry" => {
                let reason = self.refused.take().context("retry without refusal")?;
                let busy = reason == "block-busy";
                ensure!(
                    next < 12
                        && self.cut != busy
                        && self.resumed == busy
                        && v["busy"] == busy
                        && v["busy_only"] == false
                        && v["short"] == false
                        && v["eligible"] == false
                        && v["withheld"] == false,
                    "invalid context retry"
                );
                let wait = if reason == "fp-context" {
                    [23, 46, 69, 137, 274, 411][next.min(6) as usize - 1]
                } else {
                    137 * next.min(3)
                };
                let time = |name: &str| v[name].as_u64().context("missing retry time");
                let request = time("request_us")?;
                let suspended = time("suspended_us")?;
                let resume = time("resume_us")?;
                let running = time("running_us")?;
                ensure!(
                    request >= self.earliest
                        && request <= suspended
                        && suspended <= resume
                        && resume <= running
                        && v["delay_ms"] == wait,
                    "invalid context delay"
                );
                self.earliest = running
                    .checked_add(1000 * wait)
                    .context("context retry overflow")?;
                self.waits += wait;
                self.shortened += u64::from(wait < 137 * next.min(3));
                self.attempts = next;
                self.cut = false;
                self.resumed = false;
            }
            "storage-revoked" => ensure!(self.accepted, "storage revoked without valid cut"),
            _ => {}
        }
        Ok(())
    }

    pub fn finish(self, e: &Value) -> Result<Value> {
        ensure!(
            self.accepted
                && e["context_attempts"] == self.attempts + 1
                && e["final_stop"]["request_us"]
                    .as_u64()
                    .is_some_and(|r| r >= self.earliest),
            "incomplete context retry history"
        );
        Ok(json!({"shortened":self.shortened,"wait_ms":self.waits,"attempts":self.attempts+1}))
    }
}

#[test]
fn admission_waits_for_resume_and_full_delay() -> Result<()> {
    let mut trace = Trace::default();
    trace.observe("context-backoff", &json!({"limit":12}))?;
    trace.observe(
        "export-refusal",
        &json!({"attempt":1,"reason":"fp-context"}),
    )?;
    let mut sample = json!({"attempt":1,"mode":0,"pc":4,"occupied":0,"eligible":true,"timer_asserted":false,"state":11});
    assert!(trace.observe("fp-cut", &sample).is_err());
    sample["occupied"] = json!(1);
    trace.observe("fp-cut", &sample)?;
    assert!(trace.observe("storage-revoked", &Value::Null).is_err());
    trace.observe("fp-retry",&json!({"attempt":1,"busy":false,"busy_only":false,"short":false,"eligible":false,"withheld":false,"request_us":1,"suspended_us":2,"resume_us":3,"running_us":4,"delay_ms":23}))?;
    sample["occupied"] = json!(0);
    sample["attempt"] = json!(2);
    sample["state"] = json!(1);
    trace.observe("fp-cut", &sample)?;
    trace.observe("storage-revoked", &Value::Null)?;
    assert!(trace
        .finish(&json!({"context_attempts":2,"final_stop":{"request_us":23003}}))
        .is_err());
    Ok(())
}

// Reconstruct each direct transfer's suspension and resume sequence.
// Keep the expected waits independent of the controller implementation.
use super::*;

#[derive(Default)]
pub(super) struct Trace {
    started: bool,
    paced: Option<bool>,
    split: Option<bool>,
    drain: Option<bool>,
    step: bool,
    deferred: bool,
    polls: drain::Polls,
    storage: Option<String>,
    busy_count: u64,
    context_count: u64,
    original_ms: u64,
    changed: u64,
    rejected_min_us: u64,
    rejected_max_us: u64,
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
            "source-storage" => {
                let mode = v["mode"].as_str().context("missing storage mode")?;
                ensure!(
                    !self.started && self.storage.is_none() && matches!(mode, "transfer" | "busy"),
                    "unexpected context storage"
                );
                self.storage = Some(mode.to_owned());
            }
            "context-backoff" => {
                ensure!(!self.started && v["limit"] == 12, "invalid context policy");
                self.paced = v
                    .get("paced")
                    .map(|flag| flag.as_bool().context("invalid pacing flag"))
                    .transpose()?;
                self.split = v
                    .get("split")
                    .map(|flag| flag.as_bool().context("invalid split flag"))
                    .transpose()?;
                self.drain = v
                    .get("drain")
                    .map(|flag| flag.as_bool().context("invalid drain flag"))
                    .transpose()?;
                ensure!(
                    (self.split != Some(true) || self.paced == Some(false))
                        && (self.drain != Some(true)
                            || (self.split == Some(false) && self.paced == Some(false))),
                    "conflicting retry policies"
                );
                self.started = true;
                if let Some(first) = v.get("first_busy_wait_ms") {
                    ensure!(
                        first == 69
                            && self.drain == Some(true)
                            && self.storage.as_deref() == Some("transfer")
                            && v.get("context_step_ms").is_none(),
                        "invalid first busy wait"
                    );
                    self.deferred = true;
                }
                if let Some(step) = v.get("context_step_ms") {
                    ensure!(
                        step == 11
                            && self.drain == Some(true)
                            && self.storage.as_deref() == Some("transfer"),
                        "invalid context step"
                    );
                    self.step = true;
                }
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
                let early = if reason == "fp-context" {
                    [23, 46, 69, 137, 274, 411][next.min(6) as usize - 1]
                } else {
                    137 * next.min(3)
                };
                self.busy_count += u64::from(busy);
                self.context_count += u64::from(reason == "fp-context");
                let first_wait = self.deferred && busy && self.busy_count == 1;
                let polling = self.drain == Some(true) && busy && !first_wait;
                let wait = if polling {
                    0
                } else if first_wait {
                    69
                } else if self.step && reason == "fp-context" {
                    [11, 22, 33, 44, 55, 66, 77, 88, 137, 274, 411][self.context_count as usize - 1]
                } else if self.split == Some(true) && busy {
                    [69, 138, 207, 276, 345, 411][self.busy_count.min(6) as usize - 1]
                } else if (self.drain == Some(true) || self.split == Some(true))
                    && reason == "fp-context"
                {
                    [23, 46, 69, 137, 274, 411][self.context_count.min(6) as usize - 1]
                } else if self.paced == Some(true) && reason == "fp-context" {
                    [23, 46, 69, 69, 69, 69, 69, 69, 137, 274, 411][next as usize - 1]
                } else {
                    early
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
                self.earliest = if polling {
                    self.polls
                        .observe_next(&v["drain"], running, false, self.deferred)?
                } else {
                    ensure!(v["drain"].is_null(), "unexpected drain observation");
                    running
                        .checked_add(1000 * wait)
                        .context("context retry overflow")?
                };
                // The guest stops inside the suspend call and restarts
                // inside resume. Widen each interval for truncated clocks.
                // Ordered, disjoint calls plus the mandatory waits bound
                // both sums by earliest, including one us per retry.
                self.rejected_min_us += (resume - suspended).saturating_sub(1);
                self.rejected_max_us += running - request + 1;
                self.waits += wait;
                self.original_ms += early;
                let cost_us = self.earliest - running;
                self.changed += u64::from(cost_us != 1000 * early);
                self.shortened += u64::from(cost_us < 137000 * next.min(3));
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
        if self.split.is_some() {
            ensure!(self.storage.is_some(), "missing context storage");
        }
        if self.storage.as_deref() == Some("busy") {
            ensure!(
                self.split.is_some()
                    && e["clock_sampled"] == true
                    && e["stop_read"] == true
                    && self.busy_count > 0,
                "incompatible held trial"
            );
        }
        ensure!(
            e.get("context_paced") == self.paced.map(Value::Bool).as_ref()
                && e.get("context_split") == self.split.map(Value::Bool).as_ref()
                && e.get("context_drain") == self.drain.map(Value::Bool).as_ref(),
            "context policy differs from receipt"
        );
        ensure!(
            self.accepted
                && e["context_attempts"] == self.attempts + 1
                && e["final_stop"]["request_us"]
                    .as_u64()
                    .is_some_and(|r| r >= self.earliest),
            "incomplete context retry history"
        );
        ensure!(
            e.get("context_step_ms") == self.step.then(|| json!(11)).as_ref(),
            "context step differs from receipt"
        );
        ensure!(
            e.get("first_busy_wait_ms") == self.deferred.then(|| json!(69)).as_ref(),
            "first busy wait differs from receipt"
        );
        let mut report = json!({"shortened":self.shortened,"wait_ms":self.waits,"attempts":self.attempts+1,
            "rejected_min_us":self.rejected_min_us,"rejected_max_us":self.rejected_max_us,
            "split":self.split.unwrap_or(false),"busy_count":self.busy_count,
            "drain":self.drain.unwrap_or(false),"polls":self.polls.report(),
            "context_count":self.context_count,"same_sequence_context_ms":self.original_ms,
            "paced":self.paced.unwrap_or(false),"changed_waits":self.changed});
        if self.step {
            report["context_step_ms"] = json!(11);
        }
        if self.deferred {
            report["first_busy_wait_ms"] = json!(69);
        }
        Ok(report)
    }
}

#[test]
fn drain_step_replay_binds_policy_delay_and_elapsed_time() -> Result<()> {
    let replay = |step: u64, wait: u64, stop: u64, receipt: u64| -> Result<Value> {
        let mut trace = Trace::default();
        trace.observe("source-storage", &json!({"mode":"transfer"}))?;
        trace.observe(
            "context-backoff",
            &json!({"limit":12,"paced":false,"split":false,"drain":true,"context_step_ms":step}),
        )?;
        trace.observe(
            "export-refusal",
            &json!({"attempt":1,"reason":"fp-context"}),
        )?;
        trace.observe("fp-cut",&json!({"attempt":1,"mode":5,"pc":4,"occupied":0,"eligible":false,"timer_asserted":false,"state":11}))?;
        trace.observe("fp-retry",&json!({"attempt":1,"busy":false,"busy_only":false,"short":false,"eligible":false,"withheld":false,"request_us":0,"suspended_us":1,"resume_us":2,"running_us":3,"delay_ms":wait}))?;
        trace.observe("fp-cut",&json!({"attempt":2,"mode":0,"pc":4,"occupied":0,"eligible":true,"timer_asserted":false,"state":1}))?;
        trace.finish(&json!({"context_attempts":2,"context_paced":false,"context_split":false,"context_drain":true,"context_step_ms":receipt,"final_stop":{"request_us":stop}}))
    };
    assert_eq!(replay(11, 11, 11003, 11)?["wait_ms"], 11);
    assert!(replay(11, 11, 11002, 11).is_err());
    assert!(replay(11, 23, 23003, 11).is_err());
    assert!(replay(11, 11, 11003, 23).is_err());
    assert!(replay(23, 11, 11003, 11).is_err());
    Ok(())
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

#[test]
fn fourth_retry_must_match_the_declared_policy() -> Result<()> {
    let trial = |delay: u64, receipt: bool, stop: u64| -> Result<Value> {
        let mut trace = Trace::default();
        trace.observe("context-backoff", &json!({"limit":12,"paced":true}))?;
        let mut at = 0;
        for (i, wait) in [23, 46, 69, delay].into_iter().enumerate() {
            let n = i + 1;
            trace.observe(
                "export-refusal",
                &json!({"attempt":n,"reason":"fp-context"}),
            )?;
            trace.observe(
                "fp-cut",
                &json!({"attempt":n,"mode":5,"pc":4,"occupied":0,
                "eligible":false,"timer_asserted":false,"state":11}),
            )?;
            trace.observe(
                "fp-retry",
                &json!({"attempt":n,"busy":false,"busy_only":false,"short":false,
                "eligible":false,"withheld":false,"request_us":at,"suspended_us":at+1,
                "resume_us":at+5,"running_us":at+6,"delay_ms":wait}),
            )?;
            at += 6 + wait * 1000;
        }
        trace.observe(
            "fp-cut",
            &json!({"attempt":5,"mode":0,"pc":4,"occupied":0,
            "eligible":true,"timer_asserted":false,"state":1}),
        )?;
        trace.finish(
            &json!({"context_attempts":5,"context_paced":receipt,"final_stop":{"request_us":stop}}),
        )
    };
    let row = trial(69, true, 207024)?;
    assert_eq!(row["changed_waits"], 1);
    assert_eq!(row["rejected_min_us"], 12);
    assert_eq!(row["rejected_max_us"], 28);
    assert!(trial(69, true, 207023).is_err());
    assert!(trial(69, false, 207024).is_err());
    assert!(trial(137, true, 275024).is_err());
    Ok(())
}

#[test]
fn split_replay_requires_distinct_counts_and_matched_receipt() -> Result<()> {
    let replay = |cpu_wait: u64, split: bool| -> Result<Value> {
        let mut trace = Trace::default();
        trace.observe("source-storage", &json!({"mode":"transfer"}))?;
        trace.observe(
            "context-backoff",
            &json!({"limit":12,"paced":false,"split":true}),
        )?;
        let mut at = 0;
        for (i, wait) in [69, cpu_wait, 138].into_iter().enumerate() {
            let attempt = i + 1;
            let busy = i != 1;
            trace.observe(
                "export-refusal",
                &json!({"attempt":attempt,"reason":if busy {"block-busy"} else {"fp-context"}}),
            )?;
            if busy {
                trace.observe("busy-source-resumed", &json!({"attempt":attempt}))?;
            } else {
                trace.observe(
                    "fp-cut",
                    &json!({"attempt":attempt,"mode":5,"pc":4,"occupied":0,
                    "eligible":false,"timer_asserted":false,"state":11}),
                )?;
            }
            trace.observe("fp-retry",&json!({"attempt":attempt,"busy":busy,
                "busy_only":false,"short":false,"eligible":false,"withheld":false,
                "request_us":at,"suspended_us":at+1,"resume_us":at+2,"running_us":at+3,"delay_ms":wait}))?;
            at += 3 + wait * 1000;
        }
        trace.observe(
            "fp-cut",
            &json!({"attempt":4,"mode":0,"pc":4,"occupied":0,
            "eligible":true,"timer_asserted":false,"state":1}),
        )?;
        trace.finish(
            &json!({"context_attempts":4,"context_split":split,"context_paced":false,
            "final_stop":{"request_us":at}}),
        )
    };
    let r = replay(23, true)?;
    assert_eq!(r["wait_ms"], 230);
    assert_eq!(r["changed_waits"], 3);
    assert_eq!(r["same_sequence_context_ms"], 594);
    assert!(replay(46, true).is_err());
    assert!(replay(23, false).is_err());
    Ok(())
}

#[test]
fn deferred_drain_binds_first_wait_and_subsequent_generation() -> Result<()> {
    let replay = |delay: u64,
                  initial: u64,
                  budget: u64,
                  receipt: u64,
                  stop: u64|
     -> Result<Value> {
        let mut trace = Trace::default();
        trace.observe("source-storage", &json!({"mode":"transfer"}))?;
        trace.observe(
            "context-backoff",
            &json!({"limit":12,"paced":false,"split":false,
            "drain":true,"first_busy_wait_ms":69}),
        )?;
        for attempt in 1..=2 {
            let (at, wait, drain) = if attempt == 1 {
                (0, delay, Value::Null)
            } else {
                (
                    69003,
                    0,
                    json!({"initial":initial,"seen":4,"begin_us":69006,"end_us":71006,
                    "budget_ms":budget,"polls":2}),
                )
            };
            trace.observe(
                "export-refusal",
                &json!({"attempt":attempt,"reason":"block-busy"}),
            )?;
            trace.observe("busy-source-resumed", &json!({"attempt":attempt}))?;
            trace.observe("fp-retry",&json!({"attempt":attempt,"busy":true,
                "busy_only":false,"short":false,"eligible":false,"withheld":false,"drain":drain,
                "request_us":at,"suspended_us":at+1,"resume_us":at+2,"running_us":at+3,"delay_ms":wait}))?;
        }
        trace.observe(
            "fp-cut",
            &json!({"attempt":3,"mode":0,"pc":4,"occupied":0,
            "eligible":true,"timer_asserted":false,"state":1}),
        )?;
        trace.finish(
            &json!({"context_attempts":3,"context_split":false,"context_paced":false,
            "context_drain":true,"first_busy_wait_ms":receipt,"final_stop":{"request_us":stop}}),
        )
    };
    let ok = replay(69, 3, 200, 69, 71006)?;
    assert_eq!(ok["polls"]["completed"], 1);
    assert_eq!(ok["polls"]["waits"], 1);
    assert_eq!(ok["busy_count"], 2);
    assert_eq!(ok["shortened"], 2);
    assert!(replay(68, 3, 200, 69, 71006).is_err());
    assert!(replay(69, 1, 200, 69, 71006).is_err());
    assert!(replay(69, 3, 1500, 69, 71006).is_err());
    assert!(replay(69, 3, 200, 70, 71006).is_err());
    assert!(replay(69, 3, 200, 69, 71005).is_err());
    Ok(())
}

//! Direct context transfers only. Time the controller's serial etcd
//! transactions, including both positive and negative authority checks.
use super::*;

#[derive(Default)]
pub(super) struct Window {
    reserved: bool,
    active: bool,
    measured: bool,
    wait: Option<String>,
    last: u64,
    count: usize,
    fences: usize,
    pending: bool,
    total: u64,
}

// Ordered transitions from reservation through dispatch intent. A denied
// duplicate is just as important to retain as the successful operation.
const EXPECTED: [(&str, &str, bool); 12] = [
    ("reserved-1", "staged-1", true),
    ("staged-1", "target-2", false),
    ("staged-1", "target-2", false),
    ("staged-1", "storage-fenced", true),
    ("staged-1", "storage-fenced", false),
    ("staged-1", "target-2", false),
    ("staged-1", "target-2", true),
    ("staged-1", "target-2", false),
    ("target-2", "reverse-3", false),
    ("target-2", "destination-writer", true),
    ("target-2", "destination-writer", false),
    ("target-2", "dispatch", true),
];

impl Window {
    pub fn check_readback(&self, entry: &Value, repaired: bool) -> Result<bool> {
        let v = &entry["event"];
        let revision = v["commit_revision"].as_u64().context("missing revision")?;
        ensure!(
            self.measured
                && self.active
                && !self.pending
                && self.count == 9 + 2 * self.fences
                && self.fences == if repaired { 2 } else { 0 }
                && entry["us"].as_u64().is_some_and(|t| t >= self.last)
                && revision > 0
                && v["reverse_cas"] == false
                && v["cooldown_remaining_s"]
                    .as_u64()
                    .is_some_and(|ttl| ttl >= 300),
            "invalid planned commit readback"
        );
        if v.get("commit_snapshot").is_none() && v.get("from").is_none() {
            return Ok(false);
        }
        ensure!(
            v["from"] == "staged-1" && v["commit_snapshot"].as_u64().is_some_and(|s| s >= revision),
            "inconsistent planned commit snapshot"
        );
        Ok(true)
    }

    pub fn new(reserved: bool) -> Self {
        Self {
            reserved,
            ..Self::default()
        }
    }
    pub fn begin_fence(&mut self) -> Result<()> {
        ensure!(
            self.active
                && self.measured
                && !self.pending
                && self.fences < 2
                && self.count == 5 + 2 * self.fences,
            "misplaced repair fence"
        );
        self.pending = true;
        Ok(())
    }

    pub fn end_fence(&mut self) -> Result<()> {
        ensure!(
            self.pending && self.count == 7 + 2 * self.fences,
            "incomplete repair fence"
        );
        self.pending = false;
        self.fences += 1;
        Ok(())
    }

    pub fn observe(&mut self, entry: &Value, instance: &Value) -> Result<()> {
        let v = &entry["event"];
        if v["phase"] == "storage-revoked" {
            self.active = true;
            self.last = entry["us"].as_u64().unwrap_or_default();
        }
        if v["phase"] == "dispatched" {
            self.active = false;
        }
        if v.get("transaction").is_none() {
            return Ok(());
        }
        self.measured |= v.get("launch_to_reap_us").is_some() || v.get("wait").is_some();
        if !self.active || !self.measured {
            return Ok(());
        }
        let method = v["wait"].as_str().context("missing transaction wait")?;
        ensure!(
            matches!(method, "pidfd" | "poll")
                && self.wait.get_or_insert_with(|| method.to_owned()) == method,
            "inconsistent transaction wait"
        );
        let index = self.count - 2 * self.fences;
        let (from, to, ok) = if self.pending {
            match index {
                5 => ("reserved-1", "rollback-1", false),
                6 => ("staged-1", "staged-1", true),
                _ => bail!("extra transaction during repair fence"),
            }
        } else {
            *EXPECTED.get(index).context("extra transition")?
        };
        ensure!(
            v["instance"] == *instance
                && v["transaction"]
                    == format!("txn-{}", self.count + 7 + usize::from(self.reserved))
                && v["from"] == from
                && v["to"] == to
                && v["result"] == if ok { "SUCCESS" } else { "FAILURE" },
            "unexpected transfer transaction"
        );
        let us = entry["us"]
            .as_u64()
            .context("missing transaction timestamp")?;
        let elapsed = v["launch_to_reap_us"]
            .as_u64()
            .context("missing transaction duration")?;
        ensure!(
            elapsed > 0
                && us
                    .checked_sub(self.last)
                    .is_some_and(|delta| elapsed <= delta),
            "invalid transaction interval"
        );
        self.last = us;
        self.count += 1;
        self.total += elapsed;
        Ok(())
    }

    pub fn finish(self) -> Result<Value> {
        if !self.measured {
            return Ok(Value::Null);
        }
        ensure!(
            !self.active
                && !self.pending
                && matches!(self.fences, 0 | 2)
                && self.count == EXPECTED.len() + self.fences * 2,
            "incomplete transfer transactions"
        );
        Ok(json!({"wait":self.wait,"count":self.count,"launch_to_reap_us":self.total}))
    }
}

#[test]
fn rejects_changed_authority_and_timing_evidence() -> Result<()> {
    let id = json!("guest");
    let mut first = json!({"us":101,"event":{"transaction":"txn-7","from":"reserved-1",
        "to":"staged-1","result":"SUCCESS","instance":"guest","wait":"pidfd","launch_to_reap_us":100}});
    let begin = || -> Result<Window> {
        let mut window = Window::default();
        window.observe(&json!({"us":1,"event":{"phase":"storage-revoked"}}), &id)?;
        Ok(window)
    };
    let mut good = begin()?;
    good.observe(&first, &id)?;
    assert!(good.finish().is_err());
    for (field, bad) in [
        ("instance", json!("other")),
        ("wait", json!("sleep")),
        ("result", json!("FAILURE")),
        ("transaction", json!("txn-8")),
        ("launch_to_reap_us", Value::Null),
        ("launch_to_reap_us", json!(101)),
    ] {
        let mut altered = first.clone();
        altered["event"][field] = bad;
        assert!(begin()?.observe(&altered, &id).is_err());
    }
    let mut mixed = begin()?;
    mixed.observe(&first, &id)?;
    first["event"]["wait"] = json!("poll");
    assert!(mixed
        .observe(&first, &id)
        .unwrap_err()
        .to_string()
        .contains("inconsistent transaction wait"));
    Ok(())
}

// Tie the extra admission to the two actual boards, through final release.
#[derive(Default)]
pub(super) struct Reservation(usize);

impl Reservation {
    pub fn finished(&self) -> bool {
        self.0 == 14
    }
    pub fn observe(&mut self, v: &Value, e: &Value) -> Result<()> {
        let r = &e["replacement"];
        let instance = v["instance"] == e["instance"];
        let third = v["slot"] == 3;
        let (index, valid) = if v["from"] == "admitted-1" || v["to"] == "reserved-1" {
            let (i, t, outcome) = match self.0 {
                0 => (0, "txn-5", "FAILURE"),
                2 => (2, "txn-6", "SUCCESS"),
                _ => (3, "txn-7", "FAILURE"),
            };
            (
                i,
                instance
                    && v["actor"] == "controller"
                    && v["transaction"] == t
                    && v["result"] == outcome
                    && v["from"] == "admitted-1"
                    && v["to"] == "reserved-1",
            )
        } else if v.get("busy_admission_denied").is_some() {
            (
                1,
                third && v["busy_admission_denied"] == true && v["owner"] == "admitted-1",
            )
        } else if v.get("competing_claim_denied").is_some() {
            (
                4,
                third
                    && instance
                    && v["competing_claim_denied"] == true
                    && v["stale_release_denied"] == true,
            )
        } else if v["phase"] == "standby-paused" {
            (
                5,
                v["switch_connected"] == false && v["driver_wake_before_link"] == true,
            )
        } else if v["phase"] == "reserved-pair" {
            (
                6,
                third
                    && instance
                    && v["primary"] == r["old_pid"]
                    && v["spare"] == r["pid"]
                    && v["providers"] == json!([r["old_provider"], r["provider"]]),
            )
        } else if v["phase"] == "both-paused" {
            (
                7,
                v["primary_pid"] == r["old_pid"]
                    && v["spare_pid"] == r["pid"]
                    && v["source_running"] == true
                    && v["switch_connected"] == false
                    && ["primary_ms", "spare_ms"]
                        .iter()
                        .all(|k| v[*k].as_u64().is_some_and(|n| n > 0)),
            )
        } else if v["phase"] == "fp-abi" {
            (
                if self.0 == 8 { 8 } else { 9 },
                v["compatible"] == true && v["source"] == 7 && v["receiver"] == 7,
            )
        } else if v["phase"] == "storage-revoked" {
            (10, true)
        } else if v.get("storage_provider_reaped") == Some(&r["provider"]) {
            (11, true)
        } else if v["transaction"] == "txn-24" {
            (
                12,
                instance
                    && v["actor"] == "controller"
                    && v["from"] == "target-2"
                    && v.get("to") == Some(&Value::Null)
                    && v["result"] == "SUCCESS",
            )
        } else if v.get("slot").is_some() {
            (
                13,
                third && v["released"] == true && v["revision"].as_u64().is_some_and(|n| n > 0),
            )
        } else {
            return Ok(());
        };
        ensure!(
            self.0 == index && valid,
            "invalid spare reservation step {index} at {}",
            self.0
        );
        self.0 += 1;
        Ok(())
    }
}

#[test]
fn contended_slot_requires_refusal_before_admission() -> Result<()> {
    let mut slot = Reservation::default();
    let id = json!({"instance":"a"});
    let busy = json!({"slot":3,"busy_admission_denied":true,"owner":"admitted-1"});
    let mut claim = json!({"actor":"controller","from":"admitted-1","to":"reserved-1","transaction":"txn-5","result":"SUCCESS","instance":"a"});
    assert!(slot.observe(&busy, &id).is_err());
    assert!(slot.observe(&claim, &id).is_err());
    claim["result"] = json!("FAILURE");
    slot.observe(&claim, &id)?;
    slot.observe(&busy, &id)?;
    assert!(slot.observe(&busy, &id).is_err());
    assert!(!slot.finished());
    Ok(())
}

#[test]
fn planned_readback_requires_both_completed_repair_fences() {
    let event = json!({"us":100,"event":{"commit_revision":8,"commit_snapshot":8,
        "from":"staged-1","reverse_cas":false,"cooldown_remaining_s":900}});
    for repaired in [false, true] {
        for fences in 0..=3 {
            for count in 8..=15 {
                for pending in [false, true] {
                    let window = Window {
                        measured: true,
                        active: true,
                        fences,
                        count,
                        pending,
                        last: 99,
                        ..Window::default()
                    };
                    let expected = !pending
                        && if repaired {
                            (fences, count) == (2, 13)
                        } else {
                            (fences, count) == (0, 9)
                        };
                    assert_eq!(window.check_readback(&event, repaired).is_ok(), expected);
                }
            }
        }
    }
}

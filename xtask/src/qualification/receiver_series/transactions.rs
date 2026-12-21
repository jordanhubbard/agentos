//! Direct context transfers only. Time the controller's serial etcd
//! transactions, including both positive and negative authority checks.
use super::*;

#[derive(Default)]
pub(super) struct Window {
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
                && v["transaction"] == format!("txn-{}", self.count + 7)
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

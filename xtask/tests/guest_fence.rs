// SPDX-License-Identifier: BSD-2-Clause
//! Cross-check retained guest console and service observations. This
//! detects inconsistent archives. It cannot replace booting the guests.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

struct Trial {
    report: Value,
    events: Vec<Value>,
    consoles: [String; 2],
}

fn load(key: &str) -> Result<Trial> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/guest-fence");
    let file = |suffix: &str| fs::read_to_string(dir.join(format!("{key}{suffix}")));
    let mut events = Vec::new();
    for line in file(".jsonl")?.lines() {
        let mut row: Value = serde_json::from_str(line)?;
        events.push(row["event"].take());
    }
    Ok(Trial {
        report: serde_json::from_str(&file(".json")?)?,
        events,
        consoles: [file("-1.txt")?, file("-2.txt")?],
    })
}

fn check(trial: &Trial, first: &str, loss: bool) -> Result<String> {
    let r = &trial.report;
    let evidence = &r["evidence"];
    let id = evidence["instance"].as_str().context("instance")?;
    ensure!(
        r["passed"] == true
            && r["cleanup"]["children_remaining"] == 0
            && r["cleanup"]["scratch_removed"] == true
            && evidence["first_witness"] == first
            && evidence["guest_io"] == true
            && id.len() == 16
            && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "wrong trial"
    );
    let mut rows = trial.events.iter();
    // Skip unrelated fields, never rewind or rely on comparable process clocks.
    let mut next = |pattern: Value| -> Result<&Value> {
        rows.find(|row| {
            pattern
                .as_object()
                .unwrap()
                .iter()
                .all(|(k, v)| row.get(k) == Some(v))
        })
        .with_context(|| format!("missing or reordered {pattern}"))
    };
    let receipt = |epoch: usize, text: &str| -> Result<Value> {
        ensure!(
            trial.consoles[epoch - 1]
                .lines()
                .any(|s| s == format!("{text} end")),
            "missing console {text}"
        );
        Ok(json!({"epoch":epoch,"phase":"guest-receipt","receipt":text}))
    };
    let old = format!("disk-aos-{id}-1");
    let new = format!("disk-aos-{id}-2");
    next(json!({"phase":"guest-login","epoch":1}))?;
    next(receipt(1, &format!("fetch-aos-{id}-1"))?)?;
    next(receipt(1, "sync-done")?)?;
    next(receipt(1, &old)?)?;
    let pid = if loss {
        Some(
            next(json!({"phase":"source-ready"}))?["pid"]
                .as_u64()
                .context("source pid")?,
        )
    } else {
        None
    };
    next(json!({"phase":"management-partition","role":"alpha"}))?;
    next(json!({"phase":"power-loss","role":"controller"}))?;
    next(json!({"transaction":"premature","applied":false}))?;
    next(json!({"action":"withdraw","role":first,"response":"applied"}))?;
    next(json!({"transaction":"partial","applied":false}))?;
    next(json!({"phase":"power-loss","role":"successor"}))?;
    next(json!({"phase":"election"}))?;
    let other = if first == "storage" {
        "network"
    } else {
        "storage"
    };
    next(json!({"action":"withdraw","role":other,"response":"applied"}))?;
    let sealed = next(json!({"phase":"sealed","role":"storage","active":0}))?["next"]
        .as_u64()
        .context("cursor")?;
    next(json!({"phase":"sealed","role":"network","active":0}))?;
    if loss {
        let launcher = next(json!({"phase":"armed-loss","frozen":sealed}))?["launcher"]
            .as_u64()
            .context("launcher")?;
        next(json!({"phase":"launcher-reaped","launcher":launcher,"signal":9}))?;
    } else {
        next(json!({"phase":"supervisor-stopped","window":"promotion"}))?;
    }
    for (role, response) in [
        ("arbiter", "armed\nownership committed"),
        ("beta", "start pending\nstart permitted"),
        ("storage", "grant pending\napplied"),
        ("network", "grant pending\napplied"),
    ] {
        next(if loss {
            json!({"phase":"adopted-reply","role":role,"response":response})
        } else {
            json!({"phase":"confirmed","action":format!("barrier-{role}"),"response":response})
        })?;
    }
    if let Some(pid) = pid {
        next(json!({"phase":"source-after-loss","pid":pid}))?;
    } else {
        next(json!({"transaction":"replay","applied":false}))?;
        next(json!({"phase":"power-loss","role":"arbiter"}))?;
        for _ in 0..2 {
            next(json!({"phase":"voter-reaped"}))?;
        }
    }
    next(json!({"phase":"guest-login","epoch":2}))?;
    next(receipt(2, &old)?)?;
    next(receipt(2, &format!("fetch-aos-{id}-2"))?)?;
    next(receipt(2, "sync-done")?)?;
    next(receipt(2, &new)?)?;
    let counters =
        |role: &str, stage: &str| json!({"phase":"guest-counters","role":role,"stage":stage});
    let before = [
        next(counters("storage", "before"))?,
        next(counters("network", "before"))?,
    ];
    for (marker, error) in [
        ("network-refused", "403 Forbidden"),
        ("disk-refused", "(READ)"),
        ("write-refused", "(WRITE)"),
    ] {
        next(receipt(1, marker)?)?;
        ensure!(trial.consoles[0].contains(error), "missing guest error");
    }
    for (role, prior) in ["storage", "network"].into_iter().zip(before) {
        let after = next(counters(role, "after"))?;
        let count = |row: &Value, field: &str, i: usize| row[field][i].as_u64().context("counter");
        for i in 0..2 {
            ensure!(
                count(prior, "accepted", i)? > 0,
                "missing successful access"
            );
        }
        ensure!(
            prior["accepted"][0] == after["accepted"][0] && after["blocked"][1] == 0,
            "unexpected authority"
        );
        let refused = count(after, "blocked", 0)?
            .checked_sub(count(prior, "blocked", 0)?)
            .context("counter regressed")?;
        let writes = count(after, "blocked_writes", 0)?
            .checked_sub(count(prior, "blocked_writes", 0)?)
            .context("write regression")?;
        ensure!(
            refused > writes && (role != "storage" || writes > 0),
            "missing refusal"
        );
    }
    next(receipt(2, "drop-ok")?)?;
    next(receipt(2, &new)?)?;
    next(json!({"phase":"guest-volume","bytes":67108864,"verified":true}))?;
    ensure!(
        sealed > 0
            && evidence["source"] == sealed
            && evidence["sealed"] == sealed
            && evidence["destination"].as_u64().context("destination")? > 0,
        "inconsistent journal"
    );
    next(json!({"phase":"verified","source":sealed,"destination":evidence["destination"]}))?;
    Ok(id.to_owned())
}

#[test]
fn both_orders_and_launcher_outcomes() -> Result<()> {
    let mut seen = BTreeSet::new();
    for first in ["storage", "network"] {
        for loss in [false, true] {
            let key = if loss {
                format!("kill-{first}")
            } else {
                first.into()
            };
            assert!(seen.insert(check(&load(&key)?, first, loss)?));
        }
    }
    Ok(())
}

#[test]
fn reject_missing_or_contradictory_evidence() -> Result<()> {
    for phase in [
        "launcher-reaped",
        "source-after-loss",
        "guest-volume",
        "election",
        "guest-counters",
    ] {
        let mut t = load("kill-storage")?;
        t.events.retain(|e| e["phase"] != phase);
        assert!(check(&t, "storage", true).is_err(), "{phase}");
    }
    let mut t = load("storage")?;
    check(&t, "storage", false)?;
    assert!(check(&t, "network", false).is_err());
    t.consoles[0] = t.consoles[0].replace("403 Forbidden", "200 OK");
    assert!(check(&t, "storage", false).is_err());
    Ok(())
}

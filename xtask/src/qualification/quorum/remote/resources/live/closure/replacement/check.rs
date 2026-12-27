// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::collections::BTreeSet;

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(|line| {
            let mut row: Value = serde_json::from_str(line)?;
            Ok(row["event"].take())
        })
        .collect()
}

fn validate(dir: &Path, i: usize, rows: &[Value], guest: &[Value]) -> Result<String> {
    let services = ["storage", "network"];
    let role = services[i];
    let mut last = None;
    let mut ordered = |fields: Value| -> Result<&Value> {
        let mut hits = rows.iter().enumerate().filter(|(_, v)| {
            fields
                .as_object()
                .unwrap()
                .iter()
                .all(|(k, value)| v.get(k) == Some(value))
        });
        let (pos, row) = hits.next().with_context(|| format!("missing {fields}"))?;
        ensure!(
            hits.next().is_none() && last.is_none_or(|p| p < pos),
            "duplicate or reordered {fields}"
        );
        last = Some(pos);
        Ok(row)
    };
    ordered(json!({"phase":"power-loss","role":"arbiter"}))?;
    let mut id = String::new();
    let mut prev = 0;
    let mut partial = [Grant::Retired; 2];
    partial[i] = Grant::Live;
    for (point, expected) in [
        ("before-death", [Grant::Live; 2]),
        ("after-death", partial),
        ("after-retire", [Grant::Retired; 2]),
        ("after-replay", [Grant::Retired; 2]),
    ] {
        if point == "after-death" {
            ordered(json!({"role":role,"action":"concurrent","response":"custody unavailable"}))?;
            ordered(json!({"role":role,"action":"death","response":"daemon exited"}))?;
            ordered(json!({"role":services[1-i],"action":"peer-retire","response":"applied"}))?;
        }
        let first = point == "after-retire";
        if first || point == "after-replay" {
            let (generation, stage) = if first {
                ordered(json!({"role":role,"action":"fresh","response":"custody unavailable"}))?;
                ordered(
                    json!({"role":role,"action":"mismatch","response":"wrong custody identity"}),
                )?;
                ("first", "before-retire")
            } else {
                ordered(json!({"role":role,"action":"second-death","response":"daemon exited"}))?;
                ("second", "after-replay")
            };
            for step in 0..=2 {
                ordered(
                    json!({"role":role,"action":format!("{generation}-replacement-reject-{step}"),"response":"refused"}),
                )?;
            }
            if !first {
                for name in services {
                    ordered(json!({"role":name,"action":"repeat-retire","response":"refused"}))?;
                }
            }
            for client in ["alpha", "beta"] {
                ordered(
                    json!({"role":client,"action":stage,"response":"queries write read frame fetch refused"}),
                )?;
                ordered(
                    json!({"role":client,"action":format!("{stage}-update"),"response":"inactive refused"}),
                )?;
            }
            let sample = ordered(
                json!({"phase":"guest-counters","stage":stage,"role":role,"accepted":[0,0]}),
            )?;
            for epoch in 0..2 {
                ensure!(sample["blocked"][epoch].as_u64().unwrap_or(0) >= 2);
                if i == 0 {
                    ensure!(sample["blocked_writes"][epoch].as_u64().unwrap_or(0) > 0);
                }
            }
            ordered(json!({"phase":"replacement-denied","stage":stage,"publication":false}))?;
            if first {
                ordered(json!({"role":role,"action":"recover-retire","response":"applied"}))?;
            }
        }
        let record = ordered(json!({"phase":"closure-snapshot","point":point}))?;
        if id.is_empty() {
            id = record["instance"].as_str().context("instance")?.to_owned();
        }
        let raw: Value =
            serde_json::from_reader(File::open(dir.join(format!("closure-{point}.log")))?)?;
        let (rev, states) = grants(&raw, &id)?;
        ensure!(record["instance"] == id && record["revision"] == rev && states == expected);
        for (service, state) in services.into_iter().zip(states) {
            ensure!(record[service] == format!("{state:?}"));
        }
        ensure!(if point == "after-replay" {
            rev == prev
        } else {
            rev > prev
        });
        prev = rev;
    }
    let mut volumes = guest.iter().filter(|v| v["phase"] == "storage-revoked");
    let disk = volumes.next().context("missing fence")?;
    ensure!(
        volumes.next().is_none()
            && disk["retained_denied"] == json!(["write", "flush", "read", "reconnect"])
    );
    let digest = disk["disk"].as_str().context("disk")?;
    ensure!(
        digest.len() == 64
            && guest
                .iter()
                .filter(|r| r["phase"] == "source-reaped")
                .count()
                == 1
    );
    ensure!(!guest.iter().any(|r| matches!(
        r["phase"].as_str(),
        Some("destination-writer" | "remote-grant" | "dispatch-intent" | "dispatched")
    )));
    ordered(
        json!({"phase":"interrupted","fault":format!("replace-{role}"),"active":0,"owner":2,"unresolved":null,"source_sha256":digest}),
    )?;
    ordered(json!({"phase":"interrupted-volume","sha256":digest}))?;
    Ok(id)
}

#[test]
fn replay_replacement() -> Result<()> {
    let mut ids = BTreeSet::new();
    for (i, role) in ["storage", "network"].into_iter().enumerate() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../docs/qualification/dec27/live-replace/replace-{role}"
        ));
        let rows = events(&dir)?;
        let mut guest = events(&dir.join("guest"))?;
        ensure!(ids.insert(validate(&dir, i, &rows, &guest)?));
        for key in [
            "death",
            "second-death",
            "recover-retire",
            "mismatch",
            "before-retire",
            "after-replay-update",
        ] {
            let mut bad = rows.clone();
            bad.iter_mut().find(|r| r["action"] == key).unwrap()["response"] = Value::Null;
            assert!(validate(&dir, i, &bad, &guest).is_err(), "{key}");
        }
        let mut bad = rows.clone();
        bad.iter_mut()
            .find(|r| r["phase"] == "closure-snapshot" && r["point"] == "after-replay")
            .unwrap()["revision"] = json!(0);
        assert!(validate(&dir, i, &bad, &guest).is_err());
        guest.push(json!({"phase":"dispatch-intent"}));
        assert!(validate(&dir, i, &rows, &guest).is_err());
    }
    Ok(())
}

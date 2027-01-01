// SPDX-License-Identifier: BSD-2-Clause
use super::*;

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(|s| Ok(serde_json::from_str(s)?))
        .collect()
}

fn verify(dir: &Path, i: usize, rows: &[Value], guest: &[Value]) -> Result<String> {
    let services = ["storage", "network"];
    let role = services[i];
    let mut cursor = None;
    let mut one = |fields: Value| -> Result<&Value> {
        let mut hits = rows.iter().enumerate().filter(|(_, r)| {
            fields
                .as_object()
                .unwrap()
                .iter()
                .all(|(k, v)| r["event"].get(k) == Some(v))
        });
        let (index, r) = hits.next().with_context(|| format!("missing {fields}"))?;
        ensure!(
            hits.next().is_none() && cursor.is_none_or(|last| index > last),
            "duplicate or reordered {fields}"
        );
        cursor = Some(index);
        Ok(r)
    };
    let id = one(json!({"phase":"validation","applied":true,"decision":"ready"}))?["event"]
        ["instance"]
        .as_str()
        .context("instance")?;
    for name in services {
        one(json!({"phase":"live-barrier","role":name,"reply":"granted"}))?;
    }
    one(json!({"phase":"power-loss","role":"arbiter"}))?;
    let mut prev = 0;
    let mut pid = 0;
    let mut seq = None;
    let mut partial = [Grant::Retired; 2];
    partial[i] = Grant::Live;
    for (point, expected) in [
        ("both", [Grant::Live; 2]),
        ("expired", partial),
        ("restored", partial),
        ("closed", [Grant::Retired; 2]),
        ("replayed", [Grant::Retired; 2]),
    ] {
        match point {
            "expired" => {
                for name in services {
                    one(json!({"action":"early-settle","role":name,"response":"refused"}))?;
                }
                one(json!({"phase":"before-pause","role":role,"active":2}))?;
                one(json!({"action":"before-voter","role":role,"response":"watching"}))?;
                let paused = one(json!({"phase":"voter-paused","role":role}))?;
                pid = paused["event"]["pid"].as_u64().context("pid")?;
                ensure!(pid > 1);
                one(json!({"action":"peer-retire","role":services[1-i],"response":"applied"}))?;
                let expired = one(
                    json!({"action":"expired","role":role,"response":"quorum-expired-echo-fresh"}),
                )?;
                ensure!(expired["us"]
                    .as_u64()
                    .context("expiry")?
                    .checked_sub(paused["us"].as_u64().context("pause")?)
                    .is_some_and(|n| n >= 2_000_000));
            }
            "restored" => {
                for stage in ["paused", "restored"] {
                    if stage == "restored" {
                        one(json!({"phase":"voter-resumed","role":role,"pid":pid}))?;
                        one(json!({"phase":"late-read-refused","role":role}))?;
                        let log = fs::read_to_string(dir.join(format!("{role}-quorum.stderr")))?;
                        ensure!(
                            log.lines()
                                .filter(|s| *s == "aos-custody: watch expired")
                                .count()
                                == 1
                        );
                    }
                    let sample = one(json!({"phase":stage,"role":role,"active":0}))?;
                    let n = sample["event"]["next"].as_u64().context("next")?;
                    ensure!(*seq.get_or_insert(n) == n);
                    one(
                        json!({"action":stage,"role":"beta","response":"queries write read frame fetch refused"}),
                    )?;
                    one(
                        json!({"phase":"voter-denied","role":role,"point":stage,"publication":false}),
                    )?;
                }
            }
            "closed" => {
                one(json!({"action":"inhibit","role":role,"response":"isolated-2"}))?;
                one(json!({"action":"reconcile","role":role,"response":"applied"}))?;
            }
            "replayed" => {
                for name in services {
                    one(json!({"action":"repeat-retire","role":name,"response":"refused"}))?;
                }
            }
            _ => {}
        }
        let raw = serde_json::from_reader(File::open(dir.join(format!("closure-{point}.log")))?)?;
        let (rev, states) = grants(&raw, id)?;
        ensure!(
            states == expected
                && if matches!(point, "restored" | "replayed") {
                    rev == prev
                } else {
                    rev > prev
                }
        );
        one(
            json!({"phase":"closure-snapshot","instance":id,"point":point,"revision":rev,"storage":format!("{:?}",states[0]),"network":format!("{:?}",states[1])}),
        )?;
        prev = rev;
    }
    one(json!({"phase":"quarantine-confirmed","publication":false,"writers":0}))?;
    ensure!(!guest.iter().any(|r| matches!(
        r["event"]["phase"].as_str(),
        Some("destination-writer" | "remote-grant" | "dispatch-intent" | "dispatched")
    )));
    let mut fences = guest
        .iter()
        .filter(|r| r["event"]["phase"] == "storage-revoked");
    let fence = &fences.next().context("source fence")?["event"];
    ensure!(
        fences.next().is_none()
            && fence["retained_denied"] == json!(["write", "flush", "read", "reconnect"])
    );
    let digest = fence["disk"].as_str().context("volume")?;
    ensure!(digest.len() == 64);
    one(
        json!({"phase":"interrupted","fault":format!("voter-{role}"),"active":0,"owner":2,"source_sha256":digest,"unresolved":null}),
    )?;
    one(json!({"phase":"interrupted-volume","sha256":digest}))?;
    Ok(id.to_owned())
}

#[test]
fn replay_voter_loss() -> Result<()> {
    let mut ids = std::collections::BTreeSet::new();
    for (i, role) in ["storage", "network"].into_iter().enumerate() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../docs/qualification/dec27/live-voter-watch/voter-{role}"
        ));
        let rows = events(&dir)?;
        let mut guest = events(&dir.join("guest"))?;
        ensure!(ids.insert(verify(&dir, i, &rows, &guest)?));
        for (key, name, field) in [
            ("action", "early-settle", "response"),
            ("phase", "voter-resumed", "pid"),
            ("action", "expired", "response"),
            ("phase", "late-read-refused", "role"),
            ("phase", "voter-denied", "publication"),
            ("phase", "restored", "next"),
            ("action", "reconcile", "response"),
            ("phase", "closure-snapshot", "revision"),
        ] {
            let mut bad = rows.clone();
            bad.iter_mut().find(|r| r["event"][key] == name).unwrap()["event"][field] = Value::Null;
            assert!(verify(&dir, i, &bad, &guest).is_err(), "{name}");
        }
        guest.push(json!({"event":{"phase":"dispatch-intent"}}));
        assert!(verify(&dir, i, &rows, &guest).is_err());
    }
    Ok(())
}

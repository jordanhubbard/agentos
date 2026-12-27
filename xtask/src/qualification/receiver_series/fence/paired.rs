// SPDX-License-Identifier: BSD-2-Clause
//! Replay archived management fault observations independently of timing admission.
use super::*;

fn verify(rows: &[Value], raw: &Value, first: &str) -> Result<()> {
    use openssl::base64::encode_block;
    let decision = one(rows, "settlement-quarantine", None)?;
    let id = decision["instance"]
        .as_str()
        .context("management instance")?;
    let port = number(&one(rows, "publisher-bound", None)?["port"])?;
    let key = &raw["kvs"][0];
    let read = one(rows, "single-preparation", None)?;
    ensure!(
        raw["count"] == 1
            && raw["kvs"].as_array().is_some_and(|v| v.len() == 1)
            && key["version"] == 1
            && key["key"] == encode_block(format!("settle/{first}/2").as_bytes())
            && key["value"] == encode_block(format!("{id}-2-{port}").as_bytes())
            && read["role"] == first
            && number(&read["revision"])? == number(&raw["header"]["revision"])?
    );
    ensure!(
        decision["active"] == 0
            && decision["owner"] == 2
            && decision["fault"] == format!("settle-{first}")
            && decision["unresolved"] == json!(["storage", "network"])
    );
    let replay = one(rows, "remote-replay", None)?;
    ensure!(replay["paired_settlement"] == true && replay["voter_watch"] == true);
    let stop = one(rows, "supervisor-stopped", None)?;
    ensure!(stop["window"] == "settlement-pause" && stop["publication"] == false);
    let mut actions = rows.iter().skip_while(|r| *r != replay).filter(|r| {
        r.get("action").is_some()
            || matches!(
                r["phase"].as_str(),
                Some("power-loss" | "single-preparation" | "supervisor-stopped" | "voter-reaped")
            )
    });
    let action = |r: Option<&Value>, role: &str, name: &str, reply: &str| {
        r.is_some_and(|v| v["role"] == role && v["action"] == name && v["response"] == reply)
    };
    ensure!(action(
        actions.next(),
        first,
        "prepare-settlement",
        "prepared"
    ));
    ensure!(action(
        actions.next(),
        first,
        "prepare-duplicate",
        "refused"
    ));
    for role in ["storage", "network"] {
        ensure!(action(actions.next(), role, "settle-partial", "refused"));
    }
    ensure!(
        actions.next() == Some(one(rows, "power-loss", Some("arbiter"))?)
            && actions.next() == Some(read)
    );
    let mut voters = std::collections::BTreeSet::new();
    for _ in 0..2 {
        let e = actions.next().context("voter")?;
        ensure!(e["phase"] == "voter-reaped" && voters.insert(number(&e["index"])?));
    }
    ensure!(actions.next() == Some(stop));
    for role in ["storage", "network"] {
        ensure!(action(
            actions.next(),
            role,
            "expired",
            "quorum-expired-echo-fresh"
        ));
        ensure!(action(actions.next(), role, "late-settle", "refused"));
        ensure!(action(actions.next(), role, "late-prepare", "refused"));
        let a = one(rows, "expired-state", Some(role))?;
        let b = one(rows, "still-expired", Some(role))?;
        ensure!(a["active"] == 0 && b["active"] == 0 && number(&a["next"])? == number(&b["next"])?);
    }
    ensure!(
        action(
            actions.next(),
            "beta",
            "expired-beta",
            "queries write read frame fetch refused"
        ) && actions.next().is_none()
    );
    Ok(())
}

#[test]
fn replay_paired_settlement() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/live-pair-settlement");
    let dir = root.join("ordinary");
    let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    check(&dir, &dir.join("guest"), &row)?;
    let rows = events(&dir)?;
    for label in ["prepare-settlement", "prepare-duplicate", "settle-partial"] {
        for role in ["storage", "network"] {
            let mut bad = rows.clone();
            let i = bad
                .iter()
                .position(|r| r["action"] == label && r["role"] == role)
                .unwrap();
            bad[i]["response"] = json!("settled");
            assert!(settlement(&bad).is_err());
            bad.remove(i);
            assert!(settlement(&bad).is_err());
        }
    }
    for first in ["storage", "network"] {
        let dir = root.join(format!("settle-{first}"));
        let rows = events(&dir)?;
        let mut raw: Value = serde_json::from_slice(&fs::read(dir.join("settlement.json"))?)?;
        verify(&rows, &raw, first)?;
        assert!(settlement(&rows).is_err());
        for (phase, key, value) in [
            ("supervisor-stopped", "publication", json!(true)),
            ("still-expired", "next", json!(0)),
            ("expired-state", "active", json!(2)),
        ] {
            let mut bad = rows.clone();
            bad.iter_mut().find(|r| r["phase"] == phase).unwrap()[key] = value;
            assert!(verify(&bad, &raw, first).is_err());
        }
        raw["kvs"][0]["value"] = json!("stale");
        assert!(verify(&rows, &raw, first).is_err());
    }
    Ok(())
}

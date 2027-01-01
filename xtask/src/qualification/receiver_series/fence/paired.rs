// SPDX-License-Identifier: BSD-2-Clause
//! Replay archived management fault observations independently of timing admission.
use super::*;

fn verify(rows: &[Value], raw: &Value, first: &str, fault: &str) -> Result<()> {
    use openssl::base64::encode_block;
    let decision = one(rows, "settlement-quarantine", None)?;
    let id = decision["instance"]
        .as_str()
        .context("management instance")?;
    let port = number(&one(rows, "publisher-bound", None)?["port"])?;
    let both = fault != "settle";
    let disconnected = fault == "peer";
    let second = if first == "storage" {
        "network"
    } else {
        "storage"
    };
    let read = one(
        rows,
        if both {
            "both-prepared"
        } else {
            "single-preparation"
        },
        None,
    )?;
    let keys = raw["kvs"].as_array().context("keys")?;
    ensure!(raw["count"] == keys.len() && keys.len() == if both { 2 } else { 1 });
    for role in [first, second].into_iter().take(keys.len()) {
        let key = keys
            .iter()
            .find(|k| k["key"] == encode_block(format!("settle/{role}/2").as_bytes()))
            .context("wrong key")?;
        ensure!(
            key["version"] == 1
                && key["value"] == encode_block(format!("{id}-2-{port}").as_bytes())
                && read["role"] == first
                && number(&read["revision"])? == number(&raw["header"]["revision"])?
        );
    }
    ensure!(
        decision["active"] == 0
            && decision["owner"] == 2
            && decision["fault"] == format!("{fault}-{first}")
            && decision["unresolved"] == json!(["storage", "network"])
    );
    let replay = one(rows, "remote-replay", None)?;
    ensure!(replay["paired_settlement"] == true && replay["voter_watch"] == true);
    if both {
        ensure!(replay["peer_watch"] == true);
    }
    let mut actions = rows.iter().skip_while(|r| *r != replay).filter(|r| {
        r.get("action").is_some()
            || matches!(
                r["phase"].as_str(),
                Some(
                    "power-loss"
                        | "single-preparation"
                        | "supervisor-stopped"
                        | "voter-reaped"
                        | "both-prepared"
                        | "peer-disconnected"
                )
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
    if both {
        ensure!(action(
            actions.next(),
            second,
            "prepare-settlement",
            "prepared"
        ));
        ensure!(action(
            actions.next(),
            second,
            "prepare-duplicate",
            "refused"
        ));
        ensure!(action(actions.next(), first, "settle", "settled"));
        ensure!(action(actions.next(), first, "settle-again", "refused"));
    }
    if disconnected {
        ensure!(action(actions.next(), second, "settle", "settled"));
        ensure!(action(actions.next(), second, "settle-again", "refused"));
        for role in ["storage", "network"] {
            ensure!(action(actions.next(), role, "paired", "paired"));
        }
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
    if disconnected {
        for role in ["storage", "network"] {
            ensure!(action(actions.next(), role, "paired-offline", "paired"));
        }
        let progress = actions.next().context("missing observer")?;
        ensure!(
            progress["window"] == "independent-read"
                && number(&progress["last"])? >= number(&progress["first"])? + 6
        );
        ensure!(actions.next() == Some(one(rows, "peer-disconnected", Some(first))?));
    }
    let stop = actions.next().context("missing quarantine")?;
    ensure!(stop["window"] == "settlement-pause" && stop["publication"] == false);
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
        verify(&rows, &raw, first, "settle")?;
        assert!(settlement(&rows).is_err());
        for (phase, key, value) in [
            ("supervisor-stopped", "publication", json!(true)),
            ("still-expired", "next", json!(0)),
            ("expired-state", "active", json!(2)),
        ] {
            let mut bad = rows.clone();
            bad.iter_mut().find(|r| r["phase"] == phase).unwrap()[key] = value;
            assert!(verify(&bad, &raw, first, "settle").is_err());
        }
        raw["kvs"][0]["value"] = json!("stale");
        assert!(verify(&rows, &raw, first, "settle").is_err());
    }
    Ok(())
}

#[test]
fn replay_peer_contact() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec27/live-peer-contact");
    let dir = root.join("ordinary");
    let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    check(&dir, &dir.join("guest"), &row)?;
    let rows = events(&dir)?;
    for label in ["paired", "paired-offline"] {
        for role in ["storage", "network"] {
            let mut bad = rows.clone();
            let i = bad
                .iter()
                .position(|r| r["action"] == label && r["role"] == role)
                .unwrap();
            bad[i]["response"] = json!("refused");
            assert!(settlement(&bad).is_err());
            bad.remove(i);
            assert!(settlement(&bad).is_err());
        }
    }
    let mut bad = rows.clone();
    let i = bad.iter().position(|r| r["action"] == "paired").unwrap();
    let j = bad.iter().position(|r| r["action"] == "settle").unwrap();
    bad.swap(i, j);
    assert!(settlement(&bad).is_err());
    for (fault, first) in [
        ("settle", "storage"),
        ("confirm", "storage"),
        ("confirm", "network"),
        ("peer", "network"),
    ] {
        let dir = root.join(format!("{fault}-{first}"));
        let rows = events(&dir)?;
        let mut raw: Value = serde_json::from_slice(&fs::read(dir.join("settlement.json"))?)?;
        verify(&rows, &raw, first, fault)?;
        for action in [
            "expired",
            "late-settle",
            "expired-beta",
            if fault == "peer" {
                "paired-offline"
            } else if fault == "confirm" {
                "settle"
            } else {
                "settle-partial"
            },
        ] {
            let mut bad = rows.clone();
            let i = bad.iter().position(|r| r["action"] == action).unwrap();
            bad.remove(i);
            assert!(verify(&bad, &raw, first, fault).is_err());
        }
        let mut bad = rows.clone();
        bad.iter_mut()
            .find(|r| r["phase"] == "still-expired")
            .unwrap()["active"] = json!(2);
        assert!(verify(&bad, &raw, first, fault).is_err());
        raw["kvs"][0]["version"] = json!(2);
        assert!(verify(&rows, &raw, first, fault).is_err());
    }
    Ok(())
}

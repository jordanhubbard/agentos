// SPDX-License-Identifier: BSD-2-Clause
//! Recheck paired role, service and guest evidence from the arbiter loss
//! experiments. The files are regression fixtures, not fresh VM runs.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(|s| {
            let row: Value = serde_json::from_str(s)?;
            Ok(row.get("event").context("event")?.clone())
        })
        .collect()
}

fn unique<'a>(rows: &'a [Value], fields: Value) -> Result<&'a Value> {
    let mut found = rows.iter().filter(|r| {
        fields
            .as_object()
            .unwrap()
            .iter()
            .all(|(k, v)| r.get(k) == Some(v))
    });
    let event = found.next().with_context(|| format!("missing {fields}"))?;
    ensure!(found.next().is_none(), "duplicate {fields}");
    Ok(event)
}

fn validate(rows: &[Value], guest: &[Value], point: &str, stream: bool) -> Result<String> {
    let (epoch, active, first, steps) = match point {
        "before" => (1, 0, "storage", 3),
        "during" => (2, 0, "network", 4),
        "after" => (2, 2, "storage", 7),
        _ => anyhow::bail!("unknown point"),
    };
    let second = if first == "storage" {
        "network"
    } else {
        "storage"
    };
    let expected = [
        (first, "sealed"),
        ("arbiter", "partial refused"),
        (second, "sealed"),
        ("arbiter", "ownership committed"),
        ("beta", "start permitted"),
        ("storage", "granted"),
        ("network", "granted"),
    ];
    let cut = unique(rows, json!({"phase":"remote-cut"}))?;
    let id = cut["instance"].as_str().context("id")?;
    let challenged = stream && point == "after";
    for (records, phase, count) in [
        (rows, "beta-stream-confirmed", usize::from(challenged)),
        (guest, "beta-stream-denied", usize::from(challenged)),
        (guest, "alpha-stream-denied", 0),
    ] {
        ensure!(
            records.iter().filter(|e| e["phase"] == phase).count() == count,
            "unexpected {phase} count"
        );
    }
    let mut sequence = rows
        .iter()
        .skip_while(|r| r["phase"] != "remote-cut")
        .skip(1);
    for (role, reply) in &expected[..steps] {
        if challenged && *role == "storage" && *reply == "granted" {
            ensure!(
                sequence.next().context("missing confirmation")?["phase"]
                    == "beta-stream-confirmed",
                "misordered stream challenge"
            );
        }
        let record = sequence.next().context("short barrier")?;
        ensure!(
            record["phase"] == "live-barrier"
                && record["role"] == *role
                && record["reply"] == *reply,
            "wrong barrier"
        );
    }
    let loss = sequence.next().context("missing loss")?;
    ensure!(
        loss["phase"] == "power-loss"
            && loss["role"] == "arbiter"
            && sequence.all(|r| r["phase"] != "live-barrier"),
        "wrong arbiter loss"
    );
    ensure!(rows.iter().all(|r| r["phase"] != "remote-ready"));
    for (key, value) in [
        ("owner", format!("{id}-{epoch}")),
        ("start/2", format!("{id}-2")),
        ("grant/storage/2", id.to_owned()),
        ("grant/network/2", id.to_owned()),
    ] {
        let record = unique(rows, json!({"phase":"interrupted-authority","key":key}))?;
        ensure!(
            record["value"]
                == if key == "owner" || active == 2 {
                    value.as_str()
                } else {
                    ""
                },
            "wrong {key}"
        );
    }
    for role in ["storage", "network"] {
        let status = unique(rows, json!({"phase":"interrupted","role":role}))?;
        let io = unique(rows, json!({"phase":"guest-counters","role":role}))?;
        ensure!(status["active"] == active && status["old_refused"].as_u64().unwrap_or(0) > 0);
        ensure!(
            io["accepted"][0].as_u64().unwrap_or(0) > 0
                && io["accepted"][1] == 0
                && io["blocked"][0].as_u64().unwrap_or(0) > 0
                && io["blocked"][1] == u64::from(challenged && role == "network")
                && io["blocked_writes"][1] == 0
        );
        if role == "storage" {
            ensure!(io["blocked_writes"][0].as_u64().unwrap_or(0) > 0);
        }
    }
    let hash = unique(guest, json!({"phase":"storage-revoked"}))?["disk"]
        .as_str()
        .context("disk hash")?;
    ensure!(hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()));
    unique(guest, json!({"phase":"source-reaped"}))?;
    unique(guest, json!({"phase":"commit","activated":false}))?;
    unique(
        guest,
        json!({"phase":"destination-readback","point":"committed","disk":hash}),
    )?;
    ensure!(guest.iter().all(|r| !matches!(
        r["phase"].as_str(),
        Some("remote-grant" | "destination-writer" | "dispatch-intent" | "dispatched")
    )));
    unique(rows, json!({"phase":"interrupted-volume","sha256":hash}))?;
    Ok(id.to_owned())
}

#[test]
fn independent_owner_start_and_grants() -> Result<()> {
    check_interruptions("live-fence/interrupt497", false, None)?;
    check_interruptions("held-write/h250", true, None)?;
    check_interruptions("held-write/h100", true, None)?;
    check_interruptions("stream/loss-", true, Some("w1"))?;
    check_interruptions("stream/group-loss-", true, Some("x1"))
}

fn check_first_drain(guest: &[Value]) -> Result<()> {
    let revoked = unique(guest, json!({"phase":"storage-revoked"}))?;
    let pid = revoked["source_pid"].as_u64().context("source PID")?;
    let mut ordered = guest.iter();
    for fields in [
        json!({"phase":"source-storage","mode":"transfer","live_hold":true}),
        json!({"phase":"source-write-held"}),
        json!({"phase":"export-refusal","reason":"block-busy","attempt":1}),
        json!({"phase":"source-write-released"}),
        json!({"phase":"busy-source-resumed","attempt":1}),
        json!({"phase":"fp-retry","busy":true,"attempt":1}),
        json!({"phase":"held-write-verified","pid":pid}),
        json!({"phase":"storage-revoked"}),
    ] {
        let row = unique(guest, fields)?;
        ensure!(
            ordered.any(|event| std::ptr::eq(row, event)),
            "out of order"
        );
        if row["phase"] == "fp-retry" {
            ensure!(row["drain"]["seen"] == 2, "write did not drain");
        }
    }
    Ok(())
}

fn check_interruptions(prefix: &str, held: bool, reference: Option<&str>) -> Result<()> {
    let stream = reference.is_some();
    let mut ids = BTreeSet::new();
    for point in ["before", "during", "after"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24")
            .join(format!("{prefix}{point}"));
        let rows = events(&dir)?;
        let guest = events(&dir.join("guest"))?;
        if let Some(reference) = reference {
            let paired = dir.parent().context("missing series")?.join(reference);
            ensure!(
                fs::read(dir.join("inputs.sha256"))? == fs::read(paired.join("inputs.sha256"))?,
                "different worker inputs for {prefix}{point}"
            );
        }
        if held {
            check_first_drain(&guest)?;
            for phase in ["source-write-held", "fp-retry", "held-write-verified"] {
                let mut bad = guest.clone();
                bad.retain(|event| event["phase"] != phase);
                assert!(check_first_drain(&bad).is_err());
            }
        }
        for (path, pass) in [
            (dir.join("result.json"), true),
            (dir.join("guest/result.json"), false),
        ] {
            let result: Value = serde_json::from_slice(&fs::read(path)?)?;
            ensure!(
                result["passed"] == pass
                    && result["cleanup"]["scratch_removed"] == true
                    && result["cleanup"]["children_remaining"] == 0
            );
            if !pass {
                ensure!(result["error"] == "remote release interrupted");
            }
        }
        assert!(ids.insert(validate(&rows, &guest, point, stream)?));
        if stream && point == "after" {
            let mut bad = rows.clone();
            bad.retain(|r| r["phase"] != "beta-stream-confirmed");
            assert!(validate(&bad, &guest, point, stream).is_err());
            let mut missing = guest.clone();
            missing.retain(|r| r["phase"] != "beta-stream-denied");
            assert!(validate(&rows, &missing, point, stream).is_err());
        }
        for phase in [
            "live-barrier",
            "interrupted-authority",
            "guest-counters",
            "interrupted-volume",
        ] {
            let mut bad = rows.clone();
            bad.retain(|r| r["phase"] != phase);
            assert!(validate(&bad, &guest, point, stream).is_err(), "{phase}");
        }
        let mut bad = guest;
        bad.push(json!({"phase":"dispatch-intent"}));
        assert!(validate(&rows, &bad, point, stream).is_err());
    }
    Ok(())
}

fn check_transfer(rows: &[Value], guest: &[Value], result: &Value) -> Result<()> {
    let receipt = unique(rows, json!({"phase":"remote-replay"}))?;
    let e = &result["evidence"];
    ensure!(
        result["passed"] == true
            && result["cleanup"]["scratch_removed"] == true
            && result["cleanup"]["children_remaining"] == 0
    );
    ensure!(
        receipt["cut"] == e["cut"]
            && receipt["instance"] == e["instance"]
            && e["records"]["http_retry_seen"] == false
    );
    let stop = e["execution"]["dispatch_ms"].as_u64().context("dispatch")? * 1000 + 999;
    let upper = stop
        .checked_sub(e["final_stop"]["request_us"].as_u64().context("stop")?)
        .context("inverted stop")?;
    ensure!(receipt["stop_us"] == upper && receipt["application_us"] == e["application_us"]);
    let met = upper < 5_000_000
        && receipt["application_us"].as_u64().context("reply")? < 5_000_000
        && receipt["transfer_us"].as_u64().context("copy")? < 60_000_000;
    ensure!(receipt["deadline"] == met);
    let final_disk = unique(guest, json!({"phase":"destination-revoked"}))?;
    ensure!(
        final_disk["disk"].as_str().context("disk")?.len() == 64
            && final_disk["disk"] == unique(rows, json!({"phase":"remote-volume"}))?["sha256"]
    );
    let mut order = guest.iter().filter_map(|row| row["phase"].as_str());
    for phase in [
        "storage-revoked",
        "source-reaped",
        "remote-grant",
        "destination-writer",
        "dispatch-intent",
        "dispatched",
        "application-receipt",
        "destination-revoked",
    ] {
        ensure!(order.any(|x| x == phase), "missing or reordered {phase}");
    }
    for role in ["network", "storage"] {
        let counts = unique(rows, json!({"phase":"guest-counters","role":role}))?;
        ensure!(
            counts["accepted"][0].as_u64().unwrap_or(0) > 0
                && counts["accepted"][1].as_u64().unwrap_or(0) > 0
        );
        ensure!(counts["blocked"][0].as_u64().unwrap_or(0) > 0 && counts["blocked"][1] == 0);
        if role == "storage" {
            let writes = counts["blocked_writes"][0].as_u64().context("writes")?;
            ensure!(writes > 0 && writes < counts["blocked"][0].as_u64().unwrap());
        }
    }
    Ok(())
}

#[test]
fn match_guest_to_remote_disk_and_timing() -> Result<()> {
    for trial in ["sd4971", "live497c", "ld4971"] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/live-fence")
            .join(trial);
        let rows = events(&dir)?;
        let guest = events(&dir.join("guest"))?;
        let result = serde_json::from_slice(&fs::read(dir.join("guest/result.json"))?)?;
        check_transfer(&rows, &guest, &result)?;
        for (phase, field) in [
            ("remote-volume", "sha256"),
            ("remote-replay", "deadline"),
            ("remote-replay", "cut"),
            ("guest-counters", "blocked"),
        ] {
            let mut bad = rows.clone();
            bad.iter_mut().find(|r| r["phase"] == phase).unwrap()[field] = Value::Null;
            assert!(check_transfer(&bad, &guest, &result).is_err());
        }
    }
    Ok(())
}

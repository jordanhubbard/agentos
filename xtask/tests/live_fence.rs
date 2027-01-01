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
        "retire-storage" | "partition-storage" | "silent" => (2, 0, "storage", 7),
        "partition-network" => (2, 0, "network", 7),
        "retire-network" => (2, 0, "network", 7),
        "observed-storage" => (2, 0, "storage", 7),
        "observed-network" => (2, 0, "network", 7),
        "missing-storage" => (2, 0, "storage", 7),
        "missing-network" => (2, 0, "network", 7),
        "uncertain" => (2, 0, "storage", 7),
        "partial-storage" => (2, 0, "storage", 6),
        "partial-network" => (2, 0, "network", 6),
        "volume-storage" | "unretired-storage" => (1, 0, "storage", 3),
        "volume-network" | "unretired-network" => (1, 0, "network", 3),
        _ => anyhow::bail!("unknown point"),
    };
    let second = if first == "storage" {
        "network"
    } else {
        "storage"
    };
    let partial = point.starts_with("partial-");
    let expected = [
        (first, "sealed"),
        ("arbiter", "partial refused"),
        (second, "sealed"),
        ("arbiter", "ownership committed"),
        ("beta", "start permitted"),
        (if partial { first } else { "storage" }, "granted"),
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
    let observed = point.starts_with("observed-");
    let missing = point.starts_with("missing-");
    let both = point == "uncertain";
    let partition = point.starts_with("partition-");
    let recovery = partition || point == "silent";
    let retired =
        observed || partial || missing || both || recovery || point.starts_with("retire-");
    ensure!(
        rows.iter()
            .filter(|r| r["phase"] == "grant-unconfirmed")
            .count()
            == if both { 2 } else { usize::from(missing) }
    );
    let mut signalled = None;
    for (role, reply) in &expected[..steps] {
        if observed && *reply == "start permitted" {
            let vm = unique(rows, json!({"phase":"paused","role":"arbiter"}))?;
            let pid = vm["pid"].as_u64().context("no arbiter PID")?;
            ensure!(pid > 1);
            let signal = unique(rows, json!({"phase":"signal-sent"}))?;
            ensure!(
                sequence.next() == Some(signal)
                    && signal["role"] == "arbiter"
                    && signal["pid"] == pid
                    && signal["signal"] == libc::SIGKILL
            );
            signalled = Some(pid);
        }
        if retired && *reply == "ownership committed" {
            let approval = sequence.next().context("missing validation")?;
            ensure!(
                approval["phase"] == "validation"
                    && approval["instance"] == id
                    && approval["decision"] == "ready"
                    && approval["applied"] == true
                    && (1024..=65535).contains(&approval["port"].as_u64().unwrap_or(0))
            );
            unique(rows, json!({"phase":"validation"}))?;
        }
        if challenged && *role == "storage" && *reply == "granted" {
            ensure!(
                sequence.next().context("missing confirmation")?["phase"]
                    == "beta-stream-confirmed",
                "misordered stream challenge"
            );
        }
        let record = sequence.next().context("short barrier")?;
        if (both || (missing && *role == first)) && *reply == "granted" {
            ensure!(
                record["phase"] == "grant-unconfirmed"
                    && record["role"] == *role
                    && record["exit_code"] == 0
                    && record["missing"] == true
                    && !rows.iter().any(|r| r["phase"] == "live-barrier"
                        && r["role"] == *role
                        && r["reply"] == "granted")
            );
            continue;
        }
        ensure!(
            record["phase"] == "live-barrier"
                && record["role"] == *role
                && record["reply"] == *reply,
            "wrong barrier"
        );
    }
    let damaged = point.starts_with("volume-");
    let unretired = point.starts_with("unretired-");
    if unretired {
        let proposal = unique(rows, json!({"phase":"unretired-ready"}))?;
        ensure!(
            sequence.next() == Some(proposal)
                && proposal["instance"] == id
                && proposal["port"]
                    == unique(
                        rows,
                        json!({"phase":"independent-resources","disk_locked":true})
                    )?["port_reserved"]
        );
        let refused = unique(
            rows,
            json!({"phase":"live-barrier","role":"arbiter","reply":"unretired refused"}),
        )?;
        ensure!(sequence.next() == Some(refused));
    }
    let mut port = 0;
    let mut early_replay = None;
    if damaged {
        if unique(rows, json!({"phase":"validation"}))?
            .get("retirement")
            .is_some()
        {
            early_replay = Some(sequence.next().context("missing conflict")?);
            for denied in [
                json!(["put", "validation/2", "stale"]),
                json!(["del", "validation/2"]),
            ] {
                let refusal = unique(rows, json!({"principal":"validator","denied":denied}))?;
                ensure!(
                    sequence.next() == Some(refusal),
                    "missing ordered validator refusal"
                );
            }
        }
        let decision = sequence.next().context("missing decision")?;
        if let Some(proof) = decision.get("retirement") {
            let commit = proof["commit"].as_u64().context("commit revision")?;
            ensure!(
                commit > 0
                    && proof["cluster"].as_u64().is_some_and(|n| n > 0)
                    && proof["observed"].as_u64().is_some_and(|n| n >= commit)
            );
        }
        port = decision["port"].as_u64().context("port")?;
        ensure!(
            (1024..=65535).contains(&port)
                && decision["phase"] == "validation"
                && decision["applied"] == true
                && decision["instance"] == id
                && decision["decision"] == "quarantine"
        );
        unique(rows, json!({"phase":"validation"}))?;
        let duplicate = sequence.next().context("missing owner retry")?;
        ensure!(
            duplicate["transaction"] == "quarantine-replay"
                && duplicate["role"] == "arbiter"
                && duplicate["applied"] == false
        );
    }
    if both {
        ensure!(!rows
            .iter()
            .any(|r| r["phase"] == "power-loss" && r["role"] == "arbiter"));
    } else {
        let loss = sequence.next().context("missing loss")?;
        ensure!(
            loss["phase"] == "power-loss" && loss["role"] == "arbiter",
            "wrong arbiter loss"
        );
        if observed {
            ensure!(
                loss == unique(rows, json!({"phase":"power-loss","role":"arbiter"}))?
                    && loss["observed"] == true
                    && loss["signal"] == libc::SIGKILL
                    && loss.get("exit_code") == Some(&Value::Null)
                    && loss["pid"].as_u64() == signalled
            );
        }
    }
    if unretired {
        let proposal = unique(rows, json!({"phase":"unretired-ready"}))?;
        for fields in [
            json!({"principal":"validator","denied":["put","validation/2","stale"]}),
            json!({"principal":"validator","denied":["del","validation/2"]}),
            json!({"phase":"release-replay","instance":id,"applied":false,"decision":"quarantine"}),
        ] {
            ensure!(
                sequence.next() == Some(unique(rows, fields)?),
                "wrong recovery order"
            );
        }
        let decision = unique(rows, json!({"phase":"validation"}))?;
        let proof = &decision["retirement"];
        let commit = proof["commit"].as_u64().context("commit")?;
        let seen = proof["observed"].as_u64().context("snapshot")?;
        ensure!(
            sequence.next() == Some(decision)
                && decision["instance"] == id
                && decision["port"] == proposal["port"]
                && decision["decision"] == "ready"
                && decision["applied"] == true
                && commit > 0
                && proposal["revision"] == commit
                && seen >= commit
                && decision["release"]["decision"] == "quarantine"
                && decision["release"]["revision"]
                    .as_u64()
                    .context("release")?
                    > seen
        );
        unique(
            rows,
            json!({"phase":"quarantine-confirmed","writers":0,"publication":false}),
        )?;
        unique(
            rows,
            json!({"role":"beta","action":"quarantined","response":"inactive refused"}),
        )?;
        unique(
            rows,
            json!({"phase":"interrupted","fault":"unretired","owner":1,"active":0}),
        )?;
    }
    if recovery {
        let mut take = |fields: Value| -> Result<()> {
            ensure!(
                sequence.next() == Some(unique(rows, fields)?),
                "misordered closure"
            );
            Ok(())
        };
        if partition {
            take(json!({"phase":"closure-link","role":first,"up":false}))?;
            take(json!({"role":second,"action":"retire","response":"applied"}))?;
        }
        for role in ["storage", "network"] {
            if !partition || role == first {
                take(json!({"phase":"closure-unconfirmed","role":role}))?;
            }
        }
        let start = unique(rows, json!({"phase":"closure-snapshot","point":"before"}))?;
        ensure!(
            start["instance"] == id
                && start[first] == if partition { "Live" } else { "Retired" }
                && start[second] == "Retired"
        );
        take(start.clone())?;
        if partition {
            take(json!({"phase":"closure-link","role":first,"up":true}))?;
        }
        for role in ["storage", "network"] {
            let retry = partition && role == first;
            take(json!({"phase":"closure-status","role":role,"active":if retry {2} else {0}}))?;
            if retry {
                take(json!({"role":role,"action":"reconcile","response":"applied"}))?;
            }
        }
        let end = unique(rows, json!({"phase":"closure-snapshot","point":"after"}))?;
        take(end.clone())?;
        let before = start["revision"].as_u64().context("initial revision")?;
        let after = end["revision"].as_u64().context("final revision")?;
        ensure!(
            before > 0
                && after >= before
                && (!partition || after > before)
                && end["instance"] == id
                && end[first] == "Retired"
                && end[second] == "Retired"
        );
        for action in ["retire", "reconcile"] {
            ensure!(
                rows.iter().filter(|r| r["action"] == action).count() == usize::from(partition)
            );
        }
    }
    if retired {
        for (action, response) in [("retire", "applied"), ("repeat-retire", "refused")] {
            if recovery && action == "retire" {
                continue;
            }
            let mut seen = BTreeSet::new();
            for expected in ["storage", "network"] {
                let row = sequence.next().context("missing retirement")?;
                let role = row["role"].as_str().context("missing retirement role")?;
                ensure!(
                    matches!(role, "storage" | "network")
                        && seen.insert(role)
                        && (action == "retire" || role == expected)
                        && row["action"] == action
                        && row["response"] == response
                );
                unique(rows, json!({"role":role,"action":action}))?;
            }
        }
        if partial {
            let late = sequence.next().context("missing delayed grant")?;
            ensure!(
                late["phase"] == "live-barrier"
                    && late["role"] == second
                    && late["reply"] == "grant refused"
            );
        }
        unique(
            rows,
            json!({"phase":"quarantine-confirmed","writers":0,"publication":false}),
        )?;
        unique(
            rows,
            json!({"role":"beta","action":"quarantined","response":"inactive refused"}),
        )?;
    }
    if damaged {
        let replay = early_replay
            .or_else(|| sequence.next())
            .context("missing validation retry")?;
        ensure!(replay == unique(rows, json!({"phase":"validation-replay"}))?);
        ensure!(
            replay["phase"] == "validation-replay"
                && replay["instance"] == id
                && replay["port"] == port
                && replay["decision"] == "ready"
                && replay["applied"] == false
        );
        let read = sequence
            .find(|r| r["phase"] == "quarantine-readback")
            .context("no durable decision")?;
        ensure!(read["decision"] == format!("{id}-2-{port}-quarantine"));
        unique(
            rows,
            json!({"phase":"quarantine-confirmed","writers":0,"publication":false}),
        )?;
        unique(
            rows,
            json!({"principal":"validator","denied":["put","validation/2","stale"]}),
        )?;
        unique(
            rows,
            json!({"role":"beta","action":"quarantined","response":"inactive refused"}),
        )?;
    }
    ensure!(
        sequence.all(|r| r["phase"] != "live-barrier"),
        "unexpected later barrier"
    );
    ensure!(rows.iter().all(|r| r["phase"] != "remote-ready"));
    for (key, value) in [
        ("owner", format!("{id}-{epoch}")),
        ("start/2", format!("{id}-2")),
        ("grant/storage/2", id.to_owned()),
        ("grant/network/2", id.to_owned()),
    ] {
        let value = if partial && key == format!("grant/{second}/2") {
            format!("{id}-cancelled")
        } else if retired && key.starts_with("grant/") {
            format!("{id}-retired")
        } else {
            value
        };
        let record = unique(rows, json!({"phase":"interrupted-authority","key":key}))?;
        ensure!(
            record["value"]
                == if key == "owner" || active == 2 || retired {
                    value.as_str()
                } else {
                    ""
                },
            "wrong {key}"
        );
    }
    for role in ["storage", "network"] {
        let status = unique(rows, json!({"phase":"interrupted","role":role}))?;
        if damaged || retired || unretired {
            let prior = unique(rows, json!({"phase":"sealed-before","role":role}))?;
            let after = unique(rows, json!({"phase":"sealed-after","role":role}))?;
            ensure!(
                prior["active"] == 0
                    && after["active"] == 0
                    && prior["next"].is_u64()
                    && prior["next"] == after["next"]
                    && after["next"] == status["next"]
            );
            for key in ["old_refused", "new_refused"] {
                ensure!(
                    after[key].as_u64().context("late count")?
                        > prior[key].as_u64().context("early count")?
                );
            }
            for action in ["reseal", "stale", "next"] {
                unique(
                    rows,
                    json!({"role":role,"action":action,"response":"refused"}),
                )?;
            }
        }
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
    if damaged {
        unique(
            guest,
            json!({"phase":"trial-volume-damaged","offset":67108863}),
        )?;
        unique(
            guest,
            json!({"phase":"standby-populated","disk_sha256":hash}),
        )?;
        ensure!(guest.iter().all(|v| !matches!(
            v["phase"].as_str(),
            Some("commit" | "validation-ready" | "destination-pair")
        )));
    } else {
        unique(guest, json!({"phase":"commit","activated":false}))?;
        unique(
            guest,
            json!({"phase":"destination-readback","point":"committed","disk":hash}),
        )?;
    }
    ensure!(guest.iter().all(|r| !matches!(
        r["phase"].as_str(),
        Some("remote-grant" | "destination-writer" | "dispatch-intent" | "dispatched")
    )));
    unique(rows, json!({"phase":"interrupted-volume","sha256":hash}))?;
    if retired || unretired {
        unique(guest, json!({"phase":"validation-ready","disk":hash}))?;
        unique(guest, json!({"phase":"destination-pair","disk":hash}))?;
        let runner = unique(rows, json!({"phase":"live-runner"}))?;
        ensure!(runner["sha256"].as_str().is_some_and(|s| s.len() == 64));
        unique(
            guest,
            json!({"phase":"live-runner","sha256":runner["sha256"]}),
        )?;
    }
    if retired {
        unique(
            rows,
            json!({"phase":"interrupted","fault":if partial || missing || both || partition {point} else if observed {"observed"} else {"retire"},"active":0,"owner":2,"source_sha256":hash}),
        )?;
    }
    Ok(id.to_owned())
}

#[cfg(target_os = "linux")]
#[test]
fn sealed_while_validator_can_still_write() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/validation-release");
    let mut ids = BTreeSet::new();
    for first in ["storage", "network"] {
        let dir = base.join(first);
        let rows = events(&dir)?;
        let guest = events(&dir.join("guest"))?;
        let check = |r: &[Value], g: &[Value]| validate(r, g, &format!("unretired-{first}"), false);
        ensure!(ids.insert(check(&rows, &guest)?));
        let read = |file: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?)
        };
        let result = read("result.json")?;
        let failed = read("guest/result.json")?;
        ensure!(
            result["passed"] == true
                && result["evidence"]["active"] == 0
                && result["evidence"]["owner"] == 1
                && failed["passed"] == false
                && failed["error"] == "remote release interrupted"
        );
        for r in [&result, &failed] {
            ensure!(
                r["cleanup"]["children_remaining"] == 0 && r["cleanup"]["scratch_removed"] == true
            );
        }
        for principal in [
            "controller",
            "successor",
            "storage",
            "network",
            "alpha",
            "beta",
            "arbiter",
            "validator",
        ] {
            unique(
                &rows,
                json!({"principal":principal,"denied":["put","release/2","forged"]}),
            )?;
        }
        ensure!(
            fs::read_to_string(dir.join("live-arbiter.log"))?
                == "prepared\npartial refused\nunretired refused\n"
        );
        let decision = unique(&rows, json!({"phase":"validation"}))?;
        for (file, revision) in [
            ("validation.log", &decision["retirement"]["commit"]),
            ("release.log", &decision["release"]["revision"]),
        ] {
            let tx = read(file)?;
            ensure!(
                tx["succeeded"] == true
                    && tx["header"]["revision"] == *revision
                    && tx["header"]["cluster_id"] == decision["retirement"]["cluster"]
            );
        }
        let retry = read("release-replay.log")?;
        let range = &retry["responses"][0]["Response"]["response_range"];
        let record = &range["kvs"][0];
        let value = format!(
            "{}-2-{}-quarantine",
            decision["instance"].as_str().context("id")?,
            decision["port"]
        );
        ensure!(
            retry.get("succeeded").is_none_or(|v| v == false)
                && retry["header"]["cluster_id"] == decision["retirement"]["cluster"]
                && range["count"] == 1
                && record["version"] == 1
                && record["key"] == openssl::base64::encode_block(b"release/2")
                && record.get("lease").is_none_or(|v| v == 0)
                && record["create_revision"] == decision["release"]["revision"]
                && record["mod_revision"] == decision["release"]["revision"]
                && record["value"] == openssl::base64::encode_block(value.as_bytes())
        );
        for phase in ["unretired-ready", "release-replay", "quarantine-confirmed"] {
            let mut bad = rows.clone();
            bad.retain(|r| r["phase"] != phase);
            ensure!(check(&bad, &guest).is_err());
        }
        let mut bad = rows.clone();
        bad.iter_mut().find(|r| r["phase"] == "validation").unwrap()["release"]["decision"] =
            json!("ready");
        ensure!(check(&bad, &guest).is_err());
        let mut bad = guest.clone();
        bad.push(json!({"phase":"dispatch-intent"}));
        ensure!(check(&rows, &bad).is_err());
    }
    Ok(())
}

#[test]
fn retire_after_arbiter_loss() -> Result<()> {
    check_retirement("grant-retirement", "retire")
}

#[test]
fn cancel_unconsumed_grant_after_arbiter_loss() -> Result<()> {
    check_retirement("partial-grants", "partial")
}

#[test]
fn observed_arbiter_exit_blocks_release() -> Result<()> {
    check_retirement("arbiter-exit", "observed")
}

#[test]
fn missing_grant_reply_blocks_release() -> Result<()> {
    check_retirement("missing-grants", "missing")
}

#[test]
fn parallel_closure_requires_two_distinct_receipts() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec26/closure-partition/ordinary");
    let mut rows = events(&dir)?;
    let guest = events(&dir.join("guest"))?;
    let check = |r: &[Value]| validate(r, &guest, "retire-storage", false);
    check(&rows)?;
    ensure!(rows
        .iter()
        .all(|r| r["action"] != "reconcile" && r["phase"] != "closure-unconfirmed"));
    let i = rows
        .iter()
        .position(|r| r["action"] == "retire")
        .context("no closure")?;
    rows.swap(i, i + 1);
    check(&rows)?;
    rows[i + 1] = rows[i].clone();
    assert!(check(&rows).is_err());
    Ok(())
}

#[test]
fn reconcile_interrupted_closure() -> Result<()> {
    for archive in ["closure-partition", "closure-partition/serial"] {
        check_retirement(archive, "partition")?;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec26")
            .join(archive)
            .join("silent");
        let mut rows = events(&dir)?;
        let guest = events(&dir.join("guest"))?;
        validate(&rows, &guest, "silent", false)?;
        for role in ["storage", "network"] {
            ensure!(fs::read(dir.join(format!("{role}-retire.log")))?.is_empty());
        }
        rows.push(json!({"role":"network","action":"reconcile","response":"applied"}));
        assert!(validate(&rows, &guest, "silent", false).is_err());
    }
    Ok(())
}

#[test]
fn unexpected_silent_clients_fail_even_after_containment() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec26/missing-grants/unexpected");
    let rows = events(&dir)?;
    let guest = events(&dir.join("guest"))?;
    validate(&rows, &guest, "uncertain", false)?;
    for role in ["storage", "network"] {
        ensure!(fs::read_to_string(dir.join(format!("live-{role}.log")))? == "prepared\nsealed\n");
    }
    for (receipt, err) in [
        (
            "result.json",
            "unconfirmed grants, guest release withheld and both services closed",
        ),
        ("guest/result.json", "remote release interrupted"),
    ] {
        let result: Value = serde_json::from_reader(fs::File::open(dir.join(receipt))?)?;
        ensure!(
            result["passed"] == false
                && result["error"] == err
                && result["cleanup"]["children_remaining"] == 0
                && result["cleanup"]["scratch_removed"] == true
        );
    }
    let mut altered = rows.clone();
    altered.retain(|r| r["phase"] != "grant-unconfirmed" || r["role"] != "storage");
    assert!(validate(&altered, &guest, "uncertain", false).is_err());
    Ok(())
}

fn check_retirement(archive: &str, kind: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec26")
        .join(archive);
    let mut ids = BTreeSet::new();
    for first in ["storage", "network"] {
        let dir = base.join(first);
        let rows = events(&dir)?;
        let manifest = fs::read(dir.join("inputs.sha256"))?;
        let digest = format!("{:x}", Sha256::digest(&manifest));
        for point in ["before", "after"] {
            let observed = unique(&rows, json!({"phase":"resource-inputs","point":point}))?;
            ensure!(
                observed["sha256"] == digest,
                "resource input manifest mismatch"
            );
        }
        ensure!(
            manifest == fs::read(base.join("storage/inputs.sha256"))?,
            "different resource inputs"
        );
        let guest = events(&dir.join("guest"))?;
        let mode = format!("{kind}-{first}");
        let check = |r: &[Value], g: &[Value]| validate(r, g, &mode, false);
        let instance = check(&rows, &guest)?;
        if kind == "partition" {
            ensure!(fs::read(dir.join(format!("{first}-retire.log")))?.is_empty());
            ensure!(
                fs::read_to_string(dir.join(format!("{first}-retire.stderr")))?
                    .contains("timed out")
            );
            ensure!(fs::read_to_string(dir.join(format!("{first}-reconcile.log")))? == "applied\n");
            for (phase, key, value) in [
                ("closure-link", "up", json!(true)),
                ("closure-status", "active", json!(1)),
                ("closure-snapshot", first, json!("Retired")),
                ("closure-snapshot", "revision", json!(u64::MAX)),
                ("closure-unconfirmed", "role", json!("beta")),
            ] {
                let mut altered = rows.clone();
                altered
                    .iter_mut()
                    .find(|r| r["phase"] == phase)
                    .context("no closure evidence")?[key] = value;
                assert!(check(&altered, &guest).is_err(), "{phase} {key}");
            }
        }
        if kind == "missing" {
            for role in ["storage", "network"] {
                let text = fs::read_to_string(dir.join(format!("live-{role}.log")))?;
                let expected = if role == first {
                    "prepared\nsealed\n"
                } else {
                    "prepared\nsealed\ngranted\n"
                };
                ensure!(text == expected, "wrong {role} transcript");
            }
            let index = rows
                .iter()
                .position(|r| r["phase"] == "grant-unconfirmed")
                .context("no missing reply")?;
            for (key, value) in [
                ("role", json!("beta")),
                ("exit_code", json!(1)),
                ("missing", json!(false)),
            ] {
                let mut altered = rows.clone();
                altered[index][key] = value;
                assert!(check(&altered, &guest).is_err());
            }
            let mut altered = rows.clone();
            altered.push(json!({"phase":"remote-ready"}));
            assert!(check(&altered, &guest).is_err());
            let mut forged = rows.clone();
            forged[index] = json!({"phase":"live-barrier","role":first,"reply":"granted"});
            assert!(check(&forged, &guest).is_err());
        }
        if kind == "observed" {
            for (phase, key, value) in [
                ("signal-sent", "pid", json!(1)),
                ("power-loss", "signal", json!(null)),
                ("power-loss", "observed", json!(false)),
                ("power-loss", "exit_code", json!(0)),
            ] {
                let mut altered = rows.clone();
                altered
                    .iter_mut()
                    .find(|r| r["phase"] == phase && r["role"] == "arbiter")
                    .context("missing arbiter event")?[key] = value;
                assert!(check(&altered, &guest).is_err(), "{phase} {key}");
            }
            let mut released = rows.clone();
            released.push(json!({"phase":"remote-ready"}));
            assert!(check(&released, &guest).is_err());
        }
        if kind == "partial" {
            for role in ["storage", "network"] {
                let transcript = fs::read_to_string(dir.join(format!("live-{role}.log")))?;
                let expected = if role == first {
                    "granted"
                } else {
                    "grant refused"
                };
                ensure!(transcript == format!("prepared\nsealed\n{expected}\n"));
                let replies: Vec<_> = rows
                    .iter()
                    .filter(|r| r["phase"] == "live-barrier" && r["role"] == role)
                    .map(|r| r["reply"].as_str().unwrap_or_default())
                    .collect();
                ensure!(replies == ["prepared", "sealed", expected]);
            }
            let mut late = rows.clone();
            let index = late
                .iter()
                .position(|r| r["reply"] == "grant refused")
                .context("late denial")?;
            late[index]["reply"] = json!("granted");
            assert!(check(&late, &guest).is_err());
            late.remove(index);
            assert!(check(&late, &guest).is_err());
            let mut wrong = rows.clone();
            wrong
                .iter_mut()
                .find(|r| r["value"] == format!("{instance}-cancelled"))
                .context("no cancellation")?["value"] = json!(format!("{instance}-retired"));
            assert!(check(&wrong, &guest).is_err());
        }
        ensure!(ids.insert(instance));
        for (path, pass) in [
            (dir.join("result.json"), true),
            (dir.join("guest/result.json"), false),
        ] {
            let result: Value = serde_json::from_slice(&fs::read(path)?)?;
            ensure!(
                result["passed"] == pass
                    && result["cleanup"]["children_remaining"] == 0
                    && result["cleanup"]["scratch_removed"] == true
            );
            if pass {
                ensure!(
                    result["evidence"]["active"] == 0
                        && result["evidence"]["owner"] == 2
                        && result["evidence"]["fault"]
                            == if matches!(kind, "partial" | "missing" | "partition") {
                                mode.as_str()
                            } else {
                                kind
                            }
                        && result["evidence"]["source_sha256"]
                            == unique(&rows, json!({"phase":"interrupted-volume"}))?["sha256"]
                );
            } else {
                ensure!(result["error"]
                    .as_str()
                    .is_some_and(|s| s.contains("remote release interrupted")));
            }
        }
        for (key, label, field, value) in [
            ("phase", "validation", "decision", json!("quarantine")),
            ("phase", "live-runner", "sha256", json!("mismatch")),
            ("action", "retire", "response", json!("refused")),
            ("action", "repeat-retire", "response", json!("applied")),
            ("key", "grant/network/2", "value", json!("other")),
            ("phase", "sealed-after", "active", json!(2)),
            ("phase", "sealed-after", "next", json!(null)),
            ("phase", "quarantine-confirmed", "publication", json!(true)),
            ("phase", "interrupted-volume", "sha256", json!("changed")),
        ] {
            let mut altered = rows.clone();
            altered
                .iter_mut()
                .find(|row| row[key] == label)
                .context("missing mutation target")?[field] = value;
            assert!(check(&altered, &guest).is_err(), "{label} {field}");
        }
        let mut altered = guest.clone();
        altered.push(json!({"phase":"dispatched"}));
        assert!(check(&rows, &altered).is_err());
    }
    Ok(())
}

#[test]
fn volume_quarantine_survives_arbiter_loss() -> Result<()> {
    quarantine_cases("dec26/quarantine", false)?;
    quarantine_cases("dec27/validator-retirement", true)
}

fn quarantine_cases(path: &str, retired: bool) -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification")
        .join(path);
    let mut ids = BTreeSet::new();
    for first in ["storage", "network"] {
        let dir = base.join(first);
        let rows = events(&dir)?;
        let guest = events(&dir.join("guest"))?;
        let mode = format!("volume-{first}");
        let check = |r: &[Value], g: &[Value]| validate(r, g, &mode, false);
        ensure!(ids.insert(check(&rows, &guest)?));
        if retired {
            let txn: Value = serde_json::from_slice(&fs::read(dir.join("validation.log"))?)?;
            let proof = &unique(&rows, json!({"phase":"validation"}))?["retirement"];
            ensure!(
                txn["succeeded"] == true
                    && proof["commit"] == txn["header"]["revision"]
                    && proof["cluster"] == txn["header"]["cluster_id"]
            );
            let mut bad = rows.clone();
            bad.retain(|v| v["denied"] != json!(["del", "validation/2"]));
            ensure!(check(&bad, &guest).is_err());
            let mut bad = rows.clone();
            bad.iter_mut().find(|v| v["phase"] == "validation").unwrap()["retirement"]
                ["observed"] = json!(0);
            ensure!(check(&bad, &guest).is_err());
        }
        let report: Value = serde_json::from_slice(&fs::read(dir.join("guest/result.json"))?)?;
        ensure!(
            report["passed"] == false
                && report["error"] == "destination NBD digest mismatch"
                && report["cleanup"]["children_remaining"] == 0
        );
        let observed = fs::read_to_string(dir.join("guest/destination-early.log"))?;
        let digest = observed
            .trim()
            .strip_prefix("nbd-sha256=")
            .context("no probe")?;
        ensure!(
            digest.len() == 64
                && digest.bytes().all(|v| v.is_ascii_hexdigit())
                && digest != unique(&guest, json!({"phase":"storage-revoked"}))?["disk"]
        );
        for (phase, field, value) in [
            ("validation", "decision", json!("ready")),
            ("validation-replay", "applied", json!(true)),
            ("quarantine-readback", "decision", json!("foreign")),
            ("sealed-after", "active", json!(2)),
            ("sealed-before", "next", json!(0)),
            ("interrupted-volume", "sha256", json!("changed")),
        ] {
            let mut altered = rows.clone();
            altered
                .iter_mut()
                .find(|r| r["phase"] == phase)
                .context("missing record")?[field] = value;
            assert!(check(&altered, &guest).is_err());
        }
        for phase in [
            "validation-ready",
            "commit",
            "destination-writer",
            "dispatch-intent",
            "dispatched",
        ] {
            let mut altered = guest.clone();
            altered.push(json!({"phase":phase}));
            assert!(check(&rows, &altered).is_err());
        }
    }
    Ok(())
}

#[test]
fn independent_owner_start_and_grants() -> Result<()> {
    check_interruptions("live-fence/interrupt497", false, None)?;
    check_interruptions("held-write/h250", true, None)?;
    check_interruptions("held-write/h100", true, None)?;
    check_interruptions("stream/loss-", true, Some("w1"))?;
    check_interruptions("stream/group-loss-", true, Some("x1"))?;
    check_interruptions("guest-period/loss-", true, Some("c1"))?;
    check_interruptions("guest-period/net-loss-", true, Some("b1"))
}

// A correct worker manifest does not identify either scheduling binary.
// Check the two compile commands and the root task's actual serial report.
fn check_guest_period(dir: &Path, redistributed: bool) -> Result<()> {
    let (profile, guest, network) = if redistributed {
        ("seven-net20-guest36", "56 3600/10000", "600/20000")
    } else {
        ("seven-net20-guest10", "56 4000/10000", "200/20000")
    };
    let flags = fs::read_to_string(dir.join("compiler.txt"))?;
    for object in ["/rt_main.o", "/vm_manager.o"] {
        let mut commands = flags.lines().filter(|line| line.ends_with(object));
        let command = commands.next().context("missing scheduler compile")?;
        ensure!(commands.next().is_none(), "ambiguous scheduler compile");
        for feature in ["GUEST10", "GUEST40", "REFILLS"] {
            let flag = format!("-DAGENTOS_RECEIVER_{feature}=1");
            ensure!(
                command.split_whitespace().any(|word| word == flag),
                "missing {flag}"
            );
        }
    }
    let serial = fs::read_to_string(dir.join("scheduling.txt"))?;
    for (kind, value) in [
        ("guest extra refills", guest),
        ("primary VMM only", "1000/10000"),
    ] {
        let prefix = format!("[rt] receiver {kind} ");
        let mut matches = serial.lines().filter_map(|s| s.strip_prefix(&prefix));
        ensure!(
            matches.next() == Some(value) && matches.next().is_none(),
            "wrong {kind}"
        );
    }
    for name in ["net_pd", "net_virt"] {
        let mut lines = serial.lines().filter(|s| s.ends_with(&format!(" {name}")));
        ensure!(
            lines.next() == Some(format!("[rt] receiver {network} {name}").as_str())
                && lines.next().is_none(),
            "wrong {name} reservation"
        );
    }
    let records = events(dir)?;
    unique(
        &records,
        json!({"receiver_period":profile,"guest_extra_refills":56}),
    )?;
    Ok(())
}

#[test]
fn paired_receiver_reservations() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/guest-period");
    let mut instances = BTreeSet::new();
    for (prefix, redistributed) in [("c", false), ("b", true)] {
        for trial in 1..=3 {
            let dir = base.join(format!("{prefix}{trial}"));
            let guest = dir.join("guest");
            check_guest_period(&guest, redistributed)?;
            assert!(check_guest_period(&guest, !redistributed).is_err());
            let serial = fs::read_to_string(guest.join("target.serial"))?;
            let markers = serial
                .lines()
                .filter(|line| line.starts_with("[rt] receiver "))
                .collect::<Vec<_>>()
                .join("\n");
            ensure!(markers == fs::read_to_string(guest.join("scheduling.txt"))?.trim_end());
            let row: Value = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
            let profile = if redistributed {
                "seven-net20-guest36"
            } else {
                "seven-net20-guest10"
            };
            ensure!(row["receiver_period"] == profile);
            ensure!(instances.insert(row["instance"].as_str().context("instance")?.to_owned()));
            check_first_drain(&events(&guest)?)?;
        }
    }
    Ok(())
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
            if matches!(reference, "c1" | "b1") {
                let redistributed = reference == "b1";
                check_guest_period(&dir.join("guest"), redistributed)?;
                assert!(check_guest_period(&dir.join("guest"), !redistributed).is_err());
            }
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

#[test]
fn management_carrier_loss_preserves_authority_history() -> Result<()> {
    verify_outage("dec26/carrier-loss", false)
}

#[test]
fn management_packet_loss_preserves_authority_history() -> Result<()> {
    verify_outage("dec27/live-watch", true)
}

fn verify_outage(folder: &str, packets: bool) -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification")
        .join(folder);
    let change = if packets {
        "closure-filter"
    } else {
        "closure-link"
    };
    let mut ids = BTreeSet::new();
    for (role, peer) in [("storage", "network"), ("network", "storage")] {
        for healed in [false, true] {
            let dir = base.join(if healed {
                format!("heal-{role}")
            } else {
                role.to_owned()
            });
            let rows = events(&dir)?;
            let guest = events(&dir.join("guest"))?;
            let before = unique(&rows, json!({"phase":"closure-snapshot","point":"before"}))?;
            let after = unique(&rows, json!({"phase":"closure-snapshot","point":"after"}))?;
            let id = before["instance"].as_str().context("instance")?;
            ensure!(ids.insert(id.to_string()) && after["instance"] == id);
            ensure!(
                before[role] == "Live" && before[peer] == "Retired" && after[peer] == "Retired"
            );
            ensure!(after[role] == if healed { "Retired" } else { "Live" });
            if packets {
                for service in [role, peer] {
                    unique(
                        &rows,
                        json!({"role":service,"action":"watch-ready","response":"watching"}),
                    )?;
                }
                let ready = unique(
                    &rows,
                    json!({"role":role,"action":"before-drop","response":"watching"}),
                )?;
                let blocked = unique(&rows, json!({"phase":change,"role":role,"enabled":true}))?;
                let pos = |r: &Value| rows.iter().position(|v| std::ptr::eq(v, r)).unwrap();
                ensure!(pos(ready) < pos(blocked) && pos(blocked) < pos(before));
                if healed {
                    let restored =
                        unique(&rows, json!({"phase":change,"role":role,"enabled":false}))?;
                    let expired = unique(
                        &rows,
                        json!({"role":role,"action":"watch-expired","response":"expired-carrier-up"}),
                    )?;
                    let closed = unique(
                        &rows,
                        json!({"role":role,"action":"reconcile","response":"applied"}),
                    )?;
                    ensure!(
                        pos(restored) < pos(expired)
                            && pos(expired) < pos(closed)
                            && pos(closed) < pos(after)
                    );
                } else {
                    ensure!(!rows
                        .iter()
                        .any(|r| r["action"] == "watch-expired" || r["action"] == "reconcile"));
                }
            }
            let mut expected = vec![
                change,
                "closure-unconfirmed",
                "closure-snapshot",
                "closure-denied",
            ];
            if healed {
                expected.push(change);
            }
            expected.extend(["closure-denied", "closure-snapshot"]);
            if !healed {
                expected.push("closure-unresolved");
            }
            let sequence = rows
                .iter()
                .filter_map(|r| r["phase"].as_str())
                .filter(|s| s.starts_with("closure-") && *s != "closure-status")
                .collect::<Vec<_>>();
            ensure!(
                sequence == expected,
                "unexpected closure order {sequence:?}"
            );
            if !packets {
                unique(
                    &rows,
                    json!({"phase":"closure-link","role":role,"up":false}),
                )?;
            }
            for point in [
                "offline",
                if healed {
                    "reconnected"
                } else {
                    "still-offline"
                },
            ] {
                unique(
                    &rows,
                    json!({"phase":"closure-denied","point":point,"publication":false}),
                )?;
                unique(
                    &rows,
                    json!({"role":"beta","action":point,"response":"queries write read frame fetch refused"}),
                )?;
            }
            if healed {
                if !packets {
                    unique(&rows, json!({"phase":"closure-link","role":role,"up":true}))?;
                }
                unique(
                    &rows,
                    json!({"role":role,"action":"inhibit","response":"isolated-2"}),
                )?;
                unique(
                    &rows,
                    json!({"role":role,"action":"reconcile","response":"applied"}),
                )?;
            } else {
                unique(&rows, json!({"phase":"closure-unresolved","role":role}))?;
                ensure!(!rows
                    .iter()
                    .any(|r| r["action"] == "reconcile" || r["phase"] == "quarantine-confirmed"));
            }
            for service in [peer, role] {
                let open = service == role && !healed;
                let value = if open {
                    id.to_string()
                } else {
                    format!("{id}-retired")
                };
                unique(
                    &rows,
                    json!({"phase":"interrupted-authority","key":format!("grant/{service}/2"),"value":value}),
                )?;
                let samples = rows
                    .iter()
                    .filter(|r| {
                        r["phase"] == "guest-counters"
                            && r["stage"] == "interrupted"
                            && r["role"] == service
                    })
                    .collect::<Vec<_>>();
                ensure!(samples.len() == usize::from(!open));
                for io in samples {
                    ensure!(io["accepted"][1] == 0 && io["blocked"][1].as_u64().unwrap_or(0) >= 4);
                    if service == "storage" {
                        ensure!(io["blocked_writes"][1].as_u64().unwrap_or(0) >= 2);
                    }
                }
            }
            let hash = unique(&guest, json!({"phase":"storage-revoked"}))?["disk"]
                .as_str()
                .context("disk")?;
            unique(&guest, json!({"phase":"source-reaped"}))?;
            unique(&rows, json!({"phase":"interrupted-volume","sha256":hash}))?;
            ensure!(!guest.iter().any(|r| matches!(
                r["phase"].as_str(),
                Some("remote-grant" | "destination-writer" | "dispatch-intent" | "dispatched")
            )));
            for file in ["result.json", "guest/result.json"] {
                let result: Value = serde_json::from_reader(fs::File::open(dir.join(file))?)?;
                ensure!(
                    result["cleanup"]["children_remaining"] == 0
                        && result["cleanup"]["scratch_removed"] == true
                );
                if file == "result.json" {
                    let report = &result["evidence"];
                    ensure!(
                        result["passed"] == true
                            && report["source_sha256"] == hash
                            && report["owner"] == 2
                    );
                    ensure!(
                        report.get("active") == Some(&json!(healed.then_some(0)))
                            && report["unresolved"] == json!((!healed).then_some(role))
                    );
                } else {
                    ensure!(
                        result["passed"] == false
                            && result["error"] == "remote release interrupted"
                    );
                }
            }
        }
    }
    Ok(())
}

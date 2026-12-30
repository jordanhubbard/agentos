// SPDX-License-Identifier: BSD-2-Clause
//! Replay retained rows. These tests never start a new migration.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn proof() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec21/live-migration")
}

#[test]
fn fenced_retry_miss_does_not_mask_application_deadline() {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec29/paired-software");
    for (profile, timed) in [("default", false), ("candidate", true)] {
        let dir = tempfile::tempdir().unwrap();
        assert!(Command::new("tar")
            .arg("-xzf")
            .arg(evidence.join(format!("{profile}.tar.gz")))
            .arg("-C")
            .arg(dir.path())
            .status()
            .unwrap()
            .success());
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.args(["check-live-fence", "--"]);
        for index in 1..=3 {
            let trial = dir.path().join(format!("proof/t{index}"));
            cmd.arg(&trial).arg(trial.join("guest"));
        }
        let out = cmd.output().unwrap();
        let err = String::from_utf8(out.stderr).unwrap();
        assert!(
            !out.status.success() && err.contains("no shortened context retry"),
            "{err}"
        );
        assert_eq!(err.matches("fp-context 0, shortened 0").count(), 3, "{err}");
        assert!(!err.contains("live deadline missed"), "{err}");
        assert_eq!(
            err.matches("application deadline missed").count(),
            usize::from(!timed)
        );
        if !timed {
            assert!(
                err.contains("trial 1 application deadline missed (5114695 us"),
                "{err}"
            );
            assert!(err.contains("trial 1 retries (block-busy 3,"), "{err}");
        }
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let expected: Value =
            serde_json::from_slice(&fs::read(evidence.join(format!("{profile}.json"))).unwrap())
                .unwrap();
        assert_eq!(report, expected);
    }
}
fn replay(first: &Path) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
    cmd.env("AOS_REQUIRE_LIVE", "1")
        .args(["check-fp-series", "--"])
        .arg(first);
    for name in ["Lb", "Lc", "finala", "finalb", "finalc"] {
        cmd.arg(proof().join(name));
    }
    cmd.output().unwrap()
}
#[test]
fn local_live_series_rejects_mixed_or_truncated_journals() {
    let first = proof().join("La");
    let dir = tempfile::tempdir().unwrap();
    for file in ["result.json", "clock-start.console", "clock-finish.console"] {
        fs::copy(first.join(file), dir.path().join(file)).unwrap();
    }
    let mut raw = br#"{"event":{"bytes":262144,"phase":"reserved-events"},"us":0}
"#
    .to_vec();
    raw.extend(fs::read(first.join("events.jsonl")).unwrap());
    assert_eq!(raw.pop(), Some(b'\n'));
    assert!(raw.len() < 262143);
    for (size, reason) in [
        (262143, "invalid event reservation"),
        (262144, "mixed event file modes"),
    ] {
        raw.resize(size - 1, b' ');
        raw.push(b'\n');
        fs::write(dir.path().join("events.jsonl"), &raw).unwrap();
        let out = replay(dir.path());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success() && error.contains(reason), "{error}");
        raw.pop();
    }
}

#[test]
fn live_limits_and_raw_records() {
    let first = proof().join("La");
    let o = replay(&first);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let report: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(report["retry_coverage"], true);
    assert_eq!(report["trials"].as_array().unwrap().len(), 6);
    let dir = tempfile::tempdir().unwrap();
    for file in ["result.json", "clock-start.console", "clock-finish.console"] {
        fs::copy(first.join(file), dir.path().join(file)).unwrap();
    }
    let raw = fs::read_to_string(first.join("events.jsonl")).unwrap();
    for (phase, reason) in [
        ("timer-start", "missing timer-start"),
        ("replica-update", "online disk passes"),
        ("live-start", "missing live-start"),
    ] {
        let removed = raw
            .lines()
            .filter(|line| serde_json::from_str::<Value>(line).unwrap()["event"]["phase"] != phase)
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(dir.path().join("events.jsonl"), removed).unwrap();
        let bad = replay(dir.path());
        assert!(!bad.status.success() && String::from_utf8_lossy(&bad.stderr).contains(reason));
    }
    fs::write(dir.path().join("events.jsonl"), raw).unwrap();
    fs::copy(
        proof().join("Lb/clock-start.console"),
        dir.path().join("clock-start.console"),
    )
    .unwrap();
    let bad = replay(dir.path());
    assert!(
        !bad.status.success()
            && String::from_utf8_lossy(&bad.stderr).contains("different raw clock")
    );
}

#[test]
fn live_faults_stop_at_the_expected_boundary() {
    for name in ["limitB", "lossB", "damage466"] {
        let dir = proof().join(name);
        let result: Value =
            serde_json::from_slice(&fs::read(dir.join("result.json")).unwrap()).unwrap();
        let events: Vec<Value> = fs::read_to_string(dir.join("events.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
            .collect();
        let has = |p: &str| events.iter().any(|e| e["phase"] == p);
        assert!(has("live-start") && !has("dispatched") && !has("application-receipt"));
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        assert_eq!(result["cleanup"]["scratch_removed"], true);
        assert_eq!(result["passed"], name != "damage466");
        assert_eq!(has("commit"), name == "lossB");
        assert_eq!(has("destination-writer"), name == "lossB");
        let e = &result["evidence"];
        match name {
            "limitB" => {
                assert!(has("replica-cancelled") && !has("fp-cut") && has("fp-source-resumed"));
                assert_eq!(e["source_survived"], true);
                assert_eq!(e["refresh_limit_exceeded"], true);
            }
            "lossB" => {
                assert!(has("source-reaped") && has("dispatch-intent"));
                assert_eq!(e["activated"], false);
                assert_eq!(e["committed_owner"], "target-2");
            }
            _ => {
                assert!(
                    has("planned-damaged")
                        && events.iter().any(|e| e["phase"] == "receiver-scan-rejected"
                            && e["owner"] == "staged-1"
                            && e["reaped"] == true)
                );
            }
        }
    }
}

fn repair_proof() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/live-repair")
}

#[test]
fn live_repair_replays_fences_and_reports_a_real_deadline_miss() {
    let root = repair_proof();
    let replay = |first: &Path| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(first)
            .arg(root.join("fast2"))
            .arg(root.join("fast3"))
            .output()
            .unwrap()
    };
    let first = root.join("fast1");
    let trial = replay(&first);
    assert!(!trial.status.success());
    assert!(String::from_utf8_lossy(&trial.stderr).contains("application deadline missed"));
    let report: Value = serde_json::from_slice(&trial.stdout).unwrap();
    assert_eq!(report["functional"], true);
    assert_eq!(report["all_callbacks_under_limit"], false);
    assert_eq!(report["retry_coverage"], true);
    for row in report["trials"].as_array().unwrap() {
        assert_eq!(row["atomic_readback"], true);
        assert_eq!(row["repair"]["bytes"], 512 << 20);
        assert!(row["rescue_times"]["overlap_min_us"].as_u64().unwrap() > 0);
    }
    let temp = tempfile::tempdir().unwrap();
    for file in ["result.json", "clock-start.console", "clock-finish.console"] {
        fs::copy(first.join(file), temp.path().join(file)).unwrap();
    }
    let log = fs::read_to_string(first.join("events.jsonl")).unwrap();
    for target in [
        "txn-12",
        "txn-13",
        "txn-14",
        "txn-15",
        "receiver-mismatch",
        "receiver-repaired",
        "rescue-ready",
    ] {
        let altered = log
            .lines()
            .filter(|l| {
                let entry: Value = serde_json::from_str(l).unwrap();
                entry["event"]["transaction"] != target && entry["event"]["phase"] != target
            })
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(temp.path().join("events.jsonl"), altered + "\n").unwrap();
        let rejected = replay(temp.path());
        assert!(
            !rejected.status.success() && rejected.stdout.is_empty(),
            "{target}"
        );
    }
}

#[test]
fn damaged_rescue_or_failed_retry_keeps_staged_owner() {
    for name in [
        "fast-repair-bad",
        "fast-repair-repeat",
        "final-repair-bad",
        "final-repair-repeat",
        "share-repair-bad",
        "share-repair-repeat",
        "single40-repair-bad",
        "single40-repair-repeat",
        "single40-planned-parallel-damage",
        "ring475-repair-bad",
        "ring475-repair-repeat",
        "ring475-planned-parallel-damage",
    ] {
        let dir = repair_proof().join(name);
        let result: Value =
            serde_json::from_slice(&fs::read(dir.join("result.json")).unwrap()).unwrap();
        assert_eq!(result["passed"], false);
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        assert_eq!(result["cleanup"]["scratch_removed"], true);
        let events: Vec<_> = fs::read_to_string(dir.join("events.jsonl"))
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap()["event"].clone())
            .collect();
        let unprotected = name.ends_with("parallel-damage");
        if unprotected {
            assert!(events.iter().any(|e| e["phase"] == "planned-damaged"));
            assert!(events.iter().all(|e| e["phase"] != "rescue-ready"));
        } else {
            assert!(events.iter().any(|e| e["phase"] == "receiver-mismatch"));
        }
        assert!(events.iter().any(|e| e["phase"] == "receiver-scan-rejected"
            && e["owner"] == "staged-1"
            && e["reaped"] == true));
        assert!(!events.iter().any(|e| matches!(
            e["phase"].as_str(),
            Some(
                "receiver-repaired"
                    | "commit"
                    | "destination-writer"
                    | "destination-granted"
                    | "dispatch-intent"
                    | "dispatched"
                    | "application-receipt"
            )
        ) || (e["to"] == "target-2" && e["result"] == "SUCCESS")));
        if name.ends_with("bad") {
            assert!(events.iter().any(|e| e["phase"] == "rescue-invalid"));
        } else {
            let mode = if unprotected {
                "planned-parallel"
            } else {
                "damage"
            };
            assert!(events.iter().any(|e| e["phase"] == "receiver-scan"
                && e["mode"] == mode
                && e["sha256"] != e["expected"]));
        }
    }
}

#[test]
fn live_period_trials_must_remain_separate() {
    let root = repair_proof();
    let replay = |third: &str| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(root.join("ten475-1"))
            .arg(root.join("ten475-2"))
            .arg(root.join(third))
            .output()
            .unwrap()
    };
    let report = replay("ten475-3");
    assert!(!report.status.success());
    assert!(String::from_utf8_lossy(&report.stderr).contains("application deadline missed"));
    let rows: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(rows["functional"], true);
    assert_eq!(rows["retry_coverage"], true);
    let trials = rows["trials"].as_array().unwrap();
    assert_eq!(trials.len(), 3);
    assert!(trials
        .iter()
        .all(|row| row["receiver_period"] == "seven-refill-10ms"));
    let mixed = replay("final475-3");
    assert!(!mixed.status.success() && mixed.stdout.is_empty());
    assert!(String::from_utf8_lossy(&mixed.stderr).contains("mixed scheduling periods"));
}

#[test]
fn clean_protected_series_keeps_independent_scans() {
    let root = repair_proof();
    let run = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .env("AOS_REQUIRE_LIVE", "1")
        .args(["check-fp-series", "--"])
        .args((1..=3).map(|i| root.join(format!("clean475-{i}"))))
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    assert_eq!(report["retry_coverage"], true);
    assert_eq!(report["all_callbacks_under_limit"], true);
    for r in report["trials"].as_array().unwrap() {
        assert_eq!(r["receiver_period"], "seven-refill");
        assert_eq!(r["receiver_scan"]["mode"], "protected");
        assert!(r.get("repair").is_none());
        assert_eq!(r["atomic_readback"], true);
        assert!(r["planned_scan"]["overlap_min_us"].as_u64().unwrap() > 0);
    }
}

#[test]
fn split_reservation_requires_both_serial_markers() {
    let root = repair_proof();
    let first = root.join("share475-1");
    let trial = |dir: &Path| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(dir)
            .arg(root.join("share475-2"))
            .arg(root.join("share475-3"))
            .output()
            .unwrap()
    };
    let baseline = trial(&first);
    assert!(!baseline.status.success());
    let report: Value = serde_json::from_slice(&baseline.stdout).unwrap();
    assert_eq!(report["functional"], true);
    assert_eq!(report["all_callbacks_under_limit"], false);
    assert_eq!(report["retry_coverage"], false);
    let tmp = tempfile::tempdir().unwrap();
    for file in [
        "result.json",
        "events.jsonl",
        "clock-start.console",
        "clock-finish.console",
    ] {
        fs::copy(first.join(file), tmp.path().join(file)).unwrap();
    }
    let serial = fs::read_to_string(first.join("target.serial")).unwrap();
    for altered in [
        None,
        Some(serial.replace("only 1000/", "only 2500/")),
        Some(serial.replace("56 40000/", "56 25000/")),
        Some(serial.repeat(2)),
    ] {
        if let Some(bytes) = altered {
            fs::write(tmp.path().join("target.serial"), bytes).unwrap();
        }
        let rejected = trial(tmp.path());
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert!(String::from_utf8_lossy(&rejected.stderr).contains("receiver"));
    }
}

#[test]
fn live_cpu_windows_require_raw_samples_and_consistent_instrumentation() {
    let root = repair_proof();
    let sampled = root.join("frame40-1");
    let check = |first: &Path, reason: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(first)
            .arg(root.join("p40-2"))
            .arg(root.join("p40-3"))
            .output()
            .unwrap();
        assert!(!result.status.success() && result.stdout.is_empty());
        let message = String::from_utf8_lossy(&result.stderr);
        assert!(message.contains(reason), "{message}");
    };
    // A complete first trial must reach cross-trial comparison.
    check(&sampled, "mixed receiver CPU sampling");
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for file in [
        "result.json",
        "events.jsonl",
        "target.serial",
        "clock-start.console",
        "clock-finish.console",
    ] {
        fs::copy(sampled.join(file), dir.join(file)).unwrap();
    }
    check(dir, "receiver CPU replay");
    fs::copy(
        sampled.join("receiver-cpu.json"),
        dir.join("receiver-cpu.json"),
    )
    .unwrap();
    let result = dir.join("result.json");
    let mut row: Value = serde_json::from_slice(&fs::read(&result).unwrap()).unwrap();
    row["evidence"]["receiver_cpu"]["submit_callback"]["cpu_ns"] = Value::Null;
    fs::write(&result, row.to_string()).unwrap();
    check(dir, "receiver CPU windows changed");
    row["evidence"]
        .as_object_mut()
        .unwrap()
        .remove("receiver_cpu");
    fs::write(&result, row.to_string()).unwrap();
    check(dir, "unreported receiver CPU trace");
}

#[test]
fn reject_mixed_or_ambiguous_live_launches() {
    let root = repair_proof();
    let first = root.join("p40-1");
    let tmp = tempfile::tempdir().unwrap();
    for file in [
        "result.json",
        "target.serial",
        "clock-start.console",
        "clock-finish.console",
    ] {
        fs::copy(first.join(file), tmp.path().join(file)).unwrap();
    }
    let mut events: Vec<Value> = fs::read_to_string(first.join("events.jsonl"))
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    for (role, mode, reason) in [
        ("source", "tcg,thread=single", "unexpected source TCG mode"),
        ("source", "kvm", "unexpected source accelerator"),
        (
            "source",
            "tcg\" \"-accel\" \"tcg",
            "ambiguous source accelerator",
        ),
        (
            "target",
            "tcg,thread=single",
            "mixed live receiver accelerators",
        ),
        ("target", "kvm", "unexpected target accelerator"),
        (
            "target",
            "tcg\" \"-accel\" \"tcg",
            "ambiguous target accelerator",
        ),
    ] {
        let at = events
            .iter()
            .position(|v| v["event"]["launch"] == role)
            .unwrap();
        let original = events[at]["event"]["command"].as_str().unwrap().to_owned();
        events[at]["event"]["command"] =
            Value::String(original.replacen("\"tcg\"", &format!("\"{mode}\""), 1));
        fs::write(
            tmp.path().join("events.jsonl"),
            events
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        )
        .unwrap();
        events[at]["event"]["command"] = Value::String(original);
        let output = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(tmp.path())
            .arg(root.join("p40-2"))
            .arg(root.join("p40-3"))
            .output()
            .unwrap();
        let message = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success() && output.stdout.is_empty() && message.contains(reason),
            "{message}"
        );
    }
}

#[test]
fn live_receive_stage_times_bind_to_their_service_logs() {
    let root = repair_proof();
    let first = root.join("rxpath-1");
    let trial = |dir: &Path| {
        Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(dir)
            .arg(root.join("rxpath-2"))
            .arg(root.join("rxpath-3"))
            .output()
            .unwrap()
    };
    let original = trial(&first);
    let report: Value = serde_json::from_slice(&original.stdout).unwrap();
    let row = &report["trials"][0];
    assert_eq!(row["receiver_period"], "seven-path");
    let path = &row["receiver_path"];
    assert_eq!(
        path["activation_to_driver_us"].as_u64().unwrap()
            + path["driver_to_queue_us"].as_u64().unwrap()
            + path["queue_to_vmm_us"].as_u64().unwrap(),
        row["live"]["vmm_queues"]["first_rx_us"]
    );
    let tmp = tempfile::tempdir().unwrap();
    for file in [
        "result.json",
        "events.jsonl",
        "receiver-cpu.json",
        "clock-start.console",
        "clock-finish.console",
    ] {
        fs::copy(first.join(file), tmp.path().join(file)).unwrap();
    }
    let serial = fs::read_to_string(first.join("target.serial")).unwrap();
    let stamp = format!("rx-clock={:016x}", path["driver_ticks"].as_u64().unwrap());
    for altered in [
        serial.replace(&stamp, ""),
        serial.replace(
            &stamp,
            &format!(
                "rx-clock={:016x}",
                path["driver_ticks"].as_u64().unwrap() + 1
            ),
        ),
    ] {
        fs::write(tmp.path().join("target.serial"), altered).unwrap();
        let rejected = trial(tmp.path());
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        let why = String::from_utf8_lossy(&rejected.stderr);
        assert!(
            why.contains("receiver clock") || why.contains("receiver path changed"),
            "{why}"
        );
    }
}

#[test]
fn live_repair_requires_consistent_measured_boot_arguments() {
    let root = repair_proof();
    let first = root.join("sync475-1");
    let reject = |dir: &Path, reason: &str| {
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .arg(dir)
            .arg(root.join("net20-1"))
            .arg(root.join("net20-2"))
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            !result.status.success() && result.stdout.is_empty() && error.contains(reason),
            "{error}"
        );
    };
    reject(&first, "mixed live Buildroot startup modes");
    let tmp = tempfile::tempdir().unwrap();
    for entry in fs::read_dir(&first).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), tmp.path().join(entry.file_name())).unwrap();
    }
    let log = tmp.path().join("events.jsonl");
    let raw = fs::read_to_string(&log).unwrap();
    fs::write(&log, raw.replace("initramfs_async=0", "initramfs_async=1")).unwrap();
    reject(tmp.path(), "unexpected live Buildroot startup");
    fs::write(&log, raw.replace("source-bootargs", "missing-bootargs")).unwrap();
    reject(tmp.path(), "missing source-bootargs");
}

#[test]
fn committed_loss_distinguishes_pregrant_recovery_from_dispatch() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/live-cold");
    for name in ["restart", "intent", "damage"] {
        let dir = root.join(name);
        let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
        let result: Value = serde_json::from_str(&read("result.json")).unwrap();
        let events: Vec<Value> = read("events.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].clone())
            .collect();
        let phase = |p: &str| events.iter().position(|e| e["phase"] == p).unwrap();
        let has = |p: &str| events.iter().any(|e| e["phase"] == p);
        assert!(phase("live-start") < phase("source-reaped"));
        assert!(phase("source-reaped") < phase("commit"));
        assert!(!has("dispatched") && !has("application-receipt"));
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        assert_eq!(result["cleanup"]["scratch_removed"], true);
        assert_eq!(result["passed"], name != "damage");
        let evidence = &result["evidence"];
        assert!(evidence.get("live_migration").is_none());
        let attempts: Vec<_> = events.iter().filter(|e| e["to"] == "recovered-3").collect();
        if name == "intent" {
            assert!(phase("commit") < phase("destination-writer"));
            assert!(phase("destination-writer") < phase("dispatch-intent"));
            assert!(phase("dispatch-intent") < phase("post-intent-cold-refused"));
            assert_eq!(attempts.len(), 1);
            assert_eq!(attempts[0]["result"], "FAILURE");
            assert_eq!(evidence["committed_owner"], "target-2");
            assert!(!has("recovery-stage"));
            continue;
        }
        assert!(!has("destination-writer") && !has("dispatch-intent"));
        assert!(phase("commit") < phase("pre-grant-loss"));
        let loss = &events[phase("pre-grant-loss")];
        assert_eq!(loss["running_writers"], 0);
        assert_eq!(loss["cut"], events[phase("commit")]["cut"]);
        if name == "damage" {
            assert!(phase("pre-grant-loss") < phase("pre-grant-disk-damaged"));
            assert!(attempts.is_empty() && !has("recovery-stage"));
            assert_eq!(result["error"], "corrupt recovery stage or changed origin");
            continue;
        }
        assert!(phase("pre-grant-loss") < phase("recovery-stage"));
        assert!(phase("recovery-stage") < phase("cold-readback"));
        assert!(phase("cold-readback") < phase("cold-released"));
        assert_eq!(
            attempts
                .iter()
                .map(|a| a["result"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["FAILURE", "SUCCESS", "FAILURE"]
        );
        let tx = |a: &Value| read(&format!("{}.in", a["transaction"].as_str().unwrap()));
        let guard = tx(attempts[1]);
        assert_eq!(guard, tx(attempts[2]));
        let id = evidence["instance"].as_str().unwrap();
        let cut = loss["cut"].as_str().unwrap();
        for line in [
            format!("value(\"fence/{id}/source-1\") = \"nbd-v1-{cut}\""),
            format!("value(\"fence/{id}/storage-1\") = \"{cut}\""),
            format!("version(\"activation/{id}/target-2\") = \"0\""),
            format!("version(\"fence/{id}/destination-2\") = \"0\""),
        ] {
            assert!(guard.lines().any(|v| v == line));
        }
        let recovery = &evidence["recovery"];
        assert_eq!(evidence["live_fault"], "cold");
        assert_eq!(evidence["volatile_state_preserved_after_loss"], false);
        assert_eq!(recovery["epoch"], 3);
        assert_eq!(recovery["cut_disk"], loss["disk_sha256"]);
        assert_eq!(recovery["durable_disk"], loss["disk_sha256"]);
        assert_ne!(recovery["recovered_disk"], loss["disk_sha256"]);
        assert!(recovery["loss_to_service_ms"].as_u64().unwrap() < 120_000);
        let proof = &events[phase("cold-readback")];
        assert_eq!(
            proof["last_index"].as_u64().unwrap() + 1,
            loss["source_records"].as_u64().unwrap()
        );
        assert!(read("cold-readback.console").contains(proof["payload_sha256"].as_str().unwrap()));
        assert!(read("recovered.console")
            .lines()
            .any(|l| l == format!("durable-{id}")));
        assert_eq!(evidence["released"], true);
    }
}

#[test]
fn granted_receiver_loss_fences_both_sides_of_dispatch_intent() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24");
    for (name, fault) in [
        ("grant/grant", "grant-loss"),
        ("grant/intent", "loss"),
        ("dispatch-rewrite/grant-rewrite", "grant-rewrite"),
    ] {
        let read = |file: &str| fs::read_to_string(root.join(name).join(file)).unwrap();
        let result: Value = serde_json::from_str(&read("result.json")).unwrap();
        let events: Vec<Value> = read("events.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].clone())
            .collect();
        let index = |field: &str, value: &str| {
            let indices: Vec<_> = events
                .iter()
                .enumerate()
                .filter_map(|(i, e)| (e[field] == value).then_some(i))
                .collect();
            assert_eq!(indices.len(), 1, "{field} {value}");
            indices[0]
        };
        let phase = |value: &str| index("phase", value);
        assert_eq!(result["passed"], true);
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        assert_eq!(result["cleanup"]["scratch_removed"], true);
        let receipt = &result["evidence"];
        assert_eq!(receipt["committed_owner"], "target-2");
        assert_eq!(receipt["activated"], false);
        assert_eq!(receipt["running_writers"], 0);
        assert_eq!(receipt["grant_revoked"], true);
        assert_eq!(receipt["live_fault"], fault);
        assert!(receipt.get("live_migration").is_none());
        let granted = phase("destination-writer");
        let lost = phase("granted-loss");
        let revoked = phase("destination-revoked");
        let refused = index("to", "recovered-3");
        let end = phase(if fault != "loss" {
            "granted-cold-refused"
        } else {
            "post-intent-cold-refused"
        });
        assert!(phase("source-reaped") < phase("commit") && phase("commit") < granted);
        assert!(granted < lost && lost < revoked && revoked < refused && refused < end);
        assert!(events.iter().all(|e| !matches!(
            e["phase"].as_str(),
            Some("dispatched" | "application-receipt" | "recovery-stage" | "cold-http")
        )));
        let pid = events[granted]["pid"].as_u64().unwrap();
        let cut = events[granted]["cut"].as_str().unwrap();
        assert!(pid > 0 && cut.len() == 64);
        assert_eq!(events[lost]["pid"], pid);
        assert_eq!(events[lost]["cut"], cut);
        assert_eq!(events[lost]["paused"], true);
        assert_eq!(events[lost]["nic_idle"], true);
        let revoke = &events[revoked];
        assert_eq!(revoke["pid"], pid);
        assert_eq!(revoke["writes"], 0);
        assert!(revoke["first"].as_u64().unwrap() > 0);
        assert_eq!(revoke["first"], revoke["total"]);
        assert_eq!(
            read("destination-retained.log").trim(),
            "retained write flush read reconnect denied"
        );
        for side in [&events[revoked..refused], &events[refused + 1..end]] {
            assert!(side
                .iter()
                .any(|e| e["to"] == "rollback-1" && e["result"] == "FAILURE"));
        }
        assert_eq!(
            revoke["denied"],
            serde_json::json!(["write", "flush", "read", "reconnect"])
        );
        assert_eq!(events[end]["disk"], revoke["disk"]);
        assert_eq!(events[end]["cut"], cut);
        assert_eq!(events[refused]["result"], "FAILURE");
        if fault == "loss" {
            assert!(granted < phase("dispatch-intent") && phase("dispatch-intent") < lost);
            continue;
        }
        assert!(events
            .iter()
            .all(|e| e["phase"] != "dispatch-intent" && e["to"] != "dispatch"));
        let probe = index("to", "grant-only");
        assert!(revoked < probe && probe < refused);
        let id = events[probe]["instance"].as_str().unwrap();
        let grant = format!("fence/{id}/destination-2");
        if fault == "grant-rewrite" {
            assert_eq!(receipt["rewrite_refused"], true);
            let rewrite = index("to", "rewrite-grant");
            let old = index("to", "value-only-probe");
            let new = index("to", "dispatch-probe");
            let denied = phase("rewritten-grant-refused");
            assert!(
                granted < rewrite && rewrite < old && old < new && new < denied && denied < lost
            );
            assert_eq!(events[denied]["pid"], pid);
            assert_eq!(events[denied]["cut"], cut);
            let txn = |i: usize, expected: &str| {
                assert_eq!(events[i]["instance"], id);
                assert_eq!(events[i]["result"], expected);
                let label = events[i]["transaction"].as_str().unwrap();
                assert_eq!(read(&format!("{label}.log")).lines().next(), Some(expected));
                read(&format!("{label}.in"))
            };
            let write = txn(rewrite, "SUCCESS");
            let legacy = txn(old, "SUCCESS");
            let checked = txn(new, "FAILURE");
            let retire = txn(probe, "FAILURE");
            let version = format!("version(\"{grant}\") = \"1\"");
            let value = format!("value(\"{grant}\") = \"{pid}-{cut}\"");
            for input in [&checked, &retire] {
                let guard = input.split_once("\n\n").unwrap().0;
                for condition in [
                    version.clone(),
                    value.clone(),
                    format!("value(\"fence/{id}/source-1\") = \"nbd-v1-{cut}\""),
                    format!("value(\"fence/{id}/storage-1\") = \"{cut}\""),
                    format!("version(\"activation/{id}/target-2\") = \"0\""),
                ] {
                    assert!(guard.lines().any(|line| line == condition));
                }
            }
            assert!(legacy.contains(&value) && !legacy.contains(&version));
            assert_eq!(
                checked.replacen("get owner", &format!("put {grant} {pid}-{cut}"), 1),
                write
            );
            continue;
        }
        assert_eq!(events[probe]["result"], "SUCCESS");
        for (file, outcome) in [("present.log", "SUCCESS"), ("takeover.log", "FAILURE")] {
            assert_eq!(
                read(file).trim(),
                format!("{outcome}\n\nowner\n{id}-target-2")
            );
        }
        let positive = read("present.in");
        let negative = read("takeover.in");
        let guard = positive.split_once("\n\n").unwrap().0;
        let present = format!("value(\"{grant}\") = \"{pid}-{cut}\"");
        assert!(guard.contains(&present));
        assert!(guard.contains(&format!("version(\"activation/{id}/target-2\") = \"0\"")));
        assert_eq!(
            guard.replace(&present, &format!("version(\"{grant}\") = \"0\"")),
            negative.split_once("\n\n").unwrap().0
        );
        assert!(negative.contains(&format!("put owner {id}-recovered-3")));
    }
}

#[test]
fn revoked_paused_grant_requires_a_single_retirement_and_verified_cold_disk() {
    use sha2::{Digest, Sha256};
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/grant-recovery");
    for case in [
        "recover",
        "grant-damage",
        "recheck-grant-cold",
        "recheck-grant-damage",
        "resume-guard",
        "reject-damage",
    ] {
        let cancel = matches!(case, "resume-guard" | "reject-damage");
        let dir = if cancel {
            root.with_file_name("intent-cancel").join(case)
        } else {
            root.join(case)
        };
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        let result: Value = serde_json::from_str(&read("result.json")).unwrap();
        let events: Vec<Value> = read("events.jsonl")
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].take())
            .collect();
        let unique = |field: &str, value: &str| {
            let mut rows = events.iter().enumerate().filter(|(_, e)| e[field] == value);
            let (i, _) = rows.next().unwrap_or_else(|| panic!("missing {value}"));
            assert!(rows.next().is_none(), "duplicate {value}");
            i
        };
        let phase = |s: &str| unique("phase", s);
        let tx = |n: usize| {
            let stem = format!("txn-{n}");
            let event = &events[unique("transaction", &stem)];
            let log = read(&format!("{stem}.log"));
            assert_eq!(event["result"], log.lines().next().unwrap());
            read(&format!("{stem}.in"))
        };
        let ready = &events[phase("retirement-ready")];
        let pid = ready["pid"].as_u64().unwrap();
        let disk = ready["disk_sha256"].as_str().unwrap();
        let cut = ready["cut"].as_str().unwrap();
        let count = ready["source_records"].as_u64().unwrap();
        assert!(pid > 0 && (1..64).contains(&count));
        assert_eq!(ready["running_writers"], 0);
        let order = [
            "source-reaped",
            "commit",
            "destination-writer",
            "granted-loss",
            "destination-revoked",
            "retirement-ready",
        ]
        .map(phase);
        assert!(order.windows(2).all(|w| w[0] < w[1]));
        for index in [order[2], order[3], order[4]] {
            assert_eq!(events[index]["pid"], pid);
        }
        let lost = &events[order[3]];
        assert_eq!(lost["cut"], cut);
        assert_eq!(lost["paused"], true);
        assert_eq!(lost["nic_idle"], true);
        let revoked = &events[order[4]];
        assert_eq!(revoked["writes"], 0);
        assert_eq!(revoked["disk"], disk);
        assert_eq!(revoked["total"], count);
        assert_eq!(
            read("destination-retained.log").trim(),
            "retained write flush read reconnect denied"
        );
        assert!(!read("provider-destination.log")
            .lines()
            .any(|l| l.starts_with("synced ")));
        assert!(events.iter().all(|e| !matches!(
            e["phase"].as_str(),
            Some("dispatched" | "application-receipt")
        )));
        let id = events[unique("to", "grant-only")]["instance"]
            .as_str()
            .unwrap();
        let denied = format!("FAILURE\n\nowner\n{id}-target-2");
        let check = 19 + usize::from(cancel);
        let outcome = if cancel { "FAILURE" } else { "SUCCESS" };
        assert_eq!(
            read(&format!("txn-{check}.log")).trim(),
            format!("{outcome}\n\nowner\n{id}-target-2")
        );
        assert_eq!(read(&format!("txn-{}.log", check + 1)).trim(), denied);
        let present = tx(check);
        let guard = present.split_once("\n\n").unwrap().0;
        let key = format!("fence/{id}/destination-2");
        let grant = format!("value(\"{key}\") = \"{pid}-{cut}\"");
        assert!(guard.contains(&grant));
        assert_eq!(
            tx(check + 1).split_once("\n\n").unwrap().0,
            guard.replace(&grant, &format!("version(\"{key}\") = \"0\""))
        );
        for key in [
            "activation/{id}/target-2",
            "fence/{id}/retired-2",
            "fence/{id}/target-2",
            "audit/{id}/recovered-3",
        ] {
            assert!(guard.contains(&format!("version(\"{}\") = \"0\"", key.replace("{id}", id))));
        }
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        if cancel {
            let intent = phase("dispatch-intent");
            assert!(order[2] < intent && intent < order[3]);
            assert_eq!(events[intent]["pid"], pid);
            assert_eq!(events[intent]["cut"], cut);
            assert!(tx(18).contains(&format!("\nput activation/{id}/target-2 {pid}-{cut}\n")));
            assert_eq!(read("txn-18.log").trim(), "SUCCESS\n\nOK");
        }
        if case.ends_with("-damage") {
            assert_eq!(result["passed"], false);
            assert!(result["error"]
                .as_str()
                .unwrap()
                .contains("corrupt recovery stage or changed origin"));
            assert!(phase("retirement-disk-damaged") > order[5]);
            assert!(!events.iter().any(|e| e["phase"] == "recovery-stage"
                || e["phase"] == "cold-readback"
                || (e["to"] == "recovered-3" && e["result"] == "SUCCESS")));
            continue;
        }
        let mut other = cut.to_owned();
        other.replace_range(..1, if cut.starts_with('0') { "1" } else { "0" });
        let mut exact = present.clone();
        let mut suffix = String::new();
        let mut success = "SUCCESS\n\nOK\n\nOK\n\nOK\n\nOK".to_owned();
        if cancel {
            let activation = format!("activation/{id}/target-2");
            let identity = format!("value(\"{activation}\") = \"{pid}-{cut}\"");
            exact = present.replace(&format!("version(\"{activation}\") = \"0\""),
                &format!("{identity}\nversion(\"{activation}\") = \"1\"\nversion(\"{key}\") = \"1\"\nversion(\"fence/{id}/cancelled-2\") = \"0\""));
            assert_eq!(
                tx(23),
                exact.replace(
                    &identity,
                    &identity.replace(&format!("{pid}-"), &format!("{}-", pid ^ 1))
                )
            );
            assert_eq!(read("txn-23.log").trim(), denied);
            suffix = format!("\nput fence/{id}/cancelled-2 {pid}-{cut}");
            success.push_str("\n\nOK");
        }
        let admit = if cancel { 26 } else { 24 };
        assert_eq!(
            tx(admit - 2),
            exact.replace(
                &grant,
                &grant.replace(&format!("{pid}-"), &format!("{}-", pid ^ 1))
            )
        );
        assert_eq!(tx(admit - 1), exact.replace(cut, &other));
        for n in [admit - 2, admit - 1] {
            assert_eq!(read(&format!("txn-{n}.log")).trim(), denied);
        }
        let guard = exact.split_once("\n\n").unwrap().0;
        let takeover = tx(admit);
        assert_eq!(takeover, tx(admit + 1));
        assert_eq!(takeover.trim(),format!("{guard}\n\nput fence/{id}/retired-2 {cut}\nput fence/{id}/target-2 {disk}\nput owner {id}-recovered-3\nput audit/{id}/recovered-3 target-2{suffix}\n\nget owner"));
        assert_eq!(read(&format!("txn-{admit}.log")).trim(), success);
        assert_eq!(
            read(&format!("txn-{}.log", admit + 1)).trim(),
            format!("FAILURE\n\nowner\n{id}-recovered-3")
        );
        let indices = [
            order[5],
            phase("recovery-stage"),
            unique("transaction", &format!("txn-{admit}")),
            unique("transaction", &format!("txn-{}", admit + 1)),
            phase("cold-readback"),
            unique("transaction", &format!("txn-{}", admit + 2)),
            phase("cold-released"),
        ];
        assert!(indices.windows(2).all(|w| w[0] < w[1]));
        assert!(tx(admit + 2).contains(&format!("del owner\nput audit/{id}/released recovered-3")));
        assert!(read(&format!("txn-{}.log", admit + 2)).starts_with("SUCCESS\n"));
        let mut sectors = vec![0; 512 * count as usize];
        for (i, sector) in sectors.chunks_exact_mut(512).enumerate() {
            let line = format!("{id}-{i}\n");
            sector[..line.len()].copy_from_slice(line.as_bytes());
        }
        let hash = format!("{:x}", Sha256::digest(sectors));
        assert_eq!(events[indices[4]]["payload_sha256"], hash);
        assert!(read("cold-readback.console")
            .lines()
            .any(|l| l == format!("{hash}  -")));
        let proof = read("recovered.console");
        assert!(proof.lines().any(|l| l == format!("durable-{id}")));
        assert!(proof.contains("3 packets transmitted, 3 packets received, 0% packet loss"));
        assert_eq!(result["passed"], true);
        let evidence = &result["evidence"];
        if cancel {
            assert_eq!(evidence["live_fault"], "intent-cold");
            assert_eq!(evidence["dispatch_cancelled"], true);
        } else {
            assert_eq!(evidence["live_fault"], "grant-cold");
        }
        assert_eq!(evidence["volatile_state_preserved_after_loss"], false);
        assert_eq!(evidence["grant_revoked"], true);
        assert_eq!(evidence["activated"], false);
        assert_eq!(evidence["released"], true);
        let recovery = &evidence["recovery"];
        assert_eq!(recovery["epoch"], 3);
        assert_eq!(recovery["network"], "fresh");
        assert_eq!(recovery["durable_disk"], disk);
        assert_ne!(recovery["recovered_disk"], disk);
        assert!(recovery["loss_to_service_ms"].as_u64().unwrap() < 120000);
    }
}

#[test]
fn published_dispatch_intent_fails_retirement_even_after_storage_revocation() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/grant-recovery/recheck-loss");
    let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
    let result: Value = serde_json::from_str(&read("result.json")).unwrap();
    let events: Vec<Value> = read("events.jsonl")
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap()["event"].take())
        .collect();
    let index = |key: &str, val: &str| events.iter().position(|e| e[key] == val).unwrap();
    let dispatch = index("phase", "dispatch-intent");
    let revoked = index("phase", "destination-revoked");
    let checked = index("to", "grant-only");
    assert!(
        dispatch < revoked
            && revoked < checked
            && checked < index("phase", "post-intent-cold-refused")
    );
    let id = result["evidence"]["instance"].as_str().unwrap();
    let pid = events[dispatch]["pid"].as_u64().unwrap();
    let cut = events[dispatch]["cut"].as_str().unwrap();
    let activation = format!("activation/{id}/target-2");
    let present = format!("value(\"fence/{id}/destination-2\") = \"{pid}-{cut}\"");
    let absent = format!("version(\"{activation}\") = \"0\"");
    let published = read("txn-18.in");
    assert!(published.contains(&format!("put {activation} {pid}-{cut}\n")));
    assert!(read("txn-18.log").starts_with("SUCCESS\n"));
    let probe = read("txn-20.in");
    for body in [published, probe] {
        let guard = body.split_once("\n\n").unwrap().0;
        assert!(guard.contains(&present) && guard.contains(&absent));
    }
    assert_eq!(
        read("txn-20.log").trim(),
        format!("FAILURE\n\nowner\n{id}-target-2")
    );
    assert_eq!(events[checked]["result"], "FAILURE");
    assert_eq!(events[revoked]["writes"], 0);
    assert_eq!(result["passed"], true);
    assert_eq!(result["evidence"]["committed_owner"], "target-2");
    assert_eq!(result["evidence"]["running_writers"], 0);
    assert!(!events.iter().any(|e| e["phase"] == "recovery-stage"));
}

#[test]
fn local_live_callback_campaign() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/callback511");
    let mut seen = std::collections::BTreeSet::new();
    for (id, missed) in [
        ("perf", Some((0, 5_252_757))),
        ("cpu", Some((2, 6_266_036))),
        ("four", Some((1, 5_651_771))),
        ("smt", None),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .env("AOS_REQUIRE_LIVE", "1")
            .args(["check-fp-series", "--"])
            .args((1..=3).map(|i| root.join(format!("{id}{i}"))))
            .output()
            .unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        let report: Value =
            serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{id}: {e} {error}"));
        let saved = fs::read_to_string(root.join(format!("{id}.check"))).unwrap();
        let original: Value =
            serde_json::from_str(saved.lines().find(|s| s.starts_with('{')).unwrap()).unwrap();
        assert_eq!(report, original);
        assert_eq!(report["retry_coverage"], true);
        let trials = report["trials"].as_array().unwrap();
        assert_eq!(trials.len(), 3);
        for row in trials {
            assert!(seen.insert(row["instance"].as_str().unwrap().to_owned()));
            assert_eq!(row["receiver_period"], "seven-net20-guest36");
            assert_eq!(row["source_period"], "live-100");
            for key in [
                "live_hold",
                "pressure",
                "ownership_replayed",
                "reserved_events",
            ] {
                assert_eq!(row[key], true, "{key}");
            }
            assert_eq!(row["live"]["receiver_accel"], "tcg");
            assert_eq!(row["live"]["under_limit"], true);
            assert_eq!(row["context_retry"]["polls"]["completed"], 1);
            assert_eq!(row["receiver_cpu"].is_object(), id != "perf");
            if id == "cpu" {
                assert_eq!(
                    row["receiver_cpu"]["allowed_at_start"],
                    "0,2,4,6,8,10,12,14"
                );
            } else if id == "four" {
                assert_eq!(row["receiver_cpu"]["allowed_at_start"], "4,6,8,10");
            } else if id == "smt" {
                assert_eq!(row["receiver_cpu"]["allowed_at_start"], "0-15");
                assert_eq!(row["under_limit"], true);
                assert!(row["dispatch_ms"].as_u64().unwrap() < 5000);
            }
        }
        if let Some((miss, callback)) = missed {
            assert_eq!(trials[miss]["application_us"], callback);
            assert!(!out.status.success() && error.contains("application deadline missed"));
        } else {
            assert!(out.status.success(), "{error}");
            assert_eq!(report["all_callbacks_under_limit"], true);
        }
    }
}

#[test]
fn local_live_deadline_alone_does_not_qualify() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/callback511");
    let mut replay = Command::new(env!("CARGO_BIN_EXE_xtask"));
    replay
        .env("AOS_REQUIRE_LIVE", "1")
        .args(["check-fp-series", "--"]);
    for i in 1..=6 {
        replay.arg(root.join(format!("local{i}")));
        if i < 3 {
            continue;
        }
        let out = replay.output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && error.contains("no shortened context retry"),
            "{error}"
        );
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["retry_coverage"], false);
        assert_eq!(report["all_callbacks_under_limit"], true);
        let rows = report["trials"].as_array().unwrap();
        assert_eq!(rows.len(), i);
        for row in rows {
            assert_eq!(row["receiver_period"], "seven-net20-guest36");
            assert_eq!(row["source_period"], "default");
            assert_eq!(row["reserved_events"], true);
            assert_eq!(row["live"]["under_limit"], true);
            assert_eq!(row["context_retry"]["shortened"], 0);
        }
    }
}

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

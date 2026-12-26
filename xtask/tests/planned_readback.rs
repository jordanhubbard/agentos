// Run the public verifier on retained evidence. These are replay tests only.
#![cfg(target_os = "linux")]

use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

fn cohort() -> Vec<PathBuf> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec21/planned-check");
    let mut dirs = Vec::new();
    for group in ["atomic", "repeat"] {
        let mut runs: Vec<_> = fs::read_dir(base.join(group))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        runs.sort();
        assert_eq!(runs.len(), 3);
        dirs.extend(runs);
    }
    dirs
}

fn replay(runs: &[PathBuf]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["check-fp-series", "--"])
        .args(runs)
        .output()
        .unwrap()
}

#[test]
fn planned_cohort_retains_readback_and_deadline() {
    let out = replay(&cohort());
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["all_callbacks_under_limit"], true);
    assert_eq!(report["retry_coverage"], true);
    let rows = report["trials"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    for row in rows {
        assert_eq!(row["atomic_readback"], true);
        assert!(row["planned_scan"]["overlap_min_us"].as_u64().unwrap() > 0);
    }
}

#[test]
fn planned_cohort_rejects_downgrade_and_false_timing() {
    let mut runs = cohort();
    let scratch = tempfile::tempdir().unwrap();
    let original = std::mem::replace(&mut runs[0], scratch.path().to_owned());
    let raw = fs::read_to_string(original.join("events.jsonl")).unwrap();
    for (case, expected) in [
        ("old", "mixed receiver scan modes"),
        ("wrong", "inconsistent planned commit snapshot"),
        ("missing", "missing or late planned readback"),
        ("short", "invalid planned commit readback"),
        ("timing", "invalid total_us"),
        ("serial", "invalid receiver scan receipt"),
    ] {
        let mut result: Value =
            serde_json::from_slice(&fs::read(original.join("result.json")).unwrap()).unwrap();
        let mut events = String::new();
        for line in raw.lines() {
            let mut entry: Value = serde_json::from_str(line).unwrap();
            let v = &mut entry["event"];
            if v.get("commit_revision").is_some() {
                match case {
                    "old" => {
                        let m = v.as_object_mut().unwrap();
                        m.remove("commit_snapshot");
                        m.remove("from");
                    }
                    "wrong" => v["commit_snapshot"] = 1.into(),
                    "missing" => continue,
                    "short" => v["cooldown_remaining_s"] = 299.into(),
                    _ => (),
                }
            }
            if v["phase"] == "receiver-scan" && matches!(case, "timing" | "serial") {
                v["total_us"] = if case == "timing" {
                    Value::Null
                } else {
                    (v["qmp_us"].as_u64().unwrap() + v["scan_us"].as_u64().unwrap()).into()
                };
                result["evidence"]["readback"]["receiver_scan"] = v.clone();
            }
            events.push_str(&entry.to_string());
            events.push('\n');
        }
        fs::write(runs[0].join("events.jsonl"), events).unwrap();
        fs::write(runs[0].join("result.json"), result.to_string()).unwrap();
        let out = replay(&runs);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success() && err.contains(expected),
            "{case} {err}"
        );
    }
}

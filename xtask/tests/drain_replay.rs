// Exercise the public replay CLI against retained QEMU evidence.
// These checks cover verifier regressions. They do not run a new guest.
#![cfg(target_os = "linux")]

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn proof() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec21")
}

fn cancel(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_xtask"))
        .args(["check-fp-cancel", "--"])
        .arg(dir)
        .output()
        .unwrap()
}

#[test]
fn cancellation_replays_both_wait_schedules() {
    for (name, sleeps, waits) in [("split-clock", 3501, 0), ("drain-clock", 0, 11)] {
        let out = cancel(&proof().join(name).join("cancel"));
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(v["cancelled"], true);
        assert_eq!(v["attempts"], 12);
        assert_eq!(v["wait_ms"], sleeps);
        assert_eq!(v["polls"]["waits"], waits);
        assert_eq!(v["polls"]["completed"], 0);
    }
}

#[test]
fn persistent_hold_rejects_fabricated_completion() {
    let original = proof().join("drain-clock/cancel");
    let dir = tempfile::tempdir().unwrap();
    fs::copy(original.join("result.json"), dir.path().join("result.json")).unwrap();
    let mut events = String::new();
    for line in fs::read_to_string(original.join("events.jsonl"))
        .unwrap()
        .lines()
    {
        let mut e: Value = serde_json::from_str(line).unwrap();
        if e["event"]["phase"] == "fp-retry" && e["event"]["attempt"] == 2 {
            e["event"]["drain"]["seen"] = 4.into();
        }
        events.push_str(&e.to_string());
        events.push('\n');
    }
    fs::write(dir.path().join("events.jsonl"), events).unwrap();
    let out = cancel(dir.path());
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid drain interval or completion"));
}

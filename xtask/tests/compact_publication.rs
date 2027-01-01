//! Local QEMU acceptance. Requires the private compact kit and managed ARM archive.
#![cfg(target_os = "linux")]

use serde_json::Value;
use std::{
    fs,
    io::{BufRead, BufReader},
    path::Path,
    process::{Command, Stdio},
};

fn exercise(stage: &str, committed: bool, damage: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let runner = tmp.path().join("xtask");
    fs::copy(env!("CARGO_BIN_EXE_xtask"), &runner).unwrap();
    let replacement = tmp.path().join("replacement");
    fs::copy("/usr/bin/false", &replacement).unwrap();
    let mut child = Command::new("/usr/bin/timeout")
        .args(["-k", "20", "660"])
        .arg(&runner)
        .args(["qualify", "cluster-guest-io"])
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("AOS_INSTALLED_COMPACT", "1")
        .env("PC99_INSTALLED", std::env::var_os("BOOT_KIT").unwrap())
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .env("AOS_CLUSTER_GUEST_LOSS", stage)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stream = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    stream.read_line(&mut line).unwrap();
    // Replace only this test's private executable. Keep stdout open and drain it
    // even if the first line or the swap fails, so the guardian can finish.
    let swap = fs::rename(&replacement, &runner);
    std::io::copy(&mut stream, &mut std::io::sink()).unwrap();
    let status = child.wait().unwrap();
    swap.unwrap();
    println!("{stage} {}", line.trim_end());
    let dir = Path::new(
        line.trim_end()
            .strip_prefix("Qualification evidence: ")
            .unwrap(),
    );
    let result: Value =
        serde_json::from_slice(&fs::read(dir.join("result.json")).unwrap()).unwrap();
    assert_eq!(status.code(), Some(if damage { 1 } else { 0 }), "{result}");
    assert_eq!(result["passed"], !damage, "{result}");
    assert_eq!(result["cleanup"]["children_remaining"], 0);
    assert_eq!(result["cleanup"]["scratch_removed"], true);
    assert_eq!(result["cleanup"]["owner_lost"], false);

    let events: Vec<Value> = fs::read_to_string(dir.join("events.jsonl"))
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap()["event"].take())
        .collect();
    let one = |key: &str| {
        let mut matches = events.iter().filter(|e| e.get(key).is_some());
        let event = matches.next().unwrap_or_else(|| panic!("missing {key}"));
        assert!(matches.next().is_none(), "duplicate {key}");
        event
    };
    let exit = one("reaped");
    assert_eq!(exit["exit"], "signal: 9 (SIGKILL)");
    assert_eq!(exit["reaped"].as_array().unwrap().len(), 5);
    let candidate = one("publication_candidate");
    let job = candidate["publication_candidate"].as_str().unwrap();
    assert_eq!(candidate["release_revision"].is_u64(), committed);
    let replacement_boot = events
        .iter()
        .any(|e| matches!(e["boot"].as_str(), Some("gw-pc-2" | "gw-arm-2")));
    assert_eq!(replacement_boot, !damage);
    if damage {
        assert_eq!(result["error"], "disk record 0 differs");
        let fault = one("damaged");
        assert_eq!(fault["damaged"], job);
        assert_eq!(fault["offset"], 8388608);
        assert_eq!(fault["committed"], committed);
        let held = one("verification_refused");
        assert_eq!(held["verification_refused"], job);
        assert_eq!(held["quarantined"], !committed);
        assert_eq!(held["release_revision"], candidate["release_revision"]);
        assert!(!events
            .iter()
            .any(|e| e.get("publication_reconciled").is_some()));
    } else {
        let release = one("publication_reconciled");
        assert_eq!(release["publication_reconciled"], job);
        assert_eq!(release["already_committed"], committed);
        assert_eq!(release["digest"], result["evidence"]["source_unchanged"]);
        assert_eq!(result["evidence"]["cold"], true);
        assert_eq!(result["evidence"]["migration"], false);
        if committed {
            assert_eq!(release["revision"], candidate["release_revision"]);
        }
        assert!(events.iter().any(|e| e["records"] == 3
            && e["bytes"] == 67108864
            && e["verified_disk"] == result["evidence"]["completed"]["workload"]));
    }
}

#[test]
#[ignore = "private compact and managed media, QEMU and etcd"]
fn before_release() {
    exercise("before-release-damage", false, true);
    exercise("before-release", false, false);
}

#[test]
#[ignore = "private compact and managed media, QEMU and etcd"]
fn after_release() {
    exercise("after-release-damage", true, true);
    exercise("after-release", true, false);
}

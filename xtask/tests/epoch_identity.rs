// SPDX-License-Identifier: BSD-2-Clause
//! Replay the local NBD substitution and QEMU ownership evidence for #512.
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

const DIR: &str = "../docs/qualification/dec25/storage-identity";

#[test]
fn substitution_matrix() {
    for (log, expected) in [("original.log", 0), ("identity.log", 1)] {
        let mut pending = BTreeSet::new();
        for mode in [
            "default",
            "guest=yes",
            "source=yes",
            "destination=yes",
            "efi-bytes=8724152320",
            "efi-bytes=8725200896",
        ] {
            let disk = if mode == "source=yes" {
                "source.raw"
            } else {
                "work.raw"
            };
            pending.extend([
                (mode.to_owned(), disk.to_owned()),
                (mode.to_owned(), "gate".to_owned()),
            ]);
        }
        let text = fs::read_to_string(Path::new(DIR).join(log)).unwrap();
        for line in text.lines().filter(|s| s.starts_with('{')) {
            let row: Value = serde_json::from_str(line).unwrap();
            assert!(pending.remove(&(
                row["mode"].as_str().unwrap().to_owned(),
                row["replaced"].as_str().unwrap().to_owned()
            )));
            for key in [
                "startup_pinned",
                "read_denied",
                "write_denied",
                "flush_denied",
                "open_denied",
                "unchanged",
                "pass",
            ] {
                assert_eq!(row[key], expected, "{log} {line}");
            }
        }
        assert!(pending.is_empty(), "{pending:?}");
    }
}

fn window(log: &str, pid: u64, destination: bool) -> bool {
    let peer = format!("peer={pid}");
    let mut rows = log
        .lines()
        .filter(|line| line.split_whitespace().nth(1) == Some(&peer));
    let denial = |kind: &str| format!("{kind} {peer} offset=1048576 count=4096");
    if destination && rows.next() != Some(denial("withheld").as_str()) {
        return false;
    }
    let mut writes = 0;
    while let Some(line) = rows.next() {
        if line == denial("fenced") {
            return writes > 0 && rows.next().is_none();
        }
        if line.starts_with("synced ") {
            writes += 1;
        } else if destination || !line.starts_with("held-sync ") {
            return false;
        }
    }
    false
}

#[test]
fn qemu_ownership_windows() {
    for run in ["run1", "run2", "run3"] {
        let read = |name| fs::read_to_string(Path::new(DIR).join(run).join(name)).unwrap();
        let events: Vec<_> = read("events.jsonl")
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap()["event"].take())
            .filter(|e| e["phase"] == "qemu-write-denied")
            .collect();
        assert_eq!(events.len(), 3);
        for (e, stage) in events
            .iter()
            .zip(["source-revoked", "target-early", "target-revoked"])
        {
            assert_eq!(e["stage"], stage);
        }
        assert_eq!(events[0]["disk"], events[1]["disk"]);
        assert_eq!(events[1]["pid"], events[2]["pid"]);
        assert_ne!(events[0]["pid"], events[1]["pid"]);
        for (i, name) in ["provider-fp.log", "provider-destination.log"]
            .iter()
            .enumerate()
        {
            let pid = events[i]["pid"].as_u64().unwrap();
            let log = read(*name);
            assert!(window(&log, pid, i == 1), "{run} {name}");
            assert!(!window(
                &format!("{log}\nsynced peer={pid} offset=0 count=512"),
                pid,
                i == 1
            ));
            assert!(!window(&format!("{log}\n{log}"), pid, i == 1));
        }
    }
}

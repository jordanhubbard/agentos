// SPDX-License-Identifier: BSD-2-Clause
//! Offline replay of the private Arm supervisor trials.
#![cfg(target_os = "linux")]
use serde_json::{json, Value};
use std::{fs, path::Path};

#[test]
fn single_publication_at_both_writer_epochs() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/delegated-grants");
    let mut instances = std::collections::BTreeSet::new();
    for mode in [
        "dual-rewrite",
        "dual-writer",
        "dual-activation-reply",
        "dual-intent",
    ] {
        let dir = root.join(mode);
        let read = |file: &str| fs::read_to_string(dir.join(file)).unwrap();
        let result: Value = serde_json::from_str(&read("result.json")).unwrap();
        let transactions: Value = serde_json::from_str(&read("transactions.json")).unwrap();
        let events: Vec<Value> = read("events.jsonl")
            .lines()
            .map(|s| serde_json::from_str::<Value>(s).unwrap()["event"].take())
            .collect();
        let unique = |k: &str, v: &str| {
            let mut rows = events.iter().filter(|e| e[k] == v);
            let row = rows.next().unwrap();
            assert!(rows.next().is_none());
            row
        };
        let e = &result["evidence"];
        let id = e["instance"].as_str().unwrap();
        let cut = e["cut"].as_str().unwrap();
        assert!(instances.insert(id.to_owned()));
        assert_eq!(cut.len(), 64);
        assert_eq!(result["passed"], true);
        assert_eq!(result["cleanup"]["children_remaining"], 0);
        assert_eq!(result["cleanup"]["scratch_removed"], true);
        assert_eq!(e["mode"], mode);
        assert_eq!(e["owner_retained"], "recovered-3");
        assert_eq!(e["writer"], true);
        let intent = matches!(mode, "dual-intent" | "dual-activation-reply");
        assert_eq!(e["intent"], intent);
        let first = unique("placement", "Writer");
        let second = unique("recovery_request", "ReplacementWriter");
        let fence = unique("phase", "second-fence");
        assert_eq!(fence["before"], fence["after"]);
        assert!(fence["before"].as_u64().unwrap() > 0);
        assert_eq!(fence["writer"], true);
        let retired = unique("phase", "provider-retired");
        assert_eq!(retired["write_denied"], true);
        assert_eq!(retired["old_connection_denied"], true);
        assert_eq!(fence["disk"], retired["disk"]);
        for row in [first, second] {
            assert_eq!(row["cut"], cut);
            assert!(row["pid"].as_u64().unwrap() > 1);
        }
        assert_ne!(first["pid"], second["pid"]);
        for row in [first, unique("recovery_status", "ReplacementWriter")] {
            assert_eq!(row["lost_reply"], true);
            assert_eq!(row["denied"], json!(["malformed", "stale", "replay"]));
        }
        if intent {
            let decision = unique("recovery_request", "Activate");
            assert_eq!(decision["pid"], second["pid"]);
            assert_eq!(decision["interrupt"], mode == "dual-activation-reply");
            assert_eq!(decision["committed"], true);
        }
        assert_eq!(
            events
                .iter()
                .filter(|r| r["recovery_status"] == "Activate")
                .count(),
            usize::from(mode == "dual-intent")
        );
        let mut outcomes = Vec::new();
        let mut checks = [0; 3];
        let mut rewrite = None;
        let mut refused = None;
        for event in events.iter().filter(|e| e["transaction"].is_string()) {
            let key = event["transaction"].as_str().unwrap();
            let txn = &transactions[key];
            let input = txn["input"].as_str().unwrap();
            let (guard, action) = input.split_once("\n\n").unwrap();
            let outcome = txn["log"].as_str().unwrap().lines().next().unwrap();
            assert_eq!(event["result"], outcome);
            let transition = event["to"].as_str().unwrap_or("");
            let readback = transition == "rewrite-readback";
            for (i, (path, pid)) in [
                (format!("fence/{id}/destination-2"), &first["pid"]),
                (format!("fence/{id}/destination-3"), &second["pid"]),
                (format!("activation/{id}/recovered-3"), &second["pid"]),
            ]
            .iter()
            .enumerate()
            {
                let value = format!("value(\"{path}\") = ");
                if guard.lines().any(|l| l.starts_with(&value)) {
                    assert!(guard
                        .lines()
                        .any(|l| l == format!("{value}\"{pid}-{cut}\"")));
                    let version = if readback && i == 1 { 2 } else { 1 };
                    assert!(guard
                        .lines()
                        .any(|l| l == format!("version(\"{path}\") = \"{version}\"")));
                    checks[i] += 1;
                }
            }
            match transition {
                "rewrite-writer" => {
                    assert_eq!(outcome, "SUCCESS");
                    assert_eq!(
                        action.lines().next().unwrap(),
                        format!("put fence/{id}/destination-3 {}-{cut}", second["pid"])
                    );
                    rewrite = Some(guard);
                }
                "retired-3" => {
                    assert_eq!(
                        action.lines().next().unwrap(),
                        format!("put fence/{id}/retired-3 {cut}")
                    );
                    outcomes.push(outcome);
                    if mode == "dual-rewrite" {
                        assert_eq!(rewrite, Some(guard));
                        refused = Some(guard);
                    }
                }
                "rewrite-readback" => {
                    assert_eq!(outcome, "SUCCESS");
                    assert_eq!(
                        guard,
                        refused.unwrap().replace(
                            &format!("version(\"fence/{id}/destination-3\") = \"1\""),
                            &format!("version(\"fence/{id}/destination-3\") = \"2\"")
                        )
                    );
                    assert_eq!(
                        txn["log"].as_str().unwrap().trim(),
                        format!("SUCCESS\n\nowner\n{id}-recovered-3")
                    );
                }
                _ => {}
            }
        }
        // Count guarded uses as well as validating each pair of conditions.
        // Dropping both comparisons from a transaction must also fail.
        let expected = match mode {
            "dual-writer" => [10, 3, 0],
            "dual-rewrite" => [11, 4, 0],
            "dual-activation-reply" => [12, 5, 2],
            "dual-intent" => [13, 6, 3],
            _ => unreachable!(),
        };
        assert_eq!(checks, expected);
        if mode == "dual-rewrite" {
            assert_eq!(outcomes, ["FAILURE"]);
            assert_eq!(unique("to", "rewrite-readback")["result"], "SUCCESS");
            assert_eq!(e["retirement_refused"], true);
        } else {
            assert_eq!(outcomes, ["SUCCESS", "FAILURE"]);
            assert_eq!(e["retry_denied"], true);
        }
    }
}

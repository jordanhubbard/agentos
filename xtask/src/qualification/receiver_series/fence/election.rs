// SPDX-License-Identifier: BSD-2-Clause
//! Check the recorded post-election admission against the raw daemon reports.
use super::*;

#[test]
fn replay_source_admission() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/live-election-contact");
    for trial in [
        "one-storage",
        "one-network",
        "two-storage",
        "two-network",
        "control-storage",
        "control-network",
        "cut-network",
    ] {
        let dir = root.join(format!("trial-{trial}"));
        let rows = events(&dir)?;
        let timing = fs::read_to_string(dir.join("voter-timing.jsonl"))?;
        let control = trial.starts_with("control-");
        assert_eq!(timing.lines().count(), 3);
        for (i, line) in timing.lines().enumerate() {
            let voter: Value = serde_json::from_str(line)?;
            assert_eq!(voter["name"], format!("n{i}"));
            assert_eq!(
                voter["heartbeat-interval"],
                if control { "100ms" } else { "50ms" }
            );
            assert_eq!(
                voter["election-timeout"],
                if control { "1s" } else { "500ms" }
            );
        }
        let mut denied = Vec::new();
        for role in ["storage", "network"] {
            let e = one(&rows, "source-contact", Some(role))?;
            let epoch = number(&e["epoch"])?;
            let peak = number(&e["max_age_ms"])?;
            let lost = e["quorum_expired"].as_bool().context("watch diagnosis")?;
            assert_eq!(
                fs::read_to_string(dir.join(format!("{role}-source-contact.log")))?,
                format!("{epoch} {peak} {}\n", u8::from(lost))
            );
            if epoch == 0 {
                assert!(peak >= 2000 && lost);
                denied.push(role);
            }
        }
        if !denied.is_empty() {
            assert!(control || trial == "cut-network");
            assert!(rows.iter().all(|e| !matches!(
                e["phase"].as_str(),
                Some("live-runner" | "remote-cut" | "source-echo" | "remote-replay")
            )));
            if trial == "cut-network" {
                assert_eq!(denied, ["network"]);
                assert_eq!(
                    one(&rows, "source-withheld", None)?["guest_launched"],
                    false
                );
            }
            continue;
        }
        assert_ne!(trial, "cut-network");
        let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
        check(&dir, &dir.join("guest"), &row)?;
        let gateway = fs::read_to_string(dir.join("gateway.log"))?;
        for direction in ["outbound", "inbound"] {
            assert_eq!(
                gateway
                    .lines()
                    .filter(|s| *s == format!("source gateway echo forwarded {direction}"))
                    .count(),
                1
            );
        }
        assert!(gateway.contains("agentos-net-roundtrip") && gateway.contains("console proof_ms="));
        for (phase, key, value) in [
            ("live-voter-timing", "heartbeat_ms", json!(250)),
            ("source-contact", "epoch", json!(0)),
            ("source-contact", "max_age_ms", json!(2000)),
            ("source-contact", "quorum_expired", json!(true)),
            ("source-echo", "inbound", json!(false)),
            ("remote-replay", "source_admission", json!(false)),
        ] {
            let mut altered = rows.clone();
            let i = altered.iter().position(|r| r["phase"] == phase).unwrap();
            altered[i][key] = value;
            assert!(admission(&altered).is_err());
            altered.remove(i);
            assert!(admission(&altered).is_err());
        }
    }
    Ok(())
}

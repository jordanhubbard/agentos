// SPDX-License-Identifier: BSD-2-Clause
//! Check the recorded post-election admission against the raw daemon reports.
use super::*;

#[test]
fn replay_denied_source_gateway() -> Result<()> {
    use crate::cmd_test::qualification::handoff::source_probe;
    use std::io::Read;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec27");
    for name in [
        "live-pair-settlement/ordinary-first",
        "live-peer-contact/peer-network-first",
    ] {
        let guest = root.join(name).join("guest");
        let read = |path: &str| -> Result<String> {
            let mut bytes = Vec::new();
            flate2::read::GzDecoder::new(fs::File::open(guest.join(path))?)
                .read_to_end(&mut bytes)?;
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        };
        let serial = read("source.serial.gz")?;
        for marker in [
            "via net_virt (TX consumed)",
            "TX accepted by net_pd",
            "HOST_TX: QEMU bus.16 completion observed",
        ] {
            ensure!(serial.contains(marker), "missing source TX stage in {name}");
        }
        ensure!(!serial.contains("HOST_RX:") && !serial.contains("RX delivered from net_pd"));
        let trace = read("transfer.log.gz")?;
        ensure!(trace.contains("publication source: refused or malformed Ethernet frame (0)"));
        ensure!(trace.contains("3 packets transmitted, 0 packets received, 100% packet loss"));
        ensure!(!trace.contains("console proof_ms=") && source_probe(&trace, false).is_err());
    }
    Ok(())
}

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
        use crate::cmd_test::qualification::handoff::source_probe;
        source_probe(&gateway, false)?;
        assert!(source_probe(&gateway, true).is_err());
        let serial = fs::read_to_string(dir.join("guest/source-net.log"))?;
        for marker in [
            "via net_virt (TX consumed)",
            "TX accepted by net_pd",
            "HOST_TX: QEMU bus.16 completion observed",
            "HOST_RX: QEMU bus.16 frame received",
            "RX delivered from net_pd",
            "RX 1 frame(s) from net_virt total=1",
        ] {
            ensure!(
                serial.lines().any(|l| l.ends_with(marker)),
                "missing {marker}"
            );
        }
        let mut paired = rows.clone();
        for (phase, key) in [
            ("source-echo", "matched"),
            ("remote-replay", "matched_echo"),
        ] {
            paired.iter_mut().find(|v| v["phase"] == phase).unwrap()[key] = json!(true);
            assert_eq!(admission(&paired).is_ok(), phase == "remote-replay");
        }
        for (phase, key, value) in [
            ("live-voter-timing", "heartbeat_ms", json!(250)),
            ("source-contact", "epoch", json!(0)),
            ("source-contact", "max_age_ms", json!(2000)),
            ("source-contact", "quorum_expired", json!(true)),
            ("source-echo", "inbound", json!(false)),
            ("source-echo", "matched", json!(true)),
            ("remote-replay", "matched_echo", json!(true)),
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

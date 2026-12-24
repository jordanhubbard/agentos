// SPDX-License-Identifier: BSD-2-Clause
//! Independently locate the direct p99 rows in the archived paired campaign.
//! Keep this distinct from qualification-trace-paired, which enforces costs.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};

fn number(value: &Value) -> u64 {
    value.as_u64().unwrap()
}

// Each item is (generation, plain ticks, traced ticks). Ties retain
// chronological order. There are exactly 100 pairs per boot.
fn p99(log: &str, mode: usize) -> (u64, u64) {
    let mut rows = Vec::new();
    for line in log.lines().filter_map(|s| s.strip_prefix("peer-ticks ")) {
        let fields: Vec<u64> = line
            .split_whitespace()
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0], rows.len() as u64 + 1);
        assert!((1..62_500_000).contains(&fields[mode + 1]));
        rows.push((fields[0], fields[mode + 1]));
    }
    assert_eq!(rows.len(), 100);
    rows.sort_unstable_by_key(|&(generation, ticks)| (std::cmp::Reverse(ticks), generation));
    rows[1]
}

#[test]
fn archived_paired_direct_cost_attribution() {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-rank/series");
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("timings.json")).unwrap()).unwrap();
    assert_eq!(report["replay"], false);
    assert_eq!(report["target"], "test-trace-paired");
    let boots = report["samples"].as_array().unwrap();
    assert_eq!(boots.len(), 30);
    let mut hashes = BTreeSet::new();
    let (mut rate, mut latency, mut ipc, mut direct, mut all) = (0, 0, 0, 0, 0);
    for (index, boot) in boots.iter().enumerate() {
        let n = index + 1;
        assert_eq!(boot["boot"], n);
        assert_eq!(boot["functional"], true);
        assert_eq!(
            fs::read_to_string(dir.join(format!("{n}.rc")))
                .unwrap()
                .trim(),
            "0"
        );
        let raw = fs::read_to_string(dir.join(format!("{n}.log"))).unwrap();
        let hash = format!("{:x}", Sha256::digest(raw.as_bytes()));
        assert_eq!(boot["log_sha256"], hash);
        assert!(hashes.insert(hash));
        let p = &boot["publication"];
        let mut stages = raw
            .lines()
            .filter_map(|s| s.strip_prefix("peer-p99-phases "));
        for mode in 0..2 {
            let (generation, ticks) = p99(&raw, mode);
            let phase = &p["p99_phases"][mode];
            let service = number(&phase["ipc"]);
            let validation = number(&phase["validation_and_publish"]);
            assert_eq!(phase["generation"], generation);
            assert_eq!(phase["traced"], mode);
            assert_eq!(phase["notify"], 0);
            assert_eq!(service + validation, ticks);
            assert_eq!(p[["baseline_p99", "traced_p99"][mode]], ticks);
            assert_eq!(
                stages.next().unwrap(),
                format!("{generation} {mode} {service} {validation} 0")
            );
        }
        assert!(stages.next().is_none());
        // Necessary lower bound for this particular measured order
        // statistic. Removing publication could change which row ranks 99th.
        let limit = number(&p["baseline_p99"]) * 11;
        let slow = number(&p["traced_p99"]) * 10 >= limit;
        let costly = p["median_rate_loss"].as_f64().unwrap() >= 0.05;
        assert_eq!(p["within_cost_target"], !slow && !costly);
        rate += usize::from(costly);
        latency += usize::from(slow);
        ipc += usize::from(number(&p["p99_phases"][1]["ipc"]) * 10 >= limit);
        direct += usize::from(!slow && !costly);
        all += usize::from(
            !slow
                && !costly
                && boot["batch"]["within_cost_target"] == true
                && boot["combined"]["within_cost_target"] == true,
        );
    }
    assert_eq!(report["publication_pass"], direct);
    assert!(ipc <= latency);
    println!("30 boots, direct rate misses {rate}, p99 misses {latency}, at or above limit through IPC {ipc}, direct passes {direct}, all passes {all}");
}

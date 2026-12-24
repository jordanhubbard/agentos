// SPDX-License-Identifier: BSD-2-Clause
//! Direct request timing under paired pressure. Keep each boot separate.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, fs, path::Path};

const N: usize = 100;
type Pair = [u32; 2];

fn rows(log: &str, prefix: &str) -> Result<Vec<Pair>> {
    let mut rows = Vec::new();
    for line in log.lines().filter_map(|s| s.strip_prefix(prefix)) {
        let fields = line
            .split_whitespace()
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()?;
        let &[generation, plain, traced] = fields.as_slice() else {
            anyhow::bail!("invalid {prefix}row");
        };
        ensure!(
            generation as usize == rows.len() + 1 && rows.len() < N,
            "wrong generation"
        );
        rows.push([plain, traced]);
    }
    ensure!(rows.len() == N, "incomplete {prefix}series");
    Ok(rows)
}

fn median(mut ticks: Vec<u32>) -> f64 {
    ticks.sort_unstable();
    (ticks[49] + ticks[50]) as f64 / 2.0
}

fn analyze(log: &str) -> Result<Value> {
    let (_, serial) = log
        .split_once("=== Serial output ===")
        .context("serial header")?;
    ensure!(
        serial
            .lines()
            .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
                && l.contains("100 ordered batches of 64")),
        "unverified boot"
    );
    let mut reports = log
        .lines()
        .filter_map(|l| l.strip_prefix("[xtask:test] peer timing "));
    let report: Value = serde_json::from_str(reports.next().context("direct report")?)?;
    ensure!(reports.next().is_none() && report["hz"] == 62_500_000);
    let totals = rows(serial, "peer-ticks ")?;
    let ipc = rows(serial, "peer-ipc ")?;
    let mut modes = Vec::new();
    for mode in 0..2 {
        let mut order: Vec<usize> = (0..N).collect();
        order.sort_by_key(|&i| (totals[i][mode], i));
        let mut through = Vec::new();
        let mut after = Vec::new();
        for i in 0..N {
            let total = totals[i][mode];
            let elapsed = ipc[i][mode];
            ensure!(
                elapsed > 0 && elapsed <= total && total < 62_500_000,
                "invalid IPC interval"
            );
            through.push(elapsed);
            after.push(total - elapsed);
        }
        let center = [order[49], order[50]];
        let total = (totals[center[0]][mode] + totals[center[1]][mode]) as f64 / 2.0;
        ensure!(report[["baseline_median", "traced_median"][mode]] == total);
        // Peak and p99 reports break ties in chronological order, largest first.
        let mut descending: Vec<usize> = (0..N).collect();
        descending.sort_by_key(|&i| std::cmp::Reverse(totals[i][mode]));
        for (rank, field) in ["peak_phases", "p99_phases"].iter().enumerate() {
            let phase = &report[*field][mode];
            let i = descending[rank];
            ensure!(
                phase["generation"] == i + 1
                    && phase["ipc"] == through[i]
                    && phase["validation_and_publish"] == after[i]
                    && phase["notify"] == 0,
                "phase mismatch"
            );
        }
        let selected = center.map(|i| json!({"generation":i+1,"ipc":through[i],"after":after[i]}));
        modes.push(
            json!({"total":total,"center":selected,"ipc_median":median(through),
            "after_median":median(after)}),
        );
    }
    Ok(
        json!({"plain":modes[0],"traced":modes[1],"sha256":format!("{:x}", Sha256::digest(log.as_bytes()))}),
    )
}

fn archive() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/qualification/dec24/trace-median"
    ))
}

#[test]
fn median_attribution() -> Result<()> {
    let mut seen = BTreeSet::new();
    let archive_rows = fs::read_to_string(archive().join("analysis.jsonl"))?;
    let mut expected = archive_rows.lines();
    for variant in ["control", "short"] {
        for boot in 1..=3 {
            let raw = fs::read_to_string(archive().join(format!("{variant}/{boot}.log")))?;
            let measured = analyze(&raw)?;
            ensure!(seen.insert(measured["sha256"].as_str().unwrap().to_owned()));
            let row = json!({"variant":variant, "boot":boot, "measurement":measured});
            assert_eq!(
                row,
                serde_json::from_str::<Value>(expected.next().context("missing measurement")?)?
            );
            println!("{row}");
        }
    }
    ensure!(expected.next().is_none(), "unexpected extra measurement");
    Ok(())
}

#[test]
fn reject_invalid_observations() -> Result<()> {
    let log = fs::read_to_string(archive().join("control/1.log"))?;
    let first = log.lines().find(|l| l.starts_with("peer-ipc 1 ")).unwrap();
    analyze(&log)?;
    // The first plain peak is generation 100. One tick less is still
    // within that request's duration, but contradicts its phase report.
    let peak = log
        .lines()
        .find(|l| l.starts_with("peer-ipc 100 "))
        .unwrap();
    let changed = peak.replace("2896100", "2896099");
    assert_eq!(
        analyze(&log.replace(peak, &changed))
            .unwrap_err()
            .to_string(),
        "phase mismatch"
    );
    for bad in [
        "",
        "peer-ipc 2 1 2",
        "peer-ipc 1 0 0",
        "peer-ipc 1 62500000 1",
        "peer-ipc 1 2",
    ] {
        assert!(analyze(&log.replace(first, bad)).is_err());
    }
    assert!(analyze(&format!("{log}\n{first}\n")).is_err());
    Ok(())
}

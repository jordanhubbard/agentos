// SPDX-License-Identifier: BSD-2-Clause
//! The dual-period probe places its middle marker after all 64 decisions.
use super::*;
use sha2::{Digest, Sha256};

pub(super) const PROFILE: &str = "[rt] paired parent and serial 800/20000 with refills";
const LIMIT: u64 = 10_000_000; // Half an endpoint period on the host clock.

fn summarize_batch(serial: &str, csv: &str) -> Result<Value> {
    let win = windows(csv)?;
    ensure!(
        serial.lines().filter(|l| *l == PROFILE).count() == 1,
        "wrong profile"
    );
    ensure!(serial
        .lines()
        .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
            && l.contains("100 ordered batches of 64")));
    let mut ticks = Vec::new();
    for line in serial
        .lines()
        .filter_map(|l| l.strip_prefix("batch-ticks "))
    {
        let fields = line
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(fields.len() == 3 && fields[0] == ticks.len() as u64 + 1);
        ensure!(fields[1..].iter().all(|v| (1..62_500_000).contains(v)));
        ticks.push([fields[1], fields[2]]);
    }
    ensure!(ticks.len() == 100);
    let mut modes = Vec::new();
    for mode in 0..2 {
        let mut rows = Vec::new();
        let mut before = [0; 3];
        let mut after = [0; 3];
        let mut late = 0;
        for (i, pair) in ticks.iter().enumerate() {
            let seq = 2 * i + (((i + 1) & 1) ^ mode);
            let w = &win[seq];
            let boundary = w.returned.context("missing last decision marker")?;
            let calls = w
                .dispatch
                .iter()
                .filter(|&&(role, at)| role == 2 && at <= boundary)
                .count();
            ensure!(calls >= 64, "fewer than 64 serial dispatches");
            let mut pre = [0; 3];
            let mut post = [0; 3];
            for &(role, start, end) in &w.waits {
                // Split a service wait crossing the middle marker. Do not
                // add durations for distinct threads which may overlap.
                let r = role - 1;
                pre[r] = pre[r].max(end.min(boundary).saturating_sub(start));
                post[r] = post[r].max(end.saturating_sub(start.max(boundary)));
            }
            for role in 0..3 {
                before[role] += usize::from(pre[role] >= LIMIT);
                after[role] += usize::from(post[role] >= LIMIT);
            }
            late += usize::from(w.end - boundary >= LIMIT);
            rows.push((
                pair[mode],
                i + 1,
                json!({"generation":i+1,"sequence":seq+1,
                "ticks":pair[mode],"calls_ns":boundary,"remaining_ns":w.end-boundary,
                "longest_before_ns":pre,"longest_after_ns":post}),
            ));
        }
        rows.sort_by_key(|&(ticks, generation, _)| (ticks, generation));
        modes.push(
            json!({"traced":mode,"slow_tail":late,"before":before,"after":after,
            "center":[rows[49].2,rows[50].2],"p99":rows[98].2}),
        );
    }
    Ok(Value::Array(modes))
}

fn collect(dir: &Path, extension: &str) -> Result<Vec<Value>> {
    let mut seen = std::collections::BTreeSet::new();
    (1..=3)
        .map(|i| {
            let log = fs::read_to_string(dir.join(format!("{i}.{extension}")))?;
            let csv = fs::read_to_string(dir.join(format!("{i}.csv")))?;
            let serial = log
                .split_once("=== Serial output ===")
                .context("serial header")?
                .1
                .split_once("\n=====================\n")
                .context("serial footer")?
                .0;
            for input in [serial, &csv] {
                ensure!(
                    seen.insert(Sha256::digest(input.as_bytes())),
                    "duplicate capture"
                );
            }
            summarize_batch(&log, &csv)
        })
        .collect()
}

#[test]
#[ignore = "requires three fresh paired batch captures"]
fn capture() -> Result<()> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("SCHED_WORK").context("capture directory")?);
    let rows = collect(&dir, "log")?;
    let mut file = fs::File::create_new(dir.join("batch.json"))?;
    serde_json::to_writer_pretty(&mut file, &rows)?;
    file.sync_all()?;
    Ok(())
}

#[test]
fn replay_batch() -> Result<()> {
    let dir = archive().join("../trace-dual/batch");
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("report.json"))?)?;
    assert_eq!(collect(&dir, "txt")?, expected);
    Ok(())
}

#[test]
fn reject_invalid_batch() -> Result<()> {
    let dir = archive().join("../trace-dual/batch");
    let log = fs::read_to_string(dir.join("1.txt"))?;
    let csv = fs::read_to_string(dir.join("1.csv"))?;
    assert!(summarize(&log, &csv).is_err());
    assert!(summarize_batch(&log.replace(PROFILE, ""), &csv).is_err());
    assert!(summarize_batch(&log.replacen("batch-ticks 1 ", "batch-ticks 2 ", 1), &csv).is_err());
    assert!(summarize_batch(&log, &csv.replace(",switch,2,", ",switch,4,")).is_err());
    assert!(windows(&fs::read_to_string(dir.join("overflow.csv"))?).is_err());
    Ok(())
}

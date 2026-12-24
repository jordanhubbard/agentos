// SPDX-License-Identifier: BSD-2-Clause
//! Ordinary child workload. The middle marker now precedes Signal.
use super::*;
use sha2::{Digest, Sha256};

const HZ: u64 = 62_500_000;
const LIMIT: u64 = HZ / 4;
const PROFILE: &str = "[rt] serial 5000/500000 parent 10000/1000000 us";
const REFILLS: &str = "[rt] serial 5000/500000 parent 10000/1000000 us max refills";

fn numbers(row: &str) -> Result<Vec<u64>> {
    Ok(row
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()?)
}

fn median_ns(mut samples: Vec<u64>) -> Option<u64> {
    if samples.is_empty() {
        return None;
    }
    samples.sort_unstable();
    let low = samples[(samples.len() - 1) / 2];
    Some(low + (samples[samples.len() / 2] - low) / 2)
}

fn summarize_signal(log: &str, csv: &str, profile: &str) -> Result<Value> {
    let (_, output) = log
        .split_once("=== Serial output ===\n")
        .context("serial header")?;
    let (serial, verdict) = output
        .split_once("\n=====================\n")
        .context("serial footer")?;
    ensure!(
        !output.contains("=== Serial output ===\n")
            && !verdict.contains("\n=====================\n")
    );
    ensure!(
        verdict
            .lines()
            .filter(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
                && l.contains("100 paired serial samples below one second"))
            .count()
            == 1
    );
    ensure!(
        serial.lines().filter(|l| l.starts_with(PROFILE)).count() == 1,
        "mixed profile"
    );
    for marker in [
        profile,
        "[child-spawn-parent] default scheduler profile",
        "[child-spawn-parent] OK: 100 paired serial samples below one second at 62500000 Hz",
        "[child-spawn-parent] OK: 100 pool exhaustion and revocation cycles, absent stale caps and clean pages",
    ] {
        ensure!(serial.lines().filter(|l| *l == marker).count() == 1, "missing or duplicate {marker}");
    }
    let mut records = serial
        .lines()
        .filter_map(|l| l.strip_prefix("\x1b[36m[child_spawn_parent]\x1b[0m "))
        .filter(|s| {
            s.starts_with("peer ")
                || s.starts_with("producer reports")
                || s.starts_with("service progressed")
        });
    for i in 1..=100 {
        ensure!(records.next().context("missing status")? == format!("peer {i:03} status ok"));
    }
    ensure!(records.eq([
        "producer reports incomplete writes=0x00000020",
        "service progressed during stall and trace recovered"
    ]));
    let w = windows(csv)?;
    let mut rows = serial
        .lines()
        .filter(|l| l.starts_with("signal-phases ") || l.starts_with("peer-ticks "));
    let mut details = Vec::new();
    let mut max_signal = 0;
    let mut peak = Value::Null;
    let mut with_collector = 0;
    let mut gaps: [Vec<u64>; 5] = Default::default();
    let mut long_before = [0; 2];
    let mut long_signal = 0;
    for gen in 1..=100 {
        let phase = numbers(
            rows.next()
                .and_then(|s| s.strip_prefix("signal-phases "))
                .context("phases")?,
        )?;
        let pair = numbers(
            rows.next()
                .and_then(|s| s.strip_prefix("peer-ticks "))
                .context("ticks")?,
        )?;
        ensure!(
            phase.len() == 5
                && pair.len() == 3
                && phase[0] == gen
                && pair[0] == gen
                && phase[1] == 1
        );
        ensure!(
            pair[1..].iter().all(|t| (1..HZ).contains(t)) && phase[2..].iter().all(|&t| t < HZ)
        );
        ensure!(phase[2] + phase[3] + phase[4] == pair[2], "phase sum");
        for (mode, count) in long_before.iter_mut().enumerate() {
            // Traced first in odd generations, plain first in even ones.
            let seq = 2 * (gen as usize - 1) + ((gen as usize & 1) ^ mode);
            let win = &w[seq];
            let mid = win.returned.context("signal boundary")?;
            let mut calls = win
                .dispatch
                .iter()
                .take_while(|(_, t)| *t <= mid)
                .map(|(role, _)| *role);
            ensure!(
                calls.any(|r| r == 2) && calls.any(|r| r == 1),
                "missing IPC dispatch or reply"
            );
            let mut before = [0; 3];
            let mut after = [0; 3];
            for &(role, start, end) in &win.waits {
                before[role - 1] = before[role - 1].max(end.min(mid).saturating_sub(start));
                after[role - 1] = after[role - 1].max(end.saturating_sub(start.max(mid)));
            }
            let post: Vec<_> = win
                .dispatch
                .iter()
                .filter(|(_, t)| *t > mid)
                .copied()
                .collect();
            let notify = if mode == 1 { phase[4] } else { 0 };
            if mode == 1 && post.iter().any(|&(role, _)| role == 3) {
                with_collector += 1;
                if let [(3, a), (2, b), (3, c), (1, d)] = post.as_slice() {
                    let durations = [a - mid, b - a, c - b, d - c, win.end - d];
                    ensure!(durations.iter().sum::<u64>() == win.end - mid);
                    for (column, value) in gaps.iter_mut().zip(durations) {
                        column.push(value);
                    }
                }
            }
            let pre = pair[1 + mode] - notify;
            *count += usize::from(pre >= LIMIT);
            long_signal += usize::from(notify >= LIMIT);
            let sample = json!({"generation":gen,"traced":mode==1,"sequence":seq+1,"before_ticks":pre,
                "notify_ticks":notify,"before_ns":mid,"after_ns":win.end-mid,
                "wait_before_ns":before,"wait_after_ns":after,"post_dispatch":post});
            if notify > max_signal {
                max_signal = notify;
                peak = sample.clone();
            }
            if pre >= LIMIT || notify >= LIMIT {
                details.push(sample);
            }
        }
    }
    ensure!(rows.next().is_none() && max_signal > 0);
    let exact = gaps[0].len();
    Ok(json!({
        "long_before": long_before, "long_signal": long_signal,
        "signals_with_collector": with_collector, "exact_dispatch": exact,
        "other_dispatch": 100 - exact, "median_gap_ns": gaps.map(median_ns),
        "peak_notification": peak, "long": details
    }))
}

fn analyze(dir: &Path, profile: &str) -> Result<Vec<Value>> {
    let mut seen = std::collections::BTreeSet::new();
    (1..=3)
        .map(|n| {
            let log = fs::read_to_string(dir.join(format!("{n}.log")))?;
            let csv = fs::read_to_string(dir.join(format!("{n}.csv")))?;
            let report = summarize_signal(&log, &csv, profile)?;
            let ticks = log
                .lines()
                .filter(|s| s.starts_with("peer-ticks "))
                .flat_map(str::split_whitespace)
                .collect::<Vec<_>>()
                .join(" ");
            for s in [&ticks, &csv] {
                ensure!(
                    seen.insert(Sha256::digest(s.as_bytes())),
                    "duplicate telemetry"
                );
            }
            Ok(report)
        })
        .collect()
}

#[test]
#[ignore = "requires scheduler plugin captures"]
fn capture() -> Result<()> {
    let path = std::path::PathBuf::from(std::env::var_os("SCHED_WORK").context("SCHED_WORK")?);
    let profile = match std::env::var_os("SCHED_REFILLS") {
        None => PROFILE,
        Some(v) if v == "1" => REFILLS,
        _ => bail!("unknown scheduler profile"),
    };
    let reports = analyze(&path, profile)?;
    let mut file = fs::File::create_new(path.join("signal.json"))?;
    serde_json::to_writer_pretty(&mut file, &reports)?;
    file.sync_all()?;
    Ok(())
}

#[test]
fn signal_replay() -> Result<()> {
    assert_eq!(median_ns(vec![]), None);
    assert_eq!(median_ns(vec![9, 3, 6]), Some(6));
    assert_eq!(median_ns(vec![u64::MAX, u64::MAX - 1]), Some(u64::MAX - 1));
    let path = archive().join("../trace-signal");
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(path.join("signal.json"))?)?;
    assert_eq!(analyze(&path, PROFILE)?, expected);
    assert!(analyze(&path, REFILLS).is_err());
    let observed = path.join("observed");
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(observed.join("signal.json"))?)?;
    assert_eq!(analyze(&observed, REFILLS)?, expected);
    assert!(analyze(&observed, PROFILE).is_err());
    let log = fs::read_to_string(path.join("1.log"))?;
    let csv = fs::read_to_string(path.join("1.csv"))?;
    for bad in [
        log.replace(PROFILE, &format!("{PROFILE}\n{REFILLS}")),
        log.replace(PROFILE, ""),
        log.replacen("signal-phases 1 1 ", "signal-phases 2 1 ", 1),
        log.replacen("signal-phases 1 1 ", "signal-phases 1 0 ", 1),
        log.replacen("signal-phases 1 1 ", "signal-phases 1 1 62500000", 1),
        log.replacen("peer 099 status ok", "peer 100 status ok", 1),
        log.replacen(
            "incomplete writes=0x00000020",
            "incomplete writes=0x00000019",
            1,
        ),
    ] {
        assert!(summarize_signal(&bad, &csv, PROFILE).is_err());
    }
    assert!(summarize_signal(&log, &csv.replace(",switch,2,", ",switch,4,"), PROFILE).is_err());
    assert!(summarize_signal(&log, &csv.replacen(",returned,", ",finish,", 1), PROFILE).is_err());
    Ok(())
}

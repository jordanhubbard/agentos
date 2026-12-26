// SPDX-License-Identifier: BSD-2-Clause
//! Reuse the M3 ranking calculation. These extra calls change the load.
use super::super::super::{batch_costs, paired_costs, peer_costs, timing_rows, trace_equal_work};
use super::*;

fn compare(serial: &str) -> Result<Value> {
    peer_costs(serial)?;
    batch_costs(serial)?;
    paired_costs(serial, true)?.context("paired run required")?;
    trace_equal_work::compare(serial)
}

fn report(dir: &Path) -> Result<(Vec<Value>, Vec<Value>)> {
    report_from(|i| Ok(fs::read_to_string(dir.join(format!("{i}.log")))?))
}

fn report_from(mut read: impl FnMut(usize) -> Result<String>) -> Result<(Vec<Value>, Vec<Value>)> {
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    let mut paired = BTreeSet::new();
    let mut live = 0;
    let mut costs_by_boot = Vec::new();
    let mut counts_by_boot = Vec::new();
    for i in 1..=3 {
        let raw = read(i)?;
        let serial = verified_serial(&raw)?;
        ensure!(
            matches!(measurements(&raw, Profile::Paired), Err(e) if e.to_string().contains("diagnostic")),
            "expected an excluded diagnostic"
        );
        let key = [
            timing_rows(serial, "control-peer ")?,
            timing_rows(serial, "control-batch ")?,
        ];
        let [(a, b), (c, d)] = &key;
        let rows = (0..100)
            .map(|j| [[a[j], c[j], a[j] + c[j]], [b[j], d[j], b[j] + d[j]]])
            .collect::<Vec<_>>();
        ensure!(seen.insert(key), "duplicate control timings");
        let hash = format!("{:x}", Sha256::digest(raw.as_bytes()));
        let costs = compare(serial)?;
        let mut counts = json!({"boot":i,"log_sha256":hash,"p99_miss_masks":label_counts(&rows)?});
        let mut printed = raw
            .lines()
            .filter_map(|l| l.strip_prefix("[xtask:test] diagnostic equal work "));
        if let Some(entry) = printed.next() {
            ensure!(printed.next().is_none() && serial.contains(trace_equal_work::MARKER));
            let expected: Value = serde_json::from_slice(&serde_json::to_vec(&costs)?)?;
            ensure!(
                serde_json::from_str::<Value>(entry)? == expected,
                "changed equal work report"
            );
            live += 1;
        }
        if serial.contains(trace_equal_work::MARKER)
            || serial.contains("[rt] trace SC")
            || raw.contains("[xtask:test] trace-images")
        {
            counts["median_miss_bounds"] = equal::bounds(serial, &rows)?;
            images.push(trace_image::parse(&raw));
            let (_, timings) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(paired.insert(timings), "duplicated paired workload");
        }
        costs_by_boot.push(json!({"boot":i,"diagnostic":true,"costs":costs,"log_sha256":hash}));
        counts_by_boot.push(counts);
    }
    ensure!(
        images.is_empty() || trace_image::homogeneous(&images, 3),
        "missing or mixed control images"
    );
    ensure!(live == 0 || live == 3, "inconsistent live control reports");
    Ok((costs_by_boot, counts_by_boot))
}

#[test]
#[ignore = "requires fresh private control captures"]
fn capture() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("TRACE_CONTROLS").context("capture location")?);
    let (rows, labels) = report(&dir)?;
    let mut file = File::create_new(dir.join("controls.json"))?;
    serde_json::to_writer_pretty(&mut file, &rows)?;
    file.sync_all()?;
    let mut file = File::create_new(dir.join("labels.json"))?;
    serde_json::to_writer_pretty(&mut file, &labels)?;
    file.sync_all()?;
    Ok(())
}

#[test]
fn archived_controls() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-controls");
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("controls.json"))?)?;
    let (costs, labels) = report(&dir)?;
    let actual: Vec<Value> = serde_json::from_slice(&serde_json::to_vec(&costs)?)?;
    let masks: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("labels.json"))?)?;
    assert_eq!(labels, masks);
    assert_eq!(actual, expected);
    let raw = fs::read_to_string(dir.join("1.log"))?;
    let serial = verified_serial(&raw)?;
    assert!(compare(&serial.replacen("control-peer 1 ", "control-peer 2 ", 1)).is_err());
    assert!(compare(&serial.replacen("control-batch 1 ", "control-batch 1 0 ", 1)).is_err());
    Ok(())
}

// Each orientation of an odd/even pair gives each label one first call.
// Keep the two highest observations per label per scope. Histories with
// identical maxima give identical p99s under every possible continuation.
type Observation = [[u32; 3]; 2];
type Peaks = [[[u32; 2]; 3]; 2];

fn label_counts(rows: &[Observation]) -> Result<[u64; 8]> {
    use std::collections::BTreeMap;
    ensure!((2..=100).contains(&rows.len()) && rows.len() % 2 == 0);
    let mut states = BTreeMap::from([(Peaks::default(), 1u64)]);
    for block in rows.chunks_exact(2) {
        let mut next = BTreeMap::new();
        for (prior, weight) in states {
            for flip in 0..2 {
                let mut peaks = prior;
                for row in block {
                    for (label, scopes) in peaks.iter_mut().enumerate() {
                        for (pair, value) in scopes.iter_mut().zip(row[label ^ flip]) {
                            if value > pair[1] {
                                *pair = [pair[0].max(value), pair[0].min(value)];
                            }
                        }
                    }
                }
                *next.entry(peaks).or_insert(0u64) += weight;
                ensure!(next.len() <= 100_000, "control state limit");
            }
        }
        states = next;
    }
    let mut counts = [0; 8];
    for ([a, b], weight) in states {
        let mut mask = 0;
        for i in 0..3 {
            if 10 * u64::from(b[i][1]) >= 11 * u64::from(a[i][1]) {
                mask |= 1 << i;
            }
        }
        counts[mask] += weight;
    }
    ensure!(counts.iter().sum::<u64>() == 1 << (rows.len() / 2));
    Ok(counts)
}

#[test]
fn exhaustive_label_check() -> Result<()> {
    ensure!(label_counts(&[]).is_err());
    ensure!(label_counts(&[[[1; 3]; 2]; 3]).is_err());
    ensure!(label_counts(&[[[1; 3]; 2]; 102]).is_err());
    let equal = [[[10, 20, 30], [11, 20, 31]]; 2];
    assert_eq!(label_counts(&equal)?, [1, 1, 0, 0, 0, 0, 0, 0]);
    for n in (2..=18).step_by(2) {
        let rows = (0..n)
            .map(|i| {
                let a = 1 + i * 7 % 11;
                let b = 1 + i * 3 % 13;
                let c = 1 + i * 9 % 7;
                let d = 1 + i * 5 % 8;
                [[a, c, a + c], [b, d, b + d]]
            })
            .collect::<Vec<_>>();
        let mut expected = [0; 8];
        for flips in 0..(1usize << (n / 2)) {
            let mut mask = 0;
            for scope in 0..3 {
                let second = |label: usize| {
                    let mut values = rows
                        .iter()
                        .enumerate()
                        .map(|(i, row)| row[label ^ ((flips >> (i / 2)) & 1)][scope])
                        .collect::<Vec<_>>();
                    values.sort_unstable();
                    values[values.len() - 2]
                };
                if second(1) * 10 >= second(0) * 11 {
                    mask |= 1 << scope;
                }
            }
            expected[mask] += 1;
        }
        assert_eq!(label_counts(&rows)?, expected);
    }
    Ok(())
}

#[path = "trace_equal.rs"]
mod equal;

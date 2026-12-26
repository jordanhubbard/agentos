// SPDX-License-Identifier: BSD-2-Clause
//! Sensitivity of identical-work controls. Never used for qualification.
use super::*;

// Count balanced swaps for which 20 * A[rank_a] <= 19 * B[rank_b].
// A miss includes equality. Rank indices start at zero.
fn misses(rows: &[[u32; 2]], rank_a: usize, rank_b: usize) -> u64 {
    let mut count = 0;
    // Each assignment selects one unique A pivot. Break ties by source
    // index only for locating it. B comparisons always use actual ticks.
    for (i, pair) in rows.iter().enumerate() {
        for (side, &pivot) in pair.iter().enumerate() {
            let mut states = vec![(0usize, 0usize, 1u64)];
            let width = rank_b + 1;
            let mut weights = vec![0u64; (rank_a + 1) * width];
            let mut touched = Vec::new();
            for (block, pair) in rows.chunks_exact(2).enumerate() {
                for flip in 0..2 {
                    if block == i / 2 && flip != side {
                        continue;
                    }
                    let mut earlier = 0;
                    let mut faster = 0;
                    for (j, times) in pair.iter().enumerate() {
                        earlier += usize::from((times[flip], 2 * block + j) < (pivot, i));
                        faster +=
                            usize::from(19 * u64::from(times[1 - flip]) < 20 * u64::from(pivot));
                    }
                    let remaining = rows.len() - 2 * (block + 1);
                    for &(a, b, weight) in &states {
                        let (a, b) = (a + earlier, b + faster);
                        if a > rank_a || a + remaining < rank_a || b > rank_b {
                            continue;
                        }
                        let slot = a * width + b;
                        if weights[slot] == 0 {
                            touched.push((a, b, slot));
                        }
                        weights[slot] += weight;
                    }
                }
                states.clear();
                for (a, b, slot) in touched.drain(..) {
                    states.push((a, b, std::mem::take(&mut weights[slot])));
                }
                if states.is_empty() {
                    break;
                }
            }
            // No samples remain, so a == rank_a and b <= rank_b.
            count += states.iter().map(|s| s.2).sum::<u64>();
        }
    }
    count
}

// The two central ranks bound the average used by the actual gate.
// Comparing the larger A to the smaller B is sufficient for a miss.
// Comparing the smaller A to the larger B is necessary for a miss.
fn median_bounds(rows: &[[u32; 2]]) -> Result<[u64; 2]> {
    ensure!((2..=100).contains(&rows.len()) && rows.len() % 2 == 0);
    ensure!(rows.iter().flatten().all(|&t| t > 0));
    let hi = rows.len() / 2;
    let lo = hi - 1;
    let lower = misses(rows, hi, lo);
    let upper = misses(rows, lo, hi);
    ensure!(lower <= upper && upper <= 1u64 << hi);
    Ok([lower, upper])
}

#[test]
fn balanced_rank_bounds() -> Result<()> {
    assert!(median_bounds(&[]).is_err());
    assert!(median_bounds(&[[1, 1]; 3]).is_err());
    assert!(median_bounds(&[[1, 1]; 102]).is_err());
    assert!(median_bounds(&[[1, 0]; 2]).is_err());
    assert_eq!(median_bounds(&[[19, 20]; 2])?, [1, 1]);
    assert_eq!(median_bounds(&[[u32::MAX; 2]; 100])?, [0, 0]);
    for n in (2..=20).step_by(2) {
        let rows: Vec<_> = (0..n)
            .map(|i| [19 + (i * 5 % 9) as u32, 19 + (i * 7 % 11) as u32])
            .collect();
        let mut counts = [0u64; 3];
        let hi = n / 2;
        for mask in 0usize..1 << hi {
            let sample = |side: usize| {
                let mut v: Vec<_> = rows
                    .iter()
                    .enumerate()
                    .map(|(i, pair)| pair[side ^ ((mask >> (i / 2)) & 1)])
                    .collect();
                v.sort_unstable();
                [v[hi - 1], v[hi]]
            };
            let [a, b] = sample(0);
            let [c, d] = sample(1);
            counts[0] += u64::from(20 * b <= 19 * c);
            counts[1] += u64::from(20 * (a + b) <= 19 * (c + d));
            counts[2] += u64::from(20 * a <= 19 * d);
        }
        assert!(counts[0] <= counts[1] && counts[1] <= counts[2]);
        assert_eq!(median_bounds(&rows)?, [counts[0], counts[2]]);
    }
    Ok(())
}

use super::super::super::super::trace_equal_work::MARKER;

pub(super) fn bounds(serial: &str, rows: &[Observation]) -> Result<Value> {
    use super::super::super::super::{
        check_child_authority, check_fixed_pressure, live_trace_schedule,
    };
    live_trace_schedule(serial)?;
    check_child_authority(serial, false)?;
    check_fixed_pressure(serial, true)?;
    ensure!(serial
        .lines()
        .filter(|l| l.starts_with("[child-spawn-parent] lab "))
        .eq([MARKER]));
    trace_equal_work::check(serial, true)?;
    let mut result = json!({});
    for (i, kind) in ["direct", "batch", "combined"].iter().enumerate() {
        let samples: Vec<_> = rows.iter().map(|r| [r[0][i], r[1][i]]).collect();
        result[*kind] = json!(median_bounds(&samples)?);
    }
    Ok(result)
}

#[test]
fn current_equal_controls() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-equal");
    let read = |prefix: &str, i: usize| calls::read_boot_log(&dir, &format!("{prefix}{i}"), 0);
    for (prefix, files) in [("", ""), ("integrated", "integrated-")] {
        let (costs, counts) = report_from(|i| {
            let raw = read(prefix, i)?;
            ensure!(raw.contains("[xtask:test] diagnostic equal work ") == !prefix.is_empty());
            Ok(raw)
        })?;
        for (name, report) in [("controls", costs), ("labels", counts)] {
            let expected: Value =
                serde_json::from_slice(&fs::read(dir.join(format!("{files}{name}.json")))?)?;
            assert_eq!(
                serde_json::from_slice::<Value>(&serde_json::to_vec(&report)?)?,
                expected
            );
        }
    }

    let raw = read("integrated", 1)?;
    let serial = verified_serial(&raw)?;
    for bad in [
        serial.replacen("control-peer 1 ", "control-batch 1 ", 1),
        serial.replace(MARKER, ""),
        format!("{serial}\n control-peer 101 99 100"),
        serial.replacen("control-batch 100 ", "control-batch 100 62500000 ", 1),
    ] {
        assert!(trace_equal_work::check(&bad, true).is_err());
    }
    let mixed = report_from(|i| read(if i == 1 { "" } else { "integrated" }, i));
    assert!(mixed
        .unwrap_err()
        .to_string()
        .contains("mixed control images"));
    let changed = report_from(|_| {
        Ok(raw.replacen(
            "diagnostic equal work {",
            "diagnostic equal work {\"extra\":true,",
            1,
        ))
    });
    assert!(changed
        .unwrap_err()
        .to_string()
        .contains("changed equal work report"));
    Ok(())
}

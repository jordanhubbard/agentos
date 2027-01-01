// SPDX-License-Identifier: BSD-2-Clause
//! Retain the generation and arm of each guest-clock retry span.
use super::*;
use crate::cmd_test::qualification::trace_series::{RATIO_EDGES, SERIAL10_EDGES};
use crate::cmd_test::summarize_ticks;

type Savings = [[u64; 100]; 2];

fn aggregate(report: &Report) -> Result<[[Savings; 2]; 2]> {
    // Endpoint, first or repeated, arm, generation.
    let mut totals = [[[[0; 100]; 2]; 2]; 2];
    for (role, rows) in report.intervals.iter().enumerate() {
        ensure!(rows.len() == 12800, "missing endpoint attempts");
        let mut counts = [[0u64; 3]; 2];
        for (seq, row) in rows.iter().enumerate() {
            let generation = seq / 128;
            let arm = (generation + 1 + (seq % 128) / 64) % 2;
            ensure!(row.refusals > 0 || row.ticks[0] == 0);
            ensure!(row.refusals > 1 || row.ticks[1] == 0);
            counts[arm][0] += 1;
            counts[arm][1] += u64::from(row.refusals > 0);
            counts[arm][2] += u64::from(row.refusals);
            for (k, ticks) in row.ticks.iter().enumerate() {
                totals[role][k][arm][generation] += ticks;
            }
        }
        for (arm, expected) in counts.iter().enumerate() {
            let mut actual = [0u64; 3];
            for sides in &report.bins[arm] {
                let s = &sides[role];
                actual[0] += u64::from(s.calls);
                actual[1] += u64::from(s.retried);
                actual[2] += u64::from(s.rejected);
            }
            ensure!(
                actual == *expected && actual[0] == 6400,
                "retry count mismatch"
            );
        }
    }
    Ok(totals)
}

fn adjusted(batch: &[u32], saved: &[u64; 100]) -> Result<Vec<u32>> {
    ensure!(batch.len() == 100);
    batch
        .iter()
        .zip(saved)
        .map(|(&elapsed, &ticks)| {
            let left = elapsed
                .checked_sub(u32::try_from(ticks)?)
                .context("retry credit exceeds batch")?;
            Ok(left.max(1))
        })
        .collect()
}

fn outcomes(key: &TimingKey, plain: &[u32], traced: &[u32]) -> Result<[bool; 2]> {
    let add = |a: &[u32], b: &[u32]| -> Result<Vec<u32>> {
        ensure!(a.len() == 100 && b.len() == 100);
        a.iter()
            .zip(b)
            .map(|(x, y)| x.checked_add(*y).context("combined overflow"))
            .collect()
    };
    let pair = summarize_ticks(add(&key[0].0, plain)?, add(&key[0].1, traced)?, 65);
    let batch = summarize_ticks(plain.to_vec(), traced.to_vec(), 64);
    Ok([
        batch["within_cost_target"] == true,
        pair["within_cost_target"] == true,
    ])
}

// These phases start after the last measured STATUS call. Do not
// credit any part of them against kernel retry time a second time.
fn remaining(key: &TimingKey, phases: &[[u32; 3]; 100]) -> Result<Value> {
    for (&total, row) in key[1].1.iter().zip(phases) {
        ensure!(
            row.iter().copied().map(u64::from).sum::<u64>() < u64::from(total),
            "no time left for batch decisions"
        );
    }
    let bounds = wake_bounds(key, phases);
    let mut result = json!({});
    for (scope, values) in bounds.as_object().context("phase bounds")? {
        let caps = &values["minimum_cap_ticks"];
        for k in ["batch", "combined"] {
            ensure!(caps[k].is_u64() == (values[k]["within_cost_target"] == true));
            ensure!((caps[k] == 0) == (bounds["observed"][k]["within_cost_target"] == true));
        }
        result[scope] = caps["both"].clone();
    }
    Ok(result)
}

fn analyze_ranks(key: &TimingKey, report: &Report, phases: &[[u32; 3]; 100]) -> Result<Value> {
    let totals = aggregate(report)?;
    let (plain, traced) = &key[1];
    let mut result = json!({"observed":outcomes(key,plain,traced)?});
    result["post"] = remaining(key, phases)?;
    for (role, roles) in [("call", 0..1), ("reply", 1..2), ("both", 0..2)] {
        for (class, classes) in [("first", 0..1), ("later", 1..2), ("all", 0..2)] {
            let mut saved: Savings = [[0; 100]; 2];
            for endpoint in &totals[roles.clone()] {
                for row in &endpoint[classes.clone()] {
                    for (arm, values) in row.iter().enumerate() {
                        for (dst, &ticks) in saved[arm].iter_mut().zip(values) {
                            *dst += ticks;
                        }
                    }
                }
            }
            let control = adjusted(plain, &saved[0])?;
            let trial = adjusted(traced, &saved[1])?;
            let optimistic = outcomes(key, plain, &trial)?;
            let (batch, combined) = post::batch_minima(key, &trial);
            ensure!(optimistic == [batch.is_some(), combined.is_some()]);
            result[role][class] = json!({"ticks":saved.map(|v|v.iter().sum::<u64>()),
                "max_ticks":saved.map(|v|*v.iter().max().unwrap()),
                "optimistic":optimistic,"minimum_caps":[batch,combined],
                "symmetric":outcomes(key,&control,&trial)?});
            if class == "all" {
                result[role]["post"] = remaining(&[key[0].clone(), (control, trial)], phases)?;
            }
        }
    }
    Ok(result)
}

#[test]
#[ignore = "requires make qualification-trace-retry-ranks-replay"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut records = Vec::new();
    for (suite, profile, image) in [
        ("trace-budget-edges", "serial20", QUEUE_EDGES),
        ("trace-refill-pair", "ratio", RATIO_EDGES),
        ("trace-serial10", "serial10", SERIAL10_EDGES),
    ] {
        captures_at(
            &root.join(suite),
            image,
            profile,
            &mut seen,
            |dir, name, rows, bins, (key, phases)| {
                let report = analyze_budget(dir, name, rows, bins)?;
                let ranks = analyze_ranks(key, &report, phases)?;
                records.push(json!({"profile":profile,"boot":name,"ranks":ranks}));
                Ok(())
            },
        )?;
    }
    ensure!(records.len() == 9 && seen.len() == 12);
    println!("RETRY_RANKS {}", serde_json::to_string(&records)?);
    Ok(())
}

#[test]
fn preserves_arm_order_and_disjoint_credits() -> Result<()> {
    let mut report = Report::default();
    for role in 0..2 {
        report.intervals[role] = vec![RetryTicks::default(); 12800];
        for arm in 0..2 {
            report.bins[arm][0][role].calls = 6400;
        }
    }
    // First two generations run traced/plain and plain/traced respectively.
    for (role, seq, arm, n) in [
        (0, 63, 1, 11),
        (1, 64, 0, 13),
        (1, 128, 0, 17),
        (0, 192, 1, 19),
    ] {
        report.intervals[role][seq] = RetryTicks {
            refusals: 2,
            ticks: [n, 1],
        };
        report.bins[arm][0][role].retried += 1;
        report.bins[arm][0][role].rejected += 2;
    }
    let t = aggregate(&report)?;
    assert_eq!(t[0][0][1][..2], [11, 19]);
    assert_eq!(t[1][0][0][..2], [13, 17]);
    assert_eq!(t[1][1][0][..2], [1, 1]);
    report.intervals[1][128].refusals = 1;
    ensure!(aggregate(&report).is_err());
    report.intervals[1][128].ticks[1] = 0;
    ensure!(aggregate(&report).is_err());
    report.bins[0][0][1].rejected -= 1;
    aggregate(&report)?;
    report.intervals[0].pop();
    ensure!(aggregate(&report).is_err());
    Ok(())
}

#[test]
fn strict_caps_and_generation_pairing() -> Result<()> {
    let mut key = [
        (vec![100; 100], vec![100; 100]),
        (vec![100; 100], vec![100; 100]),
    ];
    key[1].1[0] = 150;
    key[1].1[1] = 120;
    let mut credit = [0; 100];
    credit[1] = 10;
    let floor = adjusted(&key[1].1, &credit)?;
    // Exactly 10 percent is a miss. The combined limit differs.
    assert_eq!(outcomes(&key, &key[1].0, &floor)?, [false, true]);
    assert_eq!(post::batch_minima(&key, &floor), (None, Some(1)));
    credit[1] = 11;
    let floor = adjusted(&key[1].1, &credit)?;
    assert_eq!(post::batch_minima(&key, &floor), (Some(11), Some(1)));
    key[0].1[2] = 130;
    assert_eq!(outcomes(&key, &key[1].0, &floor)?, [true, false]);
    credit[1] = 121;
    ensure!(adjusted(&key[1].1, &credit).is_err());
    Ok(())
}

#[test]
fn remaining_requires_disjoint_ticks() -> Result<()> {
    let key = [
        (vec![100; 100], vec![100; 100]),
        (vec![100; 100], vec![110; 100]),
    ];
    let mut phases = [[0, 3, 2]; 100];
    let report = remaining(&key, &phases)?;
    ensure!(report["signal"].is_null() && report["wait"].is_null());
    ensure!(report["signal_wait"] == 5 && report["all"] == 5);
    phases[99] = [109, 1, 0];
    ensure!(remaining(&key, &phases).is_err());
    phases[99] = [u32::MAX, 1, 0];
    ensure!(remaining(&key, &phases).is_err());
    Ok(())
}

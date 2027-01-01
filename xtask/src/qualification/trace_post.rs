// SPDX-License-Identifier: BSD-2-Clause
//! Optimistic limits for changes confined to direct work after STATUS
//! and batch work, including shared per-call savings across both.
//! The original verdict always uses the actual unmodified durations.
use super::super::super::summarize_ticks;
use super::{json, TimingKey, Value};
use anyhow::{ensure, Result};

// What if every traced call took the same number of ticks after IPC?
// A constant keeps the IPC ranks intact. Negative values mean even a
// zero-cost writer would miss that limit with the observed IPC samples.
pub(super) fn direct_budget(pair: &(Vec<u32>, Vec<u32>), ipc: &[u32]) -> Result<Value> {
    let (plain, traced) = pair;
    ensure!(plain.len() == 100 && traced.len() == 100 && ipc.len() == 100);
    let mut post = [Vec::new(), Vec::new()];
    for (i, (&elapsed, &returned)) in traced.iter().zip(ipc).enumerate() {
        ensure!(returned > 0 && returned <= elapsed);
        post[i % 2].push(elapsed - returned);
    }
    let [first, second] = post.map(|mut ticks| {
        ticks.sort_unstable();
        (f64::from(ticks[24]) + f64::from(ticks[25])) / 2.0
    });
    let ranks = |samples: &[u32]| {
        let mut sorted = samples.to_vec();
        sorted.sort_unstable();
        (
            i64::from(sorted[49]) + i64::from(sorted[50]),
            i64::from(sorted[98]),
        )
    };
    let (base, tail) = ranks(plain);
    let (calls, slow) = ranks(ipc);
    // Strict bounds on integer ticks. Adding t to both middle samples
    // adds 2t to their sum. Subtract one before rounding down at equality.
    let rate = (20 * base - 19 * calls - 1).div_euclid(38);
    let latency = (11 * tail - 10 * slow - 1).div_euclid(10);
    Ok(json!({"rate_ticks":rate, "latency_ticks":latency,
              "post_median_traced_first":first, "post_median_traced_second":second}))
}

#[test]
fn constant_post_budget_preserves_strict_ranks() -> Result<()> {
    let mut pair = (vec![190; 100], vec![200; 100]);
    let mut ipc = vec![190; 100];
    for i in (1..100).step_by(2) {
        pair.1[i] += 1;
    }
    let report = direct_budget(&pair, &ipc)?;
    ensure!(report["rate_ticks"] == 9 && report["latency_ticks"] == 18);
    ensure!(report["post_median_traced_first"] == 10.0);
    ensure!(report["post_median_traced_second"] == 11.0);
    ipc[0] = 209;
    ensure!(direct_budget(&pair, &ipc).is_err());
    pair.1[0] = 209;
    ensure!(direct_budget(&pair, &ipc)?["latency_ticks"] == 18);
    ipc[1] = 209;
    pair.1[1] = 209;
    ensure!(direct_budget(&pair, &ipc)?["latency_ticks"] == -1);
    ipc.fill(200);
    ensure!(direct_budget(&pair, &ipc)?["rate_ticks"] == -1);
    pair.0[0] += 1;
    pair.0[1..50].fill(191);
    ensure!(direct_budget(&pair, &ipc)?["rate_ticks"] == 0);
    ensure!(direct_budget(&pair, &ipc[1..]).is_err());
    Ok(())
}

fn minimum(plain: &[u32], traced: &[u32], floor: &[u32], calls: u32) -> Option<u32> {
    // Inputs come from checked 100-row series. Combined observations
    // include the same generation's frozen component in both bounds.
    let passes = |cut: u32| {
        let reduced = traced
            .iter()
            .zip(floor)
            .map(|(&duration, &limit)| duration.saturating_sub(cut).max(limit))
            .collect();
        summarize_ticks(plain.to_vec(), reduced, calls)["within_cost_target"] == true
    };
    first_pass(traced.iter().zip(floor).map(|(a, b)| a - b).max()?, passes)
}

fn first_pass(mut hi: u32, passes: impl Fn(u32) -> bool) -> Option<u32> {
    if !passes(hi) {
        return None;
    }
    // Every order statistic is nonincreasing as the cut grows.
    let mut lo = 0;
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if passes(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

fn sum(a: &[u32], b: &[u32]) -> Vec<u32> {
    a.iter().zip(b).map(|(x, y)| x + y).collect()
}

// Fewest generations whose traced time would have to improve to meet
// BOTH strict limits. A change can go all the way to that generation's
// floor. Shorter is always better, so some optimum uses only endpoints.
fn changed_generations(plain: &[u32], traced: &[u32], floor: &[u32]) -> Option<usize> {
    let mut base = plain.to_vec();
    base.sort_unstable();
    let middle = (20 * (u64::from(base[49]) + u64::from(base[50])) - 1) / 19;
    let tail = (11 * u64::from(base[98]) - 1) / 10;
    let mut rows: Vec<_> = traced.iter().copied().zip(floor.iter().copied()).collect();
    rows.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut candidates: Vec<_> = traced.iter().chain(floor).copied().collect();
    candidates.sort_unstable();
    candidates.dedup();
    let mut best = None;
    for first in candidates.into_iter().map(u64::from) {
        if first > tail || first * 2 > middle {
            break;
        }
        // Rank 50 <= first, rank 51 <= middle - first, rank 99 <= tail.
        // Process nested thresholds in increasing order. Of the available
        // crossings prefer the largest original duration: replacing a
        // smaller crossing with it cannot reduce coverage at a later bound.
        let mut selected = [false; 100];
        let mut count = 0;
        for (bound, rank) in [(first, 50), (tail.min(middle - first), 51), (tail, 99)] {
            let mut covered = rows
                .iter()
                .enumerate()
                .filter(|(i, (t, _))| selected[*i] || u64::from(*t) <= bound)
                .count();
            for (i, &(t, low)) in rows.iter().enumerate() {
                if covered >= rank {
                    break;
                }
                if !selected[i] && u64::from(t) > bound && u64::from(low) <= bound {
                    selected[i] = true;
                    covered += 1;
                    count += 1;
                }
            }
            if covered < rank {
                break;
            }
            if rank == 99 {
                best = Some(best.map_or(count, |old: usize| old.min(count)));
            }
        }
        if best == Some(0) {
            break;
        }
    }
    best
}

pub(super) fn report(key: &TimingKey, ipc: &[u32]) -> Value {
    let [(plain, traced), (control, batch)] = key;
    let direct = minimum(plain, traced, ipc, 1);
    let combined = minimum(
        &sum(plain, control),
        &sum(traced, batch),
        &sum(ipc, batch),
        65,
    );
    let batch_ok =
        summarize_ticks(control.clone(), batch.clone(), 64)["within_cost_target"] == true;
    let all = direct
        .zip(combined)
        .filter(|_| batch_ok)
        .map(|(a, b)| a.max(b));
    json!({"direct_ticks":direct,"combined_ticks":combined,"batch_pass":batch_ok,"all_ticks":all})
}

// Three independent sensitivity questions. The 50 ms allowance is a
// hypothetical saving, not an attribution to refill waits or the writer.
pub(super) fn minimum_generations(key: &TimingKey, ipc: &[u32]) -> Value {
    let [(plain, traced), (control, batch)] = key;
    let one_period: Vec<_> = batch
        .iter()
        .map(|t| t.saturating_sub(3_125_000).max(1))
        .collect();
    json!({
        "direct_to_ipc":changed_generations(plain, traced, ipc),
        "batch_up_to_50ms":changed_generations(control, batch, &one_period),
        "combined_batch_up_to_50ms":changed_generations(
            &sum(plain, control), &sum(traced, batch), &sum(traced, &one_period)),
    })
}

// Each traced batch may save min(cap, measured removable time).
// The same saving applies to its combined sample. Each rank is
// monotone in cap, so the larger finite minimum satisfies both.
pub(super) fn batch_minima(key: &TimingKey, floor: &[u32]) -> (Option<u32>, Option<u32>) {
    let [(plain, direct), (control, batch)] = key;
    assert_eq!(floor.len(), 100);
    assert!(floor
        .iter()
        .zip(batch)
        .all(|(&low, &ticks)| low > 0 && low <= ticks));
    (
        minimum(control, batch, floor, 64),
        minimum(
            &sum(plain, control),
            &sum(direct, batch),
            &sum(direct, floor),
            65,
        ),
    )
}

// Give a batch optimization every tick down to one, even time spent
// off CPU. This lower bound cannot identify a source of real savings.
#[cfg(test)]
pub(super) fn batch_report(key: &TimingKey) -> Value {
    let (plain, direct) = &key[0];
    let (batch_cut, combined) = batch_minima(key, &[1; 100]);
    let direct_ok = summarize_ticks(plain.clone(), direct.clone(), 1)["within_cost_target"] == true;
    let all = batch_cut
        .zip(combined)
        .filter(|_| direct_ok)
        .map(|(a, b)| a.max(b));
    json!({"batch_ticks":batch_cut,"combined_ticks":combined,"direct_pass":direct_ok,"all_ticks":all})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_period_respects_remaining_work_and_generation_pairing() {
        let mut key = [
            (vec![100; 100], vec![100; 100]),
            (vec![100; 100], vec![100; 100]),
        ];
        key[0].1[0] = 120;
        key[1].1[1] = 120;
        let counts = minimum_generations(&key, &[100; 100]);
        assert_eq!(counts["direct_to_ipc"], 0);
        assert_eq!(counts["batch_up_to_50ms"], 0);
        assert_eq!(counts["combined_batch_up_to_50ms"], 1);
        key[1].1.swap(0, 1);
        assert_eq!(
            minimum_generations(&key, &[100; 100])["combined_batch_up_to_50ms"],
            0
        );
        key[1].1[0..2].fill(3_125_110);
        key[0].1[0..2].fill(110);
        let counts = minimum_generations(&key, &key[0].1);
        assert!(counts["direct_to_ipc"].is_null());
        assert!(counts["batch_up_to_50ms"].is_null());
        assert!(counts["combined_batch_up_to_50ms"].is_null());
        key[1].1[0] -= 1;
        let counts = minimum_generations(&key, &[100; 100]);
        assert_eq!(counts["direct_to_ipc"], 1);
        assert_eq!(counts["batch_up_to_50ms"], 1);
        assert_eq!(counts["combined_batch_up_to_50ms"], 1);
    }

    #[test]
    fn changed_generations_preserve_joint_ranks() {
        let mut measured = [100; 100];
        measured[49..].fill(106);
        measured[98..].fill(110);
        // A single change can repair the median and the second-largest
        // observation together. Changing only a central value cannot.
        assert_eq!(
            changed_generations(&[100; 100], &measured, &[100; 100]),
            Some(1)
        );
        let mut floor = [100; 100];
        floor[98..].fill(109);
        assert_eq!(changed_generations(&[100; 100], &measured, &floor), Some(2));
        floor[98..].fill(110);
        assert_eq!(changed_generations(&[100; 100], &measured, &floor), None);
        // Equality at 5% loss fails. One central value must move by one.
        assert_eq!(
            changed_generations(&[190; 100], &[200; 100], &[199; 100]),
            Some(50)
        );
        assert_eq!(
            changed_generations(&[u32::MAX; 100], &[u32::MAX; 100], &[1; 100]),
            Some(0)
        );
    }

    #[test]
    fn changed_generations_match_exhaustive_subsets() {
        // Only eight samples are editable. Try every subset, retaining
        // the original 100-sample denominator and strict tick tests.
        for seed in 0..80u32 {
            let mut measured = [106; 100];
            measured[..(44 + seed as usize % 9)].fill(100);
            let mut low = measured;
            for i in 0..8 {
                let high = 102 + (seed * 11 + i as u32 * 7) % 12;
                measured[92 + i] = high;
                low[92 + i] = high - (seed * 3 + i as u32 * 5) % 14;
            }
            let mut expected = None;
            for mask in 0..256u32 {
                let mut trial = measured;
                for i in 0..8 {
                    if mask & (1 << i) != 0 {
                        trial[92 + i] = low[92 + i];
                    }
                }
                trial.sort_unstable();
                if 19 * (trial[49] + trial[50]) < 4000 && trial[98] < 110 {
                    let edits = mask.count_ones() as usize;
                    expected = Some(expected.map_or(edits, |old: usize| old.min(edits)));
                }
            }
            assert_eq!(
                changed_generations(&[100; 100], &measured, &low),
                expected,
                "seed {seed}"
            );
        }
    }

    #[test]
    fn batch_cut_keeps_direct_outliers_and_strict_limits() {
        let mut key = [
            (vec![100; 100], vec![100; 100]),
            (vec![100; 100], vec![100; 100]),
        ];
        assert_eq!(batch_report(&key)["all_ticks"], 0);
        // Separate outliers pass each individual p99 but their paired
        // totals both hit the strict limit of 220.
        key[0].1[0] = 120;
        key[1].1[1] = 120;
        assert_eq!(batch_report(&key)["all_ticks"], 1);
        key[1].1[0] = 120;
        key[1].1[1] = 100;
        assert_eq!(batch_report(&key)["all_ticks"], 0);
        key[1].1.fill(106);
        assert_eq!(batch_report(&key)["all_ticks"], 1);
        key[0].1[1] = 219;
        let report = batch_report(&key);
        assert_eq!(report["batch_ticks"], 1);
        assert!(report["all_ticks"].is_null());
        key[0].1[0] = 219;
        assert!(batch_report(&key)["combined_ticks"].is_null());
    }

    #[test]
    fn exhaustive_cuts_match_sorted_integer_limits() {
        for offset in 0..20 {
            let plain = vec![100; 100];
            let traced: Vec<u32> = (0..100)
                .map(|i| 91 + offset + (i * 7 + offset) % 17)
                .collect();
            let floor: Vec<u32> = traced
                .iter()
                .enumerate()
                .map(|(i, t)| t - (i as u32 + offset) % 7 - 6)
                .collect();
            let oracle = (0..=12).find(|&cut| {
                let mut v: Vec<_> = (0..100).map(|i| (traced[i] - cut).max(floor[i])).collect();
                v.sort();
                19 * (v[49] + v[50]) < 4000 && v[98] < 110
            });
            assert_eq!(minimum(&plain, &traced, &floor, 1), oracle);
        }
    }

    #[test]
    fn joint_limit_preserves_pairing_and_batch_misses() {
        let mut key = [
            (vec![100; 100], vec![106; 100]),
            (vec![100; 100], vec![105; 100]),
        ];
        let ipc = vec![90; 100];
        assert_eq!(report(&key, &ipc)["all_ticks"], 1);
        assert!(report(&key, &[106; 100])["all_ticks"].is_null());
        key[1].1[0] = 130;
        key[0].1[1] = 130;
        assert_eq!(report(&key, &ipc)["combined_ticks"], 16);
        key[1].1.swap(0, 1);
        assert_eq!(report(&key, &ipc)["combined_ticks"], 1);
        key[1].1.fill(106);
        assert!(report(&key, &ipc)["all_ticks"].is_null());
        key[1].1.fill(100);
        key[0].1.fill(100);
        assert_eq!(report(&key, &ipc)["all_ticks"], 0);
    }
}

// A fixed per-STATUS saving can affect only the through-return part of
// direct. Optimistically give the entire batch (even drain) to 64 calls.
// Keep each observed plain sample and both traced components together.
// The least passing cap is a lower bound for work removed without changing
// scheduling. It cannot predict the effect of a new schedule.
pub(super) fn service_cut(key: &TimingKey, ipc: &[u32]) -> Result<Value> {
    let [(plain, direct), (control, batch)] = key;
    for ticks in [plain.as_slice(), direct, control, batch, ipc] {
        ensure!(ticks.len() == 100 && ticks.iter().all(|&v| v > 0 && v < 62_500_000));
    }
    ensure!(ipc.iter().zip(direct).all(|(a, b)| a <= b));
    let reduce = |i: usize, cap: u32| {
        let single = direct[i] - cap.min(ipc[i] - 1);
        let group = batch[i].saturating_sub(cap.saturating_mul(64)).max(1);
        [single, group, single + group]
    };
    let minimum_for = |index: usize, base: &[u32], calls: u32| {
        first_pass(62_500_000, |cap| {
            let samples = (0..100).map(|i| reduce(i, cap)[index]).collect();
            summarize_ticks(base.to_vec(), samples, calls)["within_cost_target"] == true
        })
    };
    let one = minimum_for(0, plain, 1);
    let many = minimum_for(1, control, 64);
    let both = minimum_for(2, &sum(plain, control), 65);
    // All six constraints are monotone in the same cap.
    let all = one.zip(many).zip(both).map(|((a, b), c)| a.max(b).max(c));
    Ok(json!({"direct":one,"batch":many,"combined":both,"all":all}))
}

#[test]
fn service_cut_respects_ranks_and_post_return_floor() -> Result<()> {
    let mut key = [
        (vec![190; 100], vec![200; 100]),
        (vec![190; 100], vec![264; 100]),
    ];
    let mut ipc = vec![200; 100];
    // 200 is exactly the excluded rate limit. 264-64 is too. The sum drops by 65 to 399.
    let r = service_cut(&key, &ipc)?;
    assert_eq!(r, json!({"direct":1,"batch":2,"combined":1,"all":2}));
    ipc.fill(1);
    assert!(service_cut(&key, &ipc)?["all"].is_null());
    key[0].1.fill(190);
    key[1].1.fill(190);
    // Two exempt maxima on different generations make the sum fail.
    // IPC is already at the one-tick floor.
    // A cap of one leaves both sums above 418.
    key[0].1[0] = 300;
    key[1].1[1] = 300;
    let r = service_cut(&key, &ipc)?;
    assert_eq!(r, json!({"direct":0,"batch":0,"combined":2,"all":2}));
    key[1].1.swap(0, 1);
    assert_eq!(service_cut(&key, &ipc)?["all"], 0);
    ipc[2] = 191;
    assert!(service_cut(&key, &ipc).is_err());
    assert!(service_cut(&key, &ipc[..99]).is_err());
    ipc[2] = 0;
    assert!(service_cut(&key, &ipc).is_err());
    Ok(())
}

#[test]
fn service_cut_matches_integer_enumeration() -> Result<()> {
    // Enumerate caps directly on nonuniform data with different direct,
    // batch and combined rank orders. Include an unreachable IPC floor.
    for seed in 0..24u32 {
        let mut key = [(vec![100; 100], Vec::new()), (vec![200; 100], Vec::new())];
        let mut ipc = Vec::new();
        for i in 0..100 {
            let call = 1 + (i * 7 + seed) % 23;
            ipc.push(call);
            key[0].1.push(77 + seed + call);
            key[1].1.push(130 + (i * 17 + seed) % 140);
        }
        let expected = (0..=23).find(|&cap| {
            let mut samples = [[0u32; 100]; 3];
            for i in 0..100 {
                samples[0][i] = key[0].1[i] - ipc[i] + ipc[i].saturating_sub(cap).max(1);
                samples[1][i] = key[1].1[i].saturating_sub(64 * cap).max(1);
                samples[2][i] = samples[0][i] + samples[1][i];
            }
            samples.iter_mut().zip([100, 200, 300]).all(|(row, base)| {
                row.sort_unstable();
                19 * (row[49] + row[50]) < 40 * base && 10 * row[98] < 11 * base
            })
        });
        assert_eq!(service_cut(&key, &ipc)?["all"], json!(expected));
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Sensitivity to a uniform ceiling on traced direct IPC alone. This
//! never supplies timings to the gate or predicts a different schedule.
use super::super::super::summarize_ticks;
use super::{json, TimingKey, Value};

// The caller validated all 100 positive IPC intervals against their
// corresponding totals. Each reduced duration is monotone in the
// ceiling, hence both order statistics and the joint feasible interval.
fn ceiling(plain: &[u32], traced: &[u32], ipc: &[u32]) -> Option<u32> {
    let passes = |cap| {
        let adjusted = traced
            .iter()
            .zip(ipc)
            .map(|(&total, &call)| total - call.saturating_sub(cap))
            .collect();
        summarize_ticks(plain.to_vec(), adjusted, 1)["within_cost_target"] == true
    };
    let mut high = *ipc.iter().max()?;
    let mut low = 1;
    if !passes(low) {
        return None;
    }
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if passes(mid) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    Some(low)
}

pub(super) fn report(key: &TimingKey, ipc: &[u32]) -> Value {
    let [(plain, traced), (control, batch)] = key;
    let sum = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<_>>();
    let direct = ceiling(plain, traced, ipc);
    let combined = ceiling(&sum(plain, control), &sum(traced, batch), ipc);
    let batch_ok =
        summarize_ticks(control.clone(), batch.clone(), 64)["within_cost_target"] == true;
    let joint = direct
        .zip(combined)
        .filter(|_| batch_ok)
        .map(|(a, b)| a.min(b));
    let detail = |limit: Option<u32>| {
        limit.map(|ticks| {
            let affected = ipc.iter().filter(|&&n| n > ticks).count();
            json!({"ticks":ticks, "affected_calls":affected})
        })
    };
    json!({"direct":detail(direct), "combined":detail(combined),
           "batch_pass":batch_ok, "all":detail(joint)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_exhaustive_rank_checks() {
        for offset in 0..25 {
            let ipc: Vec<u32> = (0..100).map(|i| 1 + (i * 13 + offset) % 29).collect();
            let traced: Vec<_> = ipc
                .iter()
                .enumerate()
                .map(|(i, t)| t + offset + i as u32 % 5)
                .collect();
            let expected = (1..=29).rev().find(|&cap| {
                let mut v: Vec<_> = traced
                    .iter()
                    .zip(&ipc)
                    .map(|(t, n)| t - n + cap.min(*n))
                    .collect();
                v.sort_unstable();
                19 * (v[49] + v[50]) < 800 && v[98] < 22
            });
            assert_eq!(ceiling(&[20; 100], &traced, &ipc), expected);
        }
    }

    #[test]
    fn exact_cutoffs_and_disjoint_tail_generations() {
        assert_eq!(ceiling(&[19; 100], &[20; 100], &[20; 100]), Some(19));
        let mut key = [
            (vec![100; 100], vec![100; 100]),
            (vec![100; 100], vec![100; 100]),
        ];
        key[0].1[0] = 130;
        key[1].1[1] = 130;
        let r = report(&key, &[30; 100]);
        assert_eq!(r["direct"]["affected_calls"], 0);
        assert_eq!(r["all"]["ticks"], 19);
        assert_eq!(r["all"]["affected_calls"], 100);
        assert!(report(&key, &[10; 100])["all"].is_null());
        key[1].1[2] = 110;
        assert!(report(&key, &[30; 100])["all"].is_null());
    }
}

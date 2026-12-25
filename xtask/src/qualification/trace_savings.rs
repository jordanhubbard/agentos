// SPDX-License-Identifier: BSD-2-Clause
//! How much elapsed time must disappear to meet all three p99 limits?
//! Plain ticks and ordering stay fixed. No prediction of rescheduling.
use super::{json, TimingKey, Value};

// With 100 observations each scope may exempt one generation. Record
// which of the direct, batch and combined exemptions have been spent.
// A frozen component must retain its original ticks. A mutable one
// must keep at least one tick. None means this change alone cannot pass.
fn minimum(rows: &[(u64, u64)], limits: [u64; 3], mutable: [bool; 2]) -> Option<u64> {
    let mut cost = [u64::MAX; 8];
    cost[0] = 0;
    for &(a, b) in rows {
        let mut next = [u64::MAX; 8];
        for exempt in 0..8 {
            let x = if exempt & 1 == 0 { a.min(limits[0]) } else { a };
            let y = if exempt & 2 == 0 { b.min(limits[1]) } else { b };
            let sum = if exempt & 4 == 0 {
                (x + y).min(limits[2])
            } else {
                x + y
            };
            let min_direct = if mutable[0] { 1 } else { a };
            let min_batch = if mutable[1] { 1 } else { b };
            if x < min_direct || y < min_batch || sum < min_direct + min_batch {
                continue;
            }
            let reduction = a + b - sum;
            for (used, &previous) in cost.iter().enumerate() {
                if used & exempt == 0 && previous != u64::MAX {
                    let slot = &mut next[used | exempt];
                    *slot = (*slot).min(previous + reduction);
                }
            }
        }
        cost = next;
    }
    cost.into_iter().min().filter(|&n| n != u64::MAX)
}

pub(super) fn report(key: &TimingKey, scopes: &Value) -> Value {
    let limits =
        ["publication", "batch", "combined"].map(|s| scopes[s]["max_ticks"].as_u64().unwrap());
    let rows: Vec<_> = key[0]
        .1
        .iter()
        .zip(&key[1].1)
        .map(|(&a, &b)| (u64::from(a), u64::from(b)))
        .collect();
    json!({
        "both":minimum(&rows,limits,[true,true]),
        "direct_only":minimum(&rows,limits,[true,false]),
        "batch_only":minimum(&rows,limits,[false,true])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compare_to_all_positive_durations() {
        // Two generations suffice to exercise separate and shared exceptions.
        for a in 1..=4 {
            for b in 1..=4 {
                let rows = [(a, 4), (4, b)];
                for limit in 2..=8 {
                    for allowed in [[true, true], [false, true], [true, false]] {
                        let mut best = None;
                        for x in 1..=a {
                            for y in 1..=4 {
                                for z in 1..=4 {
                                    for w in 1..=b {
                                        if (!allowed[0] && (x, z) != (a, 4))
                                            || (!allowed[1] && (y, w) != (4, b))
                                        {
                                            continue;
                                        }
                                        if x.min(z) <= 2
                                            && y.min(w) <= 3
                                            && (x + y).min(z + w) <= limit
                                        {
                                            best = Some(
                                                best.unwrap_or(u64::MAX)
                                                    .min(a + b + 8 - x - y - z - w),
                                            );
                                        }
                                    }
                                }
                            }
                        }
                        assert_eq!(minimum(&rows, [2, 3, limit], allowed), best);
                    }
                }
            }
        }
    }
}

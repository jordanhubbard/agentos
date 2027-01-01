// SPDX-License-Identifier: BSD-2-Clause
//! Offline lower bounds only. Charge reductions once even where the
//! combined p99 overlaps a direct or batch outlier in the same generation.
use super::*;

type Pair = [u64; 2];

// Each scope can exempt one generation (the maximum of 100). Instead of
// assuming the three maxima coincide, try each still available subset.
// First clip the two components independently. Any further excess over
// the combined cap can come from either, down to the supplied floors.
fn minimum(caps: [u64; 3], rows: impl IntoIterator<Item = (Pair, Pair)>) -> Option<u64> {
    let mut best = [u64::MAX; 8];
    best[0] = 0;
    for ([a, b], [min_a, min_b]) in rows {
        let mut next = [u64::MAX; 8];
        for (used, spent) in best.into_iter().enumerate() {
            if spent == u64::MAX {
                continue;
            }
            for take in 0..8 {
                if used & take != 0 {
                    continue;
                }
                let x = if take & 1 == 0 { a.min(caps[0]) } else { a };
                let y = if take & 2 == 0 { b.min(caps[1]) } else { b };
                let sum = if take & 4 == 0 {
                    (x + y).min(caps[2])
                } else {
                    x + y
                };
                if x >= min_a && y >= min_b && sum >= min_a + min_b {
                    next[used | take] = next[used | take].min(spent + a + b - sum);
                }
            }
        }
        best = next;
    }
    best.into_iter().filter(|&n| n != u64::MAX).min()
}

pub(super) fn report(key: &TimingKey, ipc: &[u32], row: &Value) -> Result<Value> {
    let [(d, t), (b, u)] = key;
    ensure!([d.len(), t.len(), b.len(), u.len(), ipc.len()] == [100; 5]);
    ensure!(ipc.iter().zip(t).all(|(&i, &v)| i > 0 && i <= v) && u.iter().all(|&v| v > 0));
    let scopes = ["publication", "batch", "combined"];
    let mut caps = [0; 3];
    let mut misses = [0; 3];
    for (k, scope) in scopes.iter().enumerate() {
        let values = |x: &[u32], y: &[u32]| {
            let mut v = std::array::from_fn::<_, 100, _>(|i| {
                [x[i] as u64, y[i] as u64, x[i] as u64 + y[i] as u64][k]
            });
            v.sort_unstable();
            v
        };
        let plain = values(d, b)[98];
        let traced = values(t, u);
        ensure!(
            plain > 0
                && row[scope]["baseline_p99"] == plain
                && row[scope]["traced_p99"] == traced[98]
        );
        caps[k] = (11 * plain - 1) / 10;
        misses[k] = traced.iter().filter(|&&n| n > caps[k]).count();
    }
    let cost = |direct_floor: &[u32], batch_floor: &[u32]| {
        minimum(
            caps,
            (0..100).map(|i| {
                (
                    [u64::from(t[i]), u64::from(u[i])],
                    [u64::from(direct_floor[i]), u64::from(batch_floor[i])],
                )
            }),
        )
    };
    let one = &[1; 100];
    let joint = cost(one, one).context("unreachable positive minimum")?;
    ensure!((joint == 0) == misses.iter().all(|&n| n <= 1));
    Ok(json!({
        "ceilings":caps, "above":misses, "joint":joint,
        "only_batch":cost(t,one), "only_direct":cost(one,u),
        "keep_direct_ipc":cost(ipc,one)
    }))
}

// Independent exhaustive search over actual adjusted durations. Three
// rows suffice to exercise exceptions on distinct generations.
#[test]
fn joint_tail_matches_exhaustive_reductions() {
    let rows = [[4, 2], [2, 4], [3, 3]];
    for floor in [[1, 1, 1], [4, 2, 3], [3, 1, 2]] {
        let options = |i: usize| {
            (floor[i]..=rows[i][0]).flat_map(move |a| (1..=rows[i][1]).map(move |b| [a, b]))
        };
        let mut outcomes = Vec::new();
        for a in options(0) {
            for b in options(1) {
                for c in options(2) {
                    outcomes.push([a, b, c]);
                }
            }
        }
        for x in 1..=4 {
            for y in 1..=4 {
                for z in 2..=6 {
                    let best = outcomes
                        .iter()
                        .filter(|r| {
                            r.iter().filter(|v| v[0] > x).count() <= 1
                                && r.iter().filter(|v| v[1] > y).count() <= 1
                                && r.iter().filter(|v| v[0] + v[1] > z).count() <= 1
                        })
                        .map(|r| 18 - r.iter().flatten().sum::<u64>())
                        .min();
                    assert_eq!(
                        minimum([x, y, z], rows.into_iter().zip(floor.map(|n| [n, 1]))),
                        best
                    );
                }
            }
        }
    }
}

#[test]
fn strict_equality_and_frozen_intervals() -> Result<()> {
    let key = [
        (vec![10; 100], vec![11; 100]),
        (vec![10; 100], vec![11; 100]),
    ];
    let component = json!({"baseline_p99":10,"traced_p99":11});
    let row = json!({"publication":component,"batch":component,
        "combined":{"baseline_p99":20,"traced_p99":22}});
    let result = report(&key, &[11; 100], &row)?;
    ensure!(result["joint"] == 198 && result["above"] == json!([100, 100, 100]));
    for field in ["only_batch", "only_direct", "keep_direct_ipc"] {
        ensure!(result[field].is_null());
    }
    ensure!(report(&key, &[10; 100], &row)?["keep_direct_ipc"] == 198);
    ensure!(report(&key, &[12; 100], &row).is_err());
    ensure!(report(&key, &[11; 99], &row).is_err());
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Frozen plain arm and traced-only savings. This optimistic bound
//! cannot predict how a new implementation changes either schedule.
use super::*;

const FULL: u64 = 10_000;
const GROUPS: [&str; 8] = [
    "post",
    "service",
    "retry",
    "dispatch",
    "resume",
    "handoffs",
    "handoffs_retry",
    "handoffs_post",
];

fn ranks(mut samples: [u64; 100]) -> [u64; 2] {
    samples.sort_unstable();
    [samples[49] + samples[50], samples[98]]
}

fn meets([median, tail]: [u64; 2], plain: [u64; 2]) -> bool {
    19 * median < 20 * plain[0] && 10 * tail < 11 * plain[1]
}

fn minimum(plain: [u64; 2], total: &[u64; 100], span: &[u64; 100]) -> Option<u64> {
    // Each order statistic is nonincreasing even as sample identities change.
    let passes = |bps: u64| {
        let reduced = std::array::from_fn(|i| (total[i] - span[i] * bps / FULL).max(1));
        meets(ranks(reduced), plain)
    };
    if !passes(FULL) {
        return None;
    }
    let (mut lo, mut hi) = (0, FULL);
    while lo < hi {
        let mid = (lo + hi) / 2;
        if passes(mid) {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    Some(lo)
}

pub(super) fn profile(rows: &[Window]) -> Result<Value> {
    // The parent has checked generation order and the disjoint phase sums.
    let mut plain = [0; 100];
    let mut total = [0; 100];
    let mut spans = [[0; 100]; GROUPS.len()];
    for w in rows {
        let i = w.generation - 1;
        if !w.traced {
            plain[i] = w.total;
            continue;
        }
        total[i] = w.total;
        let retry = w.call_retry + w.reply_retry;
        let both = w.dispatch + w.resume;
        for (dest, ticks) in spans.iter_mut().zip([
            w.post,
            w.service,
            retry,
            w.dispatch,
            w.resume,
            both,
            both + retry,
            both + w.post,
        ]) {
            ensure!(ticks <= w.total);
            dest[i] = ticks;
        }
    }
    ensure!(!plain.contains(&0) && !total.contains(&0));
    let base = ranks(plain);
    let observed = ranks(total);
    let mut crossings = Vec::new();
    for w in rows.iter().filter(|w| w.traced) {
        let residual = w.total - w.dispatch - w.resume - w.call_retry - w.reply_retry;
        if 10 * residual >= 11 * base[1] {
            crossings.push(json!({"generation":w.generation,"residual":residual,
                "phases":components(w)?,"post":w.post}));
        }
    }
    let mut out = json!({"plain":base,"traced":observed,"within":meets(observed,base)});
    out["residual_crossings"] = json!(crossings);
    for (name, span) in GROUPS.into_iter().zip(&spans) {
        out[name] = json!(minimum(base, &total, span));
    }
    Ok(out)
}

#[test]
fn strict_limits_and_changing_tail() {
    assert!(!meets([200, 109], [190, 100]));
    assert!(!meets([199, 110], [190, 100]));
    assert!(meets([199, 109], [190, 100]));
    let mut totals = [100; 100];
    let mut spans = [0; 100];
    assert_eq!(minimum([200, 100], &totals, &spans), Some(0));
    totals[97..].copy_from_slice(&[112, 120, 130]);
    spans[98..].copy_from_slice(&[100, 100]);
    // The untouched 112 becomes the maximum. Both larger observations
    // must fall to 109 or less, even though 130 originally ranked last.
    assert_eq!(minimum([200, 100], &totals, &spans), Some(2100));
    spans[99] = 20;
    assert_eq!(minimum([200, 100], &totals, &spans), None);
    spans[99] = 21;
    assert_eq!(minimum([200, 100], &totals, &spans), Some(FULL));
    assert_eq!(minimum([190, 100], &[100; 100], &[3; 100]), Some(3334));
}

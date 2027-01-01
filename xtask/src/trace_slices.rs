// SPDX-License-Identifier: BSD-2-Clause
//! Separate diagnostic image. Preserve generation pairing and charge every read.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

#[cfg(test)]
const LEGACY: &str = "[child-spawn-parent] lab batch slices v1";
const MARKER: &str = "[child-spawn-parent] lab batch slices v2";
const SPANS: &str = "[child-spawn-parent] lab batch slices v3";
pub(super) const LONG: u64 = 1_562_500;
const PREFIX: [&str; 2] = ["plain-slices ", "traced-slices "];

pub(super) fn enabled() -> bool {
    std::env::var("AOS_TRACE_BATCH").as_deref() == Ok("7")
}

pub(super) fn check(log: &str, required: bool) -> Result<Option<Value>> {
    parse(log, required, MARKER, |_, _| {})
}

pub(super) fn live(log: &str, required: bool) -> Result<Option<Value>> {
    parse(log, required, SPANS, |_, _| {})
}

// A reported maximum must occur at least once. Each other interval is
// positive, and only the stated number can reach 25 ms.
fn check_class(n: u64, sum: u64, peak: u64, slow: u64) -> Result<()> {
    ensure!(
        peak > 0 && slow <= n && (peak >= LONG) == (slow > 0),
        "invalid STATUS peak or count"
    );
    let (lo, hi) = if slow == 0 {
        (peak + n - 1, peak * n)
    } else {
        (
            peak + (slow - 1) * LONG + (n - slow),
            slow * peak + (n - slow) * (LONG - 1),
        )
    };
    ensure!((lo..=hi).contains(&sum), "impossible STATUS sum");
    Ok(())
}

// Each group has 15 allowed calls and one denial. Enumerate counts of
// long calls, never individual ticks. Pin one occurrence of each class
// maximum to a group, allowing other calls to tie it.
#[derive(Clone, Copy)]
struct Calls {
    peak: u64,
    slow: u64,
}

impl Calls {
    fn bounds(self, n: u64, count: u64, pin: bool) -> Option<(u64, u64)> {
        let mut low = n - count + count * LONG;
        if pin {
            if self.peak >= LONG {
                if count == 0 {
                    return None;
                }
                low += self.peak - LONG;
            } else {
                low += self.peak - 1;
            }
        }
        let high = (n - count) * self.peak.min(LONG - 1) + count * self.peak;
        Some((low, high))
    }
}

// check_class already establishes that the two sums cover their minima.
// After allocating those minima, each group has two independent upper
// limits and a shared capacity. With two classes the only cuts are the
// two individual totals and their union. Accumulate remaining demand
// against all three limits with exact integer arithmetic.
fn fits(groups: &[u64], [a, d]: [Calls; 2], peaks: [usize; 2], need: [u64; 3]) -> bool {
    let Some((&room, rest)) = groups.split_first() else {
        return need == [0; 3] && a.slow == 0 && d.slow == 0;
    };
    let left = rest.len() as u64;
    for dc in d.slow.saturating_sub(left)..=d.slow.min(1) {
        let Some((dl, dh)) = d.bounds(1, dc, peaks[1] == rest.len()) else {
            continue;
        };
        for ac in a.slow.saturating_sub(15 * left)..=a.slow.min(15) {
            let Some((al, ah)) = a.bounds(15, ac, peaks[0] == rest.len()) else {
                continue;
            };
            if al + dl > room {
                continue;
            }
            let capacity = [ah.min(room - dl), dh.min(room - al), (ah + dh).min(room)];
            let remaining = std::array::from_fn(|i| need[i].saturating_sub(capacity[i]));
            if fits(
                rest,
                [
                    Calls {
                        slow: a.slow - ac,
                        ..a
                    },
                    Calls {
                        slow: d.slow - dc,
                        ..d
                    },
                ],
                peaks,
                remaining,
            ) {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
pub(super) fn wake_phases(log: &str) -> Result<(Value, [[u32; 3]; 100])> {
    diagnostic_phases(log, MARKER)
}

#[cfg(test)]
pub(super) fn call_phases(log: &str) -> Result<(Value, [[u32; 3]; 100])> {
    diagnostic_phases(log, SPANS)
}

#[cfg(test)]
fn diagnostic_phases(log: &str, marker: &str) -> Result<(Value, [[u32; 3]; 100])> {
    let mut phases = [[0; 3]; 100];
    let report =
        parse(log, true, marker, |i, parts| phases[i] = parts)?.context("missing timing rows")?;
    Ok((report, phases))
}

#[cfg(test)]
pub(super) fn replay(log: &str) -> Result<Option<Value>> {
    parse(
        log,
        true,
        if log.lines().any(|l| l == LEGACY) {
            LEGACY
        } else {
            MARKER
        },
        |_, _| {},
    )
}

// Match the unsigned decimal tokens produced by the guest, as for
// batch-ticks. Do not allocate based on the number of input fields.
pub(super) fn slice_fields<const N: usize>(row: &str) -> Result<[u32; N]> {
    let mut tokens = row.split(' ');
    let mut values = [0u32; N];
    for value in &mut values {
        let token = tokens.next().context("short slice row")?;
        ensure!(
            token.as_bytes().first().is_some_and(u8::is_ascii_digit)
                && (!token.starts_with('0') || token == "0"),
            "noncanonical slice number"
        );
        *value = token.parse()?;
    }
    ensure!(tokens.next().is_none(), "extra slice fields");
    Ok(values)
}

fn parse(
    log: &str,
    required: bool,
    marker: &str,
    mut observe: impl FnMut(usize, [u32; 3]),
) -> Result<Option<Value>> {
    let mut rows = log.lines().filter(|l| {
        l.contains("batch slices")
            || l.contains("plain-slices")
            || l.contains("traced-slices")
            || l.contains("signal-slices")
            || l.contains("call-slices")
            || l.starts_with("batch-ticks ")
    });
    if !required {
        ensure!(
            rows.all(|r| !r.contains("slices")),
            "batch slice experiment excluded"
        );
        return Ok(None);
    }
    ensure!(rows.next() == Some(marker), "missing batch slice marker");
    let (plain, traced) = super::timing_rows(log, "batch-ticks ")?;
    let mut stats = vec![];
    let mut totals = [[0u64; 5]; 2];
    let mut longest = [[0u32; 5]; 2];
    let mut long = [[0u32; 5]; 2];
    let mut tail = [0u64; 3];
    let mut peak = [0u32; 3];
    let mut stalls = [0u32; 3];
    let mut span_totals = [[0u64; 3]; 2];
    let mut span_peaks = [[0u64; 3]; 2];
    let mut span_long = [[0u64; 3]; 2];
    for i in 0..100 {
        let mut decisions = [0u64; 2];
        let mut groups = [[0u64; 4]; 2];
        ensure!(
            rows.next().is_some_and(|s| s.starts_with("batch-ticks ")),
            "missing batch total"
        );
        for (mode, total) in [plain[i], traced[i]].into_iter().enumerate() {
            let row = rows
                .next()
                .and_then(|s| s.strip_prefix(PREFIX[mode]))
                .context("missing batch slice row")?;
            let fields = slice_fields::<5>(row)?;
            ensure!(fields[0] as usize == i + 1, "wrong slice generation");
            decisions[mode] = fields[4].into();
            let mut last = 0;
            for (k, end) in fields[1..].iter().copied().chain([total]).enumerate() {
                ensure!(
                    end > last || (k == 4 && end == last),
                    "invalid batch slice time"
                );
                let ticks = end - last;
                if k < 4 {
                    groups[mode][k] = ticks.into();
                }
                last = end;
                totals[mode][k] += u64::from(ticks);
                longest[mode][k] = longest[mode][k].max(ticks);
                long[mode][k] += u32::from(ticks >= 1_562_500);
            }
            if mode == 1 && matches!(marker, MARKER | SPANS) {
                let signal = rows
                    .next()
                    .and_then(|s| s.strip_prefix("signal-slices "))
                    .context("missing Signal timing")?;
                let [generation, entry, exit] = slice_fields(signal)?;
                ensure!(
                    generation as usize == i + 1
                        && fields[4] <= entry
                        && entry < exit
                        && exit <= total,
                    "invalid Signal timing"
                );
                let parts = [entry - fields[4], exit - entry, total - exit];
                observe(i, parts);
                for (k, ticks) in parts.into_iter().enumerate() {
                    tail[k] += u64::from(ticks);
                    peak[k] = peak[k].max(ticks);
                    stalls[k] += u32::from(ticks >= 1_562_500);
                }
            }
        }
        if marker == SPANS {
            for mode in 0..2 {
                let row = rows
                    .next()
                    .and_then(|s| s.strip_prefix("call-slices "))
                    .context("missing STATUS spans")?;
                let [generation, arm, a, ap, al, d, dp, dl] =
                    slice_fields::<8>(row)?.map(u64::from);
                ensure!(
                    generation == i as u64 + 1 && arm == mode as u64,
                    "wrong STATUS generation or arm"
                );
                check_class(60, a, ap, al)?;
                check_class(4, d, dp, dl)?;
                let rest = decisions[mode]
                    .checked_sub(a + d)
                    .context("STATUS exceeds decision time")?;
                let classes = [Calls { peak: ap, slow: al }, Calls { peak: dp, slow: dl }];
                ensure!(
                    (0..4).any(|x| (0..4).any(|y| fits(
                        &groups[mode],
                        classes,
                        [x, y],
                        [a, d, a + d]
                    ))),
                    "STATUS spans cannot fit groups at generation {} arm {mode}",
                    i + 1
                );
                for (k, (sum, peak, long)) in [
                    (a, ap, al),
                    (d, dp, dl),
                    (rest, rest, u64::from(rest >= LONG)),
                ]
                .into_iter()
                .enumerate()
                {
                    span_totals[mode][k] += sum;
                    span_peaks[mode][k] = span_peaks[mode][k].max(peak);
                    span_long[mode][k] += long;
                }
            }
        }
    }
    ensure!(rows.next().is_none(), "extra batch slice data");
    for mode in 0..2 {
        stats.push(json!({"traced":mode,"total_ticks":totals[mode],"max_ticks":longest[mode],"at_least_25_ms":long[mode]}));
        if marker == SPANS {
            stats[mode]["spans"] = json!({"intervals":["allowed_call","denied_call","batch_remainder_before_append"],"total_ticks":span_totals[mode],"max_ticks":span_peaks[mode],"at_least_25_ms":span_long[mode]});
        }
    }
    if matches!(marker, MARKER | SPANS) {
        stats[1]["tail"] = json!({"phases":["append","signal_to_resume","after_resume"],
            "total_ticks":tail,"max_ticks":peak,"at_least_25_ms":stalls});
    }
    Ok(Some(stats.into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn call_spans_require_complete_consistent_pairs() -> Result<()> {
        let mut rows = format!("{SPANS}\n");
        for i in 1..=100 {
            rows.push_str(&format!("batch-ticks {i} 2000000 4000000\nplain-slices {i} 30 60 90 1900000\ntraced-slices {i} 31 62 93 3900000\nsignal-slices {i} 3910000 3920000\ncall-slices {i} 0 60 1 0 4 1 0\ncall-slices {i} 1 1600059 1600000 1 1800003 1800000 1\n"));
        }
        let report = live(&rows, true)?.unwrap();
        assert_eq!(report[0]["spans"]["at_least_25_ms"], json!([0, 0, 100]));
        assert_eq!(
            report[1]["spans"]["total_ticks"],
            json!([160005900, 180000300, 49993800])
        );
        assert_eq!(
            report[1]["spans"]["max_ticks"],
            json!([1600000, 1800000, 499938])
        );
        assert_eq!(report[1]["spans"]["at_least_25_ms"], json!([100, 100, 0]));
        assert!(live(&rows, false).is_err());
        assert!(live("call-slices 1 0 60 1 0 4 1 0", false).is_err());
        assert!(live(&rows.replace(SPANS, MARKER), true).is_err());
        for (good, bad) in [
            ("call-slices 1 0 60 1 0 4 1 0\n", ""),
            ("call-slices 1 0", "call-slices 1 1"),
            ("call-slices 2 1", "call-slices 1 1"),
            ("60 1 0", "60 0 0"),
            ("60 1 0", "61 1 0"),
            ("60 1 0", "59 1 0"),
            ("60 1 0", "060 1 0"),
            ("1600059 1600000 1", "1600059 1600000 0"),
            ("1600059 1600000 1", "1600059 1600000 2"),
            ("1800003 1800000 1", "1800003 1800000 5"),
            ("31 62 93 3900000", "975000 1950000 2925000 3900000"),
            // Only the last group can fit either peak. Its 3.2M ticks
            // fit two threshold calls but cannot fit both actual peaks.
            ("31 62 93 3900000", "200000 500000 700000 3900000"),
            // One denial per group. Four 1,000-tick denials cannot
            // all be placed in the last group despite spare total time.
            ("60 1 0 4 1 0", "60 1 0 4000 1000 0"),
            ("30 60 90 1900000", "15 60 90 1900000"),
            ("1800003 1800000 1", "2500003 2500000 1"),
            ("1800003 1800000 1", "4294967295 4294967292 1"),
        ] {
            assert!(live(&rows.replacen(good, bad, 1), true).is_err(), "{bad}");
        }
        Ok(())
    }

    // Independent two-group oracle. With only 1 and 2 ticks available,
    // or with sums at the exact minimum for threshold calls, enumerate
    // every possible split of the expensive calls between groups.
    #[test]
    fn joint_bounds_match_integer_splits() {
        for peak in [2, LONG] {
            let step = peak - 1;
            let class = |n| Calls {
                peak,
                slow: if peak == LONG { n } else { 0 },
            };
            for allowed in 1..=30u64 {
                for denied in 1..=2u64 {
                    let a = 30 + allowed * step;
                    let d = 2 + denied * step;
                    for first in 0..=16u64 {
                        for slack in [0, 1, 4] {
                            let second = (allowed + denied + slack).saturating_sub(first);
                            let rooms = [16 + first * step, 16 + second * step];
                            let expected = (0..=allowed).any(|x| {
                                (0..=denied).any(|y| {
                                    x <= 15
                                        && allowed - x <= 15
                                        && y <= 1
                                        && denied - y <= 1
                                        && x + y <= first
                                        && allowed - x + denied - y <= second
                                })
                            });
                            let actual = (0..2).any(|x| {
                                (0..2).any(|y| {
                                    fits(
                                        &rooms,
                                        [class(allowed), class(denied)],
                                        [x, y],
                                        [a, d, a + d],
                                    )
                                })
                            });
                            assert_eq!(actual, expected, "{peak} {allowed} {denied} {rooms:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn span_bounds_respect_exact_threshold() {
        assert!(check_class(4, LONG + 3, LONG, 1).is_ok());
        assert!(check_class(4, 4 * LONG, LONG, 4).is_ok());
        assert!(check_class(4, 4 * LONG, LONG, 3).is_err());
        assert!(check_class(4, 4 * (LONG - 1), LONG - 1, 0).is_ok());
    }

    #[test]
    fn ordered_checked_slices() -> Result<()> {
        let mut rows = format!("{LEGACY}\n");
        for i in 1..=100 {
            rows.push_str(&format!("batch-ticks {i} 1562510 1562512\nplain-slices {i} 1562500 1562501 1562503 1562510\ntraced-slices {i} 1 3 7 12\n"));
        }
        assert!(check(&rows, true).is_err());
        let report = replay(&rows)?.unwrap();
        assert!(report[1].get("tail").is_none());
        rows = rows.replace(LEGACY, MARKER);
        for i in 1..=100 {
            let sample = format!("traced-slices {i} 1 3 7 12\n");
            rows = rows.replace(&sample, &format!("{sample}signal-slices {i} 15 1562510\n"));
        }
        let split = check(&rows, true)?.unwrap();
        assert_eq!(
            split[1]["tail"]["total_ticks"],
            json!([300, 156249500, 200])
        );
        assert_eq!(split[1]["tail"]["max_ticks"], json!([3, 1562495, 2]));
        let changed = rows.replace("signal-slices 51 15 1562510", "signal-slices 51 12 1562512");
        let (_, phases) = wake_phases(&changed)?;
        assert_eq!(phases[49], [3, 1562495, 2]);
        assert_eq!(phases[50], [0, 1562500, 0]);
        assert_eq!(phases[51], phases[49]);
        for (good, bad) in [
            ("signal-slices 1 15", "signal-slices 1 +15"),
            ("signal-slices 1 15", "signal-slices 01 15"),
            ("plain-slices 1 1562500", "plain-slices 1 01562500"),
            ("traced-slices 1 1", "traced-slices +1 1"),
        ] {
            assert!(check(&rows.replacen(good, bad, 1), true).is_err(), "{bad}");
        }
        for bad in [
            "",
            "signal-slices 2 15 17",
            "signal-slices 1 11 17",
            "signal-slices 1 15 15",
            "signal-slices 1 15 1562513",
            "signal-slices 1 15 17 20",
        ] {
            assert!(check(&rows.replacen("signal-slices 1 15 1562510", bad, 1), true).is_err());
        }
        assert!(check("signal-slices 1 2 3", false).is_err());
        assert_eq!(
            report[0]["total_ticks"],
            json!([156250000, 100, 200, 700, 0])
        );
        assert_eq!(report[1]["max_ticks"], json!([1, 2, 4, 5, 1562500]));
        assert_eq!(report[1]["at_least_25_ms"], json!([0, 0, 0, 0, 100]));
        assert!(check(&rows, false).is_err());
        assert!(check("batch-ticks 1 20 30\n", false)?.is_none());
        assert!(check("traced-slices", false).is_err());
        let sample = "traced-slices 1 1 3 7 12";
        for replacement in [
            "",
            "plain-slices 1 1 3 7 12",
            "traced-slices 2 1 3 7 12",
            "traced-slices 1 1 3 2 12",
            "traced-slices 1 0 3 7 12",
            "traced-slices 1 1 3 7 1562513",
            "traced-slices 1 1 3 7 4294967297",
            "traced-slices 1 1 3 7",
            "traced-slices 1 1 3 7 12 13",
        ] {
            assert!(
                check(&rows.replacen(sample, replacement, 1), true).is_err(),
                "{replacement}"
            );
        }
        for bad in [
            rows.replace(MARKER, ""),
            format!("{rows}{sample}"),
            format!("{MARKER}\n{rows}"),
        ] {
            assert!(check(&bad, true).is_err());
        }
        Ok(())
    }
}

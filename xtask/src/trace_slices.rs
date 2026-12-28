// SPDX-License-Identifier: BSD-2-Clause
//! Separate diagnostic image. Preserve generation pairing and charge every read.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};

#[cfg(test)]
const LEGACY: &str = "[child-spawn-parent] lab batch slices v1";
const MARKER: &str = "[child-spawn-parent] lab batch slices v2";
const PREFIX: [&str; 2] = ["plain-slices ", "traced-slices "];

pub(super) fn enabled() -> bool {
    std::env::var("AOS_TRACE_BATCH").as_deref() == Ok("7")
}

pub(super) fn check(log: &str, required: bool) -> Result<Option<Value>> {
    parse(log, required, MARKER, |_, _| {})
}

#[cfg(test)]
pub(super) fn wake_phases(log: &str) -> Result<(Value, [[u32; 3]; 100])> {
    let mut phases = [[0; 3]; 100];
    let report =
        parse(log, true, MARKER, |i, parts| phases[i] = parts)?.context("missing timing rows")?;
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
    for i in 0..100 {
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
            let mut last = 0;
            for (k, end) in fields[1..].iter().copied().chain([total]).enumerate() {
                ensure!(
                    end > last || (k == 4 && end == last),
                    "invalid batch slice time"
                );
                let ticks = end - last;
                last = end;
                totals[mode][k] += u64::from(ticks);
                longest[mode][k] = longest[mode][k].max(ticks);
                long[mode][k] += u32::from(ticks >= 1_562_500);
            }
            if mode == 1 && marker == MARKER {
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
    }
    ensure!(rows.next().is_none(), "extra batch slice data");
    for mode in 0..2 {
        stats.push(json!({"traced":mode,"total_ticks":totals[mode],"max_ticks":longest[mode],"at_least_25_ms":long[mode]}));
    }
    if marker == MARKER {
        stats[1]["tail"] = json!({"phases":["append","signal_to_resume","after_resume"],
            "total_ticks":tail,"max_ticks":peak,"at_least_25_ms":stalls});
    }
    Ok(Some(stats.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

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

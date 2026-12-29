// SPDX-License-Identifier: BSD-2-Clause
//! Serial child replacement test, excluded from ordinary trace qualification.
use anyhow::{ensure, Context, Result};

// Exploratory build without the delayed root report, then complete profile.
pub(super) const IMAGES: [&str; 2] = [
    "620c967f8be486bb6976ded02049d3a7d432d90af17835fcd05b40dd4ba32e39",
    "846115bfbe0d2bed57a8792cea7eadf8946ffff43c90b3800272d55b50b24301",
];

const ROOT: &str = "[rt] retained child SC 10000/1000000 us without SchedControl";
const CHILD: &str = "[child-spawn-parent] lab retained context v1";
const HZ: u64 = 62_500_000;
const BURST_US: u64 = 10_000;

pub(super) fn observed(line: &str) -> bool {
    line.contains("retained-sc")
        || super::receipt_fragment(line, "retained", "child", "SC")
        || super::receipt_fragment(line, "lab", "retained", "context")
}

pub(super) fn check(serial: &str, expected: bool) -> Result<Option<serde_json::Value>> {
    let mut events = serial.lines().filter(|l| observed(l));
    if !expected {
        ensure!(
            events.next().is_none(),
            "unexpected retained context evidence"
        );
        return Ok(None);
    }
    ensure!(events.next() == Some(CHILD), "missing child context marker");
    let direct = super::timing_rows(serial, "peer-ticks ")?;
    let batch = super::timing_rows(serial, "batch-ticks ")?;
    let mut elapsed = 0;
    let mut total = 0u64;
    let mut high = 0;
    for generation in 1..=100 {
        let row = events.next().context("missing child charge")?;
        let mut fields = row.split(' ');
        ensure!(fields.next() == Some("retained-sc"));
        let id: usize = fields.next().context("missing child generation")?.parse()?;
        let us: u64 = fields.next().context("missing charge")?.parse()?;
        let ticks: u64 = fields.next().context("missing elapsed time")?.parse()?;
        ensure!(
            generation == id && row == format!("retained-sc {id} {us} {ticks}"),
            "invalid child charge row {generation}"
        );
        // Both direct calls and both batches occur during this lifetime.
        let i = generation - 1;
        let measured = [direct.0[i], direct.1[i], batch.0[i], batch.1[i]]
            .into_iter()
            .map(u64::from)
            .sum::<u64>();
        ensure!(
            ticks <= 300 * HZ
                && ticks > elapsed
                && ticks - elapsed >= measured
                && u128::from(us) * u128::from(HZ) <= u128::from(ticks - elapsed) * 1_000_000,
            "inconsistent child duration at {id}"
        );
        total = total.checked_add(us).context("child charge overflow")?;
        // One initial burst for the entire sequence. A recreated context
        // must not receive independent headroom in this comparison.
        let earned = ticks / (HZ / BURST_US);
        high = high.max(total.saturating_sub(earned));
        ensure!(high <= BURST_US, "child charge exceeds reservation at {id}");
        elapsed = ticks;
    }
    ensure!(total > BURST_US, "no evidence of replenishment");
    ensure!(
        events.eq([ROOT])
            && serial.contains(&format!(
                "{}\n{ROOT}\n{}",
                super::CHILD_AUTHORITY[2],
                super::TRACE_REFILLS
            )),
        "missing or conflicting root context receipt"
    );
    Ok(Some(serde_json::json!({
        "generations":100, "charged_us":total, "elapsed_ticks":elapsed,
        "max_excess_over_rate_us":high,
        "fraction":total as f64 * HZ as f64 / (elapsed as f64 * 1e6)
    })))
}

#[test]
fn replacement_cannot_renew_initial_allowance() -> Result<()> {
    let mut valid = format!("{CHILD}\n");
    for i in 1..=100u64 {
        valid.push_str(&format!(
            "retained-sc {i} 10000 {}\n",
            (i - 1) * HZ + HZ / 50
        ));
    }
    for i in 1..=100u64 {
        valid.push_str(&format!("peer-ticks {i} 20 30\nbatch-ticks {i} 50 60\n"));
    }
    valid.push_str(&format!(
        "{}\n{ROOT}\n{}",
        super::CHILD_AUTHORITY[2],
        super::TRACE_REFILLS
    ));
    let report = check(&valid, true)?.unwrap();
    ensure!(report["charged_us"] == 1_000_000 && report["max_excess_over_rate_us"] == 9_800);
    ensure!(check(&valid, false).is_err() && check("", false)?.is_none());
    let second = "retained-sc 2 10000 63750000";
    ensure!(valid.contains(second));
    for bad in [
        "",
        "retained-sc 1 1 63750000",
        "retained-sc 2 10000 2500000",
        "retained-sc 2 10000 1250000",
        "retained-sc 2 10000 63750000 x",
        "retained-sc 2 18446744073709551615 63750000",
    ] {
        ensure!(check(&valid.replace(second, bad), true).is_err());
    }
    for wrong in [
        valid.replace(ROOT, ""),
        valid.replace(CHILD, ""),
        valid.replace("batch-ticks 1 50", "batch-ticks 1 1250000"),
        valid.replace(super::TRACE_REFILLS, ""),
        valid.replace(
            "retained-sc 100 10000 6188750000",
            "retained-sc 100 10000 18750000001",
        ),
        format!("{valid}\n{ROOT}"),
        format!("{valid}\n lab retained\tcontext v2"),
        format!("{valid}\n {second}"),
    ] {
        ensure!(check(&wrong, true).is_err());
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Serial child replacement test, excluded from ordinary trace qualification.
use anyhow::{ensure, Context, Result};

// Exploratory, original retained, stalled and bounded control images.
// All retained profiles stay outside the fresh-context cost campaign.
pub(super) const IMAGES: [&str; 5] = [
    "620c967f8be486bb6976ded02049d3a7d432d90af17835fcd05b40dd4ba32e39",
    "846115bfbe0d2bed57a8792cea7eadf8946ffff43c90b3800272d55b50b24301",
    "3d069bbd5cfe95a0729ecbbb0a49a25758456c35c80bf3f41be44eb0e1d1dccb",
    "6edc992cd2051c1b8219eca190065c253aaa11b04a1ae2595e7a03ccc4f967bd",
    "2922ec8e45a212753be356e90380c8f8e08c69a8b9459a0fe17420f1e9e2e352",
];
pub(super) const SHORT_IMAGES: [&str; 3] = [
    "b280944b7716468be97bdbd97715360389b895608efb60eaaeb43e17aceb7158",
    "f92988fe694a0fcfd818b5af2a058572fe05e6e3727909aae37a73fac7affd92",
    "1be3c3bb0defe905131eaedb61f55970b5feb36bc67c6d0f2f1a20eb82600018",
];

pub(super) const QUARTER_IMAGES: [&str; 5] = [
    "2500aedb59d99a29e8b1a3874a5e23db93dfdc650c0d65e6f0ccce9a5220f46b",
    "2c78a96640d03119474947371fb76e4375905c2ae863794c269a3ddaf3120034",
    "c21595b87c58ebcf23bdb69f0e083ffef77f81472cf6cb96a597e46974302670",
    "a735f05fe61023b3115d4900b82cf04e70da9ee236dd9da16f933974e4b7c9fc",
    "de937b52de907d27552befbe4703f5cd9734d8c48d7046524495b5a8c7162d6a",
];

const ROOT: &str = "[rt] retained child SC 10000/1000000 us without SchedControl";
const CHILD: &str = "[child-spawn-parent] lab retained context v1";
const HZ: u64 = 62_500_000;
const BURST_US: u64 = 10_000;
#[cfg(test)]
const SHORT_ROOT: &str = "[rt] retained child SC 1000/100000 us without SchedControl";
#[cfg(test)]
const QUARTER_ROOT: &str = "[rt] retained child SC 250/25000 us without SchedControl";

pub(super) fn observed(line: &str) -> bool {
    line.contains("retained-sc")
        || line.contains("retained-timeout")
        || super::receipt_fragment(line, "retained", "child", "SC")
        || super::receipt_fragment(line, "lab", "retained", "context")
}

#[cfg(test)]
pub(super) fn check(serial: &str, expected: bool) -> Result<Option<serde_json::Value>> {
    check_mode(serial, expected, false)
}

pub(super) fn check_mode(
    serial: &str,
    expected: bool,
    stalled: bool,
) -> Result<Option<serde_json::Value>> {
    check_reservation(serial, expected, stalled, ROOT, BURST_US)
}

#[cfg(test)]
pub(super) fn check_short(serial: &str, stalled: bool) -> Result<serde_json::Value> {
    check_reservation(serial, true, stalled, SHORT_ROOT, 1_000)?
        .context("missing short reservation")
}

#[cfg(test)]
pub(super) fn check_quarter(serial: &str, stalled: bool) -> Result<serde_json::Value> {
    check_reservation(serial, true, stalled, QUARTER_ROOT, 250)?
        .context("missing quarter reservation")
}

fn check_reservation(
    serial: &str,
    expected: bool,
    stalled: bool,
    root: &str,
    burst: u64,
) -> Result<Option<serde_json::Value>> {
    ensure!(!stalled || expected);
    let mut events = serial.lines().filter(|l| observed(l));
    if !expected {
        ensure!(
            events.next().is_none(),
            "unexpected retained context evidence"
        );
        return Ok(None);
    }
    ensure!(events.next() == Some(CHILD), "missing child context marker");
    let mut timeout = 0u64;
    if stalled {
        let line = events.next().context("missing child timeout")?;
        timeout = line
            .strip_prefix("retained-timeout 50 ")
            .context("wrong stalled child")?
            .parse()?;
        ensure!(
            (2 * HZ..=3 * HZ).contains(&timeout)
                && line == format!("retained-timeout 50 {timeout}"),
            "invalid child timeout"
        );
    }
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
        if stalled && generation == 50 {
            ensure!(
                us > 0 && ticks - elapsed >= measured + timeout,
                "unaccounted stall"
            );
        }
        total = total.checked_add(us).context("child charge overflow")?;
        // One initial burst for the entire sequence. A recreated context
        // must not receive independent headroom in this comparison.
        // The burst changes, but both reservations earn 10,000 us per second.
        let earned = ticks / (HZ / 10_000);
        high = high.max(total.saturating_sub(earned));
        ensure!(high <= burst, "child charge exceeds reservation at {id}");
        elapsed = ticks;
    }
    ensure!(total > burst, "no evidence of replenishment");
    ensure!(
        events.eq([root])
            && serial.contains(&format!(
                "{}\n{root}\n{}",
                super::CHILD_AUTHORITY[2],
                super::TRACE_REFILLS
            )),
        "missing or conflicting root context receipt"
    );
    let mut report = serde_json::json!({
        "generations":100, "charged_us":total, "elapsed_ticks":elapsed,
        "max_excess_over_rate_us":high,
        "fraction":total as f64 * HZ as f64 / (elapsed as f64 * 1e6)
    });
    if stalled {
        report["timeout_ticks"] = timeout.into();
    }
    Ok(Some(report))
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
    let short = valid.replace(ROOT, SHORT_ROOT).replace(" 10000 ", " 1200 ");
    // First prefix earns 200 us in 20 ms. Later prefixes cannot rescue a miss.
    ensure!(check_short(&short, false)?["max_excess_over_rate_us"] == 1_000);
    ensure!(check_short(&short.replacen(" 1200 ", " 1201 ", 1), false).is_err());
    ensure!(check_short(&valid, false).is_err() && check(&short, true).is_err());
    let quarter = short
        .replace(SHORT_ROOT, QUARTER_ROOT)
        .replace(" 1200 ", " 450 ");
    ensure!(check_quarter(&quarter, false)?["max_excess_over_rate_us"] == 250);
    ensure!(check_quarter(&quarter.replacen(" 450 ", " 451 ", 1), false).is_err());
    ensure!(check_quarter(&short, false).is_err() && check_short(&quarter, false).is_err());
    let report = check(&valid, true)?.unwrap();
    ensure!(check_mode(&valid, true, true).is_err());
    let marker = "retained-timeout 50 125000000";
    let mut stalled = valid.replace(CHILD, &format!("{CHILD}\n{marker}"));
    ensure!(check_mode(&stalled, true, true).is_err());
    for i in 50..=100u64 {
        let old = (i - 1) * HZ + HZ / 50;
        stalled = stalled.replace(
            &format!("retained-sc {i} 10000 {old}"),
            &format!("retained-sc {i} 10000 {}", old + 2 * HZ),
        );
    }
    ensure!(check_mode(&stalled, true, true)?.unwrap()["timeout_ticks"] == 2 * HZ);
    ensure!(check(&stalled, true).is_err() && check(&stalled, false).is_err());
    for bad in [
        "",
        "retained-timeout 51 125000000",
        "retained-timeout 50 124999999",
        "retained-timeout 50 187500001",
        "retained-timeout 50 125000000\nretained-timeout 50 125000000",
    ] {
        ensure!(check_mode(&stalled.replace(marker, bad), true, true).is_err());
    }
    ensure!(check_mode(
        &stalled.replace("retained-sc 50 10000 ", "retained-sc 50 0 "),
        true,
        true
    )
    .is_err());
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

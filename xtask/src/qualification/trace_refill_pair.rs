// SPDX-License-Identifier: BSD-2-Clause
//! Compare serial scheduling profiles under fixed active CPU shares.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    RATIO_EDGES, RATIO_IMAGE, RATIO_RX, SERIAL20_IMAGE,
};

#[test]
fn refill_roles_are_distinct() -> Result<()> {
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-serial20/paired");
    let raw = read_receipt(&old, "serial20-1", 0)?;
    let serial = framed_serial(&raw)?;
    for counts in [
        "18/2/56", "2/18/56", "18/2/55", "18/56/56", "56/2/56", "56/56/56",
    ] {
        let changed = serial.replace("56/56/56", counts);
        ensure!(check_pilot_schedule(&changed, "ratio").is_ok() == (counts == "18/2/56"));
        ensure!(check_pilot_schedule(&changed, "serial20").is_ok() == (counts == "56/56/56"));
    }
    Ok(())
}

fn compare(reports: &[Report]) -> Result<Value> {
    ensure!(matches!(reports.len(), 1 | 3));
    let mut rows = Vec::new();
    for arm in 0..2 {
        for index in 0..2 {
            let mut total = Side::default();
            for report in reports {
                let mut calls = 0;
                for pair in &report.bins[arm] {
                    let s = &pair[index];
                    calls += s.calls;
                    total.retried += s.retried;
                    total.waits.extend_from_slice(&s.waits);
                    total.rejected += s.rejected;
                    total.overdrawn += s.overdrawn;
                    total.queued_ns[1] += s.queued_ns[1];
                    total.by_balance_ns[2] += s.by_balance_ns[2];
                    for (out, samples) in total.first.iter_mut().zip(&s.first) {
                        out.extend_from_slice(samples);
                    }
                }
                ensure!(calls == 6400);
                total.calls += calls;
            }
            rows.push(
                json!({"intervals":intervals(&total)?,"arm":arm,"side":index,"calls":total.calls,
            "retried":total.retried,"rejected":total.rejected,"overdrawn":total.overdrawn,
            "retry_ns":total.queued_ns[1],"positive_ns":total.by_balance_ns[2],
            "refused":first_summary(&total.first[0]),"accepted":first_summary(&total.first[1])}),
            );
        }
    }
    Ok(Value::Array(rows))
}

#[test]
#[ignore = "requires make qualification-trace-refill-pair-replay"]
fn replay() -> Result<()> {
    compare_profiles(
        "ratio",
        &RATIO_ORDER,
        [RATIO_IMAGE, RATIO_RX, RATIO_EDGES],
        &["trace-unblock"],
        "RATIO_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-serial10-replay"]
fn serial10() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        SERIAL10_EDGES, SERIAL10_IMAGE, SERIAL10_RX,
    };
    compare_profiles(
        "serial10",
        &SERIAL10_ORDER,
        [SERIAL10_IMAGE, SERIAL10_RX, SERIAL10_EDGES],
        &["trace-unblock", "trace-refill-pair"],
        "SERIAL10_SCREEN",
    )
}

fn compare_profiles(
    candidate: &str,
    order: &[&str],
    [image, rx, edges]: [&str; 3],
    prior: &[&str],
    screen: &str,
) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_order(&root, order)?;
    ensure!(check_group_links(&root, candidate)?);
    let mut seen = unblock::prior_controls(prior)?;
    let [control, trial] = screen_captures(
        &root,
        [
            ("serial20", Some((SERIAL_LOADER, SERIAL20_IMAGE))),
            (candidate, Some((SERIAL_LOADER, image))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, candidate, SERIAL_LOADER, rx)?;
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-budget-edges");
    for (source, image, profile) in [(&old, QUEUE_EDGES, "serial20"), (&root, edges, candidate)] {
        let mut reports = Vec::new();
        captures_at(
            source,
            image,
            profile,
            &mut seen,
            |dir, name, rows, output, _| {
                reports.push(analyze_budget(dir, name, rows, output)?);
                Ok(())
            },
        )?;
        ensure!(reports.len() == 3);
        for (index, report) in reports.iter().enumerate() {
            println!(
                "REFILL_BOOT {profile} {} {}",
                index + 1,
                compare(std::slice::from_ref(report))?
            );
        }
        println!("REFILL_COMPARISON {profile} {}", compare(&reports)?);
    }
    println!("{screen} {}", json!({"serial20":control,(candidate):trial}));
    if std::env::var_os(screen).is_some() {
        ensure!(
            trial == 3,
            "{candidate} passed {trial} of 3 full cost checks"
        );
    }
    Ok(())
}

// One sample per refusal, including zero queue time before re-entry.
// Attribute only time queued in the admission phase to the latest refusal.
fn intervals(total: &Side) -> Result<Value> {
    let mut waits = Vec::new();
    let mut first = 0;
    const LONG_NS: u64 = 15_000_000;
    let mut first_long_ns = 0;
    let mut first_long = 0;
    let mut repeated = 0;
    for row in &total.waits {
        let start = *row.first().context("no refusal")?;
        first += start;
        if start >= LONG_NS {
            first_long_ns += start;
            first_long += 1;
        }
        repeated += usize::from(row.len() > 1);
        waits.extend_from_slice(row);
    }
    let ns = waits.iter().sum::<u64>();
    ensure!(
        total.waits.len() == total.retried as usize
            && waits.len() == total.rejected as usize
            && ns == total.queued_ns[1]
    );
    waits.sort_unstable();
    let tail = &waits[waits.partition_point(|n| *n < LONG_NS)..];
    let rank = |p: usize| {
        waits
            .get((waits.len() * p).div_ceil(100).checked_sub(1)?)
            .copied()
    };
    Ok(
        json!({"first_ge15ms":first_long,"first_ge15ms_ns":first_long_ns,"first_ns":first,"repeat_calls":repeated,"later_ns":ns-first,
        "p50_ns":rank(50),"p99_ns":rank(99),"ge15ms":tail.len(),"ge15ms_ns":tail.iter().sum::<u64>()}),
    )
}

#[test]
fn repeated_and_long_can_overlap() -> Result<()> {
    let mut side = Side::default();
    assert_eq!(intervals(&side)?["p99_ns"], Value::Null);
    side.waits = vec![vec![0, 15_000_000], vec![14_999_999]];
    side.retried = 2;
    side.rejected = 3;
    ensure!(intervals(&side).is_err());
    side.queued_ns[1] = 29_999_999;
    assert_eq!(
        intervals(&side)?,
        json!({"first_ge15ms":0,"first_ge15ms_ns":0,"first_ns":14_999_999,"repeat_calls":1,"later_ns":15_000_000,"p50_ns":14_999_999,"p99_ns":15_000_000,"ge15ms":1,"ge15ms_ns":15_000_000})
    );
    side.waits[0].reverse();
    let swapped = intervals(&side)?;
    assert_eq!(swapped["first_ge15ms"], 1);
    assert_eq!(swapped["first_ge15ms_ns"], 15_000_000);
    assert_eq!(swapped["later_ns"], 0);
    Ok(())
}

#[test]
fn serial10_checks_period_budget_and_role() -> Result<()> {
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-serial20/paired");
    let raw = read_receipt(&old, "serial20-1", 0)?;
    let serial = framed_serial(&raw)?;
    let trial = serial.replace("800/20000", "400/10000");
    check_pilot_schedule(&trial, "serial10")?;
    ensure!(check_pilot_schedule(&trial, "serial20").is_err());
    for (from, to) in [
        ("400/10000", "800/20000"),
        ("400/10000", "800/10000"),
        ("400/10000", "400/20000"),
        ("4000/100000 400/10000", "400/10000 4000/100000"),
        ("56/56/56", "18/2/56"),
        ("flags 0/0/0", "flags 0/1/0"),
    ] {
        ensure!(check_pilot_schedule(&trial.replace(from, to), "serial10").is_err());
    }
    Ok(())
}

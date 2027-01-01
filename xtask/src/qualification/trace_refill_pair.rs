// SPDX-License-Identifier: BSD-2-Clause
//! Compare proportional refill capacities with unchanged active budgets.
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
    ensure!(reports.len() == 3);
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
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_order(&root, &RATIO_ORDER)?;
    ensure!(check_group_links(&root, "ratio")?);
    let mut seen = unblock::prior_controls(true)?;
    let [control, trial] = screen_captures(
        &root,
        [
            ("serial20", Some((SERIAL_LOADER, SERIAL20_IMAGE))),
            ("ratio", Some((SERIAL_LOADER, RATIO_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "ratio", SERIAL_LOADER, RATIO_RX)?;
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-budget-edges");
    for (source, image, profile) in [
        (&old, QUEUE_EDGES, "serial20"),
        (&root, RATIO_EDGES, "ratio"),
    ] {
        let mut reports = Vec::new();
        captures_at(
            source,
            image,
            profile,
            &mut seen,
            |dir, name, rows, output| {
                reports.push(analyze_budget(dir, name, rows, output)?);
                Ok(())
            },
        )?;
        println!("REFILL_COMPARISON {profile} {}", compare(&reports)?);
    }
    println!("RATIO_SCREEN {}", json!({"serial20":control,"ratio":trial}));
    if std::env::var_os("RATIO_SCREEN").is_some() {
        ensure!(trial == 3, "ratio passed {trial} of 3 full cost checks");
    }
    Ok(())
}

// One sample per refusal, including zero queue time before re-entry.
// Attribute only time queued in the admission phase to the latest refusal.
fn intervals(total: &Side) -> Result<Value> {
    let mut waits = Vec::new();
    let mut first = 0;
    let mut repeated = 0;
    for row in &total.waits {
        first += row.first().context("no refusal")?;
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
    let tail = &waits[waits.partition_point(|n| *n < 15_000_000)..];
    let rank = |p: usize| {
        waits
            .get((waits.len() * p).div_ceil(100).checked_sub(1)?)
            .copied()
    };
    Ok(json!({"repeat_calls":repeated,"later_ns":ns-first,
        "p50_ns":rank(50),"p99_ns":rank(99),"ge15ms":tail.len(),"ge15ms_ns":tail.iter().sum::<u64>()}))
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
        json!({"repeat_calls":1,"later_ns":15_000_000,"p50_ns":14_999_999,"p99_ns":15_000_000,"ge15ms":1,"ge15ms_ns":15_000_000})
    );
    Ok(())
}

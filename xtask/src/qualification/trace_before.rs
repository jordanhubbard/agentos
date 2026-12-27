// SPDX-License-Identifier: BSD-2-Clause
//! Use only existing direct-call clock reads. This is an observation of
//! execution order, not a substitute for the cost of the full request.
use super::super::super::summarize_ticks;
use anyhow::{ensure, Result};
use serde_json::{json, Value};

// Both vectors have already passed timing_rows and direct_components.
// Keep the names specific to each comparison: neither is a cost verdict.
fn compare(reference: Vec<u32>, other: Vec<u32>) -> Value {
    let ticks = summarize_ticks(reference, other, 1);
    json!({
        "reference_median": ticks["baseline_median"],
        "other_median": ticks["traced_median"],
        "reference_p99": ticks["baseline_p99"],
        "other_p99": ticks["traced_p99"],
        "median_rate_loss": ticks["median_rate_loss"],
        "p99_latency_increase": ticks["p99_latency_increase"],
        "inside_limits": ticks["within_cost_target"],
    })
}

pub(super) fn report(plain: &[u32], traced: &[u32]) -> Value {
    // The second IPC can follow publication on odd generations. Never
    // interpret this as a run with tracing disabled throughout.
    let mut first = Vec::with_capacity(100);
    let mut second = Vec::with_capacity(100);
    for (i, (&a, &b)) in plain.iter().zip(traced).enumerate() {
        let (early, late) = if i % 2 == 0 { (b, a) } else { (a, b) };
        first.push(early);
        second.push(late);
    }
    json!({
        "plain_to_traced": compare(plain.to_vec(), traced.to_vec()),
        "second_to_first": compare(second, first),
    })
}

#[test]
fn order_changes_without_reassigning_original_labels() {
    let mut a = [20; 100];
    let mut b = [21; 100];
    for i in (0..100).step_by(2) {
        a[i] = 10;
        b[i] = 22;
    }
    let result = report(&a, &b);
    let labels = &result["plain_to_traced"];
    assert_eq!(labels["reference_median"], 15.0);
    assert_eq!(labels["other_median"], 21.5);
    let position = &result["second_to_first"];
    assert_eq!(position["reference_median"], 15.5);
    assert_eq!(position["other_median"], 21.0);
    assert_eq!(position["reference_p99"], 21);
    assert_eq!(position["other_p99"], 22);
    assert_eq!(position["inside_limits"], false);
}

#[test]
fn strict_limits_and_single_maximum() {
    let mut b = [190; 100];
    b[99] = u32::MAX;
    assert_eq!(compare(vec![190; 100], b.to_vec())["inside_limits"], true);
    b[98] = 209;
    assert_eq!(compare(vec![190; 100], b.to_vec())["inside_limits"], false);
    assert_eq!(
        compare(vec![190; 100], vec![200; 100])["inside_limits"],
        false
    );
}

// The paired verdict uses the second largest of 100 elapsed samples.
// Count crossings against the *full* plain p99. The IPC and total ranks
// can belong to different generations, so classify before sorting.
pub(super) fn direct_crossings(plain: &[u32], traced: &[u32], returned: &[u32]) -> Result<Value> {
    ensure!(plain.len() == 100 && traced.len() == 100 && returned.len() == 100);
    let mut baseline = plain.to_vec();
    baseline.sort_unstable();
    ensure!(baseline[0] > 0);
    let threshold = 11 * u64::from(baseline[98]);
    let mut at_return = Vec::new();
    let mut after_return = Vec::new();
    for (i, (&end, &call)) in traced.iter().zip(returned).enumerate() {
        ensure!(call > 0 && call <= end);
        if 10 * u64::from(call) >= threshold {
            at_return.push(i + 1);
        } else if 10 * u64::from(end) >= threshold {
            after_return.push(i + 1);
        }
    }
    Ok(json!({"baseline_p99":baseline[98],
        "by_return":at_return,
        "after_return":after_return, "fails_before_publication":at_return.len()>=2,
        "fails_latency":at_return.len()+after_return.len()>=2}))
}

#[test]
fn direct_crossings_keep_ties_and_distinct_generations() -> Result<()> {
    let mut plain = vec![100; 100];
    plain[24] = u32::MAX;
    let mut traced = vec![109; 100];
    let mut returned = vec![108; 100];
    traced[72] = u32::MAX;
    let first = direct_crossings(&plain, &traced, &returned)?;
    assert_eq!(first["fails_latency"], false);
    traced[2] = 110;
    returned[2] = 110;
    let both = direct_crossings(&plain, &traced, &returned)?;
    assert_eq!(both["by_return"], json!([3]));
    assert_eq!(both["after_return"], json!([73]));
    assert_eq!(both["fails_latency"], true);
    assert_eq!(both["fails_before_publication"], false);
    returned[72] = u32::MAX;
    assert_eq!(
        direct_crossings(&plain, &traced, &returned)?["fails_before_publication"],
        true
    );
    returned[0] = 110;
    assert!(direct_crossings(&plain, &traced, &returned).is_err());
    assert!(direct_crossings(&plain, &traced, &returned[1..]).is_err());
    Ok(())
}

// Compare the through-return median with the full plain median, using
// twice each median so a half tick is significant at the strict cutoff.
pub(super) fn direct_rates(plain: &[u32], traced: &[u32], returned: &[u32]) -> Result<Value> {
    ensure!(plain.len() == 100 && traced.len() == 100 && returned.len() == 100);
    ensure!(returned.iter().zip(traced).all(|(&a, &b)| a > 0 && a <= b));
    let mut baseline = plain.to_vec();
    baseline.sort_unstable();
    ensure!(baseline[0] > 0);
    let rate_miss = |ticks: &[u32]| {
        let mut sorted = ticks.to_vec();
        sorted.sort_unstable();
        let twice = |v: &[u32]| u64::from(v[49]) + u64::from(v[50]);
        19 * twice(&sorted) >= 20 * twice(&baseline)
    };
    Ok(json!({"fails_rate_by_return":rate_miss(returned), "fails_rate":rate_miss(traced)}))
}

#[test]
fn median_crossing_keeps_fractional_boundary() -> Result<()> {
    let mut plain = vec![95; 100];
    let mut call = vec![100; 100];
    let mut end = call.clone();
    let exact = direct_rates(&plain, &end, &call)?;
    assert_eq!(exact["fails_rate_by_return"], true);
    assert_eq!(exact["fails_rate"], true);
    call[..50].fill(99);
    let late = direct_rates(&plain, &end, &call)?;
    assert_eq!(late["fails_rate_by_return"], false);
    assert_eq!(late["fails_rate"], true);
    end[50..].fill(u32::MAX);
    plain.fill(u32::MAX);
    assert_eq!(direct_rates(&plain, &end, &call)?["fails_rate"], false);
    plain[0] = 0;
    assert!(direct_rates(&plain, &end, &call).is_err());
    Ok(())
}

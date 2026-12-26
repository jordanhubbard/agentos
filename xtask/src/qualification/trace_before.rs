// SPDX-License-Identifier: BSD-2-Clause
//! Use only existing direct-call clock reads. This is an observation of
//! execution order, not a substitute for the cost of the full request.
use super::super::super::summarize_ticks;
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

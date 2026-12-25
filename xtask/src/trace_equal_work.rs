// SPDX-License-Identifier: BSD-2-Clause
//! Untraced control pairs exercise the same code with the same inputs.
//! Extra calls perturb the workload. Exclude them from normal timing runs.
use super::{summarize_ticks, timing_rows};
use anyhow::{ensure, Result};
use serde_json::{json, Value};

pub(super) const MARKER: &str = "[child-spawn-parent] lab equal work v1";

pub(super) fn enabled() -> bool {
    std::env::var("AOS_TRACE_BATCH").as_deref() == Ok("8")
}

pub(super) fn check(serial: &str, required: bool) -> Result<Option<Value>> {
    let mut lines = serial.lines().filter(|l| {
        l.trim_start().starts_with("control-")
            || l.trim_start().starts_with("peer-drain")
            || l.contains("lab equal work")
    });
    if !required {
        ensure!(
            lines.all(|l| l.trim_start().starts_with("peer-drain")),
            "equal work diagnostic excluded"
        );
        return Ok(None);
    }
    for _ in 0..100 {
        for prefix in ["peer-drain ", "control-peer ", "control-batch "] {
            ensure!(
                lines.next().is_some_and(|l| l.starts_with(prefix)),
                "control timing order"
            );
        }
    }
    ensure!(
        lines.next() == Some(MARKER) && lines.next().is_none(),
        "missing marker or extra control data"
    );
    Ok(Some(compare(serial)?))
}

// Also used by the older diagnostic, which predates the version marker.
pub(super) fn compare(serial: &str) -> Result<Value> {
    let (mut a, mut b) = timing_rows(serial, "control-peer ")?;
    let (c, d) = timing_rows(serial, "control-batch ")?;
    let direction = |x: &[u32], y: &[u32], calls| {
        let result = summarize_ticks(x.to_vec(), y.to_vec(), calls);
        json!({
            "reference_median":result["baseline_median"],
            "comparison_median":result["traced_median"],
            "reference_p99":result["baseline_p99"],
            "comparison_p99":result["traced_p99"],
            "median_rate_loss":result["median_rate_loss"],
            "p99_latency_increase":result["p99_latency_increase"],
            "within_thresholds":result["within_cost_target"]
        })
    };
    let both = |x: &[u32], y: &[u32], calls| json!({"a_to_b": direction(x, y, calls), "b_to_a": direction(y, x, calls)});
    let direct = both(&a, &b, 1);
    let batch = both(&c, &d, 64);
    for i in 0..100 {
        a[i] += c[i];
        b[i] += d[i];
    }
    Ok(json!({"direct":direct, "batch":batch, "combined":both(&a,&b,65)}))
}

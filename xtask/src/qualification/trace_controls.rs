// SPDX-License-Identifier: BSD-2-Clause
//! Reuse the M3 ranking calculation. These extra calls change the load.
use super::super::super::{batch_costs, paired_costs, peer_costs, summarize_ticks, timing_rows};
use super::*;

fn compare(serial: &str) -> Result<Value> {
    peer_costs(serial)?;
    batch_costs(serial)?;
    paired_costs(serial, true)?.context("paired run required")?;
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

fn report(dir: &Path) -> Result<Vec<Value>> {
    let mut seen = BTreeSet::new();
    (1..=3)
        .map(|i| {
            let raw = fs::read_to_string(dir.join(format!("{i}.log")))?;
            let serial = verified_serial(&raw)?;
            ensure!(
                matches!(measurements(&raw, Profile::Paired), Err(e) if e.to_string().contains("diagnostic")),
                "expected an excluded diagnostic"
            );
            let key = [
                timing_rows(serial, "control-peer ")?,
                timing_rows(serial, "control-batch ")?,
            ];
            ensure!(seen.insert(key), "duplicate control timings");
            Ok(json!({"boot":i,"diagnostic":true,"costs":compare(serial)?,
             "log_sha256":format!("{:x}", Sha256::digest(raw.as_bytes()))}))
        })
        .collect()
}

#[test]
#[ignore = "requires fresh private control captures"]
fn capture() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("TRACE_CONTROLS").context("capture location")?);
    let rows = report(&dir)?;
    let mut file = File::create_new(dir.join("controls.json"))?;
    serde_json::to_writer_pretty(&mut file, &rows)?;
    file.sync_all()?;
    Ok(())
}

#[test]
fn archived_controls() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-controls");
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("controls.json"))?)?;
    let actual: Vec<Value> = serde_json::from_slice(&serde_json::to_vec(&report(&dir)?)?)?;
    assert_eq!(actual, expected);
    let raw = fs::read_to_string(dir.join("1.log"))?;
    let serial = verified_serial(&raw)?;
    assert!(compare(&serial.replacen("control-peer 1 ", "control-peer 2 ", 1)).is_err());
    assert!(compare(&serial.replacen("control-batch 1 ", "control-batch 1 0 ", 1)).is_err());
    Ok(())
}

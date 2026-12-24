// SPDX-License-Identifier: BSD-2-Clause
//! Cross-check all the child notification / status probe intervals.
//! These are additional clock reads in separate, never qualifying boots.
use super::super::super::trace_schedule;
use super::*;

fn distribution(mut ticks: Vec<u64>) -> Value {
    ticks.sort_unstable();
    json!({"total":ticks.iter().sum::<u64>(), "median":(ticks[49]+ticks[50]) as f64/2.,
        "p99":ticks[98], "max":ticks[99]})
}

fn analyze(log: &str, order: usize) -> Result<(Value, TimingKey)> {
    let serial = verified_serial(log)?;
    trace_schedule(serial)?;
    ensure!(serial
        .lines()
        .filter(|l| l.starts_with("[child-spawn-parent] lab ")
            || l.starts_with("[rt] lab ")
            || l.starts_with("[serial_pd] lab "))
        .eq([format!("[child-spawn-parent] lab completion order {order}")]));
    let (costs, key) = segment_costs(serial, Profile::Paired)?;
    let mut span = Vec::new();
    let mut wait = Vec::new();
    let mut probe = Vec::new();
    let mut rest = Vec::new();
    for line in serial.lines().filter_map(|l| l.strip_prefix("join-ticks ")) {
        let row = line
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        let i = span.len();
        ensure!(i < 100 && row.len() == 4 && row[0] == (i + 1) as u64);
        // Two direct and two batch intervals lie inside peer_probe.
        // The pending publication to drain interval overlaps them.
        let sampled: u64 = key
            .iter()
            .map(|(a, b)| u64::from(a[i]) + u64::from(b[i]))
            .sum();
        ensure!(row[3] >= sampled && row[2] > 0 && row[1] < u64::MAX / 100);
        let outside = row[1].checked_sub(row[3]).context("probe exceeds span")?;
        ensure!(outside >= row[2], "wait and probe overlap");
        span.push(row[1]);
        wait.push(row[2]);
        probe.push(row[3]);
        rest.push(outside - row[2]);
    }
    ensure!(span.len() == 100);
    let report = json!({"order":order,"span":distribution(span),"wait":distribution(wait),
      "probe":distribution(probe),"other":distribution(rest),"costs":costs});
    Ok((report, key))
}

#[test]
fn child_completion_intervals() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-join");
    let mut seen = BTreeSet::new();
    let archived = fs::read_to_string(dir.join("report.json"))?;
    let mut reports = Vec::new();
    let mut images = BTreeSet::new();
    for order in 0..3 {
        let mut variant = BTreeSet::new();
        for run in 1..=3 {
            let stem = dir.join(format!("{run}{order}"));
            let stamp = fs::read_to_string(stem.with_extension("sha256"))?;
            variant.insert(stamp.clone());
            images.insert(stamp);
            let raw = fs::read_to_string(stem.with_extension("log"))?;
            ensure!(fs::read_to_string(stem.with_extension("rc"))?.trim() == "0");
            let (report, key) = analyze(&raw, order)?;
            assert!(seen.insert(key));
            assert!(measurements(&raw, Profile::Paired).is_err());
            let no_marker = raw.replace(
                &format!("[child-spawn-parent] lab completion order {order}"),
                "",
            );
            assert!(measurements(&no_marker, Profile::Paired).is_err());
            assert!(analyze(&raw, (order + 1) % 3).is_err());
            let first = raw
                .lines()
                .find(|l| l.starts_with("join-ticks 1 "))
                .context("join sample")?;
            for bad in [
                "",
                "join-ticks 1 3 1 2",
                "join-ticks 1 900000000 900000000 800000000",
                "join-ticks 1 2 1 18446744073709551615",
            ] {
                assert!(analyze(&raw.replace(first, bad), order).is_err());
            }
            reports.push(json!({
                "run": run, "log_sha256": format!("{:x}", Sha256::digest(raw.as_bytes())),
                "report": report
            }));
        }
        assert_eq!(variant.len(), 1);
    }
    assert_eq!(images.len(), 3);
    assert_eq!(serde_json::to_string(&reports)?, archived.trim());
    Ok(())
}

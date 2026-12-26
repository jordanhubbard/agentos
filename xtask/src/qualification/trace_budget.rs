// SPDX-License-Identifier: BSD-2-Clause
//! Replay scheduler register probes separately from uninstrumented pilots.
use super::super::super::super::{
    check_child_authority, check_fixed_pressure, live_trace_schedule, TRACE_BOUND,
};
use super::*;

fn bins(csv: &str, direct: &(Vec<u32>, Vec<u32>)) -> Result<[u32; 12]> {
    ensure!(csv.lines().count() == 200 && direct.0.len() == 100 && direct.1.len() == 100);
    let mut counts = [0; 12];
    for (i, line) in csv.lines().enumerate() {
        let [index, head, used, attempts, charges, queued]: [u64; 6] = line
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| anyhow::anyhow!("budget row length"))?;
        ensure!(index == i as u64 + 1 && (1..=125000).contains(&head));
        ensure!(attempts > 0 && attempts <= u32::MAX.into() && charges == attempts - 1);
        // handleSyscall+0x5c..+0x6c. No subtraction wrap on overrun.
        ensure!((charges > 0) == (head.saturating_sub(used) < 1250));
        let mode = (i / 2 + 1 + i) % 2;
        let ticks = if mode == 0 {
            direct.0[i / 2]
        } else {
            direct.1[i / 2]
        };
        let category = if charges > 0 {
            2
        } else {
            usize::from(queued != 0)
        };
        counts[mode * 6 + category * 2 + usize::from(ticks >= LONG)] += 1;
    }
    Ok(counts)
}

#[test]
fn check_budget_boundary() -> Result<()> {
    let ticks = (vec![1; 100], vec![LONG; 100]);
    let csv = (1..=200)
        .map(|i| format!("{i},2000,750,1,0,0\n"))
        .collect::<String>();
    let valid = bins(&csv, &ticks)?;
    assert_eq!((valid[0], valid[7]), (100, 100));
    for bad in [
        "1,2000,751,1,0,0",
        "1,2000,750,2,1,1",
        "1,2000,750,0,0,0",
        "1,2000,750,2,0,1",
        "2,2000,750,1,0,0",
        "1,125001,750,1,0,0",
    ] {
        ensure!(bins(&csv.replacen("1,2000,750,1,0,0", bad, 1), &ticks).is_err());
    }
    ensure!(bins(&csv.lines().skip(1).collect::<Vec<_>>().join("\n"), &ticks).is_err());
    let over = bins(
        &csv.replacen("1,2000,750,1,0,0", "1,2000,2001,2,1,1", 1),
        &ticks,
    )?;
    assert_eq!(over[11], 1);
    Ok(())
}

#[test]
fn requester_budget() -> Result<()> {
    let dir = archive().join("../trace-budget");
    let mut seen = BTreeSet::new();
    let mut images = BTreeSet::new();
    let mut summary = Vec::new();
    let mut metrics = Vec::new();
    for profile in ["entry", "recheck", "single"] {
        let mut group = Vec::new();
        for i in 1..=3 {
            let name = format!("{profile}-{i}");
            let raw = read_receipt(&dir, &name, 0)?;
            let image = trace_image::parse(&raw).context("image")?;
            images.insert(image.marker());
            group.push(Some(image));
            let serial = verified_serial(&raw)?;
            verify_schedule(serial, profile != "entry")?;
            let (mut row, key) = if profile == "single" {
                let (row, key) = measurements(&raw, Profile::Paired)?;
                ensure!(summaries_match(&raw, &row));
                tests::reported_metrics(&raw, row, key)?
            } else {
                ensure!(serial
                    .lines()
                    .filter(|l| l.starts_with("[child-spawn-parent] lab "))
                    .eq(["[child-spawn-parent] lab syscall budget"]));
                let (row, key) = tests::replay_diagnostic(&raw, serial)?;
                let csv = fs::read_to_string(dir.join(format!("{name}.csv")))?;
                summary.push(json!([name, bins(&csv, &key[0])?]));
                (row, key)
            };
            ensure!(seen.insert(key));
            for field in ["publication", "batch", "combined"] {
                row[field]["run"] = json!(name);
                metrics.push(row[field].take());
            }
        }
        ensure!(trace_image::homogeneous(&group, 3));
    }
    ensure!(images.len() == 3);
    for (name, rows) in [("bins", summary), ("data", metrics)] {
        let file = fs::read_to_string(dir.join(format!("{name}.jsonl")))?;
        let expected = file
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(rows, expected);
    }
    Ok(())
}
pub(super) fn verify_schedule(serial: &str, reduced: bool) -> Result<()> {
    verify_refills(serial, reduced.then_some("0/56/56"))
}

pub(super) fn verify_refills(serial: &str, refills: Option<&str>) -> Result<()> {
    check_child_authority(serial, false)?;
    check_fixed_pressure(serial, true)?;
    if let Some(counts) = refills {
        let changed = TRACE_BOUND.replace(
            "refills priorities",
            &format!("refills {counts} priorities"),
        );
        ensure!(live_trace_schedule(serial).is_err());
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[rt] trace SC"))
            .eq([changed.as_str()]));
        live_trace_schedule(&serial.replace(&changed, TRACE_BOUND))?;
    } else {
        live_trace_schedule(serial)?;
    }
    Ok(())
}

// Columns shared by both probes precede the optional caller clock readings.
// Counts are per request. The longest individual phase need not account
// for the whole call, so preserve calls with no phase reaching LONG.
fn spans(csv: &str, direct: &(Vec<u32>, Vec<u32>), verified: bool) -> Result<[u32; 13]> {
    spans_for(csv, direct, verified, 125000)
}

fn spans_for(
    csv: &str,
    direct: &(Vec<u32>, Vec<u32>),
    verified: bool,
    requester_ticks: u32,
) -> Result<[u32; 13]> {
    ensure!(csv.lines().count() == 200 && direct.0.len() == 100 && direct.1.len() == 100);
    let mut counts = [0; 13];
    for (i, line) in csv.lines().enumerate() {
        let v = line
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<u32>, _>>()?;
        ensure!(v.len() == if verified { 15 } else { 12 } && v[0] == (i + 1) as u32);
        for (side, off) in [1, 6].into_iter().enumerate() {
            let (head, used, attempts, queued, retry) =
                (v[off], v[off + 1], v[off + 2], v[off + 3], v[off + 4]);
            let limit = if side == 0 { requester_ticks } else { 125000 };
            ensure!((1..=limit).contains(&head) && attempts > 0);
            ensure!((attempts > 1) == (head.saturating_sub(used) < 1250));
            ensure!((attempts > 1) == (retry > 0));
            counts[side] += u32::from(attempts > 1);
            counts[side + 2] += u32::from(queued > 0);
        }
        counts[4] += u32::from(v[7] != v[11]);
        counts[5] = counts[5].max(v[11]);
        let g = i / 2;
        let total = if (g + 1 + i) % 2 == 1 {
            direct.1[g]
        } else {
            direct.0[g]
        };
        let mut phases = [v[5], v[11], v[10], 0, 0, 0];
        if verified {
            phases[3..].copy_from_slice(&v[12..]);
        } else {
            phases[3] = phases[..3]
                .iter()
                .try_fold(total, |left, &n| left.checked_sub(n))
                .context("negative residual")?;
        }
        ensure!(phases.iter().copied().map(u64::from).sum::<u64>() == u64::from(total));
        if total >= LONG {
            let bucket = phases.iter().position(|&n| n >= LONG).unwrap_or(6);
            counts[6 + bucket] += 1;
        }
    }
    Ok(counts)
}

#[test]
fn check_clock_partition() -> Result<()> {
    let ticks = (vec![LONG; 100], vec![LONG; 100]);
    let csv = (1..=200)
        .map(|i| format!("{i},2000,750,1,0,0,2000,750,1,0,0,750,5,1561740,5\n"))
        .collect::<String>();
    assert_eq!(spans(&csv, &ticks, true)?[12], 200);
    for bad in ["1561739", "1561741", "4294967295", "0,0"] {
        ensure!(spans(&csv.replacen("1561740", bad, 1), &ticks, true).is_err());
    }
    ensure!(spans(&csv, &ticks, false).is_err());
    ensure!(spans(&csv.replacen("750,1", "751,1", 1), &ticks, true).is_err());
    Ok(())
}

#[test]
fn service_budget() -> Result<()> {
    let dir = archive().join("../trace-service-budget");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    let mut results = Vec::new();
    for profile in ["normal", "reduced", "verified"] {
        for i in 1..=3 {
            let name = format!("{profile}-{i}");
            let raw = read_receipt(&dir, &name, 0)?;
            let image = trace_image::parse(&raw).context("image")?.marker();
            let limited = profile == "reduced";
            if let Some(old) = images.insert(limited, image.clone()) {
                assert_eq!(old, image);
            }
            let serial = verified_serial(&raw)?;
            verify_schedule(serial, limited)?;
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq(["[child-spawn-parent] lab both budgets"]));
            let (_, key) = tests::replay_diagnostic(&raw, serial)?;
            let csv = fs::read_to_string(dir.join(format!("{name}.csv")))?;
            let counts = spans(&csv, &key[0], profile == "verified")?;
            results.push(json!([name, counts]));
            ensure!(seen.insert(key));
        }
    }
    assert_ne!(images[&true], images[&false]);
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(dir.join("spans.json"))?)?;
    assert_eq!(results, expected);
    Ok(())
}

#[path = "trace_pressure_entry.rs"]
mod pressure_entry;

#[path = "trace_residency.rs"]
mod residency;

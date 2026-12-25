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
            check_child_authority(serial, false)?;
            check_fixed_pressure(serial, true)?;
            if profile == "entry" {
                live_trace_schedule(serial)?;
            } else {
                let changed =
                    TRACE_BOUND.replace("refills priorities", "refills 0/56/56 priorities");
                ensure!(live_trace_schedule(serial).is_err());
                ensure!(serial
                    .lines()
                    .filter(|l| l.starts_with("[rt] trace SC"))
                    .eq([changed.as_str()]));
                live_trace_schedule(&serial.replace(&changed, TRACE_BOUND))?;
            }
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

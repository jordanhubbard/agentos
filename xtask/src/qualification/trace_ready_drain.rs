// SPDX-License-Identifier: BSD-2-Clause
//! Correlate producer and collector elapsed timestamps on one guest clock.
//! Neither a WRITE bracket nor a collector bracket is on-CPU accounting.
use super::*;
use crate::cmd_test::summarize_ticks;

fn overlap(lo: u32, hi: u32, a: u32, b: u32) -> u32 {
    hi.min(b).saturating_sub(lo.max(a))
}

// Rows are Signal, queue observation, and final wait. Columns are
// before scan, inside WRITE, other scan time, and after the last stamp.
fn partition(
    edge: [u32; 9],
    signal: [u32; 2],
    decision: u32,
    total: u32,
    queue: [u32; 3],
) -> Result<[[u32; 4]; 3]> {
    let [start, a, b, c, d, end, size, checked, yields] = edge;
    let [wake, resume] = signal;
    let [before, at_wake, after] = queue;
    ensure!(decision <= wake && wake < resume && resume <= checked && checked <= total);
    ensure!(decision <= start && start <= a && a < b && b <= end && end <= total);
    ensure!(
        matches!(before, 0 | 19) && matches!(at_wake, 0 | 75 | 94) && matches!(after, 0 | 75 | 94)
    );
    ensure!(at_wake <= before + 75 && after <= at_wake);
    match size {
        75 => ensure!(c == 0 && d == 0),
        94 => ensure!(before == 19 && at_wake != 75 && after != 75 && b <= c && c < d && d <= end),
        _ => anyhow::bail!("wrong collector snapshot size"),
    }
    if at_wake == 0 {
        ensure!(end <= wake);
    }
    if after == 0 {
        ensure!(end <= checked && yields == 0);
    }
    ensure!(yields <= total - checked);
    let mut rows = [[0; 4]; 3];
    for (row, (lo, hi)) in
        rows.iter_mut()
            .zip([(wake, resume), (resume, checked), (checked, total)])
    {
        let writes = overlap(lo, hi, a, b) + overlap(lo, hi, c, d);
        *row = [
            overlap(lo, hi, 0, start),
            writes,
            overlap(lo, hi, start, end) - writes,
            overlap(lo, hi, end, total),
        ];
        ensure!(row.iter().sum::<u32>() == hi - lo);
    }
    Ok(rows)
}

// Exclude the Signal call itself. Count both the occupancy observation
// and any later yielding time up to the common finish timestamp.
fn after_return(rows: [[u32; 4]; 3]) -> [u32; 4] {
    std::array::from_fn(|i| rows[1][i] + rows[2][i])
}
// A 75-byte snapshot contains the batch alone. Only the 94-byte
// snapshot has both the direct WRITE and the batch WRITE.
fn record_ticks(edge: [u32; 9], resume: u32, finish: u32) -> [u32; 2] {
    let first = overlap(resume, finish, edge[1], edge[2]);
    if edge[6] == 75 {
        [0, first]
    } else {
        [first, overlap(resume, finish, edge[3], edge[4])]
    }
}

#[test]
fn drain_order_and_intersections() -> Result<()> {
    let edge = [8, 12, 17, 21, 25, 26, 94, 24, 1];
    let check = |e| partition(e, [10, 15], 7, 30, [19, 94, 94]);
    ensure!(check(edge)? == [[0, 3, 2, 0], [0, 5, 4, 0], [0, 1, 1, 4]]);
    ensure!(after_return(check(edge)?) == [0, 6, 5, 4]);
    ensure!(record_ticks(edge, 15, 30) == [2, 4]);
    ensure!(record_ticks(edge, 23, 30) == [0, 2]);
    for (i, v) in [
        (0, 6),
        (1, 18),
        (2, 22),
        (3, 16),
        (4, 27),
        (5, 31),
        (6, 75),
        (7, 14),
        (8, 7),
    ] {
        let mut bad = edge;
        bad[i] = v;
        ensure!(check(bad).is_err());
    }
    ensure!(partition(edge, [10, 15], 7, 30, [19, 94, 0]).is_err());
    let early = [1, 2, 6, 0, 0, 8, 75, 20, 0];
    ensure!(record_ticks(early, 3, 21) == [0, 3]);
    ensure!(
        partition(early, [10, 15], 1, 21, [0, 0, 0])? == [[0, 0, 0, 5], [0, 0, 0, 5], [0, 0, 0, 1]]
    );
    Ok(())
}

pub(super) fn report(serial: &str, key: &TimingKey) -> Result<Value> {
    let (base, batch) = &key[1];
    ensure!(base.len() == 100 && batch.len() == 100);
    let mut elapsed = [0u64; 4];
    let mut records = [0u64; 2];
    let mut without_record: [Vec<u32>; 2] = std::array::from_fn(|_| Vec::with_capacity(100));
    let mut pairs = 0;
    let mut adjusted: [Vec<u32>; 4] = std::array::from_fn(|_| Vec::with_capacity(100));
    let mut late = Vec::new();
    let mut lines = serial.lines().filter(|l| {
        l.contains("drain-brackets")
            || l.starts_with("signal-slices ")
            || l.starts_with("traced-slices ")
            || l.starts_with("turn-queue ")
    });
    let mut next = |prefix: &str| {
        lines
            .next()
            .and_then(|s| s.strip_prefix(prefix))
            .context("missing or reordered edge row")
    };
    let mut sorted = Vec::new();
    let mut long = Vec::new();
    let mut no_pre = Vec::new();
    let mut no_write = Vec::new();
    let mut no_post = Vec::new();
    let mut unique = BTreeSet::new();
    for (i, &total) in batch.iter().enumerate() {
        let g = i as u32 + 1;
        let [gen, _, _, _, decision] = trace_slices::slice_fields(next("traced-slices ")?)?;
        let [eg, edge @ ..] = trace_slices::slice_fields::<10>(next("drain-brackets ")?)?;
        let [qg, queue @ ..] = trace_slices::slice_fields::<4>(next("turn-queue ")?)?;
        let [sg, signal @ ..] = trace_slices::slice_fields::<3>(next("signal-slices ")?)?;
        ensure!([gen, eg, qg, sg] == [g; 4] && unique.insert(edge));
        let rows = partition(edge, signal, decision, total, queue)?;
        let parts = after_return(rows);
        let writes = record_ticks(edge, signal[1], total);
        ensure!(writes[0] + writes[1] == parts[1]);
        pairs += usize::from(edge[6] == 94);
        for k in 0..2 {
            records[k] += u64::from(writes[k]);
            without_record[k].push(total - writes[k]);
        }
        ensure!(parts.iter().sum::<u32>() == total - signal[1]);
        for k in 0..4 {
            elapsed[k] += u64::from(parts[k]);
            adjusted[k].push(total - parts[k]);
        }
        if total - signal[1] >= 1_562_500 {
            late.push(json!({"generation":g,"ticks":parts,"writes":writes,"size":edge[6],"pending":queue[2],"yields":edge[8]}));
        }
        let column = |k: usize| rows.iter().map(|r| r[k]).sum::<u32>();
        no_pre.push(total - column(0));
        no_write.push(total - column(1));
        no_post.push(total - column(3));
        let tail = total - signal[0];
        let item = json!({"g":g,"total":total,"tail":tail,"rows":rows,"queue":queue,"size":edge[6],"yields":edge[8]});
        if tail >= 1_562_500 {
            long.push(item.clone());
        }
        sorted.push((total, g, item));
    }
    ensure!(lines.next().is_none());
    sorted.sort_unstable_by_key(|x| (x.0, x.1));
    let after = json!({
        "columns":["before_scan","write","other_scan","after_stamp"],
        "total_ticks":elapsed,"long":late,
        "paired_snapshots":pairs, "direct_batch_ticks":records,
        "without_record":without_record.map(|v|summarize_ticks(base.clone(),v,64)),
        "removed":adjusted.map(|v| summarize_ticks(base.clone(),v,64))
    });
    Ok(json!({"after_return":after,"p99":sorted[98].2,"long":long,
        "no_pre":summarize_ticks(base.clone(),no_pre,64),
        "no_write":summarize_ticks(base.clone(),no_write,64),
        "no_post":summarize_ticks(base.clone(),no_post,64)}))
}

#[test]
#[ignore = "requires make qualification-trace-ready-drain-replay"]
fn replay() -> Result<()> {
    super::ready_spans::run(true)
}

#[test]
#[ignore = "requires make qualification-trace-asym-drain-replay"]
fn unequal_periods() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        check_trace_environment, verified_serial, ASYM_DRAIN_IMAGES,
    };
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "c25ccce5c1b8a04026e0d660be6fdc3f25cd184b061796e9328c2b4a2216cb8d";
    let stock = "91f126040337117c82eae287cfbb7ce94688067da884f1ddd70292213139cb1e";
    let mut seen = BTreeSet::new();
    for (profile, image) in ["asym", "stock"].into_iter().zip(ASYM_DRAIN_IMAGES) {
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(&dir.join("paired"), &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("image")?
                .matches_pilot(loader, image));
            check_trace_environment(&raw)?;
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, profile)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            let (split, phases) = trace_slices::call_phases(serial)?;
            check_slice_report(&raw, &split)?;
            let drain = report(serial, &key)?;
            let bounds = wake_bounds(&key, &phases);
            let total = drain["after_return"]["total_ticks"]
                .as_array()
                .context("totals")?
                .iter()
                .map(|v| v.as_u64().unwrap())
                .sum::<u64>();
            ensure!(total == phases.iter().map(|p| u64::from(p[2])).sum::<u64>());
            for prefix in ["turn-queue", "drain-brackets"] {
                let bad = serial.replacen(&format!("{prefix} 1 "), &format!("{prefix} 2 "), 1);
                ensure!(report(&bad, &key).is_err());
            }
            let stripped = raw
                .replace("drain-brackets", "removed")
                .replace("turn-queue", "removed");
            ensure!(verified_serial(&stripped).is_err());
            remember_capture(&mut seen, key, serial)?;
            println!(
                "ASYM_DRAIN {id} {}",
                json!({
                    "batch":row["batch"],"drain":drain,"no_wait":bounds["wait"]["batch"]
                })
            );
        }
    }
    check_restored_boot(&dir, "restored", loader, stock, &mut seen)
}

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

#[test]
fn drain_order_and_intersections() -> Result<()> {
    let edge = [8, 12, 17, 21, 25, 26, 94, 24, 1];
    let check = |e| partition(e, [10, 15], 7, 30, [19, 94, 94]);
    ensure!(check(edge)? == [[0, 3, 2, 0], [0, 5, 4, 0], [0, 1, 1, 4]]);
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
    ensure!(
        partition(early, [10, 15], 1, 21, [0, 0, 0])? == [[0, 0, 0, 5], [0, 0, 0, 5], [0, 0, 0, 1]]
    );
    Ok(())
}

pub(super) fn report(serial: &str, key: &TimingKey) -> Result<Value> {
    let (base, batch) = &key[1];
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
    Ok(json!({"p99":sorted[98].2,"long":long,
        "no_pre":summarize_ticks(base.clone(),no_pre,64),
        "no_write":summarize_ticks(base.clone(),no_write,64),
        "no_post":summarize_ticks(base.clone(),no_post,64)}))
}

#[test]
#[ignore = "requires make qualification-trace-ready-drain-replay"]
fn replay() -> Result<()> {
    super::ready_spans::run(true)
}

// SPDX-License-Identifier: BSD-2-Clause
//! One grouped WRITE, with the seL4 call nested inside the receipt.
use super::*;
use crate::cmd_test::{summarize_ticks, timing_rows};

fn partition(
    edge: [u32; 9],
    signal: [u32; 2],
    queue: [u32; 3],
    decision: u32,
    total: u32,
) -> Result<[u32; 3]> {
    let [scan, receipt, call, reply, accepted, end, size, checked, yields] = edge;
    let [wake, resumed] = signal;
    let [before, submitted, after] = queue;
    ensure!(
        decision <= scan
            && scan <= receipt
            && receipt <= call
            && call < reply
            && reply <= accepted
            && accepted <= end
            && end <= total
    );
    ensure!(decision <= wake && wake < resumed && resumed <= checked && checked <= total);
    ensure!(
        matches!(before, 0 | 19)
            && matches!(submitted, 0 | 75 | 94)
            && matches!(after, 0 | 75 | 94)
    );
    ensure!(submitted <= before + 75 && after <= submitted && yields <= total - checked);
    ensure!(size == 75 || (size == 94 && before == 19 && submitted != 75 && after != 75));
    if submitted == 0 {
        ensure!(end <= wake);
    }
    if after == 0 {
        ensure!(end <= checked && yields == 0);
    }
    // Another wake can precede this Signal. Charge elapsed overlap only.
    let parts = [
        call.saturating_sub(wake),
        reply.saturating_sub(call.max(wake)),
        total - reply.max(wake),
    ];
    ensure!(parts.iter().sum::<u32>() == total - wake);
    Ok(parts)
}

#[test]
fn clipped_call_window() -> Result<()> {
    let edge = [5, 6, 8, 15, 18, 20, 94, 22, 0];
    let check = |e, w| partition(e, [w, 21], [19, 94, 0], 4, 25);
    ensure!(check(edge, 4)? == [4, 7, 10]);
    ensure!(check(edge, 12)? == [0, 3, 10]);
    ensure!(check(edge, 19)? == [0, 0, 6]);
    for (i, n) in [
        (0, 3),
        (1, 9),
        (2, 15),
        (3, 19),
        (4, 21),
        (5, 23),
        (6, 93),
        (7, 26),
        (8, 1),
    ] {
        let mut bad = edge;
        bad[i] = n;
        ensure!(check(bad, 12).is_err());
    }
    ensure!(partition(edge, [12, 21], [19, 75, 0], 4, 25).is_err());
    ensure!(partition(edge, [12, 21], [19, 0, 0], 4, 25).is_err());
    Ok(())
}

// Called after checking the existing full timing, slice and pressure reports.
fn grouped(serial: &str) -> Result<Value> {
    let (plain, traced) = timing_rows(serial, "batch-ticks ")?;
    ensure!(plain.len() == 100 && traced.len() == 100);
    let mut rows = serial.lines().filter(|line| {
        [
            "traced-slices",
            "group-brackets",
            "turn-queue",
            "signal-slices",
        ]
        .iter()
        .any(|s| line.contains(s))
    });
    let mut next = |prefix: &str| {
        rows.next()
            .and_then(|s| s.strip_prefix(prefix))
            .context("missing or reordered grouped row")
    };
    let mut before_signal = Vec::with_capacity(100);
    let mut totals = [0u64; 3];
    let mut long = [0u32; 3];
    let mut adjusted: [Vec<u32>; 3] = std::array::from_fn(|_| Vec::with_capacity(100));
    let mut sorted = Vec::new();
    let mut seen = BTreeSet::new();
    let mut paired = 0;
    for (i, &total) in traced.iter().enumerate() {
        let g = i as u32 + 1;
        let [gen, _, _, _, decision] = trace_slices::slice_fields(next("traced-slices ")?)?;
        let [eg, edge @ ..] = trace_slices::slice_fields::<10>(next("group-brackets ")?)?;
        let [qg, queue @ ..] = trace_slices::slice_fields::<4>(next("turn-queue ")?)?;
        let [sg, signal @ ..] = trace_slices::slice_fields::<3>(next("signal-slices ")?)?;
        ensure!([gen, eg, qg, sg] == [g; 4] && seen.insert(edge));
        paired += usize::from(edge[6] == 94);
        let parts = partition(edge, signal, queue, decision, total)?;
        before_signal.push(signal[0]);
        for k in 0..3 {
            totals[k] += u64::from(parts[k]);
            long[k] += u32::from(parts[k] >= 781250);
            adjusted[k].push(total - parts[k]);
        }
        sorted.push((total, g, parts));
    }
    ensure!(rows.next().is_none());
    sorted.sort_unstable();
    Ok(json!({"batch":summarize_ticks(plain.clone(),traced,64),
        "without_tail":summarize_ticks(plain.clone(),before_signal,64),
        "paired":paired,"ticks":totals,"at_least_12500us":long,
        "ranks":[sorted[49],sorted[50],sorted[98]],
        "without":adjusted.map(|v|summarize_ticks(plain.clone(),v,64))}))
}

#[test]
#[ignore = "requires make qualification-trace-fifo-drain-replay"]
fn rotation() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::FIFO_DRAIN_IMAGES;
    let order = [
        "fifohalf-1",
        "fifo25-1",
        "fifo25-2",
        "fifohalf-2",
        "fifohalf-3",
        "fifo25-3",
        "restored",
    ];
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &order)?;
    let dir = root.join("paired");
    let mut seen = BTreeSet::new();
    for name in order {
        if name == "restored" {
            check_build(&dir, name, STOCK, Some(UNTREATED))?;
            check_restored_boot(&root, name, LOADER, STOCK, &mut seen)?;
            continue;
        }
        let profile = name.split_once('-').context("trial")?.0;
        let image = FIFO_DRAIN_IMAGES[usize::from(profile == "fifo25")];
        let parent = "ceb0aae420cfafbe9c6b9fac212f02680bf817155ed93828c0a6128e515d77ad";
        let collector = "bd395a7696ee7addbda27b463ca57bae7dbf6f9ab643776f279dcdb7f34fdd60";
        check_build(&dir, name, image, Some((parent, collector, FIFO_SERVICE)))?;
        let raw = read_receipt(&dir, name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("drain image")?
            .matches_pilot(LOADER, image));
        crate::cmd_test::qualification::trace_series::check_trace_environment(&raw)?;
        let (slices, bounds) = fifo_slices(&raw, profile, &mut seen)?;
        let report = grouped(framed_serial(&raw)?)?;
        ensure!(bounds["observed"] == report["batch"]);
        ensure!(bounds["without_signal_through_finish"] == report["without_tail"]);
        println!("FIFO_STATUS {name} {bounds}");
        println!("FIFO_DRAIN {name} {report}");
        println!("FIFO_WINDOWS {name} {}", slices["windows"]);
    }
    Ok(())
}

#[test]
fn grouped_capture_checks() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/trace-fifo-drain/paired");
    let raw = read_receipt(&dir, "fifohalf-1", 0)?;
    let serial = framed_serial(&raw)?;
    let mut seen = BTreeSet::new();
    let (_, bounds) = fifo_slices(&raw, "fifohalf", &mut seen)?;
    ensure!(bounds["allowed_except_peak"]["traced_p99"] == 7_826_685);
    ensure!(fifo_slices(&raw, "fifo25", &mut BTreeSet::new()).is_err());
    let summary = grouped(serial)?;
    ensure!(summary["ranks"][0] == json!([2338843, 82, [1984, 9128, 1058]]));
    ensure!(summary["ranks"].as_array().context("ranks")?.len() == 3);
    for (before, after) in [
        ("group-brackets 1 ", "group-brackets 2 "),
        ("turn-queue 2 ", "turn-queue 3 "),
        ("signal-slices 3 ", "signal-slices 4 "),
    ] {
        let changed = serial.replacen(before, after, 1);
        ensure!(serial != changed && grouped(&changed).is_err());
    }
    Ok(())
}

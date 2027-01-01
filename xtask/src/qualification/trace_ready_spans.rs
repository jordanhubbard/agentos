// SPDX-License-Identifier: BSD-2-Clause
//! Per-call diagnostic. Keep measured intervals intact and rerank
//! counterfactuals independently from the observed p99 generation.
use super::*;
use crate::cmd_test::summarize_ticks;

fn report(serial: &str, key: &TimingKey) -> Result<Value> {
    let (_, tails) = trace_slices::call_phases(serial)?;
    let mut events = serial
        .lines()
        .filter(|s| s.contains("turn-calls") || s.contains("turn-queue"));
    let mut groups = serial
        .lines()
        .filter(|s| s.starts_with("plain-slices ") || s.starts_with("traced-slices "));
    let mut sums = serial
        .lines()
        .filter_map(|s| s.strip_prefix("call-slices "));
    let mut calls = Vec::new();
    let mut observed = Vec::new();
    let mut stalls = [[0u32; 4]; 2];
    let mut queue_counts = std::collections::BTreeMap::new();
    let (base, traced) = &key[1];
    for generation in 1..=100u32 {
        let row = events
            .next()
            .and_then(|s| s.strip_prefix("turn-queue "))
            .context("missing queue")?;
        let [g, before, wake, resumed] = trace_slices::slice_fields(row)?;
        // A single pending direct record (19 bytes) can drain before
        // the batch (75 bytes) is published. Only the collector consumes.
        ensure!(
            g == generation && before <= 19 && wake <= before + 75 && resumed <= wake,
            "invalid queue"
        );
        *queue_counts
            .entry(format!("{before}/{wake}/{resumed}"))
            .or_insert(0u32) += 1;
        for mode in 0..2u32 {
            let endpoints = trace_slices::slice_fields::<5>(
                groups
                    .next()
                    .context("missing group")?
                    .split_once(' ')
                    .context("group")?
                    .1,
            )?;
            let mut start = 0;
            let mut stats = [[0u64; 3]; 2];
            let mut peak = (0, 0);
            for group in 0..4u32 {
                let row = events
                    .next()
                    .and_then(|s| s.strip_prefix("turn-calls "))
                    .context("missing calls")?;
                let fields = trace_slices::slice_fields::<19>(row)?;
                ensure!(
                    fields[..3] == [generation, mode, group],
                    "wrong STATUS position"
                );
                let mut used = 0u64;
                for (k, &ticks) in fields[3..].iter().enumerate() {
                    ensure!(ticks > 0 && u64::from(ticks) < HZ);
                    let index = 16 * group + k as u32;
                    stalls[mode as usize][group as usize] += u32::from(ticks >= 1_562_500);
                    if ticks > peak.0 {
                        peak = (ticks, index);
                    }
                    let class = usize::from((generation + index) % 16 == 0);
                    let [total, max, slow] = &mut stats[class];
                    *total += u64::from(ticks);
                    *max = (*max).max(u64::from(ticks));
                    *slow += u64::from(ticks >= 1_562_500);
                    used += u64::from(ticks);
                }
                let end = endpoints[group as usize + 1];
                ensure!(used <= u64::from(end - start), "calls exceed group");
                start = end;
            }
            let [g, m, a, ap, al, d, dp, dl] =
                trace_slices::slice_fields::<8>(sums.next().context("missing spans")?)?
                    .map(u64::from);
            ensure!(
                g == generation as u64 && m == mode as u64 && stats == [[a, ap, al], [d, dp, dl]],
                "STATUS summaries disagree"
            );
            if mode == 1 {
                let i = generation as usize - 1;
                let total = (a + d) as u32;
                calls.push(total);
                observed.push((
                    traced[i],
                    generation,
                    json!({
                        "generation":generation, "batch":traced[i], "calls":total,
                        "peak":peak.0,"index":peak.1,"denied":(peak.1+generation)%16==0,
                        "queue":[before,wake,resumed],"tail":tails[i]
                    }),
                ));
            }
        }
    }
    ensure!(events.next().is_none() && groups.next().is_none() && sums.next().is_none());
    observed.sort_by_key(|v| (v.0, v.1));
    let bounds = wake_bounds(key, &tails);
    Ok(json!({
        "p99":observed[98].2,"queues":queue_counts,"slow_by_quarter":stalls,
        "calls_only":summarize_ticks(base.clone(),calls,64),
        "no_tail":bounds["all"]["batch"],"observed":bounds["observed"]["batch"]
    }))
}

#[test]
#[ignore = "requires make qualification-trace-ready-spans-replay"]
fn replay() -> Result<()> {
    run(false)
}

pub(super) fn run(drain: bool) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        boot_sections, verified_serial, READY_DRAIN_IMAGES, READY_SPAN_IMAGES,
    };
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let mut seen = BTreeSet::new();
    let mut lives = BTreeSet::new();
    let images = if drain {
        READY_DRAIN_IMAGES
    } else {
        READY_SPAN_IMAGES
    };
    for (arm, image) in ["active56", "irq8"].into_iter().zip(images) {
        for n in 1..=3 {
            let name = format!("{arm}-{n}");
            ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "2\n");
            let raw = read_transcript(&dir.join(format!("{name}.gz")))?;
            ensure!(trace_image::parse(&raw)
                .context("missing identity")?
                .matches_pilot(loader, image));
            let (serial, _) = boot_sections(&raw)?;
            let lab = format!("[rt] lab serial OPEN {arm}");
            let (cost, key, rows) = refused_schedule(&raw, "spans", Some(&lab), arm == "irq8")?;
            let mut result = report(serial, &key)?;
            if drain {
                result["drain"] = super::ready_drain::report(serial, &key)?;
                let bad = serial.replacen("drain-brackets 1 ", "drain-brackets 2 ", 1);
                ensure!(super::ready_drain::report(&bad, &key).is_err());
            } else {
                ensure!(!serial.contains("drain-brackets"));
            }
            for (from, to) in [
                ("turn-queue 1 ", "turn-queue 2 "),
                ("turn-calls 2 0 1 ", "turn-calls 2 1 1 "),
            ] {
                ensure!(report(&serial.replacen(from, to, 1), &key).is_err());
            }
            let queue = serial
                .lines()
                .find(|s| s.starts_with("turn-queue 1 "))
                .context("queue")?;
            ensure!(report(&serial.replacen(queue, "turn-queue 1 19 94 95", 1), &key).is_err());
            let old = serial
                .lines()
                .find(|s| s.starts_with("turn-calls 1 0 0 "))
                .context("first group")?;
            let (prefix, last) = old.rsplit_once(' ').context("last call")?;
            let changed = format!("{prefix} {}", last.parse::<u32>()? + 1);
            ensure!(report(&serial.replacen(old, &changed, 1), &key).is_err());
            let (ticks, _, _) = summarize(&rows);
            ensure!(lives.insert(rows));
            remember_capture(&mut seen, key, serial)?;
            println!(
                "CALLS {}",
                json!({"boot":name,"ticks":ticks,"cost":cost,"result":result})
            );
        }
    }
    ensure!(fs::read_to_string(dir.join("stock.rc"))? == "0\n");
    let raw = read_transcript(&dir.join("stock.gz"))?;
    ensure!(trace_image::parse(&raw)
        .context("missing identity")?
        .matches_pilot(loader, stock));
    let (_, key) = measurements(&raw, Profile::Paired)?;
    remember_capture(&mut seen, key, verified_serial(&raw)?)?;
    for image in images {
        ensure!(verified_serial(&raw.replace(stock, image)).is_err());
    }
    Ok(())
}

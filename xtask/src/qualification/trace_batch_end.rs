// SPDX-License-Identifier: BSD-2-Clause
//! Resolve the final reply interval without losing the 64-transfer checks.
use super::super::super::super::super::{
    check_child_authority, check_fixed_pressure, live_trace_schedule, TRACE_BOUND,
};
use super::*;

#[derive(Default, serde::Serialize)]
struct End {
    ticks: [u64; 5],
    long: [u32; 5],
    // Each row counts long intervals with a release entry for the
    // requester, service or collector. These counts can overlap.
    queued: [[u32; 3]; 5],
    long_total: u32,
    // Traced windows only, indexed by service release during Signal
    // and long subsequent tail observation, respectively.
    signal_release_vs_long_tail: [[u32; 2]; 2],
}

fn extract(csv: &str, batches: &(Vec<u32>, Vec<u32>)) -> Result<([End; 2], [Totals; 2])> {
    use std::fmt::Write;
    ensure!(csv.ends_with('\n'));
    let mut rows = csv.lines();
    let mut original = String::new();
    let mut report = [End::default(), End::default()];
    for i in 0..200 {
        for _ in 0..64 {
            writeln!(original, "{}", rows.next().context("missing transfer")?)?;
        }
        let r = fields::<23>(rows.next())?;
        ensure!(r[0] == i as u64 + 1 && r[1] == 0);
        let mode = (i / 2 + 1 + i) % 2;
        let out = &mut report[mode];
        if mode == 1 {
            let serial_release = r[3 + 3 * 4 + 2] != 0;
            let long_tail = r[3 + 4 * 4] >= LONG;
            out.signal_release_vs_long_tail[usize::from(serial_release)][usize::from(long_tail)] +=
                1;
        }
        let mut sum = 0;
        for (k, span) in r[3..].chunks_exact(4).enumerate() {
            // Plain windows end immediately after validation and the
            // end-clock read. They have no signal or drain interval.
            if mode == 0 && k >= 3 {
                ensure!(span == [0; 4], "plain window has wake data");
            }
            let phase = if mode == 0 && k == 2 { 4 } else { k };
            sum += span[0];
            out.ticks[phase] += span[0];
            if span[0] >= LONG {
                out.long[phase] += 1;
                for (dst, n) in out.queued[phase].iter_mut().zip(&span[1..]) {
                    *dst += u32::from(*n != 0);
                }
            }
        }
        ensure!(sum == r[2], "end interval mismatch");
        out.long_total += u32::from(sum >= LONG);
        writeln!(original, "{},0,{sum}", r[0])?;
    }
    ensure!(rows.next().is_none());
    let totals = reconcile(&original, batches)?;
    for (e, t) in report.iter().zip(&totals) {
        ensure!(
            e.ticks.iter().sum::<u64>() == t.ticks[4] && u64::from(e.long_total) == t.long_spans[4]
        );
    }
    Ok((report, totals))
}

#[test]
fn matched_batch_end() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-batch-end");
    replay_end(&dir)
}

#[test]
#[ignore = "requires batch-end diagnostic and pilot captures in SCHED_WORK"]
fn new_batch_end() -> Result<()> {
    replay_end(Path::new(&std::env::var("SCHED_WORK")?))
}

fn replay_end(dir: &Path) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut distinct = BTreeSet::new();
    for profile in ["end", "low", "paired"] {
        let mut images = Vec::new();
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            check_child_authority(serial, false)?;
            check_fixed_pressure(serial, true)?;
            let reduced = TRACE_BOUND.replace("refills priorities", "refills 56/0/56 priorities");
            if profile == "end" {
                live_trace_schedule(serial)?;
            } else {
                ensure!(live_trace_schedule(serial).is_err());
                ensure!(serial
                    .lines()
                    .filter(|s| s.starts_with("[rt] trace SC"))
                    .eq([reduced.as_str()]));
                live_trace_schedule(&serial.replace(&reduced, TRACE_BOUND))?;
            }
            let marker = "[child-spawn-parent] lab batch end v1";
            let instrumented = profile != "paired";
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq(instrumented.then_some(marker)));
            let (row, key) = if instrumented {
                tests::replay_diagnostic(&raw, serial)?
            } else {
                let (row, key) = measurements(&raw, Profile::Paired)?;
                tests::reported_metrics(&raw, row, key)?
            };
            if instrumented {
                let mut csv = String::new();
                GzDecoder::new(fs::File::open(dir.join(format!("{id}.csv.gz")))?)
                    .take(2 << 20)
                    .read_to_string(&mut csv)?;
                ensure!(csv.len() < 2 << 20);
                let (report, _) = extract(&csv, &key[1])?;
                println!("END {id} {}", serde_json::to_string(&report)?);
                let mut rows = csv.lines().map(str::to_string).collect::<Vec<_>>();
                let mut first = fields::<23>(Some(&rows[64]))?;
                first[3] ^= 1;
                rows[64] = first.map(|x| x.to_string()).join(",");
                ensure!(extract(&(rows.join("\n") + "\n"), &key[1])
                    .err()
                    .context("accepted damaged interval")?
                    .to_string()
                    .contains("end interval mismatch"));
                rows[64] = csv.lines().nth(64).unwrap().to_string();
                let mut plain = fields::<23>(Some(&rows[129]))?;
                plain[16] = 1;
                rows[129] = plain.map(|x| x.to_string()).join(",");
                ensure!(extract(&(rows.join("\n") + "\n"), &key[1])
                    .err()
                    .context("accepted plain notification")?
                    .to_string()
                    .contains("plain window has wake data"));
            } else {
                println!("PILOT {id} {row}");
            }
            images.push(trace_image::parse(&raw));
            ensure!(seen.insert(key));
        }
        ensure!(trace_image::homogeneous(&images, 3));
        ensure!(distinct.insert(images[0].as_ref().unwrap().marker()));
    }
    Ok(())
}

#[path = "trace_donor.rs"]
mod donor;

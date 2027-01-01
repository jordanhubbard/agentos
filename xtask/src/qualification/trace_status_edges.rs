// SPDX-License-Identifier: BSD-2-Clause
//! Private TCG observer. Host clocks and guest counter are sampled separately.
use super::*;
use crate::cmd_test::qualification::trace_series::STATUS_EDGES;

#[path = "trace_queue_edges.rs"]
mod queue;

#[derive(Default, serde::Serialize)]
struct Bin {
    largest: [u32; 3],
    ticks: [u64; 3],
    wall_ns: [u64; 3],
    cpu_ns: [u64; 3],
}

fn bucket(duration: u64) -> usize {
    usize::from(duration >= 937_500) + usize::from(duration >= 1_562_500)
}

fn analyze(serial: &str, raw: &str, key: &TimingKey) -> Result<[[Bin; 3]; 2]> {
    let mut bins: [[Bin; 3]; 2] = Default::default();
    let mut rows = raw.lines();
    let mut spans = serial
        .lines()
        .filter_map(|s| s.strip_prefix("call-slices "));
    let mut last = [0u64; 3];
    let mut seq = 0;
    let mut credit = [[0u64; 100]; 5];
    for generation in 1..=100 {
        let mut totals = [[[0u64; 3]; 2]; 2];
        for j in 0..2 {
            let arm = (generation + j) % 2;
            for i in 0..64 {
                seq += 1;
                let mut fields = rows.next().context("missing edge row")?.split(' ');
                let mut number =
                    || -> Result<u64> { Ok(fields.next().context("missing timestamp")?.parse()?) };
                ensure!(number()? == seq, "edge row order");
                let mut delta = [[0; 3]; 3];
                for edge in 0..4 {
                    for clock in 0..3 {
                        let now = number()?;
                        ensure!(now >= last[clock], "clock reversal at {seq}");
                        if edge > 0 {
                            delta[clock][edge - 1] = now - last[clock];
                        }
                        last[clock] = now;
                    }
                }
                ensure!(fields.next().is_none());
                let duration = delta[0].iter().sum::<u64>();
                ensure!(duration > 0 && duration < 62_500_000);
                let deny = usize::from((generation + i) % 16 == 0);
                let stats = &mut totals[arm][deny];
                stats[0] += duration;
                stats[1] = stats[1].max(duration);
                stats[2] += u64::from(bucket(duration) == 2);
                if arm == 1 {
                    let [before, handler, after] = delta[0];
                    let mid = if bucket(duration) == 1 { duration } else { 0 };
                    for (scope, ticks) in [before, handler, after, mid, duration]
                        .into_iter()
                        .enumerate()
                    {
                        credit[scope][generation - 1] += ticks;
                    }
                }
                let b = &mut bins[arm][bucket(duration)];
                let mut largest = 0;
                for k in 0..3 {
                    if delta[0][k] > delta[0][largest] {
                        largest = k;
                    }
                    b.ticks[k] += delta[0][k];
                    b.wall_ns[k] += delta[1][k];
                    b.cpu_ns[k] += delta[2][k];
                }
                b.largest[largest] += 1;
            }
        }
        for (arm, groups) in totals.into_iter().enumerate() {
            let row = trace_slices::slice_fields::<8>(spans.next().context("missing spans")?)?
                .map(u64::from);
            ensure!(
                row[..2] == [generation as u64, arm as u64]
                    && row[2..5] == groups[0]
                    && row[5..] == groups[1],
                "guest STATUS mismatch generation {generation} arm {arm}"
            );
        }
    }
    ensure!(rows.next().is_none() && spans.next().is_none());
    // Exploratory only. Remove elapsed time from the traced batch alone,
    // retaining at least one tick for the enclosing batch. Rerank all 100.
    for (scope, savings) in ["request", "handler", "return", "15-25ms", "all"]
        .into_iter()
        .zip(credit)
    {
        let mut floor = Vec::with_capacity(100);
        for (&batch, saved) in key[1].1.iter().zip(savings) {
            floor.push(
                batch
                    .checked_sub(u32::try_from(saved)?)
                    .context("credit exceeds batch")?
                    .max(1),
            );
        }
        let (batch, combined) = post::batch_minima(key, &floor);
        println!(
            "EDGE_CAP {scope} {}",
            json!({"batch":batch,"combined":combined})
        );
    }
    Ok(bins)
}

#[test]
fn interval_limits() {
    assert_eq!([937499, 937500, 1562499, 1562500].map(bucket), [0, 1, 1, 2]);
}

#[test]
#[ignore = "requires make qualification-trace-status-edges-replay"]
fn replay() -> Result<()> {
    captures(STATUS_EDGES, |_, _, _, _, _| Ok(()))
}

fn captures(
    image: &str,
    observe: impl FnMut(&Path, &str, &str, &[[Bin; 3]; 2], (&TimingKey, &[[u32; 3]; 100])) -> Result<()>,
) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    captures_at(&root, image, "serial20", &mut BTreeSet::new(), observe)
}
fn captures_at(
    root: &Path,
    image: &str,
    profile: &str,
    seen: &mut BTreeSet<CaptureKey>,
    mut observe: impl FnMut(
        &Path,
        &str,
        &str,
        &[[Bin; 3]; 2],
        (&TimingKey, &[[u32; 3]; 100]),
    ) -> Result<()>,
) -> Result<()> {
    let dir = root.join("paired");
    for name in ["edge1", "edge2", "edge3"] {
        let raw = read_receipt(&dir, name, 0)?;
        ensure!(
            raw.lines()
                .filter(|s| *s == "[xtask:test] diagnostic TCG placement interval")
                .count()
                == 1
        );
        ensure!(trace_image::parse(&raw)
            .context("diagnostic image")?
            .matches_pilot(SERIAL_LOADER, image));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let (split, phases) = trace_slices::call_phases(serial)?;
        check_slice_report(&raw, &split)?;
        let rows = read_transcript(&dir.join(format!("{name}.rows.gz")))?;
        let output = analyze(serial, &rows, &key)?;
        observe(&dir, name, &rows, &output, (&key, &phases))?;
        println!("STATUS_EDGES {name} {}", serde_json::to_string(&output)?);
        remember_capture(seen, key, serial)?;
    }
    check_restored_boot(root, "restored", SERIAL_LOADER, SERIAL_STOCK, seen)
}

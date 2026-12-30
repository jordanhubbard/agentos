// SPDX-License-Identifier: BSD-2-Clause
//! Test-only attribution. The probe brackets a complete guest interval
//! and cannot locate delay more precisely inside the interval.
use super::*;
use crate::cmd_test::{summarize_ticks, timing_rows};

type Rows = [[u64; 13]; 400];

fn decode(raw: &str) -> Result<Rows> {
    let mut rows = [[0; 13]; 400];
    let mut lines = raw.lines();
    for row in &mut rows {
        let mut fields = lines.next().context("short interval capture")?.split(' ');
        for value in row {
            let field = fields.next().context("short interval row")?;
            *value = field.parse()?;
            ensure!(value.to_string() == field);
        }
        ensure!(fields.next().is_none());
    }
    ensure!(lines.next().is_none() && raw.ends_with('\n'));
    Ok(rows)
}

fn correlate(
    pid: u64,
    rows: &Rows,
    key: &TimingKey,
    ipc: &(Vec<u32>, Vec<u32>),
) -> Result<[[u64; 100]; 4]> {
    let tid = rows[0][1];
    ensure!(pid > 1 && tid > 1 && tid != pid);
    let mut last = (0, 0, 0);
    let mut waits = [[0; 100]; 4];
    for (i, &[process, thread, n, site, start, call, end, a, w0, b, c, w1, d]) in
        rows.iter().enumerate()
    {
        let generation = i / 4;
        let traced = (generation + 1 + i) % 2;
        let batch = i % 4 >= 2;
        let pair = &key[batch as usize];
        let select = |p: &(Vec<u32>, Vec<u32>)| {
            u64::from(if traced == 1 {
                p.1[generation]
            } else {
                p.0[generation]
            })
        };
        ensure!(pid == process && tid == thread && n == i as u64 + 1);
        ensure!(
            site == if !batch {
                1
            } else if traced == 1 {
                3
            } else {
                5
            }
        );
        ensure!(last.0 <= start && start < end && end - start == select(pair));
        ensure!(call == if batch { 0 } else { select(ipc) });
        ensure!(last.1 <= a && a <= b && b <= c && c <= d && 0 < w0 && last.2 <= w0 && w0 <= w1);
        // Host brackets must span both the recorded wait and the guest
        // elapsed time (one tick of endpoint quantization is possible).
        ensure!(w1 - w0 <= d - a && (end - start - 1) * 16 <= d - a);
        waits[2 * batch as usize + traced][generation] = w1 - w0;
        last = (end, d, w1);
    }
    Ok(waits)
}

fn report(key: &TimingKey, waits: &[[u64; 100]; 4]) -> Value {
    let mut best = key.clone();
    let mut totals = Vec::new();
    for (index, pair) in best.iter_mut().enumerate() {
        for traced in 0..2 {
            let series = if traced == 1 {
                &mut pair.1
            } else {
                &mut pair.0
            };
            let mut slow = Vec::new();
            let mut sum = 0u64;
            for (i, ticks) in series.iter_mut().enumerate() {
                let ns = waits[2 * index + traced][i];
                sum += ns;
                if *ticks >= 1_562_500 {
                    slow.push(json!([i + 1, *ticks, ns]));
                }
                // Round wait up and allow even time outside the MRS
                // pair to count. Keep at least one positive guest tick.
                if traced == 1 {
                    *ticks = u64::from(*ticks).saturating_sub(ns.div_ceil(16)).max(1) as u32;
                }
            }
            totals.push(json!({"wait_ns":sum,"slow":slow}));
        }
    }
    let [(a, b), (c, d)] = best;
    let add = |x: &[u32], y: &[u32]| x.iter().zip(y).map(|(i, j)| i + j).collect();
    let combined = summarize_ticks(add(&a, &c), add(&b, &d), 65);
    json!({"arms":totals,"optimistic":[summarize_ticks(a,b,1),summarize_ticks(c,d,64),combined]})
}

#[test]
#[ignore = "requires make qualification-trace-interval-replay"]
fn replay_intervals() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for id in ["sample1", "sample2", "sample3"] {
        let raw = calls::read_boot_log(&dir, id, 0)?;
        let header = raw
            .split_once("=== Serial output ===\n")
            .context("serial")?
            .0;
        ensure!(header
            .lines()
            .filter(|s| s.contains("diagnostic TCG placement"))
            .eq(["[xtask:test] diagnostic TCG placement interval"]));
        let mut pids = header
            .lines()
            .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
        let pid = pids.next().context("QEMU pid")?.parse::<u32>()? as u64;
        ensure!(pids.next().is_none());
        let (serial, costs, key) = host_wait::stock_diagnostic(&raw)?;
        let ipc = timing_rows(serial, "peer-ipc ")?;
        let data = calls::read_transcript(&dir.join(format!("{id}.rows.gz")))?;
        let mut rows = decode(&data)?;
        let waits = correlate(pid, &rows, &key, &ipc).with_context(|| id)?;
        ensure!(decode(&data.repeat(2)).is_err());
        ensure!(decode(data.split_once('\n').unwrap().1).is_err());
        ensure!(correlate(pid + 1, &rows, &key, &ipc).is_err());
        for i in 0..400 {
            let saved = rows[i];
            for col in [1, 2, 3, 5, 6, 11] {
                rows[i][col] = if col == 11 { 0 } else { saved[col] ^ 1 };
                ensure!(correlate(pid, &rows, &key, &ipc).is_err());
                rows[i] = saved;
            }
        }
        let model = report(&key, &waits);
        remember_capture(&mut seen, key, serial)?;
        println!("OBSERVED {id} {costs}");
        println!("INTERVAL {id} {model}");
    }
    Ok(())
}

#[test]
fn optimistic_wait_is_local_and_preserves_plain_samples() {
    let key = [
        (vec![100; 100], vec![120; 100]),
        (vec![200; 100], vec![240; 100]),
    ];
    let mut waits = [[0; 100]; 4];
    waits[0].fill(1600);
    waits[1].fill(17);
    waits[2].fill(3200);
    // Tie the two largest batch delays to the first two generations.
    // They cannot be carried over to reduce any other observation.
    waits[3][..2].fill(4800);
    let report = report(&key, &waits);
    let modeled = &report["optimistic"];
    for (i, (plain, traced)) in [(100, 118), (200, 240), (300, 358)].into_iter().enumerate() {
        assert_eq!(modeled[i]["baseline_p99"], plain);
        assert_eq!(modeled[i]["traced_p99"], traced);
    }
    assert_eq!(key[0].1[0], 120);
    assert_eq!(key[1].1[0], 240);
}

// SPDX-License-Identifier: BSD-2-Clause
//! Linux vCPU scheduling diagnostics. Never feed these boots into the cost gate.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

fn decode(log: &str, csv: &str, control: bool) -> Result<Value> {
    let (_, body) = log
        .split_once("=== Serial output ===\n")
        .context("serial")?;
    let (serial, verdict) = body.split_once("\n=====================").context("end")?;
    for s in [
        "[child-spawn-parent] lab vCPU thread clocks",
        "[rt] trace SC bound parent serial collector 2000/50000 us extra refills",
    ] {
        ensure!(serial.lines().filter(|l| *l == s).count() == 1);
    }
    ensure!(verdict
        .lines()
        .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
            && l.contains("100 ordered batches of 64")));
    let mut ticks = Vec::new();
    for line in serial
        .lines()
        .filter(|l| l.starts_with("peer-ticks ") || l.starts_with("batch-ticks "))
    {
        let mut f = line.split_whitespace();
        let generation = ticks.len() / 4 + 1;
        ensure!(
            f.next()
                == Some(if ticks.len() % 4 == 0 {
                    "peer-ticks"
                } else {
                    "batch-ticks"
                })
        );
        let row = f.map(str::parse::<u64>).collect::<Result<Vec<_>, _>>()?;
        ensure!(
            row.len() == 3
                && row[0] == generation as u64
                && row[1..].iter().all(|v| (1..62500000).contains(v))
        );
        for slot in 0..2 {
            ticks.push(row[1 + (generation + slot) % 2] * 16);
        }
    }
    ensure!(ticks.len() == 400);
    let mut events = String::new();
    let mut host = Vec::new();
    let mut thread = None;
    let mut need_host = true;
    for line in csv.lines() {
        let mut f = line.split(',');
        let id = f.next().context("index")?.parse::<usize>()?;
        let kind = f.next().context("kind")?;
        if need_host {
            ensure!(kind == "host" && id == host.len() + 1);
            let data = f.map(str::parse::<u64>).collect::<Result<Vec<_>, _>>()?;
            ensure!(
                data.len() == 5
                    && data[0] > 0
                    && data[1] > 0
                    && *thread.get_or_insert(data[0]) == data[0]
            );
            host.push(data);
            need_host = false;
        } else {
            ensure!(id == host.len());
            events.push_str(line);
            events.push('\n');
            need_host = kind == "finish";
        }
    }
    ensure!(need_host && host.len() == 400);
    let w = windows_count(&events, 400)?;
    let mut groups = Vec::new();
    for (mode, label) in ["plain", "traced", "batch_plain", "batch_traced"]
        .iter()
        .enumerate()
    {
        let mut indices = Vec::new();
        let (mut long, mut delay, mut idle, mut sleep, mut overlap, mut edges) = (0, 0, 0, 0, 0, 0);
        let mut waits = [0; 3];
        let mut max_delay = 0;
        for (i, s) in w.iter().enumerate() {
            if i % 4 / 2 * 2 + (i / 4 + 1 + i % 2) % 2 != mode {
                continue;
            }
            let h = &host[i];
            // The marker bracket includes both clock reads and can include a
            // replenishment before the first read or after the last.
            ensure!(
                ticks[i] <= s.end
                    && s.end < 2_000_000_000
                    && h[1] <= s.end + 1_000_000
                    && h[2] <= s.end + 1_000_000,
                "bad clocks at {}",
                i + 1
            );
            edges += usize::from(s.end - ticks[i] >= 1_000_000);
            indices.push(i);
            max_delay = max_delay.max(h[2]);
            const CUT: u64 = 25_000_000;
            if ticks[i] >= CUT {
                long += 1;
                delay += usize::from(h[2] >= CUT);
                idle += usize::from(!s.idle.is_empty());
                let off = s.end.saturating_sub(h[1]) >= CUT;
                sleep += usize::from(off);
                for (k, n) in waits.iter_mut().enumerate() {
                    let queued = s.waits.iter().any(|&(r, a, b)| r == k + 1 && b - a >= CUT);
                    *n += usize::from(queued);
                    if k == 0 && queued && off {
                        overlap += 1;
                    }
                }
            }
        }
        ensure!(indices.len() == 100);
        indices.sort_by_key(|&i| std::cmp::Reverse(ticks[i]));
        let i = indices[1];
        let s = &w[i];
        let h = &host[i];
        groups.push(json!({
            "mode": label, "long": long, "long_runqueue": delay,
            "long_off_cpu": sleep, "long_idle_seen": idle,
            "long_wait_by_role": waits, "long_requester_and_off_cpu": overlap,
            "max_runqueue_ns": max_delay, "edge_ms_or_more": edges,
            "p99": {
                "generation": i/4+1, "guest_ns": ticks[i], "wall_ns": s.end,
                "return_ns": s.returned, "cpu_ns": h[1], "runqueue_ns": h[2],
                "voluntary": h[3], "involuntary": h[4],
                "longest_wait": s.waits.iter().max_by_key(|(_,a,b)|b-a)
            }
        }));
    }
    let off = w[1].end.saturating_sub(host[1][1]);
    if control {
        ensure!(
            off >= 24_000_000
                && host[1][3] > 0
                && w[1].returned.unwrap() >= 25_000_000
                && ticks[1] >= 25_000_000
        );
    }
    Ok(json!({"control":control,"second_off_cpu_ns":off,"groups":groups}))
}

#[test]
fn replay_thread_clocks() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-preempt");
    let mut all = Vec::new();
    for name in ["1", "2", "3", "control"] {
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))?.trim() == "0");
        let log = fs::read_to_string(dir.join(format!("{name}.log")))?;
        let mut csv = String::new();
        GzDecoder::new(fs::File::open(dir.join(format!("{name}.csv.gz")))?)
            .take(4 << 20)
            .read_to_string(&mut csv)?;
        all.push(decode(&log, &csv, name == "control")?);
        if name == "1" {
            for altered in [
                csv.replacen("1,host,", "1,host,9", 1),
                csv.replacen("1,host,", "1,host,0,", 1),
                csv.replacen("2,start", "1,start", 1),
                csv.lines().take(500).collect::<Vec<_>>().join("\n"),
            ] {
                assert!(decode(&log, &altered, false).is_err());
            }
            assert!(decode(&log.replace("peer-ticks 1 ", "peer-ticks 2 "), &csv, false).is_err());
            assert!(decode(&log, &csv, true).is_err());
        }
    }
    let expected: Value = serde_json::from_slice(&fs::read(dir.join("report.json"))?)?;
    assert_eq!(json!({"boots": all}), expected);
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Join vCPU thread counters to the MCS budget probe and both guest intervals.
use super::super::super::super::super::{
    timing_rows, verify_idle_slot, verify_status_receipt, verify_trace_refills,
};
use super::*;

type Pair = (Vec<u32>, Vec<u32>);

#[derive(Default, serde::Serialize)]
struct Delays {
    calls: u32,
    requester_queued: u32,
    driver_queued: u32,
    other_reply: u32,
    fault: u32,
}

fn summarize(csv: &str, direct: &Pair, ipc: &Pair) -> Result<Value> {
    summarize_for(csv, direct, ipc, 125000)
}

fn summarize_for(csv: &str, direct: &Pair, ipc: &Pair, requester_ticks: u32) -> Result<Value> {
    ensure!(csv.ends_with('\n') && csv.lines().count() == 200);
    ensure!(ipc.0.len() == 100 && ipc.1.len() == 100);
    let mut budget = String::new();
    let mut host = [[0u32; 4]; 2];
    let mut long = [0u32; 2];
    let mut other = [0u64; 2];
    let mut delays = std::collections::BTreeMap::<_, Delays>::new();
    for (i, line) in csv.lines().enumerate() {
        let fields = line.split(',').collect::<Vec<_>>();
        ensure!(fields.len() == 20, "wrong host counter width");
        budget.push_str(&fields[..15].join(","));
        budget.push('\n');
        let v = fields
            .iter()
            .map(|s| s.parse::<u32>())
            .collect::<Result<Vec<_>, _>>()?;
        let generation = i / 2;
        let mode = (generation + 1 + i) % 2;
        let elapsed = [&ipc.0, &ipc.1][mode][generation];
        // Through accepted ReplyRecv, plus time before Call and back to user.
        let measured = [5, 10, 11, 12, 13]
            .iter()
            .map(|&j| u64::from(v[j]))
            .sum::<u64>();
        ensure!(
            measured == u64::from(elapsed),
            "direct IPC interval mismatch"
        );
        let slow = usize::from(elapsed >= LONG);
        if elapsed >= LONG {
            // First long component in chronological order. A wait can
            // straddle multiple shorter components.
            let stage = [
                (12, "entry"),
                (5, "call_retry"),
                (11, "middle"),
                (10, "reply_retry"),
                (13, "return"),
            ]
            .into_iter()
            .find_map(|(field, name)| (v[field] >= LONG).then_some(name))
            .unwrap_or("distributed");
            let d = delays.entry(stage).or_default();
            d.calls += 1;
            d.requester_queued += u32::from(v[4] != 0);
            d.driver_queued += u32::from(v[9] != 0);
            d.other_reply += u32::from(v[19] != 0);
            d.fault += u32::from(v[15] != 0 || v[16] != 0);
        }
        long[mode] += slow as u32;
        other[slow] += u64::from(v[19]);
        for (count, &delta) in host[slow].iter_mut().zip(&v[15..19]) {
            *count += u32::from(delta != 0);
        }
    }
    let phases = spans_for(&budget, direct, true, requester_ticks)?;
    Ok(json!({
        "phases": phases, "long_ipc": long, "host_events": host,
        "intervening_replies": other, "delays": delays
    }))
}

#[test]
fn host_counters_require_both_guest_intervals() -> Result<()> {
    let ticks = (vec![12; 100], vec![12; 100]);
    let ipc = (vec![10; 100], vec![10; 100]);
    let csv = (1..=200)
        .map(|i| format!("{i},2000,1,1,0,0,2000,2,1,0,0,2,3,5,2,1,0,0,0,0\n"))
        .collect::<String>();
    let report = summarize(&csv, &ticks, &ipc)?;
    assert_eq!(report["host_events"][0], json!([200, 0, 0, 0]));
    assert_eq!(report["delays"], json!({}));
    for bad in [
        csv.replacen(",3,5,2,", ",3,4,3,", 1),
        csv.replacen(",3,5,2,", ",3,5,3,", 1),
        csv.replacen(",1,0,0,0,0\n", ",1,0,0,0\n", 1),
        csv.replacen(",1,0,0,0,0\n", ",-1,0,0,0,0\n", 1),
    ] {
        assert_ne!(csv, bad);
        assert!(summarize(&bad, &ticks, &ipc).is_err());
    }
    let mut ticks = ticks;
    let mut ipc = ipc;
    ticks.1[0] = LONG + 7;
    ipc.1[0] = LONG + 5;
    let slow = csv.replacen("2000,1,1,0,0,", "2000,1,1,1,0,", 1).replacen(
        ",3,5,2,",
        &format!(",3,{LONG},2,"),
        1,
    );
    let report = summarize(&slow, &ticks, &ipc)?;
    assert_eq!(report["long_ipc"], json!([0, 1]));
    assert_eq!(
        report["delays"]["return"],
        json!({
            "calls":1, "requester_queued":1, "driver_queued":0, "other_reply":0, "fault":1
        })
    );
    Ok(())
}

#[path = "trace_admission.rs"]
mod admission;

#[test]
#[ignore = "requires marked Arm launches and register captures in SCHED_WORK"]
fn replay_residency() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for group in ["matched", "observe"] {
        let mut images = Vec::new();
        let observed = group == "observe";
        for profile in ["lazy", "pre"] {
            for n in 1..=3 {
                let id = format!("{group}-{profile}-{n}");
                let raw = read_receipt(&dir, &id, 0)?;
                let serial = framed_serial(&raw)?;
                verify_schedule(serial, false)?;
                verify_trace_refills(serial)?;
                verify_idle_slot(serial, true)?;
                verify_status_receipt(serial)?;
                ensure!(raw
                    .lines()
                    .filter(|l| l.contains("[xtask:test] lab "))
                    .eq(
                        (profile == "pre").then_some("[xtask:test] lab preallocated Arm guest RAM")
                    ));
                ensure!(serial
                    .lines()
                    .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                    .eq(observed.then_some("[child-spawn-parent] lab residency observer")));
                let (row, key) = if observed || profile == "pre" {
                    tests::replay_diagnostic(&raw, serial)?
                } else {
                    let (row, key) = measurements(&raw, Profile::Paired)?;
                    tests::reported_metrics(&raw, row, key)?
                };
                if observed {
                    let ipc = timing_rows(serial, "peer-ipc ")?;
                    let csv = fs::read_to_string(dir.join(format!("{id}.csv")))?;
                    let report = summarize(&csv, &key[0], &ipc)?;
                    println!("RESIDENCY {id} {report}");
                } else {
                    println!("PILOT {id} {row}");
                }
                ensure!(seen.insert(key));
                images.push(trace_image::parse(&raw));
            }
        }
        ensure!(trace_image::homogeneous(&images, 6));
    }
    Ok(())
}

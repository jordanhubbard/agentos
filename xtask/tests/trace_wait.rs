// SPDX-License-Identifier: BSD-2-Clause
//! Replay single-vCPU observations from the pinned QEMU diagnostic.
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{fs, path::Path};
#[path = "trace_wait/batch.rs"]
mod batch;
#[path = "trace_wait/capacity.rs"]
mod capacity;
#[path = "trace_wait/fpu.rs"]
mod fpu;
#[path = "trace_wait/signal.rs"]
mod signal;
#[path = "trace_wait/thread.rs"]
mod thread;

#[derive(Default)]
struct Window {
    returned: Option<u64>,
    end: u64,
    waits: Vec<(usize, u64, u64)>,
    dispatch: Vec<(usize, u64)>,
    idle: Vec<u64>,
    // Owner requests through the return marker and during publication.
    // Index zero means release, four aggregates unidentified threads.
    fpu: [[u32; 5]; 2],
}

fn windows(csv: &str) -> Result<Vec<Window>> {
    windows_count(csv, 200)
}

fn windows_count(csv: &str, count: usize) -> Result<Vec<Window>> {
    parse_windows(csv, count, false)
}

fn parse_windows(csv: &str, count: usize, observe_fpu: bool) -> Result<Vec<Window>> {
    let mut observations = Vec::new();
    let mut current = None;
    let mut queued = [None; 4];
    for line in csv.lines() {
        let mut fields = line.split(',');
        let id: usize = fields.next().context("id")?.parse()?;
        let event = fields.next().context("event")?;
        let role: usize = fields.next().context("role")?.parse()?;
        let ns: u64 = fields.next().context("time")?.parse()?;
        ensure!(fields.next().is_none() && id == observations.len() + 1 && id <= count);
        ensure!(role <= 4);
        if event == "fpu" {
            ensure!(observe_fpu, "FPU event outside diagnostic profile");
        } else {
            ensure!((role != 0) == matches!(event, "enqueue" | "wake" | "switch"));
        }
        if event == "start" {
            ensure!(current.is_none() && ns == 0);
            current = Some(Window::default());
            // Other threads may already be waiting at entry. Only match
            // pairs wholly observed within one request.
            queued.fill(None);
            continue;
        }
        let w = current.as_mut().context("event outside direct request")?;
        ensure!(ns >= w.end, "backwards host clock");
        w.end = ns;
        match event {
            "fpu" => w.fpu[usize::from(w.returned.is_some())][role] += 1,
            "enqueue" if role < 4 => ensure!(queued[role].replace(ns).is_none(), "double enqueue"),
            "wake" if role < 4 => {
                if let Some(start) = queued[role].take() {
                    w.waits.push((role, start, ns));
                } else {
                    ensure!(role != 1, "unmatched requester wake");
                }
            }
            "enqueue" | "wake" => (), // unrelated TCBs share role 4
            "switch" => {
                ensure!(role == 4 || queued[role].is_none(), "dispatch before wake");
                w.dispatch.push((role, ns));
            }
            "idle" => w.idle.push(ns),
            "returned" => {
                ensure!(queued[1].is_none() && w.returned.replace(ns).is_none());
            }
            "finish" => {
                ensure!(queued[1].is_none() && w.returned.is_some());
                observations.push(current.take().unwrap());
            }
            _ => bail!("unknown event"),
        }
    }
    ensure!(current.is_none() && observations.len() == count);
    Ok(observations)
}

fn summarize(log: &str, csv: &str) -> Result<Value> {
    ensure!(
        !log.lines().any(|line| line == batch::PROFILE),
        "batch profile"
    );
    let win = windows(csv)?;
    ensure!(log
        .lines()
        .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
            && l.contains("100 ordered batches of 64")));
    let mut ticks = Vec::new();
    for row in log.lines().filter_map(|l| l.strip_prefix("peer-ticks ")) {
        let fields = row
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(fields.len() == 3 && fields[0] == ticks.len() as u64 + 1);
        ensure!(fields[1..].iter().all(|v| (1..62_500_000).contains(v)));
        ticks.push([fields[1], fields[2]]);
    }
    ensure!(ticks.len() == 100);
    let mut phases = log
        .lines()
        .filter_map(|l| l.strip_prefix("peer-p99-phases "));
    let mut totals = Vec::new();
    for mode in 0..2 {
        let mut order: Vec<_> = (0..100).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(ticks[i][mode]));
        let rank = order[1];
        let row = phases
            .next()
            .context("p99 row")?
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            row.len() == 5
                && row[0] == rank as u64 + 1
                && row[1] == mode as u64
                && row[4] == 0
                && row[2].checked_add(row[3]) == Some(ticks[rank][mode])
        );
        let mut long = 0;
        let mut idle = 0;
        let mut queue = [0; 4];
        let mut during = 0;
        let mut after = 0;
        let mut peak = Value::Null;
        let mut detail = Vec::new();
        for (i, pair) in ticks.iter().enumerate() {
            // On odd generations traced runs first. CSV request numbers start at 1.
            let seq = 2 * i + (((i + 1) & 1) ^ mode);
            let w = &win[seq];
            let returned = w.returned.unwrap();
            let mut first_serial = None;
            let mut reply_dispatch = false;
            for &(role, at) in &w.dispatch {
                if role == 2 && at <= returned {
                    first_serial.get_or_insert(at);
                }
                if role == 1 && first_serial.is_some() && at <= returned {
                    reply_dispatch = true;
                }
            }
            ensure!(
                reply_dispatch,
                "request {} lacks serial dispatch and return",
                seq + 1
            );
            let mut longest = [0; 4];
            let mut before_return = false;
            let mut after_return = false;
            for &(role, start, end) in &w.waits {
                longest[role] = longest[role].max(end - start);
                if role == 1 && end - start >= 25_000_000 {
                    before_return |= end <= returned;
                    after_return |= start >= returned;
                }
            }
            if pair[mode] >= 1_562_500 {
                let waits: Vec<Value> = w
                    .waits
                    .iter()
                    .filter(|(_, start, end)| end - start >= 25_000_000)
                    .map(|&(role, start, end)| json!({"role":role,"start_ns":start,"wake_ns":end}))
                    .collect();
                detail.push(json!({"sequence":seq+1,"generation":i+1,"ticks":pair[mode],
                    "first_serial_ns":first_serial,"returned_ns":returned,"finish_ns":w.end,
                    "waits":waits}));
                long += 1;
                idle += usize::from(!w.idle.is_empty());
                for role in 1..=3 {
                    queue[role] += usize::from(longest[role] >= 25_000_000);
                }
                during += usize::from(before_return);
                after += usize::from(after_return);
            }
            if i == rank {
                peak = json!({"generation":i+1,"sequence":seq+1,"ticks":pair[mode],
                    "ipc_ticks":row[2],"first_serial_ns":first_serial,"returned_ns":returned,
                    "finish_ns":w.end,"max_requester_wait_ns":longest[1],"max_serial_wait_ns":longest[2]});
            }
        }
        totals.push(
            json!({"traced":mode,"p99":peak,"long":long,"with_idle":idle,
            "requester":queue[1],"serial":queue[2],"collector":queue[3],
            "requester_before_return":during,"requester_after_return":after,"intervals":detail}),
        );
    }
    ensure!(phases.next().is_none());
    Ok(Value::Array(totals))
}

fn archive() -> &'static Path {
    Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/qualification/dec24/trace-wait"
    ))
}

fn replay(dir: &Path, ext: &str) -> Result<Vec<Value>> {
    let mut reports = Vec::new();
    let mut observed = std::collections::BTreeSet::new();
    for i in 1..=3 {
        let log = fs::read_to_string(dir.join(format!("{i}.{ext}")))?;
        let csv = fs::read_to_string(dir.join(format!("{i}.csv")))?;
        let serial = log
            .split_once("=== Serial output ===")
            .context("serial header")?
            .1;
        ensure!(
            observed.insert(serial.to_owned()) && observed.insert(csv.clone()),
            "duplicate capture"
        );
        reports.push(summarize(serial, &csv)?);
    }
    Ok(reports)
}

#[test]
#[ignore = "requires three new release queue captures"]
fn new_release_waits() -> Result<()> {
    let dir =
        std::path::PathBuf::from(std::env::var_os("SCHED_WORK").context("capture directory")?);
    let report = replay(&dir, "log")?;
    let mut output = fs::File::create_new(dir.join("report.json"))?;
    serde_json::to_writer_pretty(&mut output, &report)?;
    output.sync_all()?;
    Ok(())
}

#[test]
fn release_waits() -> Result<()> {
    let expected: Vec<Value> = serde_json::from_slice(&fs::read(archive().join("report.json"))?)?;
    ensure!(expected.len() == 3);
    assert_eq!(replay(archive(), "txt")?, expected);
    Ok(())
}

#[test]
fn reject_malformed_windows() -> Result<()> {
    let csv = fs::read_to_string(archive().join("1.csv"))?;
    windows(&csv)?;
    for broken in [
        csv.replacen("1,start,0,0", "2,start,0,0", 1),
        csv.replacen(",returned,", ",idle,", 1),
        csv.replacen(",wake,1,", ",enqueue,1,", 1),
        csv.replacen(",enqueue,1,", ",enqueue,4,", 1),
        csv.replacen(",switch,2,", ",switch,5,", 1),
        csv.replacen(",finish,0,", ",finish,0,0\n1,finish,0,", 1),
        csv.replacen("1,switch,1,129646", "1,switch,1,1", 1),
        format!("{csv}{csv}"),
    ] {
        assert!(windows(&broken).is_err());
    }
    let log = fs::read_to_string(archive().join("1.txt"))?;
    assert!(summarize(&log, &csv.replacen(",switch,2,", ",switch,4,", 1)).is_err());
    assert!(summarize(
        &log.replace("peer-p99-phases 90", "peer-p99-phases 91"),
        &csv
    )
    .is_err());
    Ok(())
}

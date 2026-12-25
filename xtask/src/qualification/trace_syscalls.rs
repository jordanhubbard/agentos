// SPDX-License-Identifier: BSD-2-Clause
//! Single-CPU observer. Host wall intervals cannot certify guest costs.
use super::*;

const LONG_NS: u64 = 25_000_000;

#[derive(Default, serde::Serialize)]
struct Retries {
    pairs: usize,
    with_wait: usize,
    long_wait: usize,
    peer_return: usize,
}

#[derive(Default, serde::Serialize)]
struct Summary {
    windows: usize,
    long: usize,
    ambiguous_long: usize,
    // No matched long wait, requester, serial, collector.
    wait_role: [usize; 4],
    repeated_call: usize,
    repeated_reply: usize,
    dominant: [usize; 7],
    elapsed_ns: [u64; 7],
    // Per requester Call and serial ReplyRecv, over all window lengths.
    #[serde(skip)]
    retries: [Retries; 2],
}

#[derive(Default)]
struct Window {
    calls: Vec<u64>,
    replies: Vec<u64>,
    exits: Vec<(usize, u64)>,
    queued: [Option<u64>; 4],
    waits: Vec<(usize, u64, u64)>,
    restoring: Option<usize>,
    longest: (u64, usize),
    previous: u64,
    returned: Option<u64>,
}

impl Window {
    fn finish(self, identified: bool, stats: &mut Summary) -> Result<()> {
        let end = self.returned.context("no return")?;
        let first = *self.calls.first().context("missing call")?;
        let last = *self.calls.last().unwrap();
        let reply = *self.replies.first().context("missing reply")?;
        let final_reply = *self.replies.last().unwrap();
        stats.windows += 1;
        if end >= LONG_NS {
            stats.long += 1;
            let role = if self.longest.0 >= LONG_NS {
                self.longest.1
            } else {
                0
            };
            stats.wait_role[role] += 1;
        }
        // Without role markers other IPC and kernel retries look alike.
        if !identified && (self.calls.len() != 1 || self.replies.len() != 1) {
            stats.ambiguous_long += usize::from(end >= LONG_NS);
            return Ok(());
        }
        let exit = |target, low, high| {
            self.exits
                .iter()
                .find(|&&(who, t)| (!identified || who == target) && low <= t && t <= high)
                .map(|&(_, t)| t)
                .context("missing return instruction")
        };
        let to_service = exit(2, last, reply)?;
        let to_client = exit(1, final_reply, end)?;
        if identified {
            for (index, entries) in [&self.calls, &self.replies].iter().enumerate() {
                for pair in entries.windows(2) {
                    let role = index + 1;
                    let stats = &mut stats.retries[index];
                    stats.pairs += 1;
                    let within = |t| pair[0] <= t && t <= pair[1];
                    let wait = self
                        .waits
                        .iter()
                        .filter(|&&(who, a, b)| who == role && within(a) && within(b))
                        .map(|&(_, a, b)| b - a)
                        .max();
                    stats.with_wait += usize::from(wait.is_some());
                    stats.long_wait += usize::from(wait.is_some_and(|ns| ns >= LONG_NS));
                    stats.peer_return += usize::from(
                        self.exits
                            .iter()
                            .any(|&(who, t)| who == 3 - role && within(t)),
                    );
                }
            }
        }
        if end < LONG_NS {
            return Ok(());
        }
        stats.repeated_call += usize::from(self.calls.len() > 1);
        stats.repeated_reply += usize::from(self.replies.len() > 1);
        let points = [
            0,
            first,
            last,
            to_service,
            reply,
            final_reply,
            to_client,
            end,
        ];
        let mut max = (0, 0);
        for (i, p) in points.windows(2).enumerate() {
            let delta = p[1] - p[0];
            if delta > max.0 {
                max = (delta, i);
            }
            stats.elapsed_ns[i] += delta;
        }
        stats.dominant[max.1] += 1;
        Ok(())
    }
}

fn summarize(csv: &str, identified: bool) -> Result<Summary> {
    let mut stats = Summary::default();
    let mut current = None;
    for line in csv.lines() {
        let mut fields = line.split(',');
        let id = fields.next().context("id")?.parse::<usize>()?;
        let event = fields.next().context("event")?;
        let role = fields.next().context("role")?.parse::<usize>()?;
        let time = fields.next().context("time")?.parse::<u64>()?;
        ensure!(fields.next().is_none() && id == stats.windows + 1 && id <= 12800 && role <= 4);
        if event == "start" {
            ensure!(time == 0 && role == 0 && current.is_none());
            current = Some(Window::default());
            continue;
        }
        let w = current.as_mut().context("outside window")?;
        ensure!(time >= w.previous);
        w.previous = time;
        if event == "finish" {
            ensure!(role == 0);
            current.take().unwrap().finish(identified, &mut stats)?;
            continue;
        }
        // Interrupts can occur between the return and finish markers.
        let tagged = (1..=3).contains(&role);
        match event {
            "call" | "reply" if (role != 0) == identified => {
                if w.returned.is_none() {
                    if event == "call" && (!identified || role == 1) {
                        w.calls.push(time);
                    }
                    if event == "reply" && (!identified || role == 2) {
                        w.replies.push(time);
                    }
                }
            }
            "restore" | "fast" if identified && role != 0 => {
                ensure!(w.restoring.replace(role).is_none())
            }
            "eret" if role == 0 => {
                let target = if identified {
                    w.restoring.take().context("unmatched eret")?
                } else {
                    0
                };
                w.exits.push((target, time));
            }
            "enqueue" if tagged => ensure!(w.queued[role].replace(time).is_none()),
            "wake" if tagged => {
                if let Some(start) = w.queued[role].take() {
                    w.waits.push((role, start, time));
                    if w.returned.is_none() && time - start > w.longest.0 {
                        w.longest = (time - start, role);
                    }
                } else {
                    ensure!(role != 1);
                }
            }
            "enqueue" | "wake" if role == 4 => (),
            "switch" if role != 0 => ensure!(role == 4 || w.queued[role].is_none()),
            "idle" if role == 0 => (),
            "returned" if role == 0 => {
                ensure!(w.queued[1].is_none() && w.returned.replace(time).is_none())
            }
            _ => anyhow::bail!("unexpected {event} in {id}"),
        }
    }
    ensure!(stats.windows == 12800 && current.is_none());
    Ok(stats)
}

#[test]
fn handler_boundaries() -> Result<()> {
    let dir = archive().join("../trace-syscalls");
    let mut results = std::collections::BTreeMap::new();
    for mode in ["legacy", "compact", "passive"] {
        let mut images = Vec::new();
        let separate = if mode == "compact" { "large-" } else { "role-" };
        for prefix in ["", "same-", separate] {
            let identified = !prefix.is_empty();
            let name = format!("{prefix}{mode}");
            let raw = read_at(&dir, &name, 0)?;
            images.push(trace_image::parse(&raw));
            let serial = verified_serial(&raw)?;
            super::super::super::super::live_trace_schedule(serial)?;
            let mut markers = Vec::new();
            if mode != "legacy" {
                markers.push("[child-spawn-parent] lab status register v1 verified".to_owned());
            }
            markers.push(format!("[child-spawn-parent] lab {mode} kernel intervals"));
            if mode == "passive" {
                markers.push("[rt] lab serial IRQ budget bound".to_owned());
            }
            ensure!(serial
                .lines()
                .filter(|l| l.starts_with("[rt] lab ")
                    || l.starts_with("[child-spawn-parent] lab ")
                    || l.starts_with("[serial_pd] lab "))
                .eq(markers));
            tests::replay_diagnostic(&raw, serial)?;
            let mut csv = String::new();
            GzDecoder::new(fs::File::open(dir.join(format!("{name}.csv.gz")))?)
                .take(8 * 1024 * 1024 + 1)
                .read_to_string(&mut csv)?;
            ensure!(csv.len() <= 8 * 1024 * 1024);
            let stats = summarize(&csv, identified).with_context(|| name.clone())?;
            assert!(summarize(&csv, !identified).is_err());
            assert!(summarize(&csv.replacen("1,eret,", "1,unknown,", 1), identified).is_err());
            results.insert(name, stats);
        }
        ensure!(trace_image::homogeneous(&images[..2], 2));
        ensure!(images[2].is_some() && images[0] != images[2]);
        if mode == "compact" {
            let failed = read_at(&dir, "role-compact", 2)?;
            ensure!(failed.contains("QEMU exited with status exit status: 81"));
            ensure!(trace_image::parse(&failed) == images[2]);
            let mut csv = String::new();
            GzDecoder::new(fs::File::open(dir.join("role-compact.csv.gz"))?)
                .take(8 * 1024 * 1024)
                .read_to_string(&mut csv)?;
            assert!(summarize(&csv, true).is_err());
        }
    }
    let retries: std::collections::BTreeMap<_, _> = results
        .iter()
        .map(|(name, stats)| (name, &stats.retries))
        .collect();
    let expected: Value =
        serde_json::from_slice(&fs::read(dir.join("../trace-retry/retries.json"))?)?;
    assert_eq!(json!(retries), expected);
    let expected: Value = serde_json::from_slice(&fs::read(dir.join("summary.json"))?)?;
    assert_eq!(serde_json::json!(results), expected);
    Ok(())
}

#[test]
fn requester_burst() -> Result<()> {
    let dir = archive().join("../trace-syscalls");
    let mut pilots = Pilots::default();
    const READY: &str = "[child-spawn-parent] OK: 100 ordered batches of 64 status outcomes";
    const BOUND: &str = "[rt] trace SC bound parent 4000/100000 serial collector 2000/50000 us extra refills priorities 150/225/235";
    const TRIAL: &str = "[rt] lab double requester burst";
    const INSTALLED: &str = "[rt] child-spawn: root installed child fault handler";
    for i in 1..=3 {
        let name = format!("burst-{i}");
        let raw = read_at(&dir, &name, 0)?;
        let serial = verified_serial(&raw)?;
        assert!(super::super::super::super::live_trace_schedule(serial).is_err());
        ensure!(serial
            .lines()
            .filter(|l| *l == READY
                || *l == INSTALLED
                || l.starts_with("[rt] trace SC")
                || l.starts_with("[rt] lab ")
                || l.starts_with("[child-spawn-parent] lab ")
                || l.starts_with("[serial_pd] lab "))
            .eq([READY, BOUND, TRIAL, INSTALLED]));
        pilots.record(&name, &raw, serial)?;
    }
    pilots.verify(3, &dir.join("data.jsonl"))
}

#[test]
fn paired_serial_variants() -> Result<()> {
    let mut bounds_by_boot = std::collections::BTreeMap::new();
    let mut images = Vec::new();
    for (mode, folder, file) in [
        ("joined", "trace-retry", "data.jsonl"),
        ("short", "trace-retry", "short.jsonl"),
        ("slot", "trace-slot", "data.jsonl"),
        ("service", "trace-reply", "data.jsonl"),
        ("both", "trace-reply", "both.jsonl"),
        ("owner", "trace-reply", "owner.jsonl"),
        ("inline", "trace-bounds", "data.jsonl"),
    ] {
        let dir = archive().join("..").join(folder);
        let mut pilots = Pilots::default();
        const UART: &str = "[child-spawn-parent] lab same-ring paired UART writes";
        const REPLY: &str = "[child-spawn-parent] lab full register reply";
        let expected: &[&str] = match mode {
            "joined" => &[
                "[child-spawn-parent] lab status register v1 verified",
                UART,
                "[rt] lab serial IRQ budget bound",
            ],
            "short" => &[UART],
            "slot" => &["[child-spawn-parent] lab direct UART slot pairs"],
            "service" => &[REPLY],
            "both" => &["[child-spawn-parent] lab full frame parity", REPLY],
            "inline" => &[
                "[child-spawn-parent] lab full frame parity",
                "[child-spawn-parent] lab inline register reply",
            ],
            "owner" => &[
                "[child-spawn-parent] lab full frame parity",
                "[child-spawn-parent] lab owner status reply",
            ],
            _ => unreachable!(),
        };
        for i in 1..=3 {
            let name = format!("{mode}-{i}");
            let raw = read_at(&dir, &name, 0)?;
            let serial = verified_serial(&raw)?;
            super::super::super::super::live_trace_schedule(serial)?;
            ensure!(serial
                .lines()
                .filter(|line| line.starts_with("[rt] lab ")
                    || line.starts_with("[child-spawn-parent] lab ")
                    || line.starts_with("[serial_pd] lab "))
                .eq(expected.iter().copied()));
            assert!(measurements(&raw, Profile::Paired).is_err());
            let ipc = pilots
                .record(&name, &raw, serial)?
                .context("missing rank")?;
            bounds_by_boot.insert(name, ipc);
        }
        ensure!(pilots.images[0].is_some() && !images.contains(&pilots.images[0]));
        images.push(pilots.images[0].clone());
        pilots.verify(3, &dir.join(file))?;
    }
    let expected: Value =
        serde_json::from_slice(&fs::read(archive().join("../trace-bounds/pilots.json"))?)?;
    assert_eq!(json!(bounds_by_boot), expected);
    Ok(())
}

// Each bin counts control, traced and simultaneous crossings of half a
// 50 ms reservation period. Crossing it is not proof of descheduling.
#[test]
fn batch_half_period() -> Result<()> {
    use std::fmt::Write;
    let dir = archive().join("../trace-reply");
    let mut report = String::new();
    for variant in ["service", "both", "owner"] {
        for boot in 1..=3 {
            let name = format!("{variant}-{boot}");
            let raw = read_at(&dir, &name, 0)?;
            let serial = verified_serial(&raw)?;
            let mut bins = [[0usize; 3]; 2];
            let mut generation = 0usize;
            for row in serial
                .lines()
                .filter_map(|s| s.strip_prefix("batch-ticks "))
            {
                let mut words = row.split_whitespace();
                generation += 1;
                ensure!(words.next().context("id")?.parse::<usize>()? == generation);
                let control = words.next().context("control")?.parse::<u64>()? >= 1_562_500;
                let traced = words.next().context("trace")?.parse::<u64>()? >= 1_562_500;
                ensure!(words.next().is_none());
                for (count, hit) in
                    bins[generation % 2]
                        .iter_mut()
                        .zip([control, traced, control && traced])
                {
                    *count += usize::from(hit);
                }
            }
            ensure!(generation == 100);
            write!(report, "{name}")?;
            for n in bins.into_iter().flatten() {
                write!(report, " {n}")?;
            }
            writeln!(report)?;
        }
    }
    assert_eq!(report, fs::read_to_string(dir.join("occupancy.txt"))?);
    Ok(())
}

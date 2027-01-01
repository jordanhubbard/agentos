// SPDX-License-Identifier: BSD-2-Clause
//! Intersect host-observed queue intervals with the four guest STATUS markers.
use super::*;
use crate::cmd_test::qualification::trace_series::QUEUE_EDGES;

#[path = "trace_budget_edges.rs"]
mod budget;

#[derive(Default, serde::Serialize)]
struct Partition {
    // Request, handler, return. Each row is neither, requester, serial, both.
    wall_ns: [[u64; 4]; 3],
    carried: [[u32; 4]; 3],
    calls: u32,
}

#[derive(Default)]
struct State {
    bound: usize,
    waiting: usize,
    now: u64,
    entered: [u32; 3],
    woke: [u32; 3],
    removed: [u32; 3],
}

impl State {
    fn advance(&mut self, stamp: u64, bins: &mut [u64; 4]) -> Result<()> {
        let elapsed = stamp
            .checked_sub(self.now)
            .context("queue clock reversal")?;
        bins[self.waiting & 3] += elapsed;
        self.now = stamp;
        Ok(())
    }

    fn transition(&mut self, code: &str, role: usize, index: usize) -> Result<()> {
        ensure!((1..=3).contains(&role));
        let bit = 1 << (role - 1);
        if code == "B" {
            ensure!(
                index == 0 && self.bound & bit == 0,
                "late or duplicate binding"
            );
            self.bound |= bit;
            return Ok(());
        }
        ensure!(self.bound & bit != 0, "unbound role");
        match code {
            "E" => {
                ensure!(self.waiting & bit == 0, "duplicate enqueue");
                self.waiting |= bit;
                self.entered[role - 1] += 1;
            }
            "W" | "X" => {
                ensure!(self.waiting & bit != 0, "removal without enqueue");
                self.waiting &= !bit;
                if code == "W" {
                    self.woke[role - 1] += 1;
                } else {
                    self.removed[role - 1] += 1;
                }
            }
            _ => anyhow::bail!("unknown queue transition"),
        }
        Ok(())
    }
}

fn partition(
    rows: &str,
    stream: &str,
    measured: &[[Bin; 3]; 2],
    mut decisions: Option<&mut budget::Report>,
) -> Result<Value> {
    let mut bins: [[Partition; 3]; 2] = Default::default();
    let mut state = State::default();
    let mut events = stream.lines().peekable();
    let mut index = 0;
    // The caller has already checked all row lengths, sequence numbers,
    // clocks and per-generation timing totals against the guest transcript.
    for (seq, line) in rows.lines().enumerate() {
        let r = line
            .split(' ')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(r.len() == 13 && r[10] > r[1]);
        let arm = (seq / 128 + 1 + seq / 64) % 2;
        let b = &mut bins[arm][bucket(r[10] - r[1])];
        b.calls += 1;
        for edge in 0..4 {
            let mut elapsed = [0; 4];
            let mut attempt = budget::Attempt::default();
            if edge > 0 {
                b.carried[edge - 1][state.waiting & 3] += 1;
            }
            while let Some(line) = events.peek() {
                let mut fields = line.split(' ');
                let at = fields.next().context("edge")?.parse::<usize>()?;
                ensure!(at >= index, "late queue event");
                if at > index {
                    break;
                }
                let code = fields.next().context("event")?;
                let role = fields.next().context("role")?.parse()?;
                let stamp = fields.next().context("timestamp")?.parse()?;
                if let Some(report) = decisions.as_deref_mut() {
                    if let Some(side) = report.side(arm, bucket(r[10] - r[1]), edge) {
                        attempt.account(side, &state, stamp)?;
                        if matches!(code, "S" | "R" | "A" | "T") {
                            state.advance(stamp, &mut elapsed)?;
                            ensure!(
                                role == (edge + 1) / 2 && state.waiting & role == 0,
                                "wrong syscall role or queued caller"
                            );
                            attempt.decision(
                                side,
                                code,
                                &mut fields,
                                r[edge * 3 - 2]..=r[edge * 3 + 1],
                            )?;
                            ensure!(fields.next().is_none());
                            events.next();
                            continue;
                        }
                    }
                }
                ensure!(fields.next().is_none());
                state.advance(stamp, &mut elapsed)?;
                state.transition(code, role, index)?;
                events.next();
            }
            if let Some(report) = decisions.as_deref_mut() {
                if let Some(side) = report.side(arm, bucket(r[10] - r[1]), edge) {
                    attempt.account(side, &state, r[2 + edge * 3])?;
                    let ticks = attempt.finish(side)?;
                    let intervals = &mut report.intervals[(edge - 1) / 2];
                    ensure!(intervals.len() == seq, "misordered budget interval");
                    intervals.push(ticks);
                }
            }
            state.advance(r[2 + edge * 3], &mut elapsed)?;
            let running = if edge == 0 || edge == 3 { 1 } else { 2 };
            ensure!(
                state.bound == 7 && state.waiting & running == 0,
                "queued at execution edge {index}"
            );
            if edge > 0 {
                for (sum, n) in b.wall_ns[edge - 1].iter_mut().zip(elapsed) {
                    *sum += n;
                }
            }
            index += 1;
        }
    }
    ensure!(index == 51200);
    let finish = events
        .next()
        .and_then(|s| s.strip_prefix("51200 F 0 "))
        .context("missing queue footer")?
        .parse::<u64>()?;
    ensure!(
        finish >= state.now && events.next().is_none(),
        "invalid queue footer"
    );
    for (arm, expected) in bins.iter().zip(measured) {
        for (b, source) in arm.iter().zip(expected) {
            ensure!(b.calls == source.largest.iter().sum::<u32>());
            for k in 0..3 {
                ensure!(b.wall_ns[k].iter().sum::<u64>() == source.wall_ns[k]);
                ensure!(b.carried[k].iter().sum::<u32>() == b.calls);
            }
        }
    }
    ensure!(state.woke[0] > 0 && state.woke[1] > 0);
    Ok(
        json!({"entered":state.entered,"woke":state.woke,"other_removals":state.removed,
              "pending_mask":state.waiting,"bins":bins}),
    )
}

#[test]
fn overlapping_queue_intervals_keep_one_wall_clock() -> Result<()> {
    let mut state = State::default();
    let mut ns = [0; 4];
    for (t, c, r) in [
        (0, "B", 1),
        (0, "B", 2),
        (2, "E", 2),
        (7, "E", 1),
        (10, "W", 2),
        (11, "X", 1),
    ] {
        state.advance(t, &mut ns)?;
        state.transition(c, r, 0)?;
    }
    assert_eq!(ns, [2, 1, 5, 3]);
    assert_eq!(state.woke, [0, 1, 0]);
    assert_eq!(state.removed, [1, 0, 0]);
    assert!(state.advance(9, &mut ns).is_err());
    assert!(state.transition("W", 1, 2).is_err());
    assert!(state.transition("E", 3, 2).is_err());
    assert!(state.transition("B", 3, 2).is_err());
    state.transition("E", 2, 3)?;
    assert!(state.transition("E", 2, 3).is_err());
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-queue-edges-replay"]
fn replay() -> Result<()> {
    captures(QUEUE_EDGES, |dir, name, rows, output, _| {
        let events = read_transcript(&dir.join(format!("{name}.events.gz")))?;
        println!(
            "QUEUE_EDGES {name} {}",
            partition(rows, &events, output, None)?
        );
        Ok(())
    })
}

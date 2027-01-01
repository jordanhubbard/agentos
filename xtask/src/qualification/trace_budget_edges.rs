// SPDX-License-Identifier: BSD-2-Clause
//! Attribute the initiating thread's release time on Call and ReplyRecv.
use super::*;

#[derive(Default, serde::Serialize)]
pub(super) struct Report {
    #[serde(skip)]
    pub(super) intervals: [Vec<RetryTicks>; 2],
    // Arm, duration class, Call or ReplyRecv.
    bins: [[[Side; 2]; 3]; 2],
}

#[derive(Default, serde::Serialize)]
pub(super) struct Side {
    #[serde(skip)]
    role: usize,
    calls: u32,
    retried: u32,
    rejected: u32,
    overdrawn: u32,
    #[serde(skip)]
    first: [Vec<(u64, u64)>; 2],
    #[serde(skip)]
    waits: Vec<Vec<u64>>,
    // Most recent rejection before the queue interval. Zero balance
    // stays separate from overdraw and positive but insufficient credit.
    by_balance: [u32; 3],
    by_balance_ns: [u64; 3],
    // Pre-entry, from first entry through admission, after admission.
    queued_ns: [u64; 3],
    wall_ns: [u64; 3],
}

impl Report {
    pub(super) fn side(&mut self, arm: usize, class: usize, edge: usize) -> Option<&mut Side> {
        let index = match edge {
            1 => 0,
            3 => 1,
            _ => return None,
        };
        let side = &mut self.bins[arm][class][index];
        side.role = index + 1;
        Some(side)
    }
}

#[derive(Default)]
pub(super) struct Attempt {
    ticks: [u64; 2],
    started: bool,
    pending: bool,
    admitted: bool,
    transferred: bool,
    rejected: u32,
    last_tick: u64,
    last_balance: Option<usize>,
    waits: Vec<u64>,
}

impl Attempt {
    pub(super) fn account(&mut self, side: &mut Side, state: &State, end: u64) -> Result<()> {
        let ns = end
            .checked_sub(state.now)
            .context("budget clock reversal")?;
        let slot = usize::from(self.started) + usize::from(self.admitted);
        side.wall_ns[slot] += ns;
        if state.waiting & side.role != 0 {
            ensure!(!self.pending, "queued inside uninterrupted syscall check");
            side.queued_ns[slot] += ns;
            if slot == 1 {
                *self.waits.last_mut().context("no retry interval")? += ns;
                side.by_balance_ns[self.last_balance.context("no prior budget refusal")?] += ns;
            }
        }
        Ok(())
    }

    pub(super) fn decision<'a>(
        &mut self,
        side: &mut Side,
        code: &str,
        fields: &mut impl Iterator<Item = &'a str>,
        bounds: std::ops::RangeInclusive<u64>,
    ) -> Result<()> {
        match code {
            "S" => {
                ensure!(!self.pending && !self.admitted, "unexpected syscall entry");
                self.started = true;
                self.pending = true;
            }
            "A" | "R" => {
                ensure!(self.pending, "missing syscall entry");
                let mut number = || -> Result<u64> {
                    Ok(fields.next().context("missing budget field")?.parse()?)
                };
                let (tick, used, head) = (number()?, number()?, number()?);
                ensure!(
                    bounds.contains(&tick) && tick >= self.last_tick,
                    "kernel counter outside phase or out of order"
                );
                if self.rejected != 0 {
                    self.ticks[usize::from(self.rejected > 1)] += tick - self.last_tick;
                }
                self.last_tick = tick;
                // Pinned handleSyscall first excludes underflow, then branches
                // to chargeBudget when the remainder is at most 0x4e1.
                let ok = head.checked_sub(used).is_some_and(|v| v >= 1250);
                ensure!(ok == (code == "A"), "branch disagrees with budget");
                if self.rejected == 0 {
                    side.first[usize::from(ok)].push((head, used));
                }
                self.admitted = ok;
                self.pending = false;
                if !ok {
                    self.rejected += 1;
                    self.waits.push(0);
                    side.overdrawn += u32::from(used > head);
                    let class = match head.cmp(&used) {
                        std::cmp::Ordering::Less => 0,
                        std::cmp::Ordering::Equal => 1,
                        std::cmp::Ordering::Greater => 2,
                    };
                    self.last_balance = Some(class);
                    side.by_balance[class] += 1;
                }
            }
            "T" => {
                ensure!(
                    side.role == 2 && self.admitted && !self.transferred,
                    "unexpected reply transfer"
                );
                self.transferred = true;
            }
            _ => anyhow::bail!("unknown budget event"),
        }
        Ok(())
    }

    pub(super) fn finish(self, side: &mut Side) -> Result<RetryTicks> {
        ensure!(
            self.admitted && !self.pending && self.transferred == (side.role == 2),
            "missing admission or reply"
        );
        side.calls += 1;
        side.retried += u32::from(self.rejected > 0);
        side.rejected += self.rejected;
        if !self.waits.is_empty() {
            side.waits.push(self.waits);
        }
        Ok(RetryTicks {
            ticks: self.ticks,
            refusals: self.rejected,
        })
    }
}

#[test]
fn minimum_and_retry_order() -> Result<()> {
    let mut side = Side {
        role: 2,
        ..Default::default()
    };
    let mut attempt = Attempt::default();
    let mut apply = |code: &str, data: &str| {
        attempt.decision(&mut side, code, &mut data.split_whitespace(), 100..=200)
    };
    assert!(apply("A", "110 1 1251").is_err());
    apply("S", "")?;
    assert!(apply("T", "").is_err());
    assert!(apply("A", "101 1 1250").is_err());
    apply("R", "110 1 1250")?;
    apply("S", "")?;
    assert!(apply("R", "109 2 1").is_err());
    apply("R", "120 2 1")?;
    apply("S", "")?;
    assert!(apply("A", "201 1 1251").is_err());
    apply("A", "200 1 1251")?;
    apply("T", "")?;
    assert!(apply("T", "").is_err());
    assert_eq!(attempt.finish(&mut side)?.ticks, [10, 80]);
    assert_eq!((side.retried, side.rejected, side.overdrawn), (1, 2, 1));
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-budget-edges-replay"]
fn replay() -> Result<()> {
    captures(QUEUE_EDGES, |dir, name, rows, output, _| {
        analyze_budget(dir, name, rows, output).map(drop)
    })
}
#[path = "trace_refill_pair.rs"]
mod refill_pair;
fn analyze_budget(dir: &Path, name: &str, rows: &str, output: &[[Bin; 3]; 2]) -> Result<Report> {
    let events = read_transcript(&dir.join(format!("{name}.events.gz")))?;
    let mut report = Report::default();
    let queue = partition(rows, &events, output, Some(&mut report))?;
    for (arm, bins) in report.bins.iter().enumerate() {
        for (class, sides) in bins.iter().enumerate() {
            let expected = &queue["bins"][arm][class];
            for (index, side) in sides.iter().enumerate() {
                let phase = index * 2;
                ensure!(
                    side.first[0].len() == side.retried as usize
                        && side.first[1].len() == (side.calls - side.retried) as usize
                );
                ensure!(side.by_balance.iter().sum::<u32>() == side.rejected);
                ensure!(side.by_balance_ns.iter().sum::<u64>() == side.queued_ns[1]);
                let wall = &expected["wall_ns"][phase];
                ensure!(expected["calls"] == side.calls);
                ensure!(side.wall_ns.iter().sum::<u64>() == output[arm][class].wall_ns[phase]);
                ensure!(
                    side.queued_ns.iter().sum::<u64>()
                        == wall[side.role].as_u64().context("sender")?
                            + wall[3].as_u64().context("both")?
                );
            }
        }
    }
    for (arm, bins) in report.bins.iter().enumerate() {
        for index in 0..2 {
            for ok in 0..2 {
                let samples = bins
                    .iter()
                    .flat_map(|pair| pair[index].first[ok].iter())
                    .copied()
                    .collect::<Vec<_>>();
                println!(
                    "FIRST_CHECK {name} {arm} {index} {ok} {}",
                    first_summary(&samples)
                );
            }
        }
    }
    println!("BUDGET_EDGES {name} {}", serde_json::to_string(&report)?);
    Ok(report)
}

#[test]
fn retry_time_uses_latest_rejection_only() -> Result<()> {
    let mut s = Side {
        role: 1,
        ..Default::default()
    };
    let queued = State {
        waiting: 1,
        ..Default::default()
    };
    let mut a = Attempt::default();
    a.account(&mut s, &queued, 7)?;
    for (head, ns) in [("100 2 2", 11), ("105 2 1", 17), ("108 2 3", 23)] {
        a.decision(&mut s, "S", &mut std::iter::empty(), 1..=200)?;
        a.decision(&mut s, "R", &mut head.split(' '), 1..=200)?;
        a.account(&mut s, &queued, ns)?;
    }
    a.decision(&mut s, "S", &mut std::iter::empty(), 1..=200)?;
    a.decision(&mut s, "A", &mut "110 2 1252".split(' '), 1..=200)?;
    a.account(&mut s, &queued, 29)?;
    assert_eq!(a.finish(&mut s)?.ticks, [5, 5]);
    assert_eq!(s.by_balance_ns, [17, 11, 23]);
    assert_eq!(s.queued_ns, [7, 51, 29]);
    assert_eq!(s.waits, [vec![11, 17, 23]]);
    Ok(())
}

// One first comparison per endpoint per call, independent of retry count.
fn first_summary(samples: &[(u64, u64)]) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    let ranks = |mut values: Vec<u64>| {
        values.sort_unstable();
        [50, 99].map(|p: usize| values[(values.len() * p).div_ceil(100) - 1])
    };
    json!({"count":samples.len(),
        "head":ranks(samples.iter().map(|x|x.0).collect()),
        "used":ranks(samples.iter().map(|x|x.1).collect())})
}

#[test]
fn first_comparison_orders_fields_independently() {
    assert_eq!(first_summary(&[]), Value::Null);
    let pairs = (1..=100).map(|n| (n, 201 - n)).collect::<Vec<_>>();
    assert_eq!(
        first_summary(&pairs),
        json!({"count":100,"head":[50,99],"used":[150,199]})
    );
}

// The guest counter between budget decisions is independent of the
// host wall clock used for release-queue residence.
#[derive(Default, Clone, Copy)]
pub(super) struct RetryTicks {
    ticks: [u64; 2],
    refusals: u32,
}
#[path = "trace_retry_ranks.rs"]
mod ranks;

// SPDX-License-Identifier: BSD-2-Clause
//! Reconcile matched MCS budget comparisons against guest batch windows.
use super::*;

const LONG: u64 = 1_562_500; // 25 ms at 62.5 MHz, diagnostic only.

#[derive(Debug, Default, serde::Serialize)]
struct Groups {
    count: u32,
    long: u32,
    with_long_interval: u32,
    multiple_long_intervals: u32,
    dominant: u32,
    largest_phase: [u32; 4],
}

impl Groups {
    // Intervals end at accepted ReplyRecv comparisons. Include the initial
    // gap but exclude the separate batch trailer. Earlier entries win ties.
    fn record(&mut self, intervals: &[[u64; 4]; 16]) {
        self.count += 1;
        let lengths = intervals.map(|parts| parts.iter().sum::<u64>());
        let total = lengths.iter().sum::<u64>();
        if total < LONG {
            return;
        }
        self.long += 1;
        let slow = lengths.iter().filter(|&&n| n >= LONG).count();
        self.with_long_interval += u32::from(slow > 0);
        self.multiple_long_intervals += u32::from(slow > 1);
        let i = (0..16).rev().max_by_key(|&i| lengths[i]).unwrap();
        self.dominant += u32::from(lengths[i] * 10 >= total * 9);
        let phase = (0..4).rev().max_by_key(|&k| intervals[i][k]).unwrap();
        self.largest_phase[phase] += 1;
    }
}

#[test]
fn concentration_boundaries() {
    let mut groups = Groups::default();
    let mut calls = [[0; 4]; 16];
    calls[0][0] = LONG / 2;
    calls[1][1] = LONG / 2 - 1;
    groups.record(&calls);
    assert_eq!(groups.long, 0);
    calls[1][1] += 1;
    groups.record(&calls);
    assert_eq!(groups.long, 1);
    assert_eq!(groups.with_long_interval, 0);
    calls[0] = [LONG, LONG, 0, 0];
    calls[1][1] = LONG;
    groups.record(&calls);
    assert_eq!(groups.multiple_long_intervals, 1);
    calls[0] = [0, 0, 9 * LONG, 0];
    groups.record(&calls);
    calls[0][2] -= 1;
    groups.record(&calls);
    assert_eq!(groups.dominant, 1);
    assert_eq!(groups.largest_phase, [2, 0, 2, 0]);
}

#[derive(Debug, Default, serde::Serialize)]
struct Totals {
    groups: Groups,
    retries: [u64; 2],
    retried_calls: [u64; 2],
    long_gap_with_requester_queue: u32,
    long_middle_with_service_queue: u32,
    // Before Call, Call retries, to first ReplyRecv, ReplyRecv retries,
    // and after the last accepted ReplyRecv through the batch end.
    ticks: [u64; 5],
    long_spans: [u64; 5],
    long_batches: u32,
    p99_generation: usize,
    p99_ticks: [u64; 5],
    #[serde(skip)]
    intervals: Vec<[u64; 5]>,
}

pub(super) fn fields<const N: usize>(line: Option<&str>) -> Result<[u64; N]> {
    let mut parts = line.context("short batch capture")?.split(',');
    let mut row = [0; N];
    for n in &mut row {
        *n = parts.next().context("missing counter")?.parse()?;
        ensure!(*n <= u32::MAX as u64);
    }
    ensure!(parts.next().is_none());
    Ok(row)
}

fn reconcile(csv: &str, batches: &(Vec<u32>, Vec<u32>)) -> Result<[Totals; 2]> {
    ensure!(csv.ends_with('\n') && batches.0.len() == 100 && batches.1.len() == 100);
    let ranks = [&batches.0, &batches.1].map(|times| {
        let mut order: Vec<_> = (0..100).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(times[i]));
        order[1]
    });
    let mut rows = csv.lines();
    let mut totals = [Totals::default(), Totals::default()];
    for i in 0..200 {
        let mode = (i / 2 + 1 + i) % 2;
        let ticks = if mode == 0 {
            batches.0[i / 2]
        } else {
            batches.1[i / 2]
        };
        let summary = &mut totals[mode];
        let mut span = [0u64; 5];
        let mut long = false;
        let mut group = [[0; 4]; 16];
        for j in 1..=64 {
            let [window, call, gap, head, used, attempts, queued, retry, shead, sused, sattempts, squeued, sretry, middle] =
                fields(rows.next())?;
            ensure!(window == i as u64 + 1 && call == j);
            summary.long_gap_with_requester_queue += u32::from(gap >= LONG && queued > 0);
            summary.long_middle_with_service_queue += u32::from(middle >= LONG && squeued > 0);
            for (side, (h, u, n, delay)) in [
                (head, used, attempts, retry),
                (shead, sused, sattempts, sretry),
            ]
            .into_iter()
            .enumerate()
            {
                ensure!(n > 0 && (n > 1) == (h.saturating_sub(u) < 1250));
                ensure!(n > 1 || delay == 0);
                summary.retries[side] += n - 1;
                summary.retried_calls[side] += u64::from(n > 1);
            }
            let parts = [gap, retry, middle, sretry];
            group[(j as usize - 1) % 16] = parts;
            if j % 16 == 0 {
                summary.groups.record(&group);
            }
            for (k, t) in parts.into_iter().enumerate() {
                span[k] += t;
                if t >= LONG {
                    long = true;
                    summary.long_spans[k] += 1;
                }
            }
        }
        let [window, tag, end] = fields(rows.next())?;
        ensure!(window == i as u64 + 1 && tag == 0);
        span[4] = end;
        ensure!(
            span.iter().sum::<u64>() == u64::from(ticks),
            "window {window} tick mismatch"
        );
        summary.intervals.push(span);
        if i / 2 == ranks[mode] {
            summary.p99_generation = i / 2 + 1;
            summary.p99_ticks = span;
        }
        summary.long_spans[4] += u64::from(end >= LONG);
        summary.long_batches += u32::from(long || end >= LONG);
        for (dst, t) in summary.ticks.iter_mut().zip(span) {
            *dst += t;
        }
    }
    ensure!(rows.next().is_none());
    Ok(totals)
}

#[test]
fn matched_batch_transfers() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec25/trace-batch-budget");
    replay(&dir)
}

#[test]
#[ignore = "requires six external batch captures in SCHED_WORK"]
fn new_batch_transfers() -> Result<()> {
    replay(Path::new(&std::env::var("SCHED_WORK")?))
}

fn replay(dir: &Path) -> Result<()> {
    replay_profiles(dir, ["batch", "limited"])
}

#[test]
fn coupled_batch_transfers() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-coupled");
    replay_profiles(&dir, ["current", "coupled"])
}

fn replay_profiles(dir: &Path, profiles: [&str; 2]) -> Result<()> {
    let mut seen = BTreeSet::new();
    for profile in profiles {
        let mut images = Vec::new();
        for i in 1..=3 {
            let id = format!("{profile}-{i}");
            let raw = read_boot_log(dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            if profile == "coupled" {
                ensure!(budget::verify_schedule(serial, true).is_err());
                budget::verify_refills(serial, Some("0/0/56"))?;
            } else {
                budget::verify_schedule(serial, profile == "limited")?;
            }
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq(["[child-spawn-parent] lab batch budgets v1"]));
            let (_, key) = tests::replay_diagnostic(&raw, serial)?;
            images.push(trace_image::parse(&raw));
            let mut csv = String::new();
            GzDecoder::new(fs::File::open(dir.join(format!("{id}.csv.gz")))?)
                .take(2 << 20)
                .read_to_string(&mut csv)?;
            ensure!(csv.len() < 2 << 20);
            let rows = reconcile(&csv, &key[1])?;
            ensure!(rows.iter().all(|row| row.groups.count == 400));
            println!("BUDGET {id} {}", serde_json::to_string(&rows)?);
            ensure!(reconcile(&csv.replacen("1,1,", "1,2,", 1), &key[1]).is_err());
            ensure!(reconcile(csv.split_once('\n').unwrap().1, &key[1]).is_err());
            let mut wrong = key[1].clone();
            wrong.1[0] ^= 1;
            ensure!(reconcile(&csv, &wrong)
                .unwrap_err()
                .to_string()
                .contains("window 1 tick mismatch"));
            ensure!(seen.insert(key));
        }
        ensure!(trace_image::homogeneous(&images, 3));
    }
    Ok(())
}

#[path = "trace_batch_end.rs"]
mod batch_end;

// Preserve the generation pairing for the endpoint sweep. Keep the
// historical aggregate report format for all existing diagnostics.
pub(super) fn matched_intervals(csv: &str, key: &TimingKey) -> Result<(Value, Vec<[u64; 5]>)> {
    let [plain, traced] = reconcile(csv, &key[1])?;
    ensure!(plain.groups.count == 400 && traced.groups.count == 400);
    Ok((json!([plain, traced]), traced.intervals))
}

// SPDX-License-Identifier: BSD-2-Clause
//! Join the pinned MCS kernel's budget checks to the two guest clocks.
//! No pointer or message payload is retained by the observer.
use super::*;
#[path = "trace_position_phases.rs"]
mod position_phases;

#[derive(Debug, serde::Serialize)]
struct Window {
    generation: usize,
    traced: bool,
    before_call: u64,
    call_retry: u64,
    dispatch: u64,
    service: u64,
    before_reply: u64,
    reply_retry: u64,
    resume: u64,
    delivery: u64,
    reply: u64,
    before_wait: u64,
    prepare: u64,
    decode: u64,
    post: u64,
    total: u64,
    requester_queue: [u64; 3],
    service_queue: [u64; 3],
    other_replies: u64,
}

fn align(csv: &str, calls: &[Call]) -> Result<Vec<Window>> {
    ensure!(csv.ends_with('\n') && csv.lines().count() == 200 && calls.len() == 200);
    let mut rows = Vec::new();
    for (i, (line, call)) in csv.lines().zip(calls).enumerate() {
        let v: Vec<u64> = line.split(',').map(str::parse).collect::<Result<_, _>>()?;
        ensure!(
            v.len() == 23 && v[0] == i as u64 + 1,
            "kernel row {}",
            i + 1
        );
        let [first, accepted, reply, paid] = [v[12], v[13], v[14], v[15]];
        // These additions reconstruct boundaries already validated in spans.
        let entry = call.send + call.delivery;
        let exit = entry + call.service;
        let receive = exit + call.reply;
        ensure!(
            call.send <= first
                && first <= accepted
                && accepted <= entry
                && exit <= reply
                && reply <= paid
                && paid <= receive,
            "kernel stamp outside syscall in row {}",
            i + 1
        );
        ensure!(
            accepted - first == v[5] && paid - reply == v[10] && reply - accepted == v[11],
            "counter differences in row {}",
            i + 1
        );
        for (offset, queue) in [(1, 16), (6, 19)] {
            let (head, used, attempts, queued, retry) = (
                v[offset],
                v[offset + 1],
                v[offset + 2],
                v[offset + 3],
                v[offset + 4],
            );
            ensure!((1..=125000).contains(&head) && (1..=u32::MAX as u64).contains(&attempts));
            ensure!(
                (attempts > 1) == (head.saturating_sub(used) < 1250)
                    && (attempts > 1) == (retry > 0),
                "retry classification in row {}",
                i + 1
            );
            ensure!(
                queued <= u32::MAX as u64
                    && v[queue..queue + 3]
                        .iter()
                        .try_fold(0u64, |n, q| n.checked_add(*q))
                        == Some(queued),
                "queue accounting in row {}",
                i + 1
            );
        }
        ensure!(v[22] <= u32::MAX as u64);
        rows.push(Window {
            generation: call.generation,
            traced: call.traced,
            before_call: first - call.send,
            call_retry: accepted - first,
            dispatch: entry - accepted,
            service: call.service,
            before_reply: reply - exit,
            reply_retry: paid - reply,
            resume: receive - paid,
            delivery: call.delivery,
            reply: call.reply,
            before_wait: call.before_wait.context("missing receive stamp")?,
            prepare: call.prepare.context("missing send stamp")?,
            decode: call.decode.context("missing reply stamp")?,
            post: call.post,
            total: call.total,
            requester_queue: [v[16], v[17], v[18]],
            service_queue: [v[19], v[20], v[21]],
            other_replies: v[22],
        });
    }
    Ok(rows)
}

fn summary(rows: &[Window]) -> Value {
    let count = |p: fn(&Window) -> bool| rows.iter().filter(|w| p(w)).count();
    let long: Vec<_> = rows.iter().filter(|w| w.total >= LONG).collect();
    json!({
        "windows": rows.len(),
        "call_retries": count(|w| w.call_retry > 0),
        "reply_retries": count(|w| w.reply_retry > 0),
        "other_clients": count(|w| w.other_replies > 0),
        "long_delivery": count(|w| w.delivery >= LONG),
        "long_before_call": count(|w| w.before_call >= LONG),
        "long_retry": count(|w| w.call_retry >= LONG),
        "long_retry_queued": count(|w| w.call_retry >= LONG && w.requester_queue[0] > 0),
        "long_dispatch": count(|w| w.dispatch >= LONG),
        "long_dispatch_queued": count(|w| w.dispatch >= LONG && w.service_queue[1] > 0),
        "long_resume": count(|w| w.resume >= LONG),
        "long_resume_queued": count(|w| w.resume >= LONG && w.requester_queue[2] > 0),
        "long_decode": count(|w| w.decode >= LONG),
        "long_post": count(|w| w.post >= LONG),
        "long_post_queued": count(|w| w.post >= LONG && w.requester_queue[2] > 0),
        "long":long
    })
}

fn capture(
    dir: &Path,
    id: &str,
    probe: Probe,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<(String, Vec<Call>)> {
    let raw = read_receipt(dir, id, 0)?;
    let (image, schedule) = match id.split_once('-').context("missing boot number")?.0 {
        "joint" => (KERNEL_CLOCK_IMAGE, "stock"),
        "eight" => (KERNEL_EIGHT_IMAGE, "refill8"),
        "base" if matches!(probe, Probe::EveryWake) => (ALL_WAKE_BASE, "stock"),
        "base" => (KERNEL_BASE_IMAGE, "stock"),
        "trial" => (KERNEL_DUAL_IMAGE, "dual8"),
        "short" => (KERNEL_SHORT_IMAGE, "req20"),
        "cross" if matches!(probe, Probe::EveryWake) => (ALL_WAKE_CROSS, "cross"),
        _ => anyhow::bail!("unknown kernel clock experiment"),
    };
    ensure!(trace_image::parse(&raw)
        .context("launch")?
        .matches_pilot(LOADER, image));
    let serial = framed_serial(&raw)?;
    let stripped = raw
        .lines()
        .filter(|l| !SERVICE_MARKERS.iter().any(|m| l.starts_with(m)))
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(framed_serial(&stripped).is_ok() && verified_serial(&stripped).is_err());
    check_pilot_schedule(serial, schedule)?;
    for other in ["stock", "refill8", "dual8", "req20", "req40", "cross"] {
        if other != schedule {
            ensure!(check_pilot_schedule(serial, other).is_err());
        }
    }
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (_, key) = tests::replay_diagnostic(&raw, serial)?;
    let calls = spans(serial, &key, image)?;
    remember_capture(seen, key, serial)?;
    let csv = std::fs::read_to_string(dir.join(format!("{id}.csv")))?;
    // Several counters have no guest-visible equivalent. Detect accidental
    // edits to those fields too. Both files come from the trusted lab.
    let checksum = std::fs::read_to_string(dir.join(format!("{id}.csv.sha256")))?;
    ensure!(
        checksum == format!("{:x}  {id}.csv\n", Sha256::digest(csv.as_bytes())),
        "changed budget observations for {id}"
    );
    Ok((csv, calls))
}

#[derive(Default, Debug, serde::Serialize)]
struct RetryTime {
    failed_checks: usize,
    extra_wakes: u64,
    missing_wakes: usize,
    to_due: u64,
    wake_lag: u64,
    after_wake: u64,
    unknown: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    later: Option<LaterWakes>,
}

#[derive(Default, Debug, serde::Serialize)]
struct LaterWakes {
    to_due: u64,
    wake_lag: u64,
}

// The kernel reports the first eligible refill at awaken, not the
// instant of queue insertion. Later wakes stay inside after_wake.
fn retry_time(row: &[u64]) -> Result<RetryTime> {
    ensure!(row.len() >= 23 && (row.len() - 23).is_multiple_of(5));
    let tail = &row[23..];
    let mut t = RetryTime::default();
    ensure!(row[3] == 1 + (tail.len() / 5) as u64);
    ensure!(row[13].checked_sub(row[12]) == Some(row[5]));
    let mut queued = 0u64;
    for (i, r) in tail.chunks_exact(5).enumerate() {
        let [start, entries, wakes, due, now] = <[u64; 5]>::try_from(r)?;
        let end = tail.get((i + 1) * 5).copied().unwrap_or(row[13]);
        ensure!((i != 0 || start == row[12]) && start < end && end <= row[13]);
        ensure!(wakes == entries && entries <= u32::MAX as u64);
        queued = queued.checked_add(entries).context("queue overflow")?;
        t.failed_checks += 1;
        if wakes == 0 {
            ensure!(due == 0 && now == 0);
            t.missing_wakes += 1;
            t.unknown += end - start;
        } else {
            ensure!(due <= now && start <= now && now <= end);
            t.extra_wakes += wakes - 1;
            let eligible = due.max(start);
            t.to_due += eligible - start;
            t.wake_lag += now - eligible;
            t.after_wake += end - now;
        }
    }
    // Earlier enqueues can precede the first comparison in the window.
    ensure!(queued <= row[16]);
    ensure!(t.to_due + t.wake_lag + t.after_wake + t.unknown == row[5]);
    Ok(t)
}

// For the extended observer, retain the original first-wake row and append
// a count plus (due, observed) pairs for later releases in encounter order.
// Partition each interval at the previous wake. The queue insertion itself
// is not timestamped, so even time to eligibility can include running time.
fn all_wakes(row: &[u64]) -> Result<RetryTime> {
    ensure!(row.len() >= 24 && (1..=257).contains(&row[3]));
    let split = 23 + (row[3] as usize - 1) * 5;
    ensure!(split < row.len());
    let mut t = retry_time(&row[..split])?;
    ensure!(t.extra_wakes <= 256 && row[split] == t.extra_wakes);
    let mut extra = row[split + 1..].chunks_exact(2);
    ensure!(extra.remainder().is_empty() && extra.len() == t.extra_wakes as usize);
    let mut later = LaterWakes::default();
    let intervals = &row[23..split];
    for (i, r) in intervals.chunks_exact(5).enumerate() {
        let end = intervals.get((i + 1) * 5).copied().unwrap_or(row[13]);
        let mut prev = r[4];
        for _ in 1..r[2] {
            let pair = extra.next().context("missing wake")?;
            let eligible = pair[0].max(prev);
            ensure!(
                eligible <= pair[1] && pair[1] <= end,
                "wake outside retry interval"
            );
            later.to_due += eligible - prev;
            later.wake_lag += pair[1] - eligible;
            prev = pair[1];
        }
    }
    ensure!(extra.next().is_none());
    t.after_wake = t
        .after_wake
        .checked_sub(later.to_due + later.wake_lag)
        .context("later releases exceed first-wake remainder")?;
    t.to_due += later.to_due;
    t.wake_lag += later.wake_lag;
    t.later = Some(later);
    ensure!(t.to_due + t.wake_lag + t.after_wake + t.unknown == row[5]);
    Ok(t)
}

fn retry_stream(
    csv: &str,
    requester_budget: u64,
    decode: fn(&[u64]) -> Result<RetryTime>,
) -> Result<(String, Vec<RetryTime>)> {
    ensure!(csv.ends_with('\n'));
    let mut base = String::new();
    let mut times = Vec::new();
    for line in csv.lines() {
        let v = line
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<u64>, _>>()?;
        times.push(decode(&v).with_context(|| format!("retry row {}", times.len() + 1))?);
        // The first comparison reads the current refill, which cannot
        // exceed the entire reservation. Serial keeps its 2 ms budget.
        ensure!(
            (1..=requester_budget).contains(&v[1]),
            "requester head in row {}",
            times.len()
        );
        base.push_str(&line.split(',').take(23).collect::<Vec<_>>().join(","));
        base.push('\n');
    }
    Ok((base, times))
}

// A shorter period can move a stall below the 25 ms cutoff while
// increasing both its frequency and total cost. Keep the denominator,
// elapsed ticks and both modes visible even for boots without retries.
#[derive(Default, serde::Serialize)]
struct RetryTotals {
    calls: u64,
    retried: u64,
    failed_checks: usize,
    extra_wakes: u64,
    missing_wakes: usize,
    retry_ticks: u64,
    to_due_ticks: u64,
    long_retry: u64,
    long_eligibility_wait: u64,
}

impl RetryTotals {
    fn observe(&mut self, ticks: u64, time: &RetryTime) {
        self.calls += 1;
        self.retried += u64::from(ticks > 0);
        self.failed_checks += time.failed_checks;
        self.extra_wakes += time.extra_wakes;
        self.missing_wakes += time.missing_wakes;
        self.retry_ticks += ticks;
        self.to_due_ticks += time.to_due;
        self.long_retry += u64::from(ticks >= LONG);
        self.long_eligibility_wait += u64::from(time.to_due >= LONG);
    }
}

#[test]
fn count_subthreshold_retries_and_uninterrupted_calls() {
    let mut totals = RetryTotals::default();
    totals.observe(0, &RetryTime::default());
    for ticks in [LONG - 1, LONG, LONG + 1] {
        totals.observe(
            ticks,
            &RetryTime {
                failed_checks: 2,
                to_due: ticks - 1,
                ..Default::default()
            },
        );
    }
    assert_eq!(
        (totals.calls, totals.retried, totals.failed_checks),
        (4, 3, 6)
    );
    assert_eq!((totals.long_retry, totals.long_eligibility_wait), (2, 1));
    assert_eq!(
        (totals.retry_ticks, totals.to_due_ticks),
        (3 * LONG, 3 * LONG - 3)
    );
}

#[test]
fn retry_boundaries_and_missing_wakes() -> Result<()> {
    let mut row = vec![0; 23];
    row[3] = 3;
    row[5] = 100;
    row[12] = 50;
    row[13] = 150;
    row[16] = 3;
    row.extend([50, 1, 1, 70, 80, 90, 2, 2, 120, 125]);
    let t = retry_time(&row)?;
    assert_eq!(
        (t.to_due, t.wake_lag, t.after_wake, t.extra_wakes),
        (50, 15, 35, 1)
    );
    for (col, value) in [
        (3, 2),
        (5, 99),
        (16, 2),
        (23, 49),
        (24, 2),
        (25, 0),
        (26, 81),
        (27, 91),
        (28, 50),
        (28, u64::MAX),
        (32, 151),
    ] {
        let mut bad = row.clone();
        bad[col] = value;
        ensure!(retry_time(&bad).is_err(), "accepted column {col}");
    }
    ensure!(retry_time(&row[..28]).is_err() && retry_time(&row[..32]).is_err());
    row[29..].fill(0);
    let t = retry_time(&row)?;
    assert_eq!((t.unknown, t.missing_wakes), (60, 1));
    Ok(())
}

#[test]
fn later_wakes_stay_in_their_own_interval() -> Result<()> {
    let mut row = vec![0; 23];
    row[3] = 3;
    row[5] = 100;
    row[12] = 50;
    row[13] = 150;
    row[16] = 5;
    row.extend([50, 3, 3, 60, 65, 100, 2, 2, 110, 120]);
    let first = retry_time(&row)?;
    assert_eq!(
        (first.to_due, first.wake_lag, first.after_wake),
        (20, 15, 65)
    );
    // Due before previous release, exactly on the endpoint, and later.
    row.extend([3, 60, 75, 90, 100, 135, 140]);
    let t = all_wakes(&row)?;
    assert_eq!((t.to_due, t.wake_lag, t.after_wake), (50, 40, 10));
    let later = t.later.unwrap();
    assert_eq!((later.to_due, later.wake_lag), (30, 25));
    for (index, value) in [
        (3, u64::MAX),
        (3, 0),
        (33, 2),
        (33, 257),
        (34, 76),
        (35, 64),
        (37, 101),
        (38, 141),
        (39, 151),
    ] {
        let mut bad = row.clone();
        bad[index] = value;
        ensure!(all_wakes(&bad).is_err(), "accepted column {index}");
    }
    for len in 0..row.len() {
        ensure!(all_wakes(&row[..len]).is_err());
    }
    row.extend([140, 141]);
    ensure!(all_wakes(&row).is_err());
    Ok(())
}

#[test]
fn shorter_reservation_rejects_stock_head() {
    let mut row = [0; 23];
    row[1] = 50_000;
    row[3] = 1;
    row[6] = 125_000;
    let encode = |r: &[u64]| r.iter().map(u64::to_string).collect::<Vec<_>>().join(",") + "\n";
    assert!(retry_stream(&encode(&row), 50_000, retry_time).is_ok());
    row[1] += 1;
    assert!(retry_stream(&encode(&row), 50_000, retry_time).is_err());
    assert!(retry_stream(&encode(&row), 125_000, retry_time).is_ok());
}

// Re-rank both arms after removing the same class of observed time.
// This is sensitivity analysis only. A different schedule would change
// the timestamps of later calls as well.
fn retry_ranks(windows: &[Window], times: &[RetryTime]) -> Result<Value> {
    ensure!(windows.len() == 200 && times.len() == 200);
    let mut scopes = [const { [Vec::new(), Vec::new()] }; 4];
    for (w, t) in windows.iter().zip(times) {
        let later = t.later.as_ref().context("missing wake extension")?;
        let first = t.to_due.checked_sub(later.to_due).context("due ticks")?;
        ensure!(t.to_due <= w.call_retry && w.call_retry < w.total);
        for (arms, cut) in scopes.iter_mut().zip([0, first, t.to_due, w.call_retry]) {
            arms[usize::from(w.traced)].push(u32::try_from(w.total - cut)?);
        }
    }
    let mut report = serde_json::Map::new();
    for (name, [plain, traced]) in [
        "observed",
        "without_first_due",
        "without_all_due",
        "without_retry",
    ]
    .into_iter()
    .zip(scopes)
    {
        ensure!(plain.len() == 100 && traced.len() == 100);
        report.insert(
            name.into(),
            crate::cmd_test::summarize_ticks(plain, traced, 1),
        );
    }
    Ok(Value::Object(report))
}

#[derive(Clone, Copy)]
enum Probe {
    Budget,
    FirstWake,
    EveryWake,
}

fn replay_clocks(groups: [&str; 2], probe: Probe) -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    replay_archive(&dir, groups, probe, &mut BTreeSet::new(), |_, _, _, _| {
        Ok(())
    })
}

fn replay_archive(
    dir: &Path,
    groups: [&str; 2],
    probe: Probe,
    seen: &mut BTreeSet<CaptureKey>,
    mut observe: impl FnMut(&str, &str, Value, &[Window]) -> Result<()>,
) -> Result<()> {
    let retries = !matches!(probe, Probe::Budget);
    let mut boots = Vec::new();
    for group in groups {
        for n in 1..=3 {
            let id = format!("{group}-{n}");
            let (csv, calls) = capture(dir, &id, probe, seen)?;
            let digest = format!("{:x}", Sha256::digest(csv.as_bytes()));
            let (csv, times) = if retries {
                // capture() has already checked both the image and the
                // role-specific binding. The Arm counter runs at 62.5 MHz.
                let budget = match group {
                    "short" => 50_000,
                    "cross" => 100_000,
                    _ => 125_000,
                };
                let decode = if matches!(probe, Probe::EveryWake) {
                    all_wakes
                } else {
                    retry_time
                };
                retry_stream(&csv, budget, decode)?
            } else {
                (csv, vec![])
            };
            let windows = align(&csv, &calls)?;
            let positions = position_phases::report(&windows)?;
            println!("POSITION_PHASES {id} {digest} {positions}");
            observe(&id, &digest, positions, &windows)?;
            if matches!(probe, Probe::EveryWake) {
                println!("RETRY_RANKS {id} {}", retry_ranks(&windows, &times)?);
            }
            if retries {
                let mut arms = [RetryTotals::default(), RetryTotals::default()];
                for (w, t) in windows.iter().zip(&times) {
                    arms[usize::from(w.traced)].observe(w.call_retry, t);
                }
                ensure!(arms.iter().all(|a| a.calls == 100));
                println!(
                    "RETRY_TOTALS {id} {}",
                    json!({"plain":arms[0], "traced":arms[1]})
                );
                let observations: Vec<_> = windows
                    .iter()
                    .zip(times)
                    .filter(|(w, _)| w.call_retry > 0)
                    .map(|(w, t)| {
                        json!({
                            "generation": w.generation, "traced": w.traced,
                            "ticks": w.call_retry, "long": w.call_retry >= LONG,
                            "time": t
                        })
                    })
                    .collect();
                println!("RETRY_CLOCK {id} {}", json!(observations));
            }
            println!("KERNEL_CLOCK {id} {}", summary(&windows));
            boots.push((csv, calls));
        }
    }
    for (i, (csv, _)) in boots.iter().enumerate() {
        for (j, (_, calls)) in boots.iter().enumerate() {
            if i != j {
                ensure!(align(csv, calls).is_err(), "accepted swapped boot {i}/{j}");
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires ordinary, RX and retry clock captures for the 20 ms requester"]
fn replay_request20() -> Result<()> {
    replay_clocks(["base", "short"], Probe::FirstWake)?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_pinned([
        (
            "stock",
            LOADER,
            "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b",
        ),
        (
            "req20",
            LOADER,
            "c39239fead70cf73300a85c2b64898bc359d42dd5998c696476a7b21155b214d",
        ),
    ])?;
    replay_rx(
        &dir,
        "req20",
        LOADER,
        "cd8f355003c0d9e42e220c891c6f966daa3625c629f965cd74275d28cf2c7b00",
    )?;
    let raw = read_receipt(&dir.join("paired"), "req20-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "req40", "dual8"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    let binding = "800/20000 2000/50000 2000/50000";
    for wrong in [
        "800/20001 2000/50000 2000/50000",
        "2000/50000 800/20000 2000/50000",
        "2000/50000 2000/50000 800/20000",
    ] {
        ensure!(check_pilot_schedule(&serial.replace(binding, wrong), "req20").is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires six boots with the requester awaken probe"]
fn replay_retry() -> Result<()> {
    replay_clocks(["base", "trial"], Probe::FirstWake)
}

#[test]
#[ignore = "requires six all-wake observer captures"]
fn replay_all_wakes() -> Result<()> {
    replay_clocks(["base", "cross"], Probe::EveryWake)
}

#[test]
#[ignore = "requires paired dual refill and kernel observer captures"]
fn replay_dual() -> Result<()> {
    replay_clocks(["base", "trial"], Probe::Budget)?;
    let control = "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b";
    let trial = "0581e086f184501624eb7b305c6bd66df966009131bf6e24f01905183d9f9bff";
    let rx = "e78a36db5b0d5fa20fdfac5a65b8e6a96bf3700dafb8694e0ad1870ee871310e";
    replay_pinned([("stock", LOADER, control), ("dual8", LOADER, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "dual8",
        LOADER,
        rx,
    )
}

#[test]
#[ignore = "requires six matching kernel and user timestamp streams"]
fn replay() -> Result<()> {
    replay_clocks(["joint", "eight"], Probe::Budget)?;
    // Evaluate the actual cost limits only on separate uninstrumented
    // builds. Their normal refill evidence must distinguish the schedules.
    replay_pinned([
        (
            "stock",
            LOADER,
            "2b6d9665edb0573808c9c30b557efd9ba3decfabc46faf38f89784fbfa05c378",
        ),
        (
            "refill8",
            LOADER,
            "a0ad849f06cee3dab7f0851688e29a5e7d069e68cce51d81022ffb28e5574f40",
        ),
    ])
}

#[test]
fn reject_clock_and_release_splices() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec28/trace-kernel-clock/paired");
    let (csv, calls) = capture(&dir, "joint-1", Probe::Budget, &mut BTreeSet::new())?;
    let mut windows = align(&csv, &calls)?;
    position_phases::report(&windows)?;
    ensure!(position_phases::report(&windows[..199]).is_err());
    windows.swap(0, 1);
    ensure!(position_phases::report(&windows).is_err());
    windows.swap(0, 1);
    windows[1].generation = 2;
    ensure!(position_phases::report(&windows).is_err());
    windows[1].generation = 1;
    windows[0].resume += 1;
    ensure!(position_phases::report(&windows).is_err());
    windows[0].resume -= 1;
    for w in &windows {
        ensure!(w.delivery == w.before_call + w.call_retry + w.dispatch);
        ensure!(w.reply == w.before_reply + w.reply_retry + w.resume);
        ensure!(w.total == w.prepare + w.delivery + w.service + w.reply + w.decode + w.post);
    }
    let first = csv.lines().next().context("first row")?;
    let mut fields = first
        .split(',')
        .map(str::parse::<u64>)
        .collect::<Result<Vec<_>, _>>()?;
    let rejects = |v: &[u64]| {
        let changed = v.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
        align(&csv.replacen(first, &changed, 1), &calls).is_err()
    };
    for col in [0, 3, 5, 8, 10, 11, 16, 21] {
        fields[col] += 1;
        ensure!(rejects(&fields), "accepted changed column {col}");
        fields[col] -= 1;
    }
    let mut overflow = fields.clone();
    overflow[16] = u64::MAX;
    overflow[17] = 1;
    ensure!(rejects(&overflow));
    // Preserve all differences but move the entire kernel interval past user return.
    for stamp in &mut fields[12..16] {
        *stamp += 62_500_000;
    }
    ensure!(rejects(&fields));
    ensure!(align(&csv.replacen(first, "", 1), &calls).is_err());
    Ok(())
}

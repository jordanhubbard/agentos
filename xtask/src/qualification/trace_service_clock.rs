// SPDX-License-Identifier: BSD-2-Clause
//! Align the two independent timestamp streams in physical call order.
//! All intervals include descheduling. None measures CPU execution time.
use super::*;
#[path = "trace_kernel_clock.rs"]
mod kernel_clock;
use crate::cmd_test::{timing_rows, SERIAL_LOSS};

const LOADER: &str = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
const LONG: u64 = 62_500_000 / 40;

#[derive(Clone, Copy, Debug, serde::Serialize)]
struct Call {
    #[serde(skip)]
    send: u64,
    generation: usize,
    traced: bool,
    prepare: Option<u64>,
    delivery: u64,
    // Portion of delivery before the service's last pre-receive stamp.
    before_wait: Option<u64>,
    service: u64,
    reply: u64,
    decode: Option<u64>,
    post: u64,
    total: u64,
}

fn spans(serial: &str, key: &TimingKey, image: &str) -> Result<Vec<Call>> {
    let edges = image != SERVICE_CLOCK_IMAGE;
    let ipc = timing_rows(serial, "peer-ipc ")?;
    let mut rows = serial.lines().filter(|line| {
        SERVICE_MARKERS.iter().any(|m| line.contains(m.trim()))
            || line.starts_with("peer-ipc ")
            || line.starts_with("batch-ticks ")
            || line.ends_with(SERIAL_LOSS)
            || line.contains("[child_spawn_parent]\x1b[0m batch 100 ")
    });
    ensure!(rows
        .next()
        .context("last batch")?
        .ends_with(&crate::cmd_test::batch_record(100)));
    let mut stamps = Vec::with_capacity(200);
    let mut prior_exit = 0;
    for i in 1..=200 {
        let line = rows.next().context("missing service interval")?;
        let mut words = line.split(' ').skip(2);
        let mut stamp = || u64::from_str_radix(words.next().unwrap_or(""), 16);
        let (entry, exit) = (stamp()?, stamp()?);
        let mut expected = format!("lab-service {i:03} {entry:016x} {exit:016x}");
        let wait = if matches!(
            image,
            SERVICE_WAIT_IMAGE
                | KERNEL_CLOCK_IMAGE
                | KERNEL_EIGHT_IMAGE
                | KERNEL_BASE_IMAGE
                | KERNEL_DUAL_IMAGE
                | KERNEL_SHORT_IMAGE
                | ALL_WAKE_BASE
                | ALL_WAKE_CROSS
        ) {
            let t = stamp()?;
            // ReplyRecv can both reply to the first call and await the next.
            ensure!(
                t > 0 && prior_exit <= t && t < entry,
                "invalid receive stamp {i}"
            );
            expected.push_str(&format!(" {t:016x}"));
            Some(t)
        } else {
            None
        };
        ensure!(line == expected);
        prior_exit = exit;
        stamps.push((entry, exit, wait));
    }
    ensure!(rows.next().context("loss notice")?.ends_with(SERIAL_LOSS));
    let mut calls = Vec::with_capacity(200);
    let mut previous = 0;
    for g in 1..=100 {
        ensure!(rows.next().context("IPC row")?.starts_with("peer-ipc "));
        let line = rows.next().context("missing requester start")?;
        let mut words = line.split(' ').skip(2);
        let mut start = || words.next().unwrap_or("").parse::<u64>();
        let starts = [start()?, start()?];
        ensure!(line == format!("lab-start {g} {} {}", starts[0], starts[1]));
        let mut bounds = [[0; 2]; 2];
        if edges {
            let line = rows.next().context("missing call boundaries")?;
            let mut words = line.split(' ').skip(2);
            for stamp in bounds.iter_mut().flatten() {
                *stamp = words
                    .next()
                    .context("short call boundaries")?
                    .parse::<u64>()?;
            }
            let [[a, b], [c, d]] = bounds;
            ensure!(line == format!("lab-edges {g} {a} {b} {c} {d}"));
        }
        ensure!(rows
            .next()
            .context("batch row")?
            .starts_with("batch-ticks "));
        for position in 0..2 {
            let arm = (g + position) % 2;
            let start = starts[arm];
            let (entry, exit, wait) = stamps[(g - 1) * 2 + position];
            let elapsed = u64::from([&ipc.0, &ipc.1][arm][g - 1]);
            let total = u64::from([&key[0].0, &key[0].1][arm][g - 1]);
            let returned = start.checked_add(elapsed).context("return overflow")?;
            let [send, receive] = if edges {
                let [send, receive] = bounds[arm];
                ensure!(
                    start < send && receive < returned,
                    "call outside requester at {g}/{arm}"
                );
                [send, receive]
            } else {
                [start, returned]
            };
            ensure!(
                previous < start
                    && send < entry
                    && entry < exit
                    && exit < receive
                    && elapsed <= total,
                "service outside request at generation {g} arm {arm}"
            );
            previous = start.checked_add(total).context("end overflow")?;
            calls.push(Call {
                send,
                generation: g,
                traced: arm == 1,
                prepare: edges.then_some(send - start),
                delivery: entry - send,
                before_wait: wait.map(|t| t.saturating_sub(send)),
                service: exit - entry,
                reply: receive - exit,
                decode: edges.then_some(returned - receive),
                post: total - elapsed,
                total,
            });
        }
        // Both full batches must fit before the next pair can start.
        previous = previous
            .checked_add(u64::from(key[1].0[g - 1]) + u64::from(key[1].1[g - 1]))
            .context("batch overflow")?;
    }
    ensure!(rows.next().is_none(), "extra service clock observation");
    Ok(calls)
}

fn report(calls: &[Call], traced: bool) -> Value {
    let mut arm: Vec<_> = calls
        .iter()
        .copied()
        .filter(|v| v.traced == traced)
        .collect();
    arm.sort_by_key(|v| v.total);
    let phase = |ticks: fn(&Call) -> u64| {
        let mut values: Vec<_> = arm.iter().map(ticks).collect();
        values.sort_unstable();
        json!({"median":(values[49]+values[50]) as f64 / 2.,
            "p99":values[98], "max":values[99],
            "long":arm.iter().filter(|v| ticks(v) >= LONG).map(|v| v.generation).collect::<Vec<_>>()})
    };
    let mut result = json!({"delivery":phase(|v| v.delivery), "service":phase(|v| v.service),
        "reply":phase(|v| v.reply), "post":phase(|v| v.post),
        "p99_call":arm[98], "slowest":arm[99]});
    if arm[0].prepare.is_some() {
        result["prepare"] = phase(|v| v.prepare.unwrap());
        result["decode"] = phase(|v| v.decode.unwrap());
    }
    if arm[0].before_wait.is_some() {
        result["before_wait"] = phase(|v| v.before_wait.unwrap());
        result["after_wait"] = phase(|v| v.delivery - v.before_wait.unwrap());
        result["wait_later_than_send"] =
            json!(arm.iter().filter(|v| v.before_wait != Some(0)).count());
    }
    result
}

#[test]
fn service_clock_cannot_enter_ordinary_series() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec28/trace-service-clock/paired");
    let raw = read_receipt(&dir, "wait-1", 0)?;
    let serial = framed_serial(&raw)?;
    let (_, key) = tests::replay_diagnostic(&raw, serial)?;
    let calls = spans(serial, &key, SERVICE_WAIT_IMAGE)?;
    ensure!(calls.len() == 200);
    for call in calls {
        ensure!(call.before_wait.context("receive stamp")? <= call.delivery);
        ensure!(
            call.prepare.context("preparation")?
                + call.delivery
                + call.service
                + call.reply
                + call.decode.context("decode")?
                + call.post
                == call.total
        );
    }
    challenge(&raw, serial, &key, SERVICE_WAIT_IMAGE)
}

#[test]
#[ignore = "requires nine diagnostic serial service boots"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let mut seen = BTreeSet::new();
    for (name, image) in [
        ("clock", SERVICE_CLOCK_IMAGE),
        ("edges", SERVICE_EDGES_IMAGE),
        ("wait", SERVICE_WAIT_IMAGE),
    ] {
        for i in 1..=3 {
            let id = format!("{name}-{i}");
            let raw = read_receipt(&dir, &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("missing launch")?
                .matches_pilot(LOADER, image));
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, "stock")?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            let calls = spans(serial, &key, image)?;
            challenge(&raw, serial, &key, image)?;
            // Keep the full plain reference. Rank the sum per request,
            // never a sum of independently sorted phase percentiles.
            let transport = calls
                .iter()
                .filter(|v| v.traced)
                .map(|v| u32::try_from(v.delivery + v.reply))
                .collect::<Result<Vec<_>, _>>()?;
            let bound = crate::cmd_test::summarize_ticks(key[0].0.clone(), transport, 1);
            remember_capture(&mut seen, key, serial)?;
            let result = json!({
                "boot":id, "plain":report(&calls,false), "traced":report(&calls,true),
                "delivery_plus_reply_vs_full_plain":bound, "costs":row,
            });
            println!("SERVICE_CLOCK {result}");
        }
    }
    Ok(())
}

fn challenge(raw: &str, serial: &str, key: &TimingKey, image: &str) -> Result<()> {
    for other in [SERVICE_CLOCK_IMAGE, SERVICE_EDGES_IMAGE, SERVICE_WAIT_IMAGE] {
        if other != image {
            ensure!(spans(serial, key, other).is_err());
        }
    }
    let first = serial
        .lines()
        .find(|l| l.starts_with("lab-service 001 "))
        .context("first")?;
    let second = serial
        .lines()
        .find(|l| l.starts_with("lab-service 002 "))
        .context("second")?;
    let start = serial
        .lines()
        .find(|l| l.starts_with("lab-start 1 "))
        .context("start")?;
    let stale = second.replacen("002 ", "001 ", 1);
    let mut invalid = Vec::from([
        serial.replacen(&format!("{start}\n"), "", 1).replacen(
            "peer-ipc 1 ",
            &format!("{start}\npeer-ipc 1 "),
            1,
        ),
        serial.replacen(first, "", 1),
        serial.replacen(first, &stale, 1),
        serial.replacen(start, "lab-start 1 1 18446744073709551615", 1),
        format!("{serial}\n{start}"),
    ]);
    let mut times = first.split(' ').skip(2);
    let entry = times.next().context("entry")?;
    let exit = times.next().context("exit")?;
    let reversed = first.replacen(&format!("{entry} {exit}"), &format!("{exit} {entry}"), 1);
    invalid.push(serial.replacen(first, &reversed, 1));
    if image == SERVICE_WAIT_IMAGE {
        invalid.push(serial.replacen(first, &format!("lab-service 001 {entry} {exit} {entry}"), 1));
    }
    if image != SERVICE_CLOCK_IMAGE {
        let row = serial
            .lines()
            .find(|l| l.starts_with("lab-edges 1 "))
            .context("edges")?;
        invalid.push(serial.replacen(row, "lab-edges 1 1 2 3 4", 1));
    }
    for changed in invalid {
        ensure!(changed != serial && spans(&changed, key, image).is_err());
    }
    // Even stripping either timestamp stream or the entire diagnostic
    // payload cannot let a known diagnostic image count toward the series.
    let clean = raw
        .lines()
        .filter(|l| !SERVICE_MARKERS.iter().any(|m| l.starts_with(m)))
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(framed_serial(&clean).is_ok() && verified_serial(&clean).is_err());
    let renamed = clean.replace(image, &"0".repeat(64));
    verified_serial(&renamed)?;
    for marker in SERVICE_MARKERS {
        let single = format!("{marker}observation\n{renamed}");
        ensure!(framed_serial(&single).is_ok() && verified_serial(&single).is_err());
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Join the pinned MCS kernel's budget checks to the two guest clocks.
//! No pointer or message payload is retained by the observer.
use super::*;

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

fn capture(dir: &Path, id: &str, seen: &mut BTreeSet<CaptureKey>) -> Result<(String, Vec<Call>)> {
    let raw = read_receipt(dir, id, 0)?;
    let (image, schedule) = match id.split_once('-').context("missing boot number")?.0 {
        "joint" => (KERNEL_CLOCK_IMAGE, "stock"),
        "eight" => (KERNEL_EIGHT_IMAGE, "refill8"),
        "base" => (KERNEL_BASE_IMAGE, "stock"),
        "trial" => (KERNEL_DUAL_IMAGE, "dual8"),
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
    for other in ["stock", "refill8", "dual8"] {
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

fn replay_clocks(groups: [&str; 2]) -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let mut seen = BTreeSet::new();
    let mut boots = Vec::new();
    for group in groups {
        for n in 1..=3 {
            let id = format!("{group}-{n}");
            let (csv, calls) = capture(&dir, &id, &mut seen)?;
            let windows = align(&csv, &calls)?;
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
#[ignore = "requires paired dual refill and kernel observer captures"]
fn replay_dual() -> Result<()> {
    replay_clocks(["base", "trial"])?;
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
    replay_clocks(["joint", "eight"])?;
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
    let (csv, calls) = capture(&dir, "joint-1", &mut BTreeSet::new())?;
    let windows = align(&csv, &calls)?;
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

//! Keep functional outcomes separate from the M3 overhead gate.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[path = "trace_bounds.rs"]
mod bounds;
#[path = "trace_campaign.rs"]
mod campaign;

const BOOTS: usize = 30;
const CURSOR_IMAGE: &str = "705099fc02dd576b5b16532356bb91b696621f009bf952448386c2d1fd2c3b07";
const FIFO_DRAIN_IMAGES: [&str; 2] = [
    "14dd85765921f84d3eeb3ecb0e86d44179bb1d91d577cf7a5a27a861533652bc",
    "0bb615962528b77d3615d3086e3db1ec6093f6915b186a1ca75fab6d21f4cdcb",
];
const ASYM_DRAIN_IMAGES: [&str; 2] = [
    "6f0e64ce35644165c0fae602bb9db2c435eb9de76c21689d878a4bb3ce9b4a3b",
    "a42aa5d3ea8af39b0fb5b8edd4d67c299ecac959a207d7f4031300069d08515e",
];
const READY_DRAIN_IMAGES: [&str; 2] = [
    "4e30258f4f871044b6d919273b2d05ca2def07c3968ad1f024ce79e1b56dbd6e",
    "b044a4f5897a8b1244f0075ee06f7faf0946574a8188e9423e6110a6cd080a25",
];
const READY_SPAN_IMAGES: [&str; 2] = [
    "ef7dab34bd7f71d85cea10bf642ecacdd51978eae005dc29a0551978e9b5a9d8",
    "bfbe1811e7783d626f770130dfbdf572acb0a87efbe3a9800382c6186c9be06d",
];
const READY_IRQ_IMAGES: [&str; 4] = [
    "684e844d87e7746c612a0a0a498243e8b7b96fe2503437c11999a4065c2bf15b",
    "5b5dbc79460415050597e5d8c456fc39b228579f7df5efad2755ff460a0e8d1f",
    "f27508ef2d1bdb795e602a4446e019fd965548edf8213dcb975bf44c61f8550f",
    "fa299157cd40d47b7c89b0323fb207af754337f2e4b413b44b47c81d0dbf3332",
];
const FROZEN_IMAGES: [&str; 4] = [
    "305fc2ac47b9f21b80b23b6097d99e95a9270f86eee8c81f38c23c338e2ea6c8",
    "75a3414caab978a1875381e7ac526459fae0261e5af04bf088b670788316ed97",
    "d4c10b1e194e6200735213afa39cb64529f10b7796b99bda747fd56822f4e455",
    "91ea29b1960ddc8f0401ddee5abd0a7bd3548e964d2d20305738dc1dec464cf6",
];
const IRQ_EIGHT_IMAGES: [&str; 3] = [
    "5cc64c97878dd83349d90404720f14587260a1b99c8a48e97a0332e0499ca7cf",
    "6f9a7ca43dd43be1a1351b74c75ad7ab6f466bf48ead288d3652060eb6f14e9b",
    "7be7d3b2c9f21a79a594a656bb2073ff932250113f6e644e422db5866ec0fb34",
];
const CARRY_IMAGES: [&str; 5] = [
    "bafac902017727eb4445d0c19f38997e16eba87218b0e4a203714bab529fcf97",
    "896ccbb617c9fe553dc249d802d72fe1a8e7a4dc27a326c4b89dbd0c574f38e2",
    "9cedf01718e00b7b21d4a1d1620068e70d0c6a809aaf3b55ec180f496ad4e4e4",
    "e039c5c19101f0e99b7b54c0832f7dd6cc1ac45ccb2132f51cb95ff635239ec4",
    "05c6f7497ad917f5164255bab439cb853a2af911b9981ab4de9d4615feb5250c",
];
const WORD_TURN_IMAGES: [&str; 2] = [
    "d0d96d36d214f9bfe49adc2622b12cac7b5a1a9de9888bf7d1955121dc5ed1c2",
    "ab2439242d02e3e92391d684dbb491c9a3fa790d0734d0fde4e5881fb622da27",
];
const TURN_IMAGES: [&str; 2] = [
    "2132f952ffb37a387220bc2289118d9368e41f274c55c2ea6bf6bfc9f948e182",
    "502bba0d1871f1d20d9b2bd9dd77ba2b61523d41b495cd57be56cabcb84f5be1",
];
const SERVICE_CLOCK_IMAGE: &str =
    "b7bad08ebc17d846e186afea34446b20b4bb41d8efbf725414d6b9ca109d147b";
const SERVICE_EDGES_IMAGE: &str =
    "e2c013698d7b4fdb33f555f3c414ed7966fa8d0dd1041e6ea2e1bc5500c8a09a";
const SERVICE_WAIT_IMAGE: &str = "d0588ebd3500defe46fd5c4dce25c4102aee34921805dec497822956a0d73576";
const KERNEL_CLOCK_IMAGE: &str = "4eca2998631de2ceb316eb6b87c888f08aeab785c1273a1cc6faa04edd676e7b";
const KERNEL_EIGHT_IMAGE: &str = "46d6a44f965498b53b02fdb2456ef6a16f99ec7d628f3514ac0ba62e26bd63cd";
const KERNEL_BASE_IMAGE: &str = "88c3d1706ae1424667f19ce1f8e307582b8bce6a025f879ea6f7cfd0d5fbd472";
const KERNEL_DUAL_IMAGE: &str = "c0f86a9a545ff81d8a042361ccffedcac5680491789429cb1e6a5382d4b40295";
const KERNEL_SHORT_IMAGE: &str = "49e3462c0c7b4b0b1c767d27a7610a0e70dbd4fa81fb83d9c674a003ff788610";
const ALL_WAKE_BASE: &str = "9cd893c8a19979a35899a6f0ae1c5ee9613967b0e16d682c0dd7fee1934d3b2b";
const ALL_WAKE_CROSS: &str = "a23cd6fda85198cbe608a430e21b35b639fe926e128f8ed842ab3fb3ae20cbfe";
const SERVICE_MARKERS: [&str; 3] = ["lab-service", "lab-start ", "lab-edges "];

const CHILD_CPU_IMAGES: [&str; 2] = [
    "78b77e5d19afc71c745a366fd9ba0629d4f6abaa545761b09e201d54e557ca04",
    "70a8377230d48cc89447cafa3004c3b50d354ff88afa95b1353aa3f15bd56e20",
];

const PARK_IMAGES: [&str; 3] = [
    "cf13d581021a5508f3a09229ce44d5ec82e0852b67ddeaea236dceb03a937a86",
    "bfce097e305db3da81f7cb08b2f1609fecd16a741e3500b2fb9b141a937478cb",
    "119edb90ce42e3cf601f15b30187e33b50e1d0288dfaa266e493701044f48589",
];

const INVERT_IMAGE: &str = "d0f12754f7f095f35844d3f7ff174fe93d632936c4187f776c3fc866c5008d30";
const INVERT_SUFFIX: &str = " lab reversed order v1";
const FLIP_BATCH_IMAGE: &str = "7fdf021bb5c9cbd831056aefb47f292f1086b43976911fceef718560a50b7380";
const FLIP_DIRECT_IMAGE: &str = "307585590b77640d63237051c8a4020bcaf7d48d2d602f9e5419da47f1a80dee";
const FRAME_FLIP_IMAGE: &str = "1f87797c313a38663410d7159338484b15a3ba44881a1cd524b09868e46145d8";
const FLIP_BATCH_SUFFIX: &str = " lab batch flip v1";
const FLIP_DIRECT_SUFFIX: &str = " lab direct flip v1";

fn reject_placement(log: &str) -> Result<()> {
    ensure!(
        !log.lines()
            .any(|line| line.trim_start().starts_with("PLACEMENT ")),
        "host affinity diagnostic excluded from qualification"
    );
    Ok(())
}

fn verified_serial(log: &str) -> Result<&str> {
    reject_placement(log)?;
    serial_with_host_placement(log)
}

// Only the placement replay may enter here directly, after binding the
// four host observations to the launcher PID and selected CPU masks.
fn serial_with_host_placement(log: &str) -> Result<&str> {
    ensure!(
        ![
            INVERT_IMAGE,
            INVERT_SUFFIX,
            FLIP_BATCH_IMAGE,
            FLIP_BATCH_SUFFIX,
            FLIP_DIRECT_IMAGE,
            FLIP_DIRECT_SUFFIX,
            FRAME_FLIP_IMAGE,
        ]
        .iter()
        .any(|s| log.contains(s)),
        "reversed order cannot qualify"
    );
    checked_serial_body(log)
}

// Failure evidence can establish that an injected fault was detected.
// It needs the same clock and launcher exclusions as a successful boot.
fn check_trace_environment(log: &str) -> Result<()> {
    ensure!(
        !log.contains("[xtask:test] timer slack"),
        "host timer diagnostics cannot qualify trace costs"
    );
    ensure!(
        !log.contains("[rt] lab priorities") && !log.contains("lab-yields"),
        "priority diagnostics cannot qualify trace costs"
    );
    ensure!(
        !log.contains("[xtask:test] diagnostic icount"),
        "instruction-clock diagnostics cannot qualify wall-time costs"
    );
    ensure!(
        !log.contains("[xtask:test] lab ")
            && !log.contains("[xtask:test] paired TCG")
            && !log.contains("[xtask:test] diagnostic TCG placement")
            && !log.contains("[xtask:test] diagnostic status instructions"),
        "launcher experiments cannot qualify trace costs"
    );
    Ok(())
}

fn checked_serial_body(log: &str) -> Result<&str> {
    ensure!(
        !log.contains("lab park-poll") && !PARK_IMAGES.iter().any(|image| log.contains(image)),
        "early child suspension diagnostic"
    );
    ensure!(!log.contains(SERIAL_STALL_IMAGE), "silent child diagnostic");
    ensure!(
        !log.contains(CURSOR_IMAGE) && !log.contains("trace cursor coverage"),
        "cursor probe excluded from qualification"
    );
    ensure!(
        !log.contains(SERVICE_CLOCK_IMAGE)
            && !log.contains(SERVICE_EDGES_IMAGE)
            && !log.contains(SERVICE_WAIT_IMAGE)
            && !log.contains(KERNEL_CLOCK_IMAGE)
            && !log.contains(KERNEL_EIGHT_IMAGE)
            && !log.contains(KERNEL_BASE_IMAGE)
            && !log.contains(KERNEL_DUAL_IMAGE)
            && !log.contains(KERNEL_SHORT_IMAGE)
            && !log.contains(ALL_WAKE_BASE)
            && !log.contains(ALL_WAKE_CROSS)
            && !SERVICE_MARKERS.iter().any(|marker| log.contains(marker)),
        "serial service clock diagnostic excluded from qualification"
    );
    ensure!(
        !ring_capture(log),
        "diagnostic serial capture excluded from qualification"
    );
    super::super::trace_slices::check(log, false)?;
    check_trace_environment(log)?;
    let serial = framed_serial(log)?;
    super::super::check_serial_child_timeout(serial, false)?;
    ensure!(
        !FROZEN_IMAGES.iter().any(|image| log.contains(image))
            && !WORD_TURN_IMAGES.iter().any(|image| log.contains(image))
            && !READY_DRAIN_IMAGES.iter().any(|image| log.contains(image))
            && !FIFO_DRAIN_IMAGES.iter().any(|image| log.contains(image))
            && !log.contains("group-brackets")
            && !ASYM_DRAIN_IMAGES.iter().any(|image| log.contains(image))
            && !log.contains("drain-brackets")
            && !READY_SPAN_IMAGES.iter().any(|image| log.contains(image))
            && !log.contains("turn-calls ")
            && !log.contains("turn-queue ")
            && !READY_IRQ_IMAGES.iter().any(|image| log.contains(image))
            && !IRQ_EIGHT_IMAGES.iter().any(|image| log.contains(image))
            && !CARRY_IMAGES.iter().any(|image| log.contains(image))
            && !TURN_IMAGES.iter().any(|image| log.contains(image))
            && !serial.contains("turn-ticks")
            && !serial.contains("lab turn "),
        "requester turn diagnostic excluded from qualification"
    );
    ensure!(
        !super::super::trace_retained::IMAGES
            .iter()
            .chain(super::super::trace_retained::SHORT_IMAGES.iter())
            .chain(super::super::trace_retained::QUARTER_IMAGES.iter())
            .any(|image| log.contains(image))
            && !serial.lines().any(super::super::trace_retained::observed),
        "retained child context excluded from trace qualification"
    );
    // The observer queries and resets the child's MCS accounting
    // between phases. Even a partial dump is a different workload.
    ensure!(
        !CHILD_CPU_IMAGES.iter().any(|image| log.contains(image))
            && !serial.contains("child-cpu")
            && !serial
                .lines()
                .any(|l| super::super::receipt_fragment(l, "lab", "child", "CPU")),
        "child CPU diagnostic excluded from qualification"
    );
    Ok(serial)
}

fn ring_capture(log: &str) -> bool {
    log.contains("[xtask:test] diagnostic serial ring")
        || log.contains("[xtask:test] serial ring reads")
}

fn framed_serial(log: &str) -> Result<&str> {
    let serial = serial_payload(log)?;
    super::super::check_pressure_order(serial)?;
    Ok(serial)
}

const SERIAL_STALL_IMAGE: &str = "8bffcfe3c6fa687a2a54c4eaa30e6f13786a0331006c54c8df5c87e274bbdd10";

fn serial_payload(log: &str) -> Result<&str> {
    ensure!(
        !log.contains("peer-expired")
            && !log.contains("peer-cutoff")
            && !log.contains("window-expired"),
        "expired paired trace in passing log"
    );
    let (serial, verdict) = boot_sections(log)?;
    use super::super::{
        BATCH_COMPLETE, CHILD_AUTHORITY, FIXED_PRESSURE, GIFT_WITHDRAWN, SERIAL_COMPLETE,
        SERIAL_LOSS, SERIAL_RECOVERED, WITHHELD_READ_FAULT,
    };
    // An RX-only verdict has the same batch count as a paired boot.
    // Bind the complete launcher marker list to the recorded workload.
    let mut markers = vec![
        SERIAL_COMPLETE,
        BATCH_COMPLETE,
        SERIAL_LOSS,
        SERIAL_RECOVERED,
    ];
    let gift = verdict.contains(GIFT_WITHDRAWN);
    let fixed = verdict.contains(FIXED_PRESSURE);
    // Keep incomplete serial rows measurable. The independent authority
    // and pressure checks below still withhold their qualification credit.
    ensure!(
        (gift || !serial.lines().any(|s| s == GIFT_WITHDRAWN))
            && (fixed || !serial.lines().any(|s| s == FIXED_PRESSURE)),
        "launcher omitted recorded probe"
    );
    if verdict.contains(&format!("{SERIAL_RECOVERED} + {GIFT_WITHDRAWN}")) {
        markers.extend([GIFT_WITHDRAWN, WITHHELD_READ_FAULT]);
        markers.extend_from_slice(CHILD_AUTHORITY);
    } else {
        // The first two archive formats put the fault immediately
        // before the ledger. Neither supported fixed pressure.
        ensure!(!fixed, "fixed pressure in legacy verdict");
        for &marker in CHILD_AUTHORITY {
            if marker.starts_with("pd=") {
                if gift {
                    markers.push(GIFT_WITHDRAWN);
                }
                markers.push(WITHHELD_READ_FAULT);
            }
            markers.push(marker);
        }
    }
    if fixed {
        markers.push(FIXED_PRESSURE);
    }
    ensure!(
        verdict
            == format!(
                "PASS [board=qemu_virt_aarch64]: found marker \"{}\"",
                markers.join(" + ")
            ),
        "missing or conflicting boot verdict"
    );
    Ok(serial)
}

// A single boot has exactly one launcher verdict, after the serial dump.
// Reject a prior verdict or one embedded in guest output even when the
// trailing verdict and all timing summaries agree.
fn boot_sections(log: &str) -> Result<(&str, &str)> {
    let header = "=== Serial output ===\n";
    let footer = "\n=====================\n";
    let (prefix, output) = log.split_once(header).context("missing serial output")?;
    let (serial, report) = output.split_once(footer).context("missing serial footer")?;
    ensure!(
        (prefix.is_empty() || prefix.ends_with('\n'))
            && log.matches(header.trim()).count() == 1
            && !report.contains(footer.trim())
            && log
                .lines()
                .filter(|line| line.trim() == footer.trim())
                .count()
                == 1,
        "ambiguous serial output"
    );
    ensure!(
        log.matches("PASS [board=").count() + log.matches("FAIL [board=").count() == 1,
        "missing or conflicting boot verdict"
    );
    let verdict = report
        .lines()
        .find(|line| line.starts_with("PASS [board=") || line.starts_with("FAIL [board="))
        .context("missing or conflicting boot verdict")?;
    Ok((serial, verdict))
}

#[derive(Clone, Copy, PartialEq)]
enum Profile {
    Batch,
    Paired,
    Adjacent,
    PackedReplay,
}

fn measurements(log: &str, profile: Profile) -> Result<(Value, TimingKey)> {
    let serial = verified_serial(log)?;
    check_extra_work(serial, profile)?;
    segment_costs(serial, profile)
}

fn check_extra_work(serial: &str, profile: Profile) -> Result<()> {
    super::super::trace_equal_work::check(serial, false)?;
    ensure!(
        !serial.lines().any(|line| {
            line.starts_with("join-ticks ")
                || line.starts_with("retype-ticks ")
                || line.starts_with("direct-ipc-ticks ")
                || line.starts_with("trace-intervals")
                || line.starts_with("lab-calls ")
                || line.trim_start().starts_with("cycle-ticks")
        }),
        "additional diagnostic workload excluded from qualification"
    );
    let lab = serial.lines().filter(|line| {
        line.starts_with("[child-spawn-parent] lab ")
            || line.starts_with("[rt] lab ")
            || line.starts_with("[serial_pd] lab ")
    });
    if profile == Profile::PackedReplay {
        ensure!(
            lab.eq(["[child-spawn-parent] lab packed outcomes v1"]),
            "missing or conflicting packed outcome receipt"
        );
    } else {
        ensure!(
            lab.count() == 0,
            "experimental transport excluded from qualification"
        );
    }
    Ok(())
}

fn segment_costs(serial: &str, profile: Profile) -> Result<(Value, TimingKey)> {
    let adjacent = profile == Profile::Adjacent;
    let direct = if adjacent {
        super::super::live_peer_costs(serial, true)?
    } else {
        super::super::peer_costs(serial)?
    };
    let batch = super::super::batch_costs(serial)?;
    let row = if let Some(combined) =
        super::super::profile_costs(serial, profile != Profile::Batch, adjacent)?
    {
        json!({"publication":direct,"batch":batch,"combined":combined})
    } else {
        json!({"direct":direct,"batch":batch})
    };
    let key = [
        super::super::timing_rows(serial, "peer-ticks ")?,
        super::super::timing_rows(serial, "batch-ticks ")?,
    ];
    Ok((row, key))
}

// A wrapper, PID, path or different whitespace can change a log digest
// without changing any guest observations. Compare both full numeric
// sequences in generation order. Keep the file digest for provenance.
type TimingKey = [(Vec<u32>, Vec<u32>); 2];
type CaptureKey = (TimingKey, Vec<Vec<u32>>);

fn remember_capture(seen: &mut BTreeSet<CaptureKey>, key: TimingKey, serial: &str) -> Result<()> {
    // Compare only columns the image reports. Earlier images predate
    // IPC phases and the unpaired workload has no drain interval.
    let present = |tag: &str| serial.lines().any(|s| s.trim_start().starts_with(tag));
    let mut extra = Vec::new();
    if present("peer-ipc") {
        let (plain, traced) = super::super::timing_rows(serial, "peer-ipc ")?;
        extra.extend([plain, traced]);
    }
    if present("peer-drain") {
        extra.push(super::super::drain_ticks(serial, true)?);
    }
    if present("window-ticks") {
        // The traced window equals the drain by contract. Include both
        // here since uniqueness applies across boots, never within one.
        let (plain, traced) = super::super::timing_rows(serial, "window-ticks ")?;
        extra.extend([plain, traced]);
    }
    let current = (key, extra);
    require_fresh_columns(seen, &current)?;
    seen.insert(current);
    Ok(())
}

// Compare before insertion so a rejected capture never becomes a baseline.
// Compare complete ordered columns even when moved to another arm
// or between IPC, total duration, window and drain records.
fn require_fresh_columns(seen: &BTreeSet<CaptureKey>, key: &CaptureKey) -> Result<()> {
    ensure!(
        !seen.iter().any(|prior| prior.0 == key.0),
        "duplicate guest timing series"
    );
    fn columns((totals, extra): &CaptureKey) -> impl Iterator<Item = &Vec<u32>> {
        totals.iter().flat_map(|(a, b)| [a, b]).chain(extra)
    }
    for previous in seen {
        for column in columns(previous) {
            ensure!(
                !columns(key).any(|v| v == column),
                "reused guest timing column"
            );
        }
    }
    Ok(())
}

#[path = "trace_before.rs"]
mod before;
#[path = "trace_ceiling.rs"]
mod ceiling;
#[path = "trace_order.rs"]
mod order;
#[path = "trace_recurrence.rs"]
mod recurrence;
#[path = "trace_savings.rs"]
mod savings;

#[path = "trace_delivery.rs"]
mod delivery;

#[path = "trace_post.rs"]
mod post;

// With 100 samples at most one traced observation may reach 110% of
// control p99. Keep every crossing, including ties, in generation order.
// This diagnostic never changes the timings or the qualification verdict.
fn tail_crossings(key: &TimingKey) -> Value {
    let [(plain, traced), (control, batch)] = key;
    let mut report = json!({});
    for name in ["publication", "batch", "combined"] {
        let ticks = |a: u32, b: u32| match name {
            "publication" => a,
            "batch" => b,
            _ => a + b,
        };
        let mut base: Vec<_> = plain
            .iter()
            .zip(control)
            .map(|(&a, &b)| ticks(a, b))
            .collect();
        let p99 = *base.select_nth_unstable(98).1;
        let max_ticks = (u64::from(p99) * 11 - 1) / 10;
        let mut crossings = Vec::new();
        for (i, (&a, &b)) in traced.iter().zip(batch).enumerate() {
            let elapsed = u64::from(ticks(a, b));
            if elapsed > max_ticks {
                crossings.push(json!({"generation": i+1, "traced_first": i%2 == 0,
                    "excess_ticks":elapsed-max_ticks}));
            }
        }
        report[name] = json!({"max_ticks":max_ticks,
            "minimum_changes":crossings.len().saturating_sub(1), "crossings":crossings});
    }
    report
}

// Compare the same generation before sorting destroys the pairing.
// The fixed 25 ms boundary is descriptive, never a cost gate.
fn long_pairs(key: &TimingKey) -> Result<Value> {
    const TICKS: u32 = 62_500_000 / 40;
    let mut report = json!({"threshold_ticks": TICKS});
    for ((plain, traced), scope) in key.iter().zip(["direct", "batch"]) {
        ensure!(
            plain.len() == 100 && traced.len() == 100,
            "incomplete timing pairs"
        );
        let mut groups = [[0u32; 4]; 2];
        for (i, (&a, &b)) in plain.iter().zip(traced).enumerate() {
            let bin = usize::from(a >= TICKS) + 2 * usize::from(b >= TICKS);
            // Generation one starts with tracing enabled in both scopes.
            groups[i % 2][bin] += 1;
        }
        for ([neither, plain_only, traced_only, both], first) in
            groups.into_iter().zip(["traced_first", "plain_first"])
        {
            report[scope][first] = json!({"neither":neither, "plain_only":plain_only,
                "traced_only":traced_only, "both":both});
        }
    }
    Ok(report)
}

// Failure diagnostics are untrusted. Only report the specific deadline
// when the captured producer line and the launcher's verdict agree.
// Diagnostic replays still need to classify real deadline failures. Only
// apply launcher exclusions when accepting a fault as qualification evidence.
fn qualification_failure_serial<'a>(log: &'a str, failure: &str) -> Option<&'a str> {
    check_trace_environment(log).ok()?;
    failure_serial(log, failure)
}

fn failure_serial<'a>(log: &'a str, failure: &str) -> Option<&'a str> {
    reject_placement(log).ok()?;
    let (serial, verdict) = boot_sections(log).ok()?;
    if verdict != format!("FAIL [board=qemu_virt_aarch64]: {failure}")
        || !serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] FAIL"))
            .eq([failure])
    {
        return None;
    }
    Some(serial)
}

fn batch_timeout(log: &str) -> Option<(u32, bool, u64)> {
    const FAILURE: &str = "[child-spawn-parent] FAIL batch deadline";
    const PREFIX: &str = "batch overrun generation/traced/ticks ";
    let serial = failure_serial(log, FAILURE)?;
    let prefix = collector_prefix(serial, FAILURE).ok()?;
    if log.matches("batch overrun").count() != 1
        || log.contains("peer-expired")
        || log.contains("peer-cutoff")
        || log.contains("peer overrun")
    {
        return None;
    }
    let row = serial
        .lines()
        .take_while(|line| *line != FAILURE)
        .find_map(|line| line.strip_prefix(PREFIX))?;
    let mut fields = row.split(' ');
    let generation = fields.next()?.parse().ok()?;
    let traced = match fields.next()? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let ticks = fields.next()?.parse().ok()?;
    // The same failure message is used for zero-length intervals.
    // Do not describe a clock failure as crossing the deadline.
    (fields.next().is_none()
        && row == format!("{generation} {} {ticks}", u8::from(traced))
        && prefix.matches_generation(u64::from(generation))
        && ticks >= 62_500_000)
        .then_some((generation, traced, ticks))
}

#[cfg(test)]
fn drain_timeout(log: &str) -> Option<(u32, String)> {
    drain_failure(log).map(|(last, detail, _)| (last, detail))
}

// The first sampled boundary at or beyond the deadline localizes a
// delay. It does not identify which thread ran during that interval.
fn crossing(before: u64, wake: u64, resumed: u64) -> &'static str {
    const HZ: u64 = 62_500_000;
    if before >= HZ {
        "before_batch"
    } else if wake >= HZ {
        "before_signal"
    } else if resumed >= HZ {
        "signal"
    } else {
        "after_signal"
    }
}

const DRAIN_FAILURE: &str = "[child-spawn-parent] FAIL paired trace drain deadline";
const WINDOW_FAILURE: &str = "[child-spawn-parent] FAIL contiguous window deadline";
const DIRECT_FAILURE: &str = "[child-spawn-parent] FAIL peer deadline";

struct CollectorPrefix {
    before_failure: usize,
    total: usize,
}

impl CollectorPrefix {
    // The producer waits for the collector tail before advancing. Only
    // records from the failing generation may still be in flight.
    fn matches_generation(&self, generation: u64) -> bool {
        (1..=100).contains(&generation)
            && self.before_failure >= 2 * (generation as usize - 1)
            && self.total <= 2 * generation as usize
    }
}

fn collector_prefix(serial: &str, failure: &str) -> Result<CollectorPrefix> {
    use super::super::{batch_record, collector_records, peer_record};
    // Delivery may lag publication. Require an exact prefix of the normal
    // peer/batch stream, including any records arriving after the failure.
    let mut records = 0usize;
    let mut before_failure = None;
    for line in serial.lines() {
        if line == failure {
            before_failure = Some(records);
        }
        let Some((_, row)) = collector_records(line).next() else {
            continue;
        };
        let generation = records / 2 + 1;
        let expected = if records % 2 == 0 {
            peer_record(generation)
        } else {
            batch_record(generation)
        };
        ensure!(
            generation <= 100 && row == expected,
            "invalid collector prefix at generation {generation}"
        );
        records += 1;
    }
    Ok(CollectorPrefix {
        before_failure: before_failure.context("missing failure")?,
        total: records,
    })
}

// Paired publication never sends a notification during the direct call.
// Classify only the first sampled boundary past the deadline. Neither
// interval distinguishes execution from time waiting to be scheduled.
fn direct_failure(log: &str) -> Option<Value> {
    let serial = failure_serial(log, DIRECT_FAILURE)?;
    let prefix = collector_prefix(serial, DIRECT_FAILURE).ok()?;
    if log.matches("peer-phases").count() != 1
        || log.matches("peer overrun").count() != 1
        || ["peer-cutoff", "peer-expired", "batch overrun"]
            .iter()
            .any(|s| log.contains(s))
    {
        return None;
    }
    let mut lines = serial.lines().take_while(|s| *s != DIRECT_FAILURE);
    let row = lines.find_map(|s| s.strip_prefix("peer-phases "))?;
    let mut fields = row.split(' ');
    let generation = fields.next()?.parse::<u32>().ok()?;
    let mode = fields.next()?.parse::<u32>().ok()?;
    let ipc = fields.next()?.parse::<u64>().ok()?;
    let post = fields.next()?.parse::<u64>().ok()?;
    let elapsed = ipc.checked_add(post)?;
    if !prefix.matches_generation(u64::from(generation))
        || mode > 1
        || ipc == 0
        || elapsed < 62_500_000
        || row != format!("{generation} {mode} {ipc} {post} 0")
        || !lines.any(|s| {
            s == format!("peer overrun generation/traced/ticks {generation} {mode} {elapsed}")
        })
    {
        return None;
    }
    // A peer record can already be visible (including from the preceding
    // traced arm on odd generations), but this batch cannot have started.
    let prior = 2 * (generation as usize - 1);
    if prefix.total > prior + usize::from(mode == 1 || generation % 2 == 1) {
        return None;
    }
    Some(json!({"generation":generation,"traced":mode==1,"ipc":ipc,
        "validation_and_publish":post,"total":elapsed,
        "first_expired":if ipc >= 62_500_000 {"ipc_return"} else {"direct_end"}}))
}

fn drain_failure(log: &str) -> Option<(u32, String, Option<Value>)> {
    let serial = failure_serial(log, DRAIN_FAILURE)?;
    // Older launchers printed only the raw guest counters. If a breakdown
    // is present, it must be the launcher's and agree with every counter.
    let marker = "[xtask:test] trace drain failure";
    if log.contains(marker) {
        let row = drain_diagnostic(serial, DRAIN_FAILURE)?;
        let expected = format!("\n=====================\n\n{marker} {row}\nFAIL [board=");
        if log.matches(marker).count() != 1 || !log.contains(&expected) {
            return None;
        }
    }
    parse_drain_failure(log, serial, false)
}

// Live launches have a final serial capture and a separate launcher error.
// Never infer a timeout from a guest line alone or change the launch verdict.
pub(in crate::cmd_test) fn drain_diagnostic(serial: &str, error: &str) -> Option<Value> {
    if !matches!(error, DRAIN_FAILURE | WINDOW_FAILURE)
        || !serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] FAIL"))
            .eq([error])
        || serial.contains("PASS [board=")
        || serial.contains("FAIL [board=")
        || serial.contains("[xtask:test] trace drain failure")
    {
        return None;
    }
    if error == WINDOW_FAILURE {
        return window_diagnostic(serial);
    }
    parse_drain_failure(serial, serial, true)?.2
}

fn window_diagnostic(serial: &str) -> Option<Value> {
    if serial.matches("window-expired").count() != 1
        || [
            "peer-expired",
            "peer-cutoff",
            "peer overrun",
            "batch overrun",
        ]
        .iter()
        .any(|s| serial.contains(s))
    {
        return None;
    }
    let prefix = collector_prefix(serial, WINDOW_FAILURE).ok()?;
    let line = serial
        .split_once(WINDOW_FAILURE)?
        .0
        .lines()
        .last()?
        .strip_prefix("window-expired ")?;
    let [generation, traced, direct, batch, total]: [u64; 5] = line
        .split(' ')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let hz = 62_500_000;
    if line != format!("{generation} {traced} {direct} {batch} {total}")
        || !(1..=100).contains(&generation)
        || traced > 1
        || !(1..hz).contains(&direct)
        || batch == 0
        || total < hz
    {
        return None;
    }
    if traced == 1 {
        if !prefix.matches_generation(generation) {
            return None;
        }
    } else {
        // On odd generations the traced arm must already have drained.
        let expected = 2 * (generation as usize - 1 + generation as usize % 2);
        if prefix.before_failure != expected || prefix.total != expected {
            return None;
        }
    }
    let before = total.checked_sub(batch)?;
    let transition = before.checked_sub(direct)?;
    Some(
        json!({"generation":generation, "profile":"adjacent","traced":traced==1,
        "hz":hz, "finished":total,"batch_start":before,"overrun":total-hz,
        "first_expired_boundary":if before>=hz {"before_batch"} else {"batch_end"},
        "ticks":{"direct":direct,"transition":transition,"batch_with_drain":batch}}),
    )
}

fn parse_drain_failure(
    log: &str,
    serial: &str,
    diagnostic: bool,
) -> Option<(u32, String, Option<Value>)> {
    let prefix = collector_prefix(serial, DRAIN_FAILURE).ok()?;
    if [
        "batch overrun",
        "peer overrun",
        "peer-phases",
        "window-expired",
    ]
    .iter()
    .any(|marker| log.contains(marker))
    {
        return None;
    }
    let last = prefix.before_failure.div_ceil(2) as u32;
    // Historical failures did not include a breakdown. Never attribute
    // timings from a wrapper or a second, contradictory failure.
    if !log.contains("peer-expired") {
        return (!log.contains("peer-cutoff")).then_some((last, String::new(), None));
    }
    if log.matches("peer-expired").count() != 1 {
        return None;
    }
    let raw = serial
        .lines()
        .take_while(|l| *l != DRAIN_FAILURE)
        .find_map(|l| l.strip_prefix("peer-expired "))?;
    let [generation, direct, control, batch, total]: [u64; 5] = raw
        .split(' ')
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()
        .ok()?
        .try_into()
        .ok()?;
    let hz = 62_500_000;
    if raw != format!("{generation} {direct} {control} {batch} {total}")
        || !prefix.matches_generation(generation)
        || !(1..hz).contains(&direct)
        || !(1..hz).contains(&control)
        || batch == 0
        || total < hz
    {
        return None;
    }
    let before = total.checked_sub(batch)?;
    let other = before.checked_sub(direct)?.checked_sub(control)?;
    let mut detail = String::new();
    let mut breakdown = None;
    if log.contains("peer-cutoff") {
        if log.matches("peer-cutoff").count() != 1 {
            return None;
        }
        let prior = serial.split_once("peer-expired ")?.0;
        let fields = prior.lines().last()?.strip_prefix("peer-cutoff ")?;
        let [id, work, signal, yields, expired]: [u64; 5] = fields
            .split(' ')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()
            .ok()?
            .try_into()
            .ok()?;
        let wait = batch.checked_sub(work)?.checked_sub(signal)?;
        let resumed = total - wait;
        if fields != format!("{id} {work} {signal} {yields} {expired}")
            || id != generation
            || (expired != 0 && !(hz.max(resumed)..=total).contains(&expired))
            || (yields > 0 && resumed >= hz)
        {
            return None;
        }
        // With no expired poll the producer observed tail == head.
        // The collector issues both serial writes before releasing tail.
        // A real polling timeout can still have either line in flight.
        if expired == 0 {
            let (before, _) = prior.split_once("peer-cutoff ")?;
            if super::super::collector_records(before).count() != 2 * generation as usize {
                return None;
            }
        }
        let wake = resumed - signal;
        let mut fields = json!({
            "generation":generation, "first_expired_boundary":crossing(before, wake, resumed),
            "batch_start":before, "signal_start":wake, "signal_return":resumed,
            "finished":total, "overrun":total-hz, "yields":yields
        });
        if diagnostic {
            fields["hz"] = hz.into();
            fields["expired_poll"] = expired.into();
            fields["control_kind"] = if generation % 2 == 1 {
                "plain_direct"
            } else {
                "plain_batch"
            }
            .into();
            fields["ticks"] = json!({
                "direct":direct, "control":control, "transition":other,
                "batch_before_signal":work, "signal":signal, "after_signal":wait
            });
        }
        breakdown = Some(fields);
        detail = format!(", before_signal={work}, signal={signal}, after_signal={wait}, yields={yields}, expired_poll={expired}");
    }
    let kind = if generation % 2 == 1 {
        "plain_direct"
    } else {
        "plain_batch"
    };
    Some((last, format!(", generation={generation}, direct={direct}, {kind}={control}, transition={other}, before_batch={before}, batch_with_drain={batch}, total_ticks={total}{detail}"), breakdown))
}

use super::super::trace_image;
#[derive(Default, serde::Serialize)]
struct Launch {
    #[serde(skip)]
    costs: Option<[campaign::Miss; 3]>,
    #[serde(skip)]
    post: Option<Value>,
    #[serde(skip)]
    delivery: Option<Value>,
    #[serde(skip)]
    cutoff: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    direct_cutoff: Option<Value>,
    #[serde(skip)]
    summaries_match: Option<bool>,
    #[serde(skip)]
    ipc: Option<bounds::Bounds>,
    #[serde(skip)]
    long_pairs: Option<Value>,
    #[serde(skip)]
    order: Option<Value>,
    #[serde(skip)]
    tails: Option<recurrence::Tails>,
    #[serde(skip)]
    before: Option<Value>,
    #[serde(skip)]
    ceiling: Option<Value>,
    #[serde(skip)]
    direct_budget: Option<Value>,
    #[serde(skip)]
    minimum_generations: Option<Value>,
    #[serde(skip)]
    service_cut: Option<Value>,
    #[serde(skip)]
    crossings: Option<Value>,
    #[serde(skip)]
    savings: Option<Value>,
    boot: usize,
    priorities_verified: bool,
    refills_verified: bool,
    status_replies_verified: bool,
    idle_slot_verified: bool,
    log_sha256: Option<String>,
    images: Option<trace_image::Identity>,
}

// Match the launcher's canonical output verbatim. Parsing the JSON back
// would accept duplicate fields and can round floating-point measurements.
fn summaries_match(log: &str, row: &Value) -> bool {
    let Some((host, rest)) = log.split_once("=== Serial output ===\n") else {
        return false;
    };
    let timing = |line: &&str| {
        line.trim_start()
            .strip_prefix("[xtask:test] ")
            .is_some_and(|s| {
                ["peer timing", "batch timing", "paired timing"]
                    .iter()
                    .any(|tag| s.starts_with(tag))
            })
    };
    let mut records = host.lines().filter(timing);
    let direct = if row.get("combined").is_some() {
        "publication"
    } else {
        "direct"
    };
    for (tag, metric) in [("peer", direct), ("batch", "batch"), ("paired", "combined")] {
        if let Some(value) = row.get(metric) {
            let expected = format!("[xtask:test] {tag} timing {value}");
            if records.next() != Some(expected.as_str()) {
                return false;
            }
        }
    }
    records.next().is_none() && !rest.lines().any(|line| timing(&line))
}

#[test]
#[ignore = "reads two archived 30-boot pressure series"]
fn replay_direct_phases() -> Result<()> {
    let proof = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification");
    for (name, complete, attributed) in [("intervals", 24, 24), ("status-reply", 29, 0)] {
        let archive = proof.join(format!("dec25/trace-{name}/series"));
        let expected: Vec<Value> = serde_json::from_slice(&fs::read(
            proof.join(format!("dec26/trace-sporadic-irq/{name}.json")),
        )?)?;
        ensure!(expected.len() == BOOTS);
        let mut seen = BTreeSet::new();
        let temp = private_dir().tempdir()?;
        let mut counted = 0;
        for (i, record) in expected.iter().enumerate() {
            let n = i + 1;
            let rc = fs::read_to_string(archive.join(format!("{n}.rc")))?;
            let status = rc.trim().parse::<u32>()?;
            ensure!(status <= 1);
            let log = calls::read_boot_log(&archive, &n.to_string(), status)?;
            fs::write(temp.path().join(format!("{n}.log")), log)?;
            fs::write(temp.path().join(format!("{n}.rc")), rc)?;
            let mut launch = Launch::default();
            let row = read_capture(temp.path(), n, &mut seen, Profile::Paired, &mut launch);
            ensure!(record["boot"] == n && record["log_sha256"] == json!(launch.log_sha256));
            if status != 0 {
                ensure!(row.is_err() && launch.before.is_none() && record["ipc"].is_null());
                continue;
            }
            let row = row?;
            if let Some(phases) = launch.before {
                counted += 1;
                let rates = &phases["direct_rates"];
                let tail = &phases["direct_crossings"];
                ensure!(
                    rates == &record["ipc"]["direct_rates"]
                        && tail == &record["ipc"]["direct_crossings"]
                );
                ensure!(
                    row["publication"]["within_cost_target"]
                        == (rates["fails_rate"] == false && tail["fails_latency"] == false)
                );
            } else {
                ensure!(
                    record["ipc"].is_null()
                        && row["publication"].get("direct_components").is_none()
                );
            }
        }
        ensure!(seen.len() == complete && counted == attributed);
        println!("PHASES {name} complete={complete} attributed={counted}");
    }
    Ok(())
}

#[cfg(test)]
fn read_boot(
    dir: &Path,
    n: usize,
    seen: &mut BTreeSet<CaptureKey>,
    profile: Profile,
) -> Result<Value> {
    read_capture(dir, n, seen, profile, &mut Launch::default())
}

// These experiments retain the stock schedule. Keep their success, RX
// and fault binaries in the dedicated pilot readers only.
const GROUP_IMAGE: &str = "4fcf313d8a8169a5a0e5f58667276177d4ff85fe9de69de483fc8c2df09c13ae";
const GROUP_RX: &str = "98f1bd6e90996757fabe57673c19ee67a3926444317a1bac3758bc7cc6bbcc4d";
// Joint STATUS register loop and grouped collector, plus the new
// STATUS-only control linked on the same lab base.
const FRAME_CONTROL: &str = "09f89c4b843b36e01b79d3c00575b2267cefd32696186566f719d7b0abd98ab2";
const JOINT_PHASES: &str = "c68d65feb35c4832da46e0d09c0ccb85951c4a6d8d66e336cdd1fe78068fd147";
const FRAME_PHASES: &str = "36e3596abdebb26e33f2b26a7f4fe0e7c5c94750543353e07704f7bfef030522";
const FRAME_DEEP: &str = "7c6f4869109f2b1c302c8d2be1c7440f308add06336901ec4827a015fd3c90ee";
const FIVE_CONTROL: &str = "965914d2a8a509603daac9456fab5d3faf194762dee7123dbc2033bec00367fb";
const MIDCARRY_IMAGE: &str = "7bea2fb1b4d7887dd7d1d05e6cdbd7a33ef1dd9813b4b4da0eefcb9886642e58";
const MIDCARRY_RX: &str = "7febf3a759b3382dd767049e71bc96afeea12044dc8659f01b5561f1a7f92582";
const SHARED_CARRY_IMAGE: &str = "8d9b067fa873b29a633c6d64a360dcf60874b8a57a3d268019d81c512c08caac";
const SHARED_CARRY_RX: &str = "079290413e361d598cb8ab3b9207a52690bb8793d4a9d4fb68bbe90dbc4aec4d";
const MIDFIFO_IMAGE: &str = "8a4274e91c913654187661ad64fe9619b4ee7a5474999ef24721cd0bc0f86369";
const MIDFIFO_RX: &str = "aa96057b6c66b730c05127ca2c9a4c3ab025fda5070f8e784b98d41255f410ec";
const RQ20_IMAGE: &str = "6b49abf4fdb4c4f59718e74e62f4d351de0187483f276bb731bc551d7cbe35f8";
const RQ20_RX: &str = "8aae44be18af6a91a07c75992c97d6f250870462a43402bd81b92baf9e9fb0b8";
const SERIAL32_IMAGE: &str = "e90012883fd2a127f9c4954e9d94ce88b8246ddc061a029eacb4136ba010e15d";
const SERIAL32_RX: &str = "7a9a12a081a9432d4f1d582f8b397f8f51a9437cafbd243c5adfac0626cb5589";
const SERIAL17_IMAGE: &str = "6b77bbe932051a0e10d9ac09daea56431140b9d7877231ae6349be7a75e87e38";
const SERIAL17_RX: &str = "0eacf0352e3b8ab95843fdb54e86e0e9d4e80ba0ced896a70071bb33e7e633a0";
const FIFO15_IMAGE: &str = "6923ab69e6a830805b3e7017d89be54575b401e62ea5c069215a04d6680412cc";
const FIFO15_RX: &str = "5676f088472b5a264aeefc63e16bf7db8eae7711e676380333918d3d77df6e3c";
const FIFO3_IMAGE: &str = "f250f157aa84c3aacd51a770a5b3fd202fe1f97f2afbe4b4bd1c73827592dc10";
const FIFO3_RX: &str = "d5d3b8a3694ee8c3e271f57a2f861e531113ae47f90e611be85f4f6ef2efd6e0";
const FIFO28_IMAGE: &str = "71ca9532a40662d874a77c6d226cb5d765c68524c93de48538df01f13179ef52";
const FIFO28_RX: &str = "7f3dab613f967da92d752b06d7c90354dc8ecf4904259be9bd05d599795aa6dc";
const FIFOHALF_IMAGE: &str = "141c4711c0ba58dec89c408c5cc2446324482e8aaf25fba1995496f040077ede";
const FIFOHALF_RX: &str = "40c911efc5f09d91d8efdffec916a28b10ed493568e021154671721cb209d027";
const FIFO25_IMAGE: &str = "21b17be187dcb4a8f3810436242b6efbcdbb21bf57d7e50c7efd85ac98bd4d96";
const FIFO25_RX: &str = "8754afe31f8f59892c57d4a6423abebe5106e9c3a1fb8e29da380bcd94b13128";
const FIFO32_IMAGE: &str = "56355a00c8b51078eea3ecf78fe16b64576409ef5ad5b1fe575c8c4f33872756";
const FIFO32_RX: &str = "5cae89444da5cfad4c75a0a105806df7677bdca4422d927e41ddaca0d17219e9";
const ALL25_RX: &str = "5fc44ab853401e4827d6b4fd40977d8549a81aff7a1d0676c46bd3786ff8ad0a";
const ALL25_IMAGE: &str = "a8bd56ca956dfa32226e5947e6cdbca8285e7efc85c06e4552558fd11f69ede3";
const FRAME_MID_RX: &str = "d29cb7435c06a2f898d6560aa471b0a8d62d1041e4a45302894dcd9edc32d450";
const FRAME_MID_IMAGE: &str = "615f4f4dbb2029df01bb3de1e19a8336db9127b31774ed2e1e1990c9296745c7";
const FIVE_IMAGE: &str = "4ae9e76c85fafe219791e8bb26abdd70e904f91569928a3ad88097eed1af91fc";
const FIVE_RX: &str = "a662315ffdd513502dc312cfb9fef99b5adbf024950aeb29b9fca83ac4c35a41";
const HALF_RX: &str = "e023eab9f954281a792584ae230aa7aa6af421e9c7f0ac547d50a63f52ec75df";
const HALF_IMAGE: &str = "c2d9fa777b7add4cc54f511067bc2db1d1bcf6a3442c9b43f056198a93876a49";
const REQUESTER_HALF_IMAGE: &str =
    "ed1839355b2764aff78e61bd3b2d9f68bd3a40e9c4dc48cc260a39c7e32cb7bd";
const SEVEN_ABORTED: &str = "5eede5a519d2dbe32e739bbe105d3a7149c633ba5277f3b36789472ceed4e049";
const FIFO16_IMAGE: &str = "3841d05d57a4ad481a205287d7e37724ffb471633a4819e7e9aca225c279ad70";
const FIFO16_RX: &str = "d9f51e87a73958aa0521092eaf8df958175ba67971316f3915ea5be0f424a8fe";
const TRIO_IMAGE: &str = "0df33298734ddfa7c8a3a76e9c099027f6c50e04f1d1f96e9112bdacfb34b215";
const TRIO_CONTROL: &str = "051388ed1c54cb39f426bdb1ce0c1219d6f684e0b58031c95d64f97524ad6138";
const TRIO_RX: &str = "28b3316995c77e5ba12b7e1ff967d5fccf9c06ec7ea9515d8177636cabbeeb9c";
const FRAME_SERIAL20: &str = "a41038177c9921f48dadde809e3b30d64845e3b76ecfe9c024d4444e06ccc693";
const FRAME_SERIAL20_RX: &str = "c2ee816f1236790bd5cedd12c6921b9982059e8cc7fe701f02d30898749a336e";
const FRAME_GROUP: &str = "5dbb062d395a6df8842046f4b7dddab5ff905dd9c5a0b8b7f09a633557019341";
const FRAME_GROUP_RX: &str = "319d71422b9d53170b83ece188d9821a10e13a69d49dd2ab4b7186876831ede4";
const FRAME_GROUP_FAULT: &str = "b969536ca788fa18489ecf21d147cc370e42ff0f671e9c3b76c711f844812e11";
const FRAME_GROUP_DIRTY: &str = "f7a2d172e5d5d6aa95ad19bc241cbcb3cb2e4a67d1ea66a27c2a4b4259a28204";
const FOLD: &str = "2ba56003b6d5ed123ae5699eef2aef7183def43a282d155a4800afce81182134";
const FOLD_RX: &str = "b4cec46af721fc2322360512df508bbbcc0896d3d9561d3c992f121f0bf3bab0";
const FOLD_FAULT: &str = "de76ddc41aa01aa62c6f55b26ecebe0ffad6236fb763aab836e8fcf0e28e0c24";
const FOLD_DIRTY: &str = "f7c288638de162ede8ec8ae19faaa39a5fcdc220a4bbeaff4925fe3f9833047e";
const JOINED_IMAGE: &str = "df5f1ddd0b80cbeac84fe17e11b51c7f7294cdb09580cd27728849432dd8b762";
const JOINED_RX: &str = "721f5d1fae412d700bb3f28e1cd2e7d9722700f3eea985c74b567d00e76a4997";
const PREFIX_IMAGE: &str = "cafdd6f1c4d4329a06020e5cc392833686c5dc00f8f1dc1ff14fe9baf9a912ab";
const PREFIX_RX: &str = "b8efc69b4369b95406154f8b61d3cf9f580c008249645df7aff94205ecab1e1a";
const INLINE_IMAGE: &str = "8395c682f9e2f456a51c67654897bbb86b414bbb27e35aff4aae9b860539f7d8";
const INLINE_RX: &str = "f809eb3148bdfd1f765bfca6f35c09616a79dd195591c4b42b55da3978ee553e";
const FOUR_IMAGE: &str = "3e551dea3d3e8997b0ca1f11ec98d074f7fb9716c6d675e71da33cc1b578acec";
const FOUR_RX: &str = "b6778bcde3667eb342c9fe246a163edc390f17a7e15ca1ce9f46c220584427a8";
const LANES_IMAGE: &str = "1503de369c56423ff36165ee18150e5f9369f17189502b2cd14f2ad6c6e9214e";
const LANES_RX: &str = "d6b6704a05742fe0aa6e045f5a73105f2e36ac70b614155c9edf99d8e9467ea4";
const PAIR_TRIAL: &str = "c3d11f3d8ad70141925324e8664f414e89b80d32dec8268c3f18ba9abf3b75e1";
const PAIR_SCALAR: &str = "1a6d044ed69a2daa01323e119326788381b24aaa8bd9bbb271bafff2f35f72c8";
const PAIR_RX: &str = "268aecca22200bd4890e2a5155387b34c031276a80d408fe50441f38e6277715";
const PAIR_FAULT: &str = "1395992d62f63427d7d5166db738b6722041b802e4d441c248d6f02a9f077242";
const PAIR_DIRTY: &str = "14617f18e9f2ea7d7219e5355a721dd36cbf7ee0e43e7a8327dfef7f08bfcb76";
const PRIVATE_CODE_IMAGES: &[&str] = &[
    FIVE_CONTROL,
    FOLD,
    FOLD_RX,
    FOLD_FAULT,
    FOLD_DIRTY,
    FRAME_CONTROL,
    FRAME_GROUP,
    FRAME_GROUP_RX,
    FRAME_GROUP_FAULT,
    FRAME_GROUP_DIRTY,
    PAIR_TRIAL,
    PAIR_SCALAR,
    PAIR_RX,
    PAIR_FAULT,
    PAIR_DIRTY,
    LANES_IMAGE,
    LANES_RX,
    GROUP_IMAGE,
    GROUP_RX,
    JOINED_IMAGE,
    JOINED_RX,
    PREFIX_IMAGE,
    PREFIX_RX,
    INLINE_IMAGE,
    INLINE_RX,
    FOUR_IMAGE,
    FOUR_RX,
    // Earlier paired collector experiments with requester changes.
    "ae6c2fa5f50449cdaae9bec9d3b98ef527ba4ec0ae881d6bce4a3fa3bd9cd797",
    "4e3054d06a944f86f2e37b6eb855d5bcbd83698393dc366aa0f3054bee49305e",
    "8828ee076509dd841d3c67407fdfb8276aac954c960cffe437f33df57d744d41",
    "d430eb22a75cc1c587a7b39e5fb1dc831f5bb03296446b2d4363a7ba6e41d19a",
    // dec30/trace-repeat-status
    "09dcca2abd91cd2feae9fd0b1cac28811170cb66b9c2b18472750717b50d3185",
    "c3f6da4942c6509d974d6d8ada637b744c63a3af88d36abaa28c81e0785cfd95",
    "b3fb1f19d8abc5db45c973cf50949c3ee99b9ab78ba7e0a40cd33d36c05a652f",
    // dec31/trace-status-chain
    "9e8206c308e1807e3cd1e0a7d5c154df674ba5e7a92e6608da300646620618a2",
    "f4acddf2ae32b1ee7290a55b867108f8a719fb24be96b9ddf198c1cdddebf718",
    "07502c62f82f50e89807cec6a7194b8624c6343b06ed9b595e9add73a082c0d1",
    // dec31/trace-status-frame
    "570cf0291b76526a4f04897a973a90faf9eed5bc301239a388c4f09733ade20a",
    "10dab9b1597c7571bd01dab4dede414fc1e26af5a52f12adae2eb8e523ad9abe",
    "5fefbcac09d44bdc59d8e785ed9a7bb4cd5ed7aa216fb3a6c3254b11f1d9b8b2",
    "21215b3c7c9c9e73fe3f09439fb6571f3ee4916ed6baaafcbb31c815be707d81",
    // dec31/trace-status-frame/scalar
    "95c9014a1918f3e4ab5f5375e8241a656b1e1d8d931274be7c6817eff5834167",
    "df780a3e04a7b62198c46899cfe11d6023aace4305d4b4eb784697f190e19c8e",
    "562afc647bb8dcf8d1f5ea3330b754d8b0c123d5d93fdd94dd692c7b16c08760",
    "f03ba07a6074441535db1938de6ae4641a878df7ecf05a7a138817c5359069d7",
];
// Known private schedules. Even a rewritten stock binding line must
// not admit these images into a normal series. Offline pilot replay
// checks the exact alternative schedule and image independently.
const GROUP37_IMAGE: &str = "49c1ece5bbd94e9b5fe96a14136472980166e44f571807064eb12b883e634649";
const GROUP37_RX: &str = "56ba221a2ab685045307378819376c870b41954c0190462158ebdc110e86ef8e";
const SERIAL37_IMAGE: &str = "ae417ff6ef9c6a817b271d42256e94a2730b14771092351e9146382989009e3d";
const SERIAL37_RX: &str = "efc6dd2c8226f6e29bb59cff45272fc37aea271ef5e6930d195b311a21ae66f3";
const ASYMMETRIC_IMAGE: &str = "4c083c9b858df8336d110998d0049f2ed7c0e4d75ecbb31e6746a16a748a5979";
const SERIAL10_IMAGE: &str = "2c0f46c0fb3b8211e01c32fb44fff6c99d65084cc308b56f5cd81c6a4bad4c67";
const SERIAL10_RX: &str = "978bdddb1e7d1fb165ceb9364e08d01758f046fcb660b6ae6dc884a8a9f81f91";
const SERIAL10_EDGES: &str = "32e57a86be3e9bd4b8c40cf193d93ec5b6275129f3d09b46503cabbd225d7413";
const RATIO_IMAGE: &str = "914d1ee4fe1a68367bfd21ed17cde97c1ddb1ec0b5c9383dfd91a07ad99f6bc6";
const RATIO_RX: &str = "3d314d9de265ae40611da1ca19f10536728b2e446efbf19070438adf96527ce1";
const RATIO_EDGES: &str = "d4f3039cafb7c11d9e8661db269d48bb04106d5fce278886301d53075f3ed6db";
const UNBLOCK_RX: &str = "720251226beb12c415035b8406cdf683816f300d4efc34929a7f0d10bef57299";
const UNBLOCK_IMAGE: &str = "2e91e0f7426b3b60418b45335dc378eb3d58f7d0a9105701f70393ea91d06c9f";
const SERIAL20_IMAGE: &str = "780c3c8634244e1842fd6e09d382223f47ee029bb48ea7e90b7e793644872c25";
const SERIAL20_RX: &str = "10d3e600e2c2231fc7405c72284935f3071f8a86e1bb20ae095f170ae4673a6f";
const QUEUE_EDGES: &str = "f876cc1780eff3e2eb41475be8ff713beb4659410a499cd0b37eb2a4b0e174ab";
const STATUS_EDGES: &str = "c5176bbce3c0f8dbef672a6a2fffc97ca542184906ae7c7b7f2b07f9ff06ebb5";
const SERIAL20_PHASES: &str = "d81abe96c06070827ce4cd1c31c87bffdeac3c8b9946352a0ee9ca6627b3e7bf";
const DEEP_PHASES: &str = "274cb4ab9fdc021ca075fa20da99495189473656d16d936932bd906fda5833b8";
const DEEP_GROUP_PHASES: &str = "520f427d16474f142202e605e81c6d3e907e95dc5e8b430f8b01512ce1293a3a";
const DEEP_GROUP_IMAGE: &str = "ec437b9c4a2dd17cabfd99a956c5eb84c0c1a557efeccdea9bab625debcb8905";
const DEEP_GROUP_RX: &str = "844244b3a6d48c2c94eddc997dbbd79ce4dc0164a3359461b1cb923befffad92";
const DEEP_CONTROL_IMAGE: &str = "bc3ebff04e824bb5125a90add5081cff794e1b36b0e032d33035f488be5af4a4";
const ASYMMETRIC_RX: &str = "7e8546a0b33c9a7254bf08d6cbe1b06c7aa7e09aad98ef0199986eed2baf47c9";
const ASYMMETRIC_SPANS: &str = "65890b9f7850da5e6460394690a004446d9e4668d23b4fe38829b44b88acfb27";
const OFFSET_IMAGE: &str = "63f07a3a4e220ac7b0f81c63ff602941b92136b4e0c9dbb79f90b55a775af0e1";
const OFFSET_RX: &str = "b14abb684d4a462c90bf14ffd75248d1b324ac4828b3c4b1ab050b50399ab957";
const LONG_SERIAL_IMAGE: &str = "b2605758988bf06bcd9f32384ba7101ac296a397f477d31ef5e1dc18299266ef";
const LONG_SERIAL_RX: &str = "1c081e2efdf10548ebd7e11e20e9f7bab2787e7bb5b910ef69a3a03dc70580ea";
const SHORT_CONTROL_IMAGE: &str =
    "8cd9bce7253537794ac830334c592abc17f1e8b58940ddb9876dc11fada0aff5";

// Pin auxiliary builds too, even when a qualification transcript is relabelled.
const REG_IMAGE: &str = "01ab9ec6ed5890b8d8074feec7a82f7fde5cc3dcd60fa78778ca120580d2346b";
const REG_REFUSED: &str = "bee532b820c836714ed17c6eb463c8419f7503a646f47bcd6daf704f1ae46fd0";
const REG_RX: &str = "4fe79dbfc66bcca092d321727da4d19bd6f1daca3eecd367b1642f177fe7a28a";
const REG_INITIAL: &str = "9a71dffd53c6c54e4ececd45b137098446ad1faea868c514a0fadd8f8ed81d24";
const REG_FAULT: &str = "e282f618ec14a3e5e1f1fe5599d6e3ff64850d063135ff208f3d939fdbf80497";
const PRIVATE_AUXILIARY: &[(&str, &str, &str)] = &[
    ("batch-register", "rx", REG_RX),
    ("midfifo", "rx", MIDFIFO_RX),
    ("midcarry", "rx", MIDCARRY_RX),
    ("midcarry/shared", "rx", SHARED_CARRY_RX),
    ("rq20", "rx", RQ20_RX),
    ("serial32", "rx", SERIAL32_RX),
    ("serial17", "rx", SERIAL17_RX),
    ("fifo3", "rx", FIFO3_RX),
    ("fifo15", "rx", FIFO15_RX),
    ("fifohalf", "rx", FIFOHALF_RX),
    ("fifo28", "rx", FIFO28_RX),
    ("fifo25", "rx", FIFO25_RX),
    ("fifo32", "rx", FIFO32_RX),
    ("all25", "rx", ALL25_RX),
    ("frame-mid", "rx", FRAME_MID_RX),
    ("frame-five", "rx", FIVE_RX),
    ("trio", "rx", TRIO_RX),
    ("fifo16", "rx", FIFO16_RX),
    ("serial-half", "rx", HALF_RX),
    ("frame-period", "rx", FRAME_SERIAL20_RX),
    ("frame-phases", "joint-1", JOINT_PHASES),
    ("frame-phases", "frame-1", FRAME_PHASES),
    ("group37", "rx", GROUP37_RX),
    ("serial37", "rx", SERIAL37_RX),
    ("asymmetric", "rx", ASYMMETRIC_RX),
    ("asymmetric", "spans-1", ASYMMETRIC_SPANS),
    ("long-serial", "rx", LONG_SERIAL_RX),
    ("offset", "rx", OFFSET_RX),
    ("deep-group", "rx", DEEP_GROUP_RX),
    ("serial20", "rx", SERIAL20_RX),
    ("unblock", "rx", UNBLOCK_RX),
    ("refill-pair", "rx", RATIO_RX),
    ("serial10", "rx", SERIAL10_RX),
    ("serial10", "edge1", SERIAL10_EDGES),
    ("refill-pair", "edge1", RATIO_EDGES),
    ("serial20", "spans-1", SERIAL20_PHASES),
    ("status-edges", "edge1", STATUS_EDGES),
    ("queue-edges", "edge1", QUEUE_EDGES),
    ("deep-phases", "deep-1", DEEP_PHASES),
    ("deep-phases", "deepgroup-1", DEEP_GROUP_PHASES),
];

// Schedule text is not an image identity. Cover earlier builds of the same
// profile too. Each tuple points to a real capture exercised below.
#[rustfmt::skip]
const PRIVATE_SCHEDULES: &[(&str, &str, &str)] = &[
    ("midfifo", "midfifo", MIDFIFO_IMAGE),
    ("midcarry", "midcarry", MIDCARRY_IMAGE),
    ("midcarry/shared", "midcarry", SHARED_CARRY_IMAGE),
    ("rq20", "rq20", RQ20_IMAGE),
    ("serial32", "serial32", SERIAL32_IMAGE),
    ("serial17", "serial17", SERIAL17_IMAGE),
    ("fifo3", "fifo3", FIFO3_IMAGE),
    ("fifo15", "fifo15", FIFO15_IMAGE),
    ("fifohalf", "fifohalf", FIFOHALF_IMAGE),
    ("fifo28", "fifo28", FIFO28_IMAGE),
    ("fifo25", "fifo25", FIFO25_IMAGE),
    ("fifo32", "fifo32", FIFO32_IMAGE),
    ("all25", "all25", ALL25_IMAGE),
    ("frame-mid", "mid", FRAME_MID_IMAGE),
    ("frame-five", "five", FIVE_IMAGE),
    ("trio", "five", TRIO_CONTROL),
    ("trio", "trio", TRIO_IMAGE),
    ("fifo16", "fifo16", FIFO16_IMAGE),
    ("serial-half", "half", HALF_IMAGE),
    ("requester-half", "rqhalf", REQUESTER_HALF_IMAGE),
    ("batch-register", "regbatch", REG_IMAGE),
    ("frame-period", "deepgroup", FRAME_DEEP),
    ("frame-period", "serial20", FRAME_SERIAL20),
    ("group37", "group37", GROUP37_IMAGE),
    ("serial37", "serial37", SERIAL37_IMAGE),
    ("offset", "offset", OFFSET_IMAGE),
    ("long-serial", "longserial", LONG_SERIAL_IMAGE),
    ("long-serial", "shortpair", SHORT_CONTROL_IMAGE),
    ("asymmetric", "asym", ASYMMETRIC_IMAGE),
    ("asymmetric", "deep", DEEP_CONTROL_IMAGE),
    ("deep-group", "deepgroup", DEEP_GROUP_IMAGE),
    ("serial20", "serial20", SERIAL20_IMAGE),
    ("unblock", "unblock", UNBLOCK_IMAGE),
    ("refill-pair", "ratio", RATIO_IMAGE),
    ("serial10", "serial10", SERIAL10_IMAGE),
    ("short-pair", "shortpair", "3837879c3f89abc8ccd85913f5cf643d74c91c959315083730571d306d2820be"),
    ("short-refill", "short8", "82db464c55232b1d8b4288e87e68de58e3a12e95aff7299da70bc8d24146576d"),
    ("short-refill", "dual8", "079e0986fafd4ea9fb2a120007232abf31f9f49671fb7f733c552addf24217d0"),
    ("deep-irq", "deep", "55f710a71d9fbc9ec061c93f749a9ce44f811b5dc524d91fb34df7f32d47b26a"),
    ("deep-irq", "deepirq", "c5b2bf3f10a3c5ffa42a779370a3f281f2d77e564bc3b5a7fe04e0f1d8bd74f0"),
    ("request-depth", "deep", "63b1980098ed644ae1e35a00cf635a32e3fee783841a476f930646435aa77900"),
    ("request-depth", "req100", "7248b41181533ee3a8cc0c5a0d439f4e8911f35deff789e0daed809e33549970"),
    ("deep-sporadic", "sporadic", "1568498833ba350d412f54c4ea82f79c701bc2d533a3f5dafca104c744babed1"),
    ("endpoint-share", "sender", "731468f66b8e1447fe711c779567b85361f2d83391a44747c3d0f0b1eb96f405"),
    ("endpoint-share", "server", "1417fd8130ca69a39d409a6d19727ebc6b52997eb79b6ffedc4de9af2f15fd2d"),
    ("serial-period", "serialonly", "5ec3361048246d93070f2dc4034e603149474d771c1c1ced223eeaa94f65b97f"),
    ("dual-period", "tandem", "916bf467f58fc5e850a2d566304fa0a167f9160abf296af0e744373401d39592"),
];

fn read_capture(
    dir: &Path,
    n: usize,
    seen: &mut BTreeSet<CaptureKey>,
    profile: Profile,
    launch: &mut Launch,
) -> Result<Value> {
    let status = fs::read_to_string(dir.join(format!("{n}.rc")))?;
    let path = dir.join(format!("{n}.log"));
    let mut log = String::new();
    use std::io::Read;
    File::open(&path)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut log)?;
    ensure!(log.len() <= 8 * 1024 * 1024, "oversize test log");
    let hash = format!("{:x}", Sha256::digest(log.as_bytes()));
    launch.log_sha256 = Some(hash.clone());
    launch.images = trace_image::parse(&log);
    ensure!(
        !PRIVATE_CODE_IMAGES.iter().any(|image| log.contains(image)),
        "private code image excluded, log_sha256={hash}"
    );
    ensure!(
        !log.contains(SEVEN_ABORTED)
            && !log.contains(REG_REFUSED)
            && !log.contains(REG_INITIAL)
            && !log.contains(REG_FAULT)
            && !log.contains("lab compact batch parity")
            && !PRIVATE_SCHEDULES
                .iter()
                .any(|&(_, _, digest)| log.contains(digest))
            && !PRIVATE_AUXILIARY
                .iter()
                .any(|&(_, _, digest)| log.contains(digest)),
        "private period image excluded, log_sha256={hash}"
    );
    ensure!(
        !ring_capture(&log),
        "diagnostic serial capture excluded, log_sha256={hash}"
    );
    if status.trim() != "0" {
        if profile == Profile::Paired {
            if let Some(detail) = direct_failure(&log) {
                launch.direct_cutoff = Some(detail.clone());
                bail!("serial direct deadline {detail}, log_sha256={hash}");
            }
        }
        if let Some((generation, traced, ticks)) = batch_timeout(&log) {
            bail!("serial batch deadline, generation={generation}, traced={traced}, ticks={ticks}, log_sha256={hash}");
        }
        if let Some((last, detail, cutoff)) = drain_failure(&log) {
            launch.cutoff = cutoff;
            bail!(
                "paired trace drain deadline, peer lines before failure={last}{detail}, log_sha256={hash}"
            );
        }
        for failure in [
            DRAIN_FAILURE,
            DIRECT_FAILURE,
            "[child-spawn-parent] FAIL batch deadline",
        ] {
            if let Some(serial) = failure_serial(&log, failure) {
                if let Err(err) = collector_prefix(serial, failure) {
                    bail!("{err}, log_sha256={hash}");
                }
            }
        }
        bail!("test process failed, log_sha256={hash}");
    }
    let (mut row, key) = measurements(&log, profile)?;
    launch.summaries_match = Some(summaries_match(&log, &row));
    // Preserve measurements from historical logs but never qualify a
    // series without the post-bind record inside every serial stream.
    let serial = verified_serial(&log)?;
    row["pressure_verified"] = super::super::check_fixed_pressure(
        serial,
        matches!(profile, Profile::Paired | Profile::Adjacent),
    )
    .is_ok()
    .into();
    row["authority_verified"] = super::super::check_child_authority(serial, false)
        .is_ok()
        .into();
    row["schedule_verified"] = super::super::trace_schedule(serial).is_ok().into();
    launch.priorities_verified = super::super::live_trace_schedule(serial).is_ok();
    launch.refills_verified = super::super::verify_trace_refills(serial).is_ok();
    launch.status_replies_verified = super::super::verify_status_receipt(serial).is_ok();
    launch.idle_slot_verified = super::super::verify_idle_slot(serial, true).is_ok();
    let ipc = if matches!(profile, Profile::Paired | Profile::Adjacent) {
        bounds::estimate(&row["publication"], &key[0].1)?
    } else {
        None
    };
    let pairs = (profile == Profile::Paired)
        .then(|| long_pairs(&key))
        .transpose()?;
    let crossings = pairs.as_ref().map(|_| tail_crossings(&key));
    let delivery = if profile == Profile::Paired {
        Some(delivery::breakdown(serial, &key)?)
    } else {
        None
    };
    let savings = crossings
        .as_ref()
        .map(|limits| savings::report(&key, limits));
    let (post, before, ceiling, direct_budget, minimum_generations, service_cut) =
        if profile == Profile::Paired && row["publication"].get("direct_components").is_some() {
            let (plain, ipc) = super::super::timing_rows(serial, "peer-ipc ")?;
            let mut phases = before::report(&plain, &ipc);
            phases["direct_rates"] = before::direct_rates(&key[0].0, &key[0].1, &ipc)?;
            phases["direct_crossings"] = before::direct_crossings(&key[0].0, &key[0].1, &ipc)?;
            (
                Some(post::report(&key, &ipc)),
                Some(phases),
                Some(ceiling::report(&key, &ipc)),
                Some(post::direct_budget(&key[0], &ipc)?),
                Some(post::minimum_generations(&key, &ipc)),
                Some(post::service_cut(&key, &ipc)?),
            )
        } else {
            (None, None, None, None, None, None)
        };
    let order = pairs.as_ref().map(|_| order::report(&key));
    let tails = pairs.as_ref().map(|_| recurrence::collect(&key));
    let costs = (profile == Profile::Paired)
        .then(|| campaign::classify(&key, &row))
        .transpose()?;
    remember_capture(seen, key, serial)?;
    launch.costs = costs;
    launch.tails = tails;
    launch.post = post;
    launch.delivery = delivery;
    launch.crossings = crossings;
    launch.savings = savings;
    launch.long_pairs = pairs;
    launch.order = order;
    launch.before = before;
    launch.ceiling = ceiling;
    launch.direct_budget = direct_budget;
    launch.minimum_generations = minimum_generations;
    launch.service_cut = service_cut;
    launch.ipc = ipc;
    row["boot"] = n.into();
    row["functional"] = true.into();
    row["log_sha256"] = hash.into();
    Ok(row)
}

pub(super) fn test(run: &Run) -> Result<Value> {
    let profile = match std::env::var_os("AOS_TRACE_PAIRED") {
        None => Profile::Batch,
        Some(v) if v == "1" => Profile::Paired,
        Some(v) if v == "adjacent" => Profile::Adjacent,
        Some(v) if v == "packed-replay" => Profile::PackedReplay,
        _ => bail!("unknown trace series profile"),
    };
    let paired = profile != Profile::Batch;
    let target = match profile {
        Profile::Paired => "test-trace-paired",
        Profile::Batch => "test-trace-batch",
        Profile::Adjacent => "test-trace-adjacent",
        Profile::PackedReplay => "packed-outcomes-lab",
    };
    // Explicit replay is for offline measurement only. Do not label it a fresh run.
    let replay = std::env::var_os("AOS_TRACE_REPLAY").map(PathBuf::from);
    ensure!(
        profile != Profile::PackedReplay || replay.is_some(),
        "packed outcome analysis requires archived boots"
    );
    let dir = replay.as_deref().unwrap_or(&run.dir);
    let mut seen = BTreeSet::new();
    let mut samples = Vec::new();
    let mut authority = Vec::new();
    let mut launches = Vec::new();
    for n in 1..=BOOTS {
        if replay.is_none() {
            let status = run.step(
                &n.to_string(),
                Command::new("make").args([target, "QEMU_TEST_TIMEOUT=240"]),
                480,
            );
            fs::write(
                dir.join(format!("{n}.rc")),
                if status.is_ok() { "0\n" } else { "1\n" },
            )?;
        }
        let mut receipt = Launch {
            boot: n,
            ..Default::default()
        };
        let mut row = read_capture(dir, n, &mut seen, profile, &mut receipt)
            .unwrap_or_else(|e| json!({"boot":n,"functional":false,"error":format!("{e:#}")}));
        launches.push(receipt);
        // Keep archived timing reports byte-compatible. Bind the separate
        // authority verdict to the same bounded read and log digest.
        let verified = row
            .as_object_mut()
            .context("non-object boot result")?
            .remove("authority_verified")
            == Some(Value::Bool(true));
        let pressure = row
            .as_object_mut()
            .context("non-object boot result")?
            .remove("pressure_verified")
            == Some(Value::Bool(true));
        authority.push(json!({"boot":n, "log_sha256":row["log_sha256"], "verified":verified, "pressure":pressure}));
        run.event(row.clone())?;
        samples.push(row);
    }
    fs::write(
        run.dir.join("authority.json"),
        serde_json::to_vec_pretty(&authority)?,
    )?;
    let summaries: Vec<_> = launches
        .iter()
        .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"matched":l.summaries_match}))
        .collect();
    fs::write(
        run.dir.join("summaries.json"),
        serde_json::to_vec_pretty(&summaries)?,
    )?;
    let require_ranks = matches!(profile, Profile::Paired | Profile::Adjacent);
    if profile == Profile::Paired {
        fs::write(
            run.dir.join("costs.json"),
            serde_json::to_vec_pretty(&campaign::report(&launches))?,
        )?;
        fs::write(
            run.dir.join("recurrence.json"),
            serde_json::to_vec_pretty(&recurrence::report(&launches))?,
        )?;
        fs::write(
            run.dir.join("delivery.json"),
            serde_json::to_vec_pretty(&delivery::report(&launches))?,
        )?;
        let cutoffs: Vec<_> = launches
            .iter()
            .filter_map(|l| {
                l.cutoff.as_ref().map(|cutoff| {
                    json!({
                        "boot":l.boot, "log_sha256":l.log_sha256, "ticks":cutoff
                    })
                })
            })
            .collect();
        fs::write(
            run.dir.join("cutoffs.json"),
            serde_json::to_vec_pretty(&json!({"hz":62500000, "failures_with_breakdown":cutoffs}))?,
        )?;
        let rows: Vec<_> = launches
            .iter()
            .map(|l| {
                json!({
                    "boot":l.boot, "log_sha256":l.log_sha256, "pairs":l.long_pairs
                })
            })
            .collect();
        fs::write(
            run.dir.join("long-pairs.json"),
            serde_json::to_vec_pretty(&rows)?,
        )?;
        let orders: Vec<_> = launches
            .iter()
            .map(|l| {
                json!({
                    "boot":l.boot, "log_sha256":l.log_sha256, "order":l.order
                })
            })
            .collect();
        fs::write(
            run.dir.join("order.json"),
            serde_json::to_vec_pretty(&orders)?,
        )?;
        let before: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"ipc":l.before}))
            .collect();
        fs::write(
            run.dir.join("before-publication.json"),
            serde_json::to_vec_pretty(&before)?,
        )?;
        let budgets: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"direct_budget":l.direct_budget}))
            .collect();
        fs::write(
            run.dir.join("direct-budget.json"),
            serde_json::to_vec_pretty(&budgets)?,
        )?;
        let cuts: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"service_cut":l.service_cut}))
            .collect();
        fs::write(
            run.dir.join("service-cut.json"),
            serde_json::to_vec_pretty(&cuts)?,
        )?;
        let changes: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"minimum_generations":l.minimum_generations}))
            .collect();
        fs::write(
            run.dir.join("minimum-generations.json"),
            serde_json::to_vec_pretty(&changes)?,
        )?;
        let ceilings: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"ceiling":l.ceiling}))
            .collect();
        fs::write(
            run.dir.join("ipc-ceiling.json"),
            serde_json::to_vec_pretty(&ceilings)?,
        )?;
        let post: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot,"log_sha256":l.log_sha256,"post_return":l.post}))
            .collect();
        fs::write(
            run.dir.join("post-return.json"),
            serde_json::to_vec_pretty(&post)?,
        )?;
        let savings: Vec<_> = launches
            .iter()
            .map(|l| json!({"boot":l.boot, "log_sha256":l.log_sha256, "minimum_ticks":l.savings}))
            .collect();
        fs::write(
            run.dir.join("savings.json"),
            serde_json::to_vec_pretty(&savings)?,
        )?;
        let tails: Vec<_> = launches
            .iter()
            .map(|l| {
                json!({
                    "boot":l.boot, "log_sha256":l.log_sha256, "scopes":l.crossings
                })
            })
            .collect();
        fs::write(
            run.dir.join("tails.json"),
            serde_json::to_vec_pretty(&tails)?,
        )?;
    }
    if require_ranks {
        fs::write(
            run.dir.join("ipc.json"),
            serde_json::to_vec_pretty(&bounds::report(&launches))?,
        )?;
    }
    let pass = |key: &str| {
        samples
            .iter()
            .filter(|s| s[key]["within_cost_target"] == true)
            .count()
    };
    let functional = samples.iter().filter(|s| s["functional"] == true).count();
    let scheduled = samples
        .iter()
        .filter(|s| s["schedule_verified"] == true)
        .count();
    let mut summary = json!({"replay":replay.is_some(),"functional":functional,"boots":BOOTS,
        "schedule_verified":scheduled,
        "target":target,"batch_pass":pass("batch"),"samples":samples});
    if profile == Profile::PackedReplay {
        summary["experimental"] = true.into();
    }
    let primary = if paired { "publication" } else { "direct" };
    summary[format!("{primary}_pass")] = pass(primary).into();
    if paired {
        summary["combined_pass"] = pass("combined").into();
    }
    let windows = samples
        .iter()
        .filter(|s| s["combined"]["window"]["within_cost_target"] == true)
        .count();
    if profile == Profile::Adjacent {
        summary["window_pass"] = windows.into();
    }
    fs::write(
        run.dir.join("timings.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    let consistent = trace_image::homogeneous(
        &launches
            .iter()
            .map(|l| l.images.clone())
            .collect::<Vec<_>>(),
        BOOTS,
    );
    fs::write(
        run.dir.join("images.json"),
        serde_json::to_vec_pretty(&json!({"consistent":consistent,"boots":launches}))?,
    )?;
    ensure!(
        functional == BOOTS,
        "incomplete functional series, see timings.json"
    );
    ensure!(
        launches
            .iter()
            .all(|launch| launch.summaries_match == Some(true)),
        "missing or inconsistent launcher timing summaries, see summaries.json"
    );
    ensure!(
        scheduled == BOOTS,
        "unverified pressure scheduling profile, see timings.json"
    );
    ensure!(
        consistent,
        "missing or inconsistent trace launch images, see images.json"
    );
    ensure!(
        launches.iter().all(|launch| launch.priorities_verified),
        "unverified trace priorities, see images.json"
    );
    ensure!(
        launches.iter().all(|launch| launch.refills_verified),
        "unverified pressure refills, see images.json"
    );
    ensure!(
        launches.iter().all(|launch| launch.status_replies_verified),
        "unverified serial status replies, see images.json"
    );
    if require_ranks {
        ensure!(
            launches.iter().all(|launch| launch.idle_slot_verified),
            "unverified idle serial slot, see images.json"
        );
        bounds::require_complete(&launches)?;
    }
    // Missing authority or pressure evidence invalidates a cost comparison.
    // Keep the timing reports for diagnosis, but surface this failure first.
    ensure!(
        authority
            .iter()
            .all(|row| row["verified"] == true && row["pressure"] == true),
        "unverified child authority or pressure, see authority.json"
    );
    ensure!(
        pass(primary) == BOOTS
            && pass("batch") == BOOTS
            && (!paired || pass("combined") == BOOTS)
            && (profile != Profile::Adjacent || windows == BOOTS),
        "M3 cost exceeded, see timings.json"
    );
    Ok(summary)
}

#[cfg(test)]
#[path = "trace_calls.rs"]
mod calls;
#[cfg(test)]
#[path = "trace_early.rs"]
mod early;

#[cfg(test)]
#[path = "trace_register_fields.rs"]
mod register_fields;

#[cfg(test)]
pub(super) fn period_dir(suite: &str) -> PathBuf {
    let day = if matches!(
        suite,
        "rq20" | "fifo25" | "fifo32" | "fifohalf" | "fifo3" | "fifo15" | "fifo28"
    ) {
        "jan02"
    } else if matches!(
        suite,
        "frame-period"
            | "frame-mid"
            | "all25"
            | "serial17"
            | "serial32"
            | "midfifo"
            | "midcarry"
            | "midcarry/shared"
            | "frame-five"
            | "trio"
            | "fifo16"
            | "serial-half"
            | "requester-half"
            | "batch-register"
    ) {
        "jan01"
    } else {
        "dec31"
    };
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../docs/qualification/{day}/trace-{suite}"))
}
#[cfg(test)]
mod tests {
    #[test]
    fn stock_schedule_does_not_authorize_private_code() -> Result<()> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification");
        let tmp = private_dir().tempdir()?;
        let mut identities = BTreeSet::new();
        for (dir, roles) in [
            ("jan01/trace-fold", &["fold-1", "rx", "fault", "dirty"][..]),
            ("jan01/trace-frame-five", &["framegroup-1"]),
            ("dec30/trace-repeat-status", &["trial-1", "rx", "fault"][..]),
            ("dec31/trace-status-chain", &["trial-1", "rx", "fault"]),
            (
                "dec31/trace-status-frame",
                &["trial-1", "rx", "fault", "dirty"],
            ),
            (
                "dec31/trace-status-frame/scalar",
                &["trial-1", "rx", "fault", "dirty"],
            ),
            (
                "dec31/trace-pair-words",
                &["trial-1", "scalar-1", "rx", "fault", "dirty"],
            ),
            ("dec31/trace-lanes", &["lanes-1", "rx"]),
            ("dec28/trace-twin", &["twin-1", "rx"]),
            ("dec28/trace-both-ends", &["ends-1", "rx"]),
            ("dec31/trace-group", &["group-1", "rx"]),
            (
                "dec31/trace-frame-group",
                &["frame-1", "framegroup-1", "rx", "fault", "dirty"],
            ),
            ("dec31/trace-joined", &["joined-1", "rx"]),
            ("dec31/trace-prefix", &["prefix-1", "rx"]),
            ("dec31/trace-inline", &["inline-1", "rx"]),
            ("dec31/trace-four", &["four-1", "rx"]),
        ] {
            for &name in roles {
                let rc = if matches!(name, "fault" | "dirty") {
                    2
                } else {
                    0
                };
                let raw = calls::read_boot_log(&base.join(dir).join("paired"), name, rc)?;
                let image = trace_image::parse(&raw).context("private launch")?;
                ensure!(identities.insert(image.image_digest().to_owned()));
                if name.ends_with("-1") {
                    let serial = verified_serial(&raw)?;
                    crate::cmd_test::live_trace_schedule(serial)?;
                    crate::cmd_test::verify_trace_refills(serial)?;
                }
                fs::write(tmp.path().join("1.rc"), format!("{rc}\n"))?;
                fs::write(tmp.path().join("1.log"), &raw)?;
                let err = read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired)
                    .err()
                    .with_context(|| format!("private image admitted {dir}/{name}"))?;
                ensure!(
                    err.to_string().contains("private code image"),
                    "{dir}/{name}: {err}"
                );
            }
        }
        ensure!(identities.len() == PRIVATE_CODE_IMAGES.len());
        Ok(())
    }

    #[test]
    fn exchanged_endpoint_periods_cannot_claim_stock() -> Result<()> {
        use crate::cmd_test::{
            live_trace_schedule, verify_trace_refills, TRACE_BOUND, TRACE_REFILLS,
        };
        let tmp = private_dir().tempdir()?;
        fs::write(tmp.path().join("1.rc"), "0\n")?;
        let mut images = BTreeSet::new();
        for &(dir, profile, digest) in PRIVATE_SCHEDULES {
            let archive = period_dir(dir).join("paired");
            let raw = calls::read_boot_log(&archive, &format!("{profile}-1"), 0)?;
            ensure!(images.insert(digest));
            ensure!(
                trace_image::parse(&raw)
                    .context("pilot image")?
                    .image_digest()
                    == digest
            );
            let mut changed = raw.clone();
            for line in framed_serial(&raw)?.lines() {
                if line.starts_with("[rt] trace SC bound ") {
                    changed = changed.replace(line, TRACE_BOUND);
                } else if line.starts_with("[rt] trace refills ") {
                    changed = changed.replace(line, TRACE_REFILLS);
                }
            }
            ensure!(changed != raw, "{dir}/{profile} already stock");
            let serial = verified_serial(&changed)?;
            live_trace_schedule(serial)?;
            verify_trace_refills(serial)?;
            fs::write(tmp.path().join("1.log"), changed)?;
            let row = read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired);
            ensure!(row.is_err(), "{dir}/{profile} admitted with stock labels");
            ensure!(row
                .unwrap_err()
                .to_string()
                .contains("private period image"));
        }
        Ok(())
    }

    #[test]
    fn private_period_image_cannot_claim_stock_schedule() -> Result<()> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
        let archive = base.join("trace-asymmetric/paired");
        let tmp = private_dir().tempdir()?;
        fs::write(tmp.path().join("1.rc"), "0\n")?;
        let stock = calls::read_boot_log(&archive, "stock-1", 0)?;
        fs::write(tmp.path().join("1.log"), &stock)?;
        let mut launch = Launch::default();
        let row = read_capture(
            tmp.path(),
            1,
            &mut BTreeSet::new(),
            Profile::Paired,
            &mut launch,
        )?;
        for field in [
            "pressure_verified",
            "authority_verified",
            "schedule_verified",
        ] {
            ensure!(row[field] == true, "missing stock {field}");
        }
        ensure!(launch.priorities_verified && launch.refills_verified);
        let stock_image = launch.images.context("stock image")?;
        for &(suite, name, private) in PRIVATE_AUXILIARY {
            let raw = calls::read_boot_log(&period_dir(suite).join("paired"), name, 0)?;
            ensure!(
                trace_image::parse(&raw)
                    .context("auxiliary image")?
                    .image_digest()
                    == private,
                "{suite}/{name} image"
            );
            let changed = stock.replace(stock_image.image_digest(), private);
            ensure!(changed != stock);
            fs::write(tmp.path().join("1.log"), changed)?;
            let error =
                read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired).unwrap_err();
            ensure!(error.to_string().contains("private period image"));
        }
        Ok(())
    }

    #[test]
    fn reject_narrowed_status_replies() -> Result<()> {
        use super::super::super::{verify_status_receipt, STATUS_RECEIPT};
        use std::io::Read;

        let mut raw = String::new();
        flate2::read::GzDecoder::new(
            &include_bytes!("../../../docs/qualification/dec25/trace-status-reply/before.log.gz")[..],
        )
        .read_to_string(&mut raw)?;
        // The old launcher passed all 100 pairs despite the driver's
        // injected high length bit. Historical timings remain readable.
        measurements(&raw, Profile::Paired)?;
        let serial = verified_serial(&raw)?;
        assert!(verify_status_receipt(serial).is_err());
        let mark = "[child-spawn-parent] OK: 100 paired serial samples";
        let marked = serial.replacen(mark, &format!("{STATUS_RECEIPT}\n{mark}"), 1);
        verify_status_receipt(&marked)?;
        for invalid in [
            format!("STATUS challenge index words label op bytes 10 8 8197 4294975493 4\n{marked}"),
            format!("{marked}\n[child-spawn-parent] FAIL malformed STATUS reply residue\n"),
            format!("{serial}\n{STATUS_RECEIPT}\n"),
            format!("{marked}\n{STATUS_RECEIPT}\n"),
            marked.replace(STATUS_RECEIPT, &format!("echo {STATUS_RECEIPT}")),
            marked.replace("replies verified v1", "replies verified v2"),
            marked.replace(mark, "missing"),
        ] {
            assert!(verify_status_receipt(&invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn reject_crossed_or_guest_supplied_launcher_timings() -> Result<()> {
        use std::io::Read;
        let mut raw = String::new();
        flate2::read::GzDecoder::new(
            &include_bytes!("../../../docs/qualification/dec24/trace-cutoff/bound/series/1.log.gz")
                [..],
        )
        .read_to_string(&mut raw)?;
        let raw = raw.as_str();
        let (row, key) = measurements(raw, Profile::Paired)?;
        assert!(summaries_match(raw, &row));
        reported_metrics(raw, row.clone(), key.clone())?;
        let peer = format!("[xtask:test] peer timing {}\n", row["publication"]);
        let batch = format!("[xtask:test] batch timing {}\n", row["batch"]);
        let missing = raw.replace(&peer, "");
        for altered in [
            missing.clone(),
            raw.replace(&peer, &peer.repeat(2)),
            raw.replacen(
                "\"baseline_p99\":",
                "\"baseline_p99\":0,\"baseline_p99\":",
                1,
            ),
            raw.replace(&peer, "[xtask:test] peer timing {\n"),
            raw.replace(
                &peer,
                &format!("[xtask:test] peer timing {}\n", row["batch"]),
            ),
            missing.replace(&batch, &format!("{batch}{peer}")),
            missing.replace(
                "=== Serial output ===\n",
                &format!("=== Serial output ===\n{peer}"),
            ),
            format!("{raw}\n{peer}"),
        ] {
            assert!(!summaries_match(&altered, &row));
            assert!(reported_metrics(&altered, row.clone(), key.clone()).is_err());
        }
        Ok(())
    }

    #[test]
    // Diagnostic only. Aggregation can hide failures of individual boots.
    fn quota_pressure_by_position() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/serial-quota/series");
        let saved: Value = serde_json::from_slice(&fs::read(archive.join("offline.json"))?)?;
        let temp = private_dir().tempdir()?;
        let mut seen = BTreeSet::new();
        let mut passed = 0;
        // Phase, position (first, second), mode (plain, traced).
        let mut cells: [[[Vec<u32>; 2]; 2]; 3] = Default::default();
        for n in 1..=BOOTS {
            let rc = format!("{n}.rc");
            fs::copy(archive.join(&rc), temp.path().join(rc))?;
            let mut raw = String::new();
            GzDecoder::new(File::open(archive.join(format!("{n}.log.gz")))?)
                .take(8 * 1024 * 1024 + 1)
                .read_to_string(&mut raw)?;
            fs::write(temp.path().join(format!("{n}.log")), &raw)?;
            let mut row = read_boot(temp.path(), n, &mut seen, Profile::Paired)?;
            for field in ["pressure_verified", "authority_verified"] {
                assert_eq!(
                    row.as_object_mut().unwrap().remove(field),
                    Some(json!(true))
                );
            }
            assert_eq!(row["schedule_verified"], true);
            let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&row)?)?;
            assert_eq!(normalized, saved["samples"][n - 1], "boot {n}");
            passed += usize::from(
                ["publication", "batch", "combined"]
                    .iter()
                    .all(|k| row[k]["within_cost_target"] == true),
            );
            let (_, [(plain, traced), (batch, charged)]) = measurements(&raw, Profile::Paired)?;
            for (mode, (direct, grouped)) in
                [(plain, batch), (traced, charged)].into_iter().enumerate()
            {
                for (i, (a, b)) in direct.into_iter().zip(grouped).enumerate() {
                    // Odd generations trace first in both segments.
                    let pos = (i + 1 + mode) % 2;
                    for (phase, ticks) in [a, b, a + b].into_iter().enumerate() {
                        cells[phase][pos][mode].push(ticks);
                    }
                }
            }
        }
        assert_eq!((seen.len(), passed), (30, 9));
        let stats = cells.map(|phase| {
            phase.map(|pos| {
                pos.map(|mut v| {
                    assert_eq!(v.len(), 1500);
                    v.sort_unstable();
                    // Twice the median, nearest-rank p99 and count at or above 25 ms.
                    [
                        v[749] + v[750],
                        v[1484],
                        v.iter().filter(|&&t| t >= 1_562_500).count() as u32,
                    ]
                })
            })
        });
        let expected: Value = serde_json::from_str(include_str!(
            "../../../docs/qualification/dec24/serial-reply/position.json"
        ))?;
        assert_eq!(json!(stats), expected);
        Ok(())
    }

    #[test]
    fn current_authority_must_be_in_the_serial_stream() -> Result<()> {
        use super::super::super::{
            CHILD_AUTHORITY, GIFT_WITHDRAWN, GIFT_WRITE_FAULT, WITHHELD_READ_FAULT,
        };
        let raw = include_str!("../../../docs/qualification/dec24/child-handoff/final/paired.log");
        let d = private_dir().tempdir()?;
        fs::write(d.path().join("1.rc"), "0\n")?;
        let check = |text: &str| -> Result<bool> {
            fs::write(d.path().join("1.log"), text)?;
            let row = read_boot(d.path(), 1, &mut BTreeSet::new(), Profile::Paired)?;
            Ok(row["authority_verified"] == true)
        };
        assert!(check(raw)?);
        // Preserve every line and the launcher verdict. Move individual
        // receipts across the operation they are supposed to confirm.
        let mut accepted = Vec::new();
        let swap = |a: &str, b: &str| {
            raw.replacen(a, "SWAP_RECEIPT", 1)
                .replacen(b, a, 1)
                .replacen("SWAP_RECEIPT", b, 1)
        };
        let [peer, reclaimed, empty, validated, installed, entry, ledger] = *CHILD_AUTHORITY;
        let heading = "[child-spawn-parent] endowment delta (report, not proof; seL4 has no cap enumeration):";
        let mut contradictions = Vec::new();
        for (name, edited) in [
            ("missing heading", raw.replacen(heading, "", 1)),
            ("missing total", raw.replacen("total=2", "", 1)),
            ("wrong total", raw.replacen("total=2", "total=3", 1)),
            (
                "truncated",
                raw.replacen("truncated_adds=0", "truncated_adds=1", 1),
            ),
            ("saturated", raw.replacen("saturated=0", "saturated=1", 1)),
            ("duplicate", raw.replacen("total=2", "total=2\ntotal=2", 1)),
            (
                "second PD",
                raw.replacen(entry, &format!("{entry}\npd=other index=2 frame=1"), 1),
            ),
            ("swapped counters", swap("total=2", "saturated=0")),
            ("late counter", swap("saturated=0", ledger)),
            ("early total", swap(entry, "total=2")),
        ] {
            assert_ne!(raw, edited);
            if check(&edited)? {
                contradictions.push(name);
            }
        }
        ensure!(
            contradictions.is_empty(),
            "accepted inconsistent ledgers: {contradictions:?}"
        );
        for (a, b) in [
            (peer, reclaimed),
            (reclaimed, empty),
            (empty, installed),
            (installed, GIFT_WITHDRAWN),
            (GIFT_WITHDRAWN, validated),
            (validated, entry),
            (entry, ledger),
            (installed, WITHHELD_READ_FAULT),
        ] {
            if check(&swap(a, b))? {
                accepted.push((a, b));
            }
        }
        ensure!(
            accepted.is_empty(),
            "accepted {} receipt inversions: {accepted:?}",
            accepted.len()
        );
        for marker in CHILD_AUTHORITY
            .iter()
            .copied()
            .chain([GIFT_WITHDRAWN, WITHHELD_READ_FAULT])
        {
            let missing = raw.replacen(marker, "", 1);
            assert!(!check(&format!("{marker}\n{missing}"))?);
            assert!(!check(&raw.replacen(
                marker,
                &format!("{marker}\n{marker}"),
                1
            ))?);
        }
        for extra in [
            GIFT_WRITE_FAULT,
            "pd=child_spawn_child index=2 endpoint=1",
            "[child-spawn-parent] FAIL pool teardown",
        ] {
            assert!(!check(&raw.replacen(
                GIFT_WITHDRAWN,
                &format!("{GIFT_WITHDRAWN}\n{extra}"),
                1
            ))?);
        }
        Ok(())
    }
    use super::*;
    #[test]
    fn instrumented_driver_is_excluded_even_with_valid_rows() -> Result<()> {
        let raw = include_str!("../../../docs/qualification/dec24/trace-burst/1.txt");
        measurements(raw, Profile::Paired)?;
        for marked in [
            format!("[xtask:test] lab preallocated Arm guest RAM\n{raw}"),
            format!("{raw}\n[xtask:test] lab unknown launcher option\n"),
            format!("[xtask:test] diagnostic icount shift=4\n{raw}"),
            format!("{raw}\n[xtask:test] diagnostic icount shift=3\n"),
            format!("{raw}\ntrace cursor coverage 100 odd 98 spans 2 wraps\n"),
            format!("{CURSOR_IMAGE}\n{raw}"),
        ] {
            assert!(measurements(&marked, Profile::Paired).is_err());
        }
        for marker in [
            "[serial_pd] lab split report writes",
            "[serial_pd] lab 304 complete report writes",
        ] {
            let observed = raw.replacen("peer-ticks 1 ", &format!("{marker}\npeer-ticks 1 "), 1);
            verified_serial(&observed)?;
            assert!(measurements(&observed, Profile::Paired).is_err());
        }
        Ok(())
    }
    #[test]
    fn reject_crossed_outcomes_and_contradictory_verdicts() -> Result<()> {
        let raw = include_str!("../../../docs/qualification/dec24/trace-frame/1.log");
        let serial = verified_serial(raw)?;
        let (_, verdict) = boot_sections(raw)?;
        let pressure = crate::cmd_test::FIXED_PRESSURE;
        for changed in [
            verdict.replace("62500000 Hz", "62500001 Hz"),
            verdict.replace("0x00000020", "0x00000000"),
            format!("{} + {pressure}\"", verdict.trim_end_matches('"')),
            String::from("PASS [board=qemu_virt_aarch64]: 100 ordered batches of 64"),
        ] {
            assert_ne!(changed, verdict);
            assert!(verified_serial(&raw.replace(verdict, &changed)).is_err());
        }
        let exchange = |a: &str, b: &str| {
            let x = serial.lines().find(|s| s.contains(a)).unwrap();
            let y = serial.lines().find(|s| s.contains(b)).unwrap();
            raw.replacen(x, "<tmp>", 1)
                .replacen(y, x, 1)
                .replacen("<tmp>", y, 1)
        };
        for altered in [
            exchange(" peer 042 ", " batch 042 "),
            exchange(" batch 042 ", " peer 043 "),
        ] {
            assert!(
                verified_serial(&altered).is_err(),
                "crossed outcomes accepted"
            );
        }
        for verdict in [
            "FAIL [board=qemu_virt_aarch64]: failed",
            "PASS [board=other]: unrelated",
        ] {
            assert!(verified_serial(&format!("{raw}\n{verdict}\n")).is_err());
            assert!(verified_serial(&format!("{verdict}\n{raw}")).is_err());
            assert!(verified_serial(&raw.replacen(
                "peer 001 ",
                &format!("{verdict}\npeer 001 "),
                1
            ))
            .is_err());
            assert!(verified_serial(&format!("{raw}\n  {verdict}\n")).is_err());
        }
        Ok(())
    }
    #[test]
    fn full_frame_pilot_costs_match_serial_and_stay_out_of_gate() -> Result<()> {
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-frame");
        let mut seen = BTreeSet::new();
        for n in 1..=3 {
            assert_eq!(
                fs::read_to_string(archive.join(format!("{n}.rc")))?.trim(),
                "0"
            );
            let raw = fs::read_to_string(archive.join(format!("{n}.log")))?;
            let serial = verified_serial(&raw)?;
            super::super::super::trace_schedule(serial)?;
            let marker = "[child-spawn-parent] lab full frame parity";
            assert!(
                serial
                    .lines()
                    .filter(|l| l.starts_with("[child-spawn-parent] lab ")
                        || l.starts_with("[rt] lab "))
                    .eq([marker])
            );
            let (_, key) = replay_diagnostic(&raw, serial)?;
            assert!(seen.insert(key));
        }
        Ok(())
    }

    pub(super) fn replay_diagnostic(raw: &str, serial: &str) -> Result<(Value, TimingKey)> {
        assert!(measurements(raw, Profile::Paired).is_err());
        let (row, key) = segment_costs(serial, Profile::Paired)?;
        reported_metrics(raw, row, key)
    }

    pub(super) fn reported_metrics(
        raw: &str,
        row: Value,
        key: TimingKey,
    ) -> Result<(Value, TimingKey)> {
        ensure!(
            summaries_match(raw, &row),
            "pilot timing records disagree with guest measurements"
        );
        let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&row)?)?;
        Ok((normalized, key))
    }

    #[test]
    fn refill_pilots_match_serial_and_stay_out_of_gate() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/trace-capacity");
        let timings = fs::read_to_string(dir.join("data.jsonl"))?;
        let mut saved = timings.lines();
        let mut seen = BTreeSet::new();
        let mut images = BTreeSet::new();
        for role in ["parent", "serial", "both"] {
            let mut image = None;
            for n in 1..=3 {
                let name = format!("{role}-{n}");
                let rc = fs::read_to_string(dir.join(format!("{name}.rc")))?;
                let mut raw = String::new();
                GzDecoder::new(fs::File::open(dir.join(format!("{name}.log.gz")))?)
                    .take(8 * 1024 * 1024 + 1)
                    .read_to_string(&mut raw)?;
                ensure!(raw.len() <= 8 * 1024 * 1024);
                let digest = fs::read_to_string(dir.join(format!("{name}.sha256")))?;
                let hash = digest
                    .strip_suffix("  _build/qemu_virt_aarch64/agentos.img\n")
                    .context("image path")?;
                let receipt = trace_image::parse(&raw).context("image receipt")?.marker();
                assert_eq!(receipt.split_whitespace().last(), Some(hash));
                assert_eq!(image.get_or_insert_with(|| receipt.clone()), &receipt);
                let failure = match name.as_str() {
                    "both-3" => Some((
                        92,
                        "peer-cutoff 92 15680365 95230 0 62645008",
                        "peer-expired 92 2841304 44027090 15780473 62649529",
                    )),
                    "serial-3" => Some((
                        94,
                        "peer-cutoff 94 40266224 24250 0 0",
                        "peer-expired 94 5214 27691384 40290852 67987681",
                    )),
                    "both-2" => Some((
                        86,
                        "peer-cutoff 86 37766500 105667 0 62773611",
                        "peer-expired 86 7807 24892761 37881828 62782861",
                    )),
                    _ => None,
                };
                if let Some((generation, cutoff, expired)) = failure {
                    assert_eq!(rc, "2\n");
                    assert!(measurements(&raw, Profile::Paired).is_err());
                    let (last, detail) = drain_timeout(&raw).context("cutoff")?;
                    assert_eq!(last, generation);
                    assert!(detail.contains("plain_batch="));
                    assert!(raw
                        .lines()
                        .filter(|l| l.starts_with("peer-cutoff ") || l.starts_with("peer-expired "))
                        .eq([cutoff, expired]));
                    continue;
                }
                assert_eq!(rc, "0\n");
                let serial = verified_serial(&raw)?;
                super::super::super::live_trace_schedule(serial)?;
                let marker = format!("[rt] lab {role} 248 extra refills");
                assert!(serial
                    .lines()
                    .filter(|s| s.starts_with("[rt] lab ")
                        || s.starts_with("[child-spawn-parent] lab ")
                        || s.starts_with("[serial_pd] lab "))
                    .eq([marker.as_str()]));
                let (mut row, key) = replay_diagnostic(&raw, serial)?;
                assert!(seen.insert(key));
                for metric in ["publication", "batch", "combined"] {
                    row[metric]["run"] = json!(name);
                    let archived: Value =
                        serde_json::from_str(saved.next().context("timing row")?)?;
                    assert_eq!(row[metric], archived);
                }
            }
            assert!(images.insert(image.context("missing image")?));
        }
        assert!(saved.next().is_none());
        Ok(())
    }
    #[test]
    fn ordinary_pressure_archive_preserves_failures_and_order() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-rerun");
        let expected: Value = serde_json::from_slice(&fs::read(archive.join("replay.json"))?)?;
        let d = private_dir().tempdir()?;
        let mut seen = BTreeSet::new();
        let mut long = [[0usize; 2]; 2];
        let mut passed = 0;
        for n in 1..=BOOTS {
            let name = format!("{n}.log");
            let rc = format!("{n}.rc");
            fs::copy(archive.join(&rc), d.path().join(rc))?;
            let raw = if matches!(n, 8 | 11) {
                fs::read_to_string(archive.join(&name))?
            } else {
                let mut text = String::new();
                GzDecoder::new(File::open(archive.join(format!("{name}.gz")))?)
                    .take(8 * 1024 * 1024 + 1)
                    .read_to_string(&mut text)?;
                text
            };
            fs::write(d.path().join(name), &raw)?;
            let result = read_boot(d.path(), n, &mut seen, Profile::Paired);
            let saved = &expected["samples"][n - 1];
            if matches!(n, 8 | 11) {
                assert_eq!(saved["functional"], false);
                assert_eq!(saved["error"], format!("{:#}", result.unwrap_err()));
                continue;
            }
            let mut row = result?;
            for key in ["authority_verified", "pressure_verified"] {
                assert_eq!(row.as_object_mut().unwrap().remove(key), Some(json!(false)));
            }
            let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&row)?)?;
            assert_eq!(&normalized, saved, "boot {n}");
            assert_eq!(row["schedule_verified"], true);
            passed += usize::from(
                ["publication", "batch", "combined"]
                    .iter()
                    .all(|k| row[k]["within_cost_target"] == true),
            );
            let (plain, traced) =
                super::super::super::timing_rows(verified_serial(&raw)?, "peer-ticks ")?;
            for (mode, series) in [plain, traced].iter().enumerate() {
                assert_eq!(series.len(), 100);
                for (index, &ticks) in series.iter().enumerate() {
                    let position = (index + 1 + mode) % 2;
                    long[mode][position] += usize::from(ticks >= 1_562_500);
                }
            }
        }
        assert_eq!(seen.len(), 28);
        assert_eq!(passed, 10);
        assert_eq!(long, [[27, 31], [39, 34]]);
        Ok(())
    }
    #[test]
    fn paired_ipc_rows_belong_before_their_batches() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec25/trace-thread/series");
        let raw = calls::read_boot_log(&dir, "7", 0)?;
        let parse = |log: &str| measurements(log, Profile::Paired);
        let (report, _) = parse(&raw)?;
        assert_eq!(report["publication"]["within_cost_target"], true);
        let ipc = raw.lines().find(|s| s.starts_with("peer-ipc 1 ")).unwrap();
        let batch = raw
            .lines()
            .find(|s| s.starts_with("batch-ticks 1 "))
            .unwrap();
        let without = raw.replacen(ipc, "", 1);
        for bad in [
            without.replacen(batch, &format!("{batch}\n{ipc}"), 1),
            raw.replacen(batch, &format!("{batch}\n {batch}"), 1),
            raw.replacen("peer-ipc 1 ", "peer-ipc +1 ", 1),
            raw.replacen("peer-drain 1 ", "peer-drain 01 ", 1),
        ] {
            assert!(parse(&bad).is_err());
        }
        Ok(())
    }

    #[test]
    fn adjacent_plain_window_cannot_be_reused_as_batch_ticks() -> Result<()> {
        let mut seen = BTreeSet::new();
        let mut windows = Vec::new();
        for boot in 1..=3 {
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../docs/qualification/dec24/trace-adjacent/adjacent")
                .join(format!("{boot}.log"));
            let raw = fs::read_to_string(path)?;
            let (_, key) = measurements(&raw, Profile::Adjacent)?;
            let serial = framed_serial(&raw)?;
            windows.push(super::super::super::timing_rows(serial, "window-ticks ")?.0);
            remember_capture(&mut seen, key, serial)?;
        }
        // An older unpaired capture supplies no auxiliary columns.
        // Its totals still cannot recycle one of the contiguous windows.
        for plain in windows {
            let key = [(vec![1; 100], vec![2; 100]), (plain, vec![3; 100])];
            let err = remember_capture(&mut seen, key, "").unwrap_err();
            ensure!(err.to_string().contains("reused guest timing column"));
        }
        ensure!(seen.len() == 3);
        Ok(())
    }

    #[test]
    fn adjacent_windows_include_both_segments_and_match_consumption() -> Result<()> {
        let raw = include_str!("../../../docs/qualification/dec24/trace-adjacent/adjacent/1.log");
        let parse = |s: &str| measurements(s, Profile::Adjacent);
        let (report, _) = parse(raw)?;
        let window = &report["combined"]["window"];
        assert_eq!(window["calls_per_sample"], 65);
        assert_eq!(window["baseline_p99"], 6266900);
        assert_eq!(window["traced_p99"], 9434762);
        assert_eq!(window["traced_max"], report["combined"]["drain_max"]);
        assert_eq!(window["within_cost_target"], false);
        assert!(measurements(raw, Profile::Paired).is_err());
        assert!(measurements(raw, Profile::Batch).is_err());
        assert!(parse(include_str!(
            "../../../docs/qualification/dec24/trace-asym/paired.log"
        ))
        .is_err());

        let row = "window-ticks 1 3141808 9434762";
        let drain = "peer-drain 1 9434762";
        for bad in [
            raw.replace(row, ""),
            raw.replace(row, &format!("{row}\n{row}")),
            raw.replace(row, "window-ticks 1 3141394 9434762"),
            raw.replace(row, "window-ticks 1 62500000 9434762"),
            raw.replace(row, "window-ticks 1 3141808 9434761"),
            raw.replace("9434762", "9398882"),
            raw.replace(&format!("{drain}\n{row}"), &format!("{row}\n{drain}")),
            raw.replace("contiguous 65-call windows", "unknown profile"),
        ] {
            assert_ne!(raw, bad);
            assert!(parse(&bad).is_err());
        }
        Ok(())
    }
    #[test]
    fn require_post_bind_record_inside_serial() -> Result<()> {
        let raw = include_str!("../../../docs/qualification/dec24/trace-short/base1.log");
        let bound = "[rt] trace SC bound parent serial collector 2000/50000 us extra refills";
        let installed = "[rt] child-spawn: root installed child fault handler";
        let check = |log: &str| super::super::super::trace_schedule(verified_serial(log)?);
        let good = raw.replacen(installed, &format!("{bound}\n{installed}"), 1);
        let live = |log: &str| super::super::super::live_trace_schedule(verified_serial(log)?);
        assert!(live(&good).is_err());
        let current = good.replace(bound, super::super::super::TRACE_BOUND);
        live(&current)?;
        for bad in [
            current.replace("150/225/235", "150/100/160"),
            current.replace(installed, &format!("{bound}\n{installed}")),
            current.replace(installed, &format!("lab-yields 1 0\n{installed}")),
            current.replace(
                installed,
                &format!("[rt] lab priorities 150 155 235\n{installed}"),
            ),
        ] {
            assert!(live(&bad).is_err());
        }
        check(&good)?;
        for bad in [
            format!("{raw}\n{bound}\n"),
            good.replace(bound, &format!("{bound}\n{bound}")),
            good.replace(bound, &format!("[rt] paired serial 800/20000\n{bound}")),
            good.replace(bound, &bound.replace("2000/50000", "800/20000")),
            raw.replacen(installed, &format!("{installed}\n{bound}"), 1),
        ] {
            assert!(check(&bad).is_err());
        }
        Ok(())
    }
    #[test]
    fn full_ring_corruption_survives_old_success_verdict() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec25/trace-halfword");
        let original = calls::read_boot_log(&dir, "fault", 0)?;
        let payload = serial_payload(&original)?;
        let prefix = "[child_spawn_parent]\x1b[0m ";
        let damaged = format!("{prefix}!{}", ".".repeat(254));
        assert_eq!(payload.matches(&damaged).count(), 1);
        let err = "expected collector full fragment at producer record 211";
        assert_eq!(verified_serial(&original).unwrap_err().to_string(), err);
        let detected = calls::read_boot_log(&dir, "detected", 2)?;
        assert!(detected.contains(err) && detected.contains(&damaged));
        let image = trace_image::parse(&original).context("missing fault image")?;
        assert_eq!(trace_image::parse(&detected), Some(image));
        Ok(())
    }

    #[test]
    fn verdict_cannot_supply_missing_collector_evidence() {
        let raw = include_str!("../../../docs/qualification/dec24/trace-burst/1.txt");
        let loss = "[child_spawn_parent]\x1b[0m producer reports incomplete writes=0x00000020";
        let recovery =
            "[child_spawn_parent]\x1b[0m service progressed during stall and trace recovered";
        let serial = verified_serial(raw).unwrap();
        assert!(serial.contains(loss) && serial.contains(recovery) && !serial.contains("PASS ["));
        let full = format!("[child_spawn_parent]\x1b[0m {}", ".".repeat(255));
        let last = format!("{}\n", &full[..full.len() - 2]);
        assert_eq!(serial.matches(&full).count(), 15);
        assert_eq!(serial.matches(&last).count(), 1);
        for bad in [
            raw.replacen(&full, "", 1),
            raw.replacen(&full, &full.replacen('.', "!", 1), 1),
            raw.replacen(&full, &format!("{full}\n{full}"), 1),
            raw.replacen(&last, "", 1),
            raw.replacen(&last, &format!("{full}\n"), 1),
            raw.replacen(loss, "swap", 1)
                .replacen(&full, loss, 1)
                .replacen("swap", &full, 1),
            raw.replacen("pressure collector ready", "", 1),
            raw.replacen(loss, &format!("{loss}\n[child_spawn_parent] P001"), 1),
            raw.replacen(loss, &format!("{loss}\n {loss}"), 1),
            raw.replacen(loss, &format!("{loss}\n\x1b[31m{loss}"), 1),
            raw.replacen(recovery, &format!("{recovery}\n{loss}"), 1),
            raw.replacen(loss, "", 1),
            raw.replacen(recovery, "", 1),
            raw.replacen(loss, &loss.replace("parent", "child"), 1),
            raw.replacen(loss, &loss.replace("0020", "001f"), 1),
            raw.replacen(recovery, &format!("{recovery}\n{recovery}"), 1),
            raw.replacen(loss, "swap", 1)
                .replacen(recovery, loss, 1)
                .replacen("swap", recovery, 1),
            format!("{raw}\n=== Serial output ===\n"),
            format!("{raw}\n=====================\n"),
        ] {
            assert!(verified_serial(&bad).is_err());
        }
    }

    #[test]
    fn paired_cursor_timeout_precedes_timing_and_matches_schedule() -> Result<()> {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-cursor");
        let timeout =
            "\x1b[36m[child_spawn_parent]\x1b[0m cursor expired under withheld notification";
        let schedule = "[rt] paired parent and serial 800/20000 with refills";
        let mut seen = BTreeSet::new();
        for variant in ["original", "dual"] {
            for n in 1..=3 {
                let raw = fs::read_to_string(dir.join(variant).join(format!("{n}.log")))?;
                // Only this archived experiment added a cursor fault after
                // recovery. Validate it separately and exclude it from the
                // ordinary FIFO transcript only after checking its position.
                assert!(verified_serial(&raw).is_err());
                let serial = serial_payload(&raw)?;
                let lines: Vec<_> = serial.lines().collect();
                let index = |s: &str| {
                    lines
                        .iter()
                        .position(|l| l.ends_with(s))
                        .context("missing marker")
                };
                assert_eq!(lines.iter().filter(|l| **l == timeout).count(), 1);
                assert!(
                    index("service progressed during stall and trace recovered")? < index(timeout)?
                );
                assert!(
                    index(timeout)?
                        < lines
                            .iter()
                            .position(|l| l.starts_with("peer-ticks "))
                            .context("missing timings")?
                );
                assert_eq!(
                    lines.iter().filter(|l| **l == schedule).count(),
                    usize::from(variant == "dual")
                );
                let ordinary = raw.replacen(timeout, "", 1);
                let (measured, key) = measurements(&ordinary, Profile::Paired)?;
                assert!(seen.insert(key));
                let decoded: Value = serde_json::from_slice(&serde_json::to_vec(&measured)?)?;
                for (label, field) in [
                    ("peer", "publication"),
                    ("batch", "batch"),
                    ("paired", "combined"),
                ] {
                    let prefix = format!("[xtask:test] {label} timing ");
                    let stored = raw
                        .lines()
                        .find_map(|l| l.strip_prefix(&prefix))
                        .context("missing timing")?;
                    assert_eq!(decoded[field], serde_json::from_str::<Value>(stored)?);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn shared_signal_requires_order_complete_timing_and_end_to_end_deadline() {
        let mut log = String::from("[child-spawn-parent] paired trace publication 100 signals\n");
        for i in 1..=100 {
            let delay = if i % 2 == 1 { 37 } else { 57 };
            let mut block = [b'A'; 16];
            block[(16 - i % 16) % 16] = b'D';
            let codes = std::str::from_utf8(&block).unwrap().repeat(4);
            log.push_str(&format!("[child_spawn_parent]\x1b[0m peer {i:03} status ok\n[child_spawn_parent]\x1b[0m batch {i:03} {codes}\npeer-ticks {i} 5 6\nbatch-ticks {i} 25 26\npeer-drain {i} {delay}\n"));
        }
        let parse = |s: &str| super::super::super::paired_costs(s, true);
        let report = parse(&log).unwrap().unwrap();
        assert_eq!(report["baseline_median"], 30.0);
        assert_eq!(report["traced_max"], 32);
        assert_eq!(report["drain_max"], 57);
        assert_eq!(report["within_cost_target"], false);
        assert!(super::super::super::paired_costs(&log, false).is_err());
        // The diagnostic reverses both pairs. The earlier direct call
        // is traced on even generations, so only those have a 5-tick
        // direct control instead of the 25-tick intervening batch.
        let reversed = log
            .lines()
            .map(|line| match line.strip_prefix("peer-drain ") {
                Some(row) => {
                    let (i, ticks) = row.split_once(' ').unwrap();
                    format!("peer-drain {i} {}", if ticks == "37" { 57 } else { 37 })
                }
                None => line.to_owned(),
            })
            .collect::<Vec<_>>()
            .join("\n");
        let reverse = |s: &str| {
            super::super::super::ordered_notification_costs::<true, true>(s, true, false, false)
        };
        assert_eq!(reverse(&reversed).unwrap().unwrap(), report);
        assert!(reverse(&log).is_err() && parse(&reversed).is_err());
        assert!(reverse(&reversed.replace("peer-drain 3 57", "peer-drain 3 56")).is_err());
        assert!(reverse(&reversed.replace("peer-drain 4 37", "peer-drain 4 36")).is_err());
        // Crossed orders put both control segments (5 + 25 ticks) or
        // neither inside the traced window. Test both parity boundaries.
        for direct in [true, false] {
            let mut crossed = log.clone();
            for i in 1..=100 {
                let old = if i % 2 == 1 { 37 } else { 57 };
                let delay = if (i % 2 == 0) == direct { 62 } else { 32 };
                crossed = crossed.replace(
                    &format!("peer-drain {i} {old}\n"),
                    &format!("peer-drain {i} {delay}\n"),
                );
            }
            let check = |s: &str| {
                if direct {
                    super::super::super::ordered_notification_costs::<true, false>(
                        s, true, false, false,
                    )
                } else {
                    super::super::super::ordered_notification_costs::<false, true>(
                        s, true, false, false,
                    )
                }
            };
            assert_eq!(check(&crossed).unwrap().unwrap()["drain_max"], 62);
            assert!(parse(&crossed).is_err() && reverse(&crossed).is_err());
            for (value, short) in [(62, 61), (32, 31)] {
                assert!(check(&crossed.replacen(
                    &format!(" {value}\n"),
                    &format!(" {short}\n"),
                    1
                ))
                .is_err());
            }
        }
        let conflicts = [
            " [child-spawn-parent] paired trace publication 99 signals",
            "[child-spawn-parent] paired\ttrace  publication 100 final signals",
            "[child-spawn-parent] contiguous 65-call windows v2",
            " window-ticks 1 30 37",
            " early-wake 1 0 0 0 0",
            "[child-spawn-parent] lab early  notification v1",
        ];
        let accepted: Vec<_> = conflicts
            .into_iter()
            .filter(|extra| parse(&format!("{log}{extra}\n")).is_ok())
            .collect();
        assert!(accepted.is_empty(), "accepted conflicts: {accepted:?}");
        for bad in [
            log.replace("batch 032 D", "batch 032 A"),
            log.replace("batch 016 ", "batch 017 "),
            log.replace("peer 098 status ok", "peer 098 status no"),
            log.replace(&"AAAAAAAAAAAAAAAD".repeat(4), "AD"),
            format!("{log}[child_spawn_parent]\x1b[0m  batch 100 AD\n"),
            format!("{log}[child_spawn_parent] peer 100 status ok\n"),
            format!("{log}[child_spawn_parent]\x1b[0m peer\t100 status ok\n"),
            log.replace("100 signals", "99 signals"),
            log.replace("peer 003", "batch 003"),
            log.replace("peer-drain 3 37\n", ""),
            log.replace("peer-drain 3 37", "peer-drain 2 37"),
            log.replace("peer-drain 3 37", "peer-drain 3 36"),
            log.replace("peer-drain 4 57", "peer-drain 4 56"),
            log.replace("peer-drain 3 37", "peer-drain 3 62500000"),
            log.replace("batch-ticks 4 25", "batch-ticks 4 62499995"),
        ] {
            assert!(parse(&bad).is_err());
        }
    }
    #[test]
    fn reused_timing_column_is_detected_even_after_relabeling() {
        let original = [(vec![1; 100], vec![2; 100]), (vec![3; 100], vec![4; 100])];
        let seen = BTreeSet::from([(original, (5..=9).map(|i| vec![i; 100]).collect())]);
        for source in 1..=9 {
            for target in 0..9 {
                let mut columns = std::array::from_fn(|i| vec![10 + i as u32; 100]);
                columns[target].fill(source);
                let [a, b, c, d, e, f, g, h, i] = columns;
                let mut key = ([(a, b), (c, d)], vec![e, f, g, h, i]);
                assert!(require_fresh_columns(&seen, &key).is_err());
                // A matching prefix alone is insufficient.
                for column in key.0.iter_mut().flat_map(|(a, b)| [a, b]).chain(&mut key.1) {
                    column[99] += 10;
                }
                assert!(require_fresh_columns(&seen, &key).is_ok());
            }
        }
    }
    #[test]
    fn changed_totals_cannot_reuse_one_ipc_or_drain_column() -> Result<()> {
        use std::io::Read;
        let capture = include_bytes!(
            "../../../docs/qualification/dec27/trace-compact/paired/compact-1.log.gz"
        );
        let mut raw = String::new();
        flate2::read::GzDecoder::new(&capture[..]).read_to_string(&mut raw)?;
        // Change all four totals and one IPC column away from ranked
        // observations. Then leave exactly one column intact per variant.
        let changed = raw
            .replace("peer-ticks 3 45204 2194210", "peer-ticks 3 45203 2194209")
            .replace("peer-ipc 3 45148 2194053", "peer-ipc 3 45147 2194053")
            .replace(
                "batch-ticks 3 199989 10144433",
                "batch-ticks 3 199988 10144432",
            );
        let ipc = changed.replace("peer-drain 3 12384320", "peer-drain 3 12384319");
        let drain = changed.replace("peer-ipc 3 45147 2194053", "peer-ipc 3 45147 2194052");
        let fresh = drain.replace("peer-drain 3 12384320", "peer-drain 3 12384319");
        ensure!(changed != ipc && changed != drain && fresh != drain);
        let dir = private_dir().tempdir()?;
        for (n, text) in [(1, &raw), (2, &ipc), (3, &drain), (4, &fresh)] {
            fs::write(dir.path().join(format!("{n}.rc")), "0\n")?;
            fs::write(dir.path().join(format!("{n}.log")), text)?;
            let mut launch = Launch::default();
            read_capture(
                dir.path(),
                n,
                &mut BTreeSet::new(),
                Profile::Paired,
                &mut launch,
            )?;
            ensure!(launch.summaries_match == Some(true));
        }
        let mut seen = BTreeSet::new();
        read_boot(dir.path(), 1, &mut seen, Profile::Paired)?;
        for n in [2, 3] {
            let result = read_boot(dir.path(), n, &mut seen, Profile::Paired);
            ensure!(result.is_err(), "accepted repeated column in variant {n}");
            ensure!(result
                .unwrap_err()
                .to_string()
                .contains("reused guest timing column"));
            ensure!(seen.len() == 1);
        }
        read_boot(dir.path(), 4, &mut seen, Profile::Paired)?;
        ensure!(seen.len() == 2);
        Ok(())
    }

    #[test]
    fn changing_one_batch_cannot_reuse_three_timing_columns() -> Result<()> {
        let raw = include_str!("../../../docs/qualification/dec24/trace-burst/1.txt");
        let changed = raw.replace("batch-ticks 1 4703274 ", "batch-ticks 1 4703275 ");
        ensure!(raw != changed);
        let dir = private_dir().tempdir()?;
        let mut seen = BTreeSet::new();
        for (n, text) in [(1, raw), (2, changed.as_str())] {
            fs::write(dir.path().join(format!("{n}.rc")), "0\n")?;
            fs::write(dir.path().join(format!("{n}.log")), text)?;
            // Both are structurally valid when read alone.
            read_boot(dir.path(), n, &mut BTreeSet::new(), Profile::Paired)?;
        }
        read_boot(dir.path(), 1, &mut seen, Profile::Paired)?;
        let second = read_boot(dir.path(), 2, &mut seen, Profile::Paired);
        ensure!(second.is_err(), "reused three of four guest timing columns");
        ensure!(second
            .unwrap_err()
            .to_string()
            .contains("reused guest timing column"));
        ensure!(seen.len() == 1);
        Ok(())
    }
    #[test]
    fn changed_wrapper_cannot_reuse_guest_samples() {
        let raw = include_str!("../../../docs/qualification/dec24/trace-burst/1.txt");
        let copy = format!(
            "another run\n{}",
            raw.replace("batch-ticks ", "batch-ticks  ")
        );
        let d = private_dir().tempdir().unwrap();
        let mut seen = BTreeSet::new();
        for (i, log) in [(1, raw), (2, copy.as_str())] {
            fs::write(d.path().join(format!("{i}.rc")), "0\n").unwrap();
            fs::write(d.path().join(format!("{i}.log")), log).unwrap();
        }
        let first = read_boot(d.path(), 1, &mut seen, Profile::Paired).unwrap();
        assert_eq!(first["functional"], true);
        assert_eq!(first["schedule_verified"], false);
        assert_eq!(first["publication"]["within_cost_target"], false);
        assert_eq!(
            read_boot(d.path(), 2, &mut seen, Profile::Paired)
                .unwrap_err()
                .to_string(),
            "duplicate guest timing series"
        );
    }
    #[test]
    fn requester_burst_measurements_match_guest_ticks() {
        let dir =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-burst");
        let mut seen = BTreeSet::new();
        for n in 1..=3 {
            let raw = fs::read_to_string(dir.join(format!("{n}.txt"))).unwrap();
            let expected: Value =
                serde_json::from_slice(&fs::read(dir.join(format!("{n}.json"))).unwrap()).unwrap();
            assert_eq!(
                expected["serial_sha256"],
                format!("{:x}", Sha256::digest(raw.as_bytes()))
            );
            let (row, key) = measurements(&raw, Profile::Paired).unwrap();
            // Compare both reports after the same JSON float decoding.
            let row: Value = serde_json::from_slice(&serde_json::to_vec(&row).unwrap()).unwrap();
            assert!(seen.insert(key));
            for (field, saved) in [
                ("publication", "peer"),
                ("batch", "batch"),
                ("combined", "paired"),
            ] {
                assert_eq!(row[field], expected[saved]);
            }
            assert_eq!(row["publication"]["within_cost_target"], false);
        }
    }
    #[test]
    fn packed_receipt_is_exclusive_to_the_lab() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/trace-rerun/packed");
        let mut seen = BTreeSet::new();
        for i in 1..=3 {
            let log = fs::read_to_string(dir.join(format!("{i}.log")))?;
            assert!(measurements(&log, Profile::Paired).is_err());
            let marker = "[child-spawn-parent] lab packed outcomes v1";
            for other in ["", "[rt] lab serial IRQ budget bound"] {
                assert!(measurements(&log.replace(marker, other), Profile::PackedReplay).is_err());
            }
            assert!(measurements(
                &log.replace(marker, &format!("{marker}\n{marker}")),
                Profile::PackedReplay
            )
            .is_err());
            let row = read_boot(&dir, i, &mut seen, Profile::PackedReplay)?;
            assert_eq!(row["schedule_verified"], true);
            assert_eq!(row["publication"]["within_cost_target"], i > 1);
            assert_eq!(row["combined"]["within_cost_target"], true);
            assert_eq!(row["batch"]["within_cost_target"], true);
        }
        Ok(())
    }

    #[test]
    fn seven_ms_deadline_is_not_a_completed_boot() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/jan01/trace-serial-seven");
        let raw = calls::read_boot_log(&dir, "seven-1", 2)?;
        ensure!(
            trace_image::parse(&raw)
                .context("missing pilot image")?
                .image_digest()
                == SEVEN_ABORTED
        );
        let (_, _, Some(cutoff)) = drain_failure(&raw).context("missing expiry")? else {
            anyhow::bail!("missing counters")
        };
        ensure!(cutoff["generation"] == 30 && cutoff["finished"] == 63_229_329);
        let report = drain_diagnostic(
            failure_serial(&raw, DRAIN_FAILURE).context("missing serial")?,
            DRAIN_FAILURE,
        )
        .context("missing diagnostic")?;
        ensure!(
            report["generation"] == 30
                && report["first_expired_boundary"] == "before_signal"
                && report["finished"] == 63_229_329
                && report["overrun"] == 729_329
                && report["control_kind"] == "plain_batch"
        );
        ensure!(
            drain_failure(&raw.replace("peer-cutoff 30 22472474", "peer-cutoff 30 22472473"))
                .is_none()
        );
        let tmp = private_dir().tempdir()?;
        fs::write(tmp.path().join("1.log"), &raw)?;
        for rc in ["2\n", "0\n"] {
            fs::write(tmp.path().join("1.rc"), rc)?;
            let error =
                read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired).unwrap_err();
            ensure!(error.to_string().contains("private period image"));
        }
        println!("SEVEN_EXPIRY {report}");
        Ok(())
    }

    #[test]
    fn stalled_collector_with_substituted_decision() -> Result<()> {
        let archive =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-skew");
        let temp = private_dir().tempdir()?;
        let mut seen = BTreeSet::new();
        for (n, id) in [(1, "intact"), (2, "damaged")] {
            let raw = calls::read_boot_log(&archive, id, 2)?;
            let hash = format!("{:x}", Sha256::digest(raw.as_bytes()));
            fs::write(temp.path().join(format!("{n}.log")), &raw)?;
            fs::write(temp.path().join(format!("{n}.rc")), "2\n")?;
            let mut launch = Launch::default();
            let err = read_capture(temp.path(), n, &mut seen, Profile::Paired, &mut launch)
                .unwrap_err()
                .to_string();
            assert_eq!(launch.log_sha256.as_ref(), Some(&hash));
            assert!(launch.images.is_some());
            if id == "intact" {
                assert!(err.contains("peer lines before failure=1, generation=2"));
                let cutoff = launch.cutoff.context("missing cutoff")?;
                assert_eq!(cutoff["generation"], 2);
                assert_eq!(cutoff["finished"], 62_505_056);
            } else {
                assert_eq!(
                    err,
                    format!("invalid collector prefix at generation 1, log_sha256={hash}")
                );
                assert!(launch.cutoff.is_none());
            }
        }
        assert!(seen.is_empty());
        Ok(())
    }

    #[test]
    fn cutoff_includes_work_before_the_batch() -> Result<()> {
        use std::io::Read;

        let mut log = String::new();
        flate2::read::GzDecoder::new(
            &include_bytes!("../../../docs/qualification/dec25/trace-status-reply/series/2.log.gz")
                [..],
        )
        .read_to_string(&mut log)?;
        let (last, _, report) = drain_failure(&log).context("missing drain failure")?;
        assert_eq!(last, 50);
        let batch = log.lines().find(|l| l.contains(" batch 050 ")).unwrap();
        let peer = log.lines().find(|l| l.contains(" peer 050 ")).unwrap();
        // A stalled collector may have emitted just the peer, or neither
        // record of the final pair. Every emitted decision still matters.
        let partial = log.replace(&format!("{batch}\n"), "");
        assert_eq!(drain_failure(&partial).unwrap().0, 50);
        assert_eq!(drain_failure(&partial.replace(peer, "")).unwrap().0, 49);
        let late = partial.replace(peer, "").replacen(
            DRAIN_FAILURE,
            &format!("{DRAIN_FAILURE}\n{peer}\n{batch}"),
            1,
        );
        assert_eq!(drain_failure(&late).unwrap().0, 49);
        assert!(drain_failure(&late.replace("batch 050 ", "batch 051 ")).is_none());
        for bad in [
            log.replace(batch, &batch.replacen('D', "A", 1)),
            log.replace(batch, &format!("{batch}\n{batch}")),
            log.replace(peer, ""),
            log.replace("batch 049 ", "batch 050 "),
            log.replace("batch 050 ", "batch\t050 "),
            log.replace(
                batch,
                &format!("{batch}\n[child_spawn_parent]\x1b[0m peer 051 status ok"),
            ),
        ] {
            assert!(drain_failure(&bad).is_none());
        }
        assert_eq!(
            report.context("missing cutoff")?,
            json!({
                "generation":50, "first_expired_boundary":"before_signal",
                "batch_start":25086921, "signal_start":65920874, "signal_return":66040032,
                "finished":66073808, "overrun":3573808, "yields":0
            })
        );
        // The signal cannot consume more than the batch. Check before
        // subtracting untrusted counters, even for a maximal u64.
        for invalid in ["40986888", "18446744073709551615"] {
            assert!(drain_failure(
                &log.replace("119158 0 66047409", &format!("{invalid} 0 66047409"))
            )
            .is_none());
        }
        let hz = 62_500_000;
        assert_eq!(crossing(hz, hz, hz), "before_batch");
        assert_eq!(crossing(hz - 1, hz, hz), "before_signal");
        assert_eq!(crossing(1, hz - 1, hz), "signal");
        assert_eq!(crossing(1, 2, hz - 1), "after_signal");
        Ok(())
    }

    #[test]
    fn completed_poll_requires_delivery_before_cutoff() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec27/live-source35/gate-first.log.gz");
        let mut gate = String::new();
        GzDecoder::new(File::open(file)?).read_to_string(&mut gate)?;
        // The gate contains other QEMU launches. Isolate only its last boot.
        let start = gate
            .rfind("=== Serial output ===\n")
            .context("missing serial")?;
        let raw = &gate[start..];
        let (generation, _, detail) = drain_failure(raw).context("original cutoff")?;
        assert_eq!(generation, 56);
        assert_eq!(detail.unwrap()["first_expired_boundary"], "before_signal");
        let batch = raw
            .lines()
            .find(|l| l.contains(" batch 056 "))
            .context("batch")?;
        let missing = raw.replace(&format!("{batch}\n"), "");
        assert!(
            drain_failure(&missing).is_none(),
            "missing acknowledged batch"
        );
        let late = missing.replacen(DRAIN_FAILURE, &format!("{batch}\n{DRAIN_FAILURE}"), 1);
        assert!(drain_failure(&late).is_none(), "batch after cutoff");
        for replacement in [
            "peer-cutoff 056 ",
            "batch overrun\npeer-cutoff 56 ",
            "peer overrun\npeer-cutoff 56 ",
        ] {
            assert!(drain_failure(&raw.replace("peer-cutoff 56 ", replacement)).is_none());
        }
        assert!(drain_failure(&raw.replace("peer-expired 56 ", "peer-expired +56 ")).is_none());

        // This separate boot expired inside the loop. A pending final
        // record is possible even though the original log contains it.
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec27/live-source35/serial-repeat.log.gz");
        let mut repeat = String::new();
        GzDecoder::new(File::open(file)?).read_to_string(&mut repeat)?;
        let batch = repeat
            .lines()
            .find(|l| l.contains(" batch 096 "))
            .context("repeat batch")?;
        let pending = repeat.replace(&format!("{batch}\n"), "");
        for log in [&repeat, &pending] {
            let (_, _, timing) = drain_failure(log).context("expired inside poll")?;
            assert_eq!(timing.unwrap()["first_expired_boundary"], "after_signal");
        }
        Ok(())
    }

    #[test]
    fn window_receipt_requires_the_correct_arm_and_complete_prior_output() {
        let prefix = "window-expired 1 1 10 62500000 62500020";
        let capture = format!("{prefix}\n{WINDOW_FAILURE}\n");
        let row = drain_diagnostic(&capture, WINDOW_FAILURE).unwrap();
        assert_eq!(row["traced"], true);
        assert_eq!(row["ticks"]["transition"], 10);
        assert_eq!(row["overrun"], 20);
        assert!(drain_diagnostic(&capture, DRAIN_FAILURE).is_none());
        for invalid in [
            "window-expired 1 0 10 62500000 62500020",
            "window-expired 2 1 10 62500000 62500020",
            "window-expired 1 1 10 62499989 62499999",
            "window-expired 1 1 10 62500000 62500009",
            "window-expired 1 1 10 62500000 062500020",
            "window-expired 1 1 10 62500000 62500020\nother",
        ] {
            assert!(drain_diagnostic(&capture.replace(prefix, invalid), WINDOW_FAILURE).is_none());
        }
        assert!(drain_diagnostic(&format!("{prefix}\n{capture}"), WINDOW_FAILURE).is_none());
    }

    #[test]
    fn withheld_wake_uses_original_pair_deadline() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/trace-cutoff/withheld.log.gz");
        let mut log = String::new();
        GzDecoder::new(File::open(path)?)
            .take(8 * 1024 * 1024 + 1)
            .read_to_string(&mut log)?;
        let (_, detail) = drain_timeout(&log).context("missing withheld signal timeout")?;
        let prior = log.lines().find(|l| l.contains("batch 001 ")).unwrap();
        let missing = log.replace(prior, "");
        assert!(drain_timeout(&missing).is_none());
        let late = missing.replacen(DRAIN_FAILURE, &format!("{DRAIN_FAILURE}\n{prior}"), 1);
        assert!(drain_timeout(&late).is_none());
        let cutoff = drain_failure(&log).unwrap().2.unwrap();
        assert_eq!(cutoff["first_expired_boundary"], "after_signal");
        assert_eq!(cutoff["signal_start"], 6356186);
        let (serial, _) = boot_sections(&log)?;
        let row = drain_diagnostic(serial, DRAIN_FAILURE).context("missing breakdown")?;
        assert_eq!(row["control_kind"], "plain_batch");
        assert_eq!(row["ticks"]["after_signal"], 56217978);
        assert_eq!(row["expired_poll"], 62569160);
        assert_eq!(
            row["ticks"]
                .as_object()
                .unwrap()
                .values()
                .map(|v| v.as_u64().unwrap())
                .sum::<u64>(),
            62574211
        );
        assert!(drain_diagnostic(serial, DIRECT_FAILURE).is_none());
        assert!(drain_diagnostic(&format!("{serial}\n{DRAIN_FAILURE}"), DRAIN_FAILURE).is_none());
        let marker = format!("[xtask:test] trace drain failure {row}\n");
        let updated = log.replacen("FAIL [board=", &format!("{marker}FAIL [board="), 1);
        assert_eq!(drain_failure(&updated), drain_failure(&log));
        assert!(drain_failure(&updated.replace(&marker, &marker.repeat(2))).is_none());
        assert!(
            drain_failure(&updated.replace(&marker, &marker.replace("56217978", "0"))).is_none()
        );
        assert!(drain_failure(&format!("{marker}{log}")).is_none());
        // The batch itself has used only 0.902 s at failure.
        assert!(detail.contains("batch_with_drain=56346127, total_ticks=62574211"));
        assert!(detail.ends_with("before_signal=128102, signal=47, after_signal=56217978, yields=174, expired_poll=62569160"));
        let line = "peer-cutoff 2 128102 47 174 62569160";
        for invalid in [
            "peer-cutoff 1 128102 47 174 62569160",
            "peer-cutoff 2 128102 47 174 62499999",
            "peer-cutoff 2 128102 47 174 62574212",
            "peer-cutoff 2 56346127 1 174 62569160",
            "peer-cutoff 2 56346127 0 174 0",
            "peer-cutoff 2 128102 47 174 62569160 1",
            "peer-cutoff 2 128102 47 174 62569160\nextra",
        ] {
            assert!(drain_timeout(&log.replace(line, invalid)).is_none());
        }
        assert!(drain_timeout(&format!("{line}\n{log}")).is_none());
        assert!(drain_timeout(&format!("{line}\n{}", log.replace(line, ""))).is_none());
        Ok(())
    }

    #[test]
    fn expired_segments_match_injected_pause() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/trace-deadline");
        let temp = private_dir().tempdir()?;
        let mut seen = BTreeSet::new();
        for (boot, name, expected) in [
            (1, "gap", "generation=1, direct=18048, plain_direct=4525, transition=62681149, before_batch=62703722, batch_with_drain=6288314, total_ticks=68992036"),
            (2, "batch", "generation=2, direct=19619, plain_batch=18871746, transition=355, before_batch=18891720, batch_with_drain=72176832, total_ticks=91068552"),
        ] {
            let mut log = String::new();
            GzDecoder::new(File::open(archive.join(format!("{name}.log.gz")))?)
                .take(8 * 1024 * 1024 + 1).read_to_string(&mut log)?;
            let rc = fs::read_to_string(archive.join(format!("{name}.rc")))?;
            assert_eq!(rc.trim(), "2");
            fs::write(temp.path().join(format!("{boot}.rc")), rc)?;
            fs::write(temp.path().join(format!("{boot}.log")), &log)?;
            let err = read_boot(temp.path(), boot, &mut seen, Profile::Paired).unwrap_err();
            assert!(err.to_string().contains(&format!("peer lines before failure={boot}, {expected}, log_sha256=")));
            assert!(seen.is_empty());
            let line = log.lines().find(|l| l.starts_with("peer-expired ")).unwrap();
            for invalid in [
                "peer-expired 0 1 1 62500000 62500002",
                "peer-expired 101 1 1 62500000 62500002",
                "peer-expired 2 1 1 5 7",
                "peer-expired 2 1 1 62500000 62500001",
                "peer-expired 2 1 1 18446744073709551615 62500000",
                "peer-expired 2 1 1 62500000",
                "peer-expired 2 1 1 62500000 62500002 3",
            ] {
                assert!(drain_timeout(&log.replace(line, invalid)).is_none());
            }
            assert!(drain_timeout(&format!("{line}\n{log}")).is_none());
            assert!(drain_timeout(&format!("{line}\n{}", log.replace(line, ""))).is_none());
        }
        Ok(())
    }

    #[test]
    fn drain_deadline_requires_matching_evidence() -> Result<()> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-rerun");
        let mut seen = BTreeSet::new();
        for (n, peer) in [(8, 49), (11, 15)] {
            let raw = fs::read_to_string(path.join(format!("{n}.log")))?;
            let hash = format!("{:x}", Sha256::digest(raw.as_bytes()));
            let err = read_boot(&path, n, &mut seen, Profile::Paired).unwrap_err();
            assert_eq!(err.to_string(),format!("paired trace drain deadline, peer lines before failure={peer}, log_sha256={hash}"));
            assert!(seen.is_empty());
            assert_eq!(
                drain_timeout(&raw.replacen("FAIL paired", "FAIL other", 1)),
                None
            );
            assert_eq!(
                drain_timeout(&raw.replace("FAIL [board=", "PASS [board=")),
                None
            );
            assert_eq!(
                drain_timeout(&raw.replace("peer 001 status", "peer 002 status")),
                None
            );
            assert_eq!(drain_timeout(&format!("{raw}{raw}")), None);
            for conflict in ["PASS [board=other]: stale", "FAIL [board=other]: stale"] {
                assert!(drain_timeout(&format!("{conflict}\n{raw}")).is_none());
                assert!(drain_timeout(&raw.replacen(
                    "=== Serial output ===\n",
                    &format!("=== Serial output ===\n{conflict}\n"),
                    1
                ))
                .is_none());
            }
        }
        Ok(())
    }

    #[test]
    fn reject_missing_and_failed_samples() {
        let d = private_dir().tempdir().unwrap();
        let path = d.path();
        let mut seen = BTreeSet::new();
        assert!(read_boot(path, 1, &mut seen, Profile::Batch).is_err());
        fs::write(path.join("1.rc"), "2\n").unwrap();
        assert!(read_boot(path, 1, &mut seen, Profile::Batch).is_err());
        assert!(measurements(
            "=== Serial output ===\nPASS [board=qemu_virt_aarch64]: 100 ordered batches of 64",
            Profile::Batch
        )
        .is_err());
    }
}

#[cfg(test)]
#[path = "trace_controls.rs"]
mod trace_controls;

#[cfg(test)]
#[path = "trace_register.rs"]
mod trace_register;

#[cfg(test)]
#[path = "trace_ipc_floor.rs"]
mod trace_ipc_floor;

#[cfg(test)]
#[path = "trace_join.rs"]
mod trace_join;

#[cfg(test)]
#[path = "trace_fanout.rs"]
mod trace_fanout;

#[cfg(test)]
#[path = "trace_icount.rs"]
mod trace_icount;

#[cfg(test)]
#[path = "trace_placement.rs"]
mod trace_placement;

#[cfg(test)]
#[path = "trace_host_wait.rs"]
mod host_wait;

#[cfg(test)]
#[path = "trace_interval_wait.rs"]
mod interval_wait;

#[cfg(test)]
#[path = "trace_joint.rs"]
mod joint;

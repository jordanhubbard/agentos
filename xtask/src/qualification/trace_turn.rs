// SPDX-License-Identifier: BSD-2-Clause
//! Diagnostic only. Include the admission interval and the entire
//! lifetime so postponing work cannot masquerade as a faster call.
use super::*;

const HZ: u64 = 62_500_000;
type Row = [u64; 4];

#[path = "trace_ready_drain.rs"]
mod ready_drain;
#[path = "trace_ready_spans.rs"]
mod ready_spans;

// Only inspect the documented refusal. Never convert a failed launcher
// verdict into a qualifying capture, even if every timing row is present.
const IRQ_BOUND: &str = "[rt] lab serial IRQ budget bound";
fn irq_sample(raw: &str, mode: &str) -> Result<(Value, TimingKey, Vec<Row>)> {
    refused_schedule(raw, mode, Some(IRQ_BOUND), false)
}

fn refused_schedule(
    raw: &str,
    mode: &str,
    lab: Option<&str>,
    reduced: bool,
) -> Result<(Value, TimingKey, Vec<Row>)> {
    ensure!(lab.is_some() || reduced);
    use crate::cmd_test::qualification::trace_series::boot_sections;
    use crate::cmd_test::{
        check_pressure_order, BATCH_COMPLETE, SERIAL_COMPLETE, SERIAL_LOSS, SERIAL_RECOVERED,
        TRACE_BOUND, TRACE_REFILLS,
    };
    const REFUSED: &str = "FAIL [board=qemu_virt_aarch64]: missing, conflicting or misplaced pressure refill evidence";
    let (serial, verdict) = boot_sections(raw)?;
    ensure!(verdict == REFUSED && measurements(raw, Profile::Paired).is_err());
    ensure!(!serial.contains("FAIL") && !serial.contains("expired"));
    ensure!(serial
        .lines()
        .filter(|line| line.contains("[rt] lab "))
        .eq(lab));
    let profile = if reduced { "refill8" } else { "stock" };
    let marker = refill_pilot(profile).unwrap_or(TRACE_REFILLS);
    let prefix = lab.map(|line| format!("{line}\n")).unwrap_or_default();
    let binding = format!("{prefix}{marker}\n{TRACE_BOUND}\n");
    ensure!(serial.contains(&binding) && verify_trace_refills(serial).is_err());
    // Remove only the exact additional lab record for reservation checks.
    check_pilot_schedule(&serial.replacen(&prefix, "", 1), profile)?;
    check_pressure_order(serial)?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    for marker in [
        SERIAL_LOSS,
        SERIAL_RECOVERED,
        SERIAL_COMPLETE,
        BATCH_COMPLETE,
    ] {
        ensure!(
            serial.matches(marker).count() == 1,
            "missing or duplicate {marker}"
        );
    }
    let (row, key) = segment_costs(serial, Profile::Paired)?;
    ensure!(
        crate::cmd_test::qualification::trace_series::summaries_match(
            raw,
            &json!({"direct":row["publication"]})
        )
    );
    let rows = if mode == "spans" {
        let (split, _) = trace_slices::call_phases(serial)?;
        check_slice_report(raw, &split)?;
        phases(
            &serial.replacen("[child-spawn-parent] lab batch slices v3\n", "", 1),
            "direct",
            &key,
        )?
    } else {
        phases(serial, mode, &key)?
    };
    Ok((row, key, rows))
}

#[test]
#[ignore = "requires make qualification-trace-irq-turn-replay"]
fn irq_turn() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::boot_sections;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut turns = BTreeSet::new();
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    for (mode, image, other) in [
        (
            "direct",
            "be7483d9728e863a3702cfd050690cfdde0ba5195eceeaf7bbf1b71efe8a5007",
            "yield",
        ),
        (
            "yield",
            "a69e9271bbd2c0d1c9bda0e8f2345b2de38fbd54cd3280df3751e77643758714",
            "direct",
        ),
    ] {
        for n in 1..=3 {
            let name = format!("{mode}{n}");
            ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "2\n");
            let raw = read_transcript(&dir.join(format!("{name}.gz")))?;
            ensure!(trace_image::parse(&raw)
                .context("missing image")?
                .matches_pilot(loader, image));
            let (cost, key, rows) = irq_sample(&raw, mode).with_context(|| name.clone())?;
            ensure!(irq_sample(&raw, other).is_err());
            for field in [
                "[rt] lab serial IRQ budget bound",
                "turn-ticks 50 ",
                "misplaced pressure refill evidence",
                "total=2",
            ] {
                ensure!(
                    irq_sample(&raw.replacen(field, "", 1), mode).is_err(),
                    "accepted missing {field}"
                );
            }
            remember_capture(&mut seen, key, boot_sections(&raw)?.0)?;
            let (_, _, times) = summarize(&rows);
            ensure!(turns.insert(rows));
            println!(
                "{}",
                json!({"boot":name, "cost":cost, "times":times,"launcher_rejected":true})
            );
        }
    }
    Ok(())
}

fn phases(serial: &str, mode: &str, key: &TimingKey) -> Result<Vec<Row>> {
    let mut events = serial.lines().filter(|l| {
        l.contains("turn-ticks")
            || l.contains("lab turn ")
            || (mode != "silent"
                && !mode.starts_with("quiet-")
                && l.contains("[child-spawn-parent] lab "))
            || l.trim_start().starts_with("peer-ipc")
            || l.trim_start().starts_with("batch-ticks")
    });
    let marker = if mode == "silent" {
        "lab turn frozen".to_owned()
    } else if let Some(writer) = mode.strip_prefix("quiet-") {
        format!("lab turn {writer}")
    } else {
        format!("[child-spawn-parent] lab turn {mode}")
    };
    ensure!(events.next() == Some(marker.as_str()), "wrong turn mode");
    let ipc = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
    ensure!(key.iter().all(|(a, b)| a.len() == 100 && b.len() == 100));
    let mut rows = Vec::new();
    let mut total = 0;
    for i in 0..100 {
        let n = i + 1;
        ensure!(events.next() == Some(format!("peer-ipc {n} {} {}", ipc.0[i], ipc.1[i]).as_str()));
        let row = events.next().context("missing turn")?;
        let mut cols = row.split(' ').skip(2);
        let mut ticks = [0u64; 4];
        for t in &mut ticks {
            *t = cols.next().context("short turn")?.parse()?;
            ensure!(*t > 0 && *t < 300 * HZ, "invalid turn interval");
        }
        let [setup, wait, probe, teardown] = ticks;
        ensure!(row == format!("turn-ticks {n} {setup} {wait} {probe} {teardown}"));
        let (a, b) = &key[1];
        ensure!(events.next() == Some(format!("batch-ticks {n} {} {}", a[i], b[i]).as_str()));
        let measured: u64 = key
            .iter()
            .map(|(a, b)| u64::from(a[i]) + u64::from(b[i]))
            .sum();
        ensure!(probe >= measured, "probe shorter than measured work in {n}");
        total += setup + wait + probe + teardown;
        ensure!(total <= 300 * HZ, "lifetime exceeds launch timeout");
        rows.push(ticks);
    }
    ensure!(events.next().is_none(), "extra turn data");
    Ok(rows)
}

fn summarize(rows: &[Row]) -> (u64, u64, Value) {
    let sums: Row = std::array::from_fn(|k| rows.iter().map(|r| r[k]).sum());
    let mut windows: Vec<_> = rows.iter().map(|r| r[1] + r[2]).collect();
    windows.sort_unstable();
    let total = sums.iter().sum();
    let max = windows[99];
    (
        total,
        max,
        json!({"phase_totals":sums,"total":total, "admitted_probe_max":max,
        "admitted_probe_p99":windows[98], "windows_ge_second":windows.iter().filter(|&&x| x>=HZ).count()}),
    )
}

fn isolation(raw: &str, modes: &[usize]) -> Result<()> {
    let starts: Vec<_> = raw
        .match_indices("     Running `")
        .map(|(i, _)| i)
        .filter(|&i| {
            raw[i..]
                .lines()
                .next()
                .unwrap()
                .contains("--log-isolation-probe ")
        })
        .chain([raw.len()])
        .collect();
    ensure!(starts.len() == modes.len() + 1 && !raw[..starts[0]].contains("=== Serial output ==="));
    for (range, mode) in starts.windows(2).zip(modes) {
        let boot = &raw[range[0]..range[1]];
        ensure!(boot
            .lines()
            .next()
            .unwrap()
            .contains(&format!("--log-isolation-probe {mode} ")));
        let (serial, verdict) = boot_sections(boot)?;
        ensure!(verdict.starts_with("PASS [board=qemu_virt_aarch64]:"));
        if *mode == 4 {
            let (_, after) = serial
                .split_once("[rt] log isolation: collector config write fault verified\n")
                .context("missing collector fault")?;
            ensure!(
                after
                    .lines()
                    .filter(|s| *s == "[cc_pd] collector fault: retained full ring after 32 drops")
                    .count()
                    >= 3
            );
        } else {
            ensure!(serial.contains("[rt] log isolation: expected client data fault verified"));
            for marker in crate::cmd_test::LOG_RECOVERY_MARKERS {
                ensure!(serial.contains(marker), "missing recovery receipt {marker}");
            }
        }
    }
    Ok(())
}

fn host_runs(root: &Path, profile: &str) -> Result<()> {
    let read = |name: &str| read_boot_log(root, &format!("{profile}-{name}"), 0);
    let mut fixed = Vec::new();
    for (i, line) in read("qualification-log-cost")?.lines().enumerate() {
        let row: Value = serde_json::from_str(line)?;
        ensure!(row["pair"] == i && row["operations"] == 100000);
        for key in ["counter_ns", "counter_and_ring_ns", "counter_and_fixed_ns"] {
            ensure!(row[key].as_u64().is_some_and(|n| n > 0));
        }
        fixed.push(row["counter_and_fixed_ns"].as_u64().unwrap());
    }
    ensure!(fixed.len() == 30);
    let mut times: [Vec<u64>; 8] = std::array::from_fn(|_| Vec::new());
    for (i, line) in read("qualification-log-boundaries")?.lines().enumerate() {
        let row: Value = serde_json::from_str(line)?;
        let round = i / 8;
        let mode = (round + i % 8) % 8;
        ensure!(
            row["round"] == round
                && row["length"] == [19, 75][mode & 1]
                && row["wrap"] == (mode >> 1) & 1
                && row["partial"] == mode >> 2
                && row["operations"] == 100000
        );
        times[mode].push(
            row["elapsed_ns"]
                .as_u64()
                .filter(|n| *n > 0)
                .context("host clock")?,
        );
    }
    ensure!(times.iter().all(|v| v.len() == 32));
    let median = |mut v: Vec<u64>| {
        v.sort_unstable();
        (v[v.len() / 2 - 1] as f64 + v[v.len() / 2] as f64) / 200000.0
    };
    println!(
        "HOST {profile} fixed16={} boundaries={:?}",
        median(fixed),
        times.map(median)
    );
    isolation(&read("test-log-isolation")?, &[1, 2, 3])?;
    isolation(&read("test-log-collector-fault")?, &[4])
}

#[test]
#[ignore = "requires six instrumented requester turns"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    for profile in ["stock", "words"] {
        host_runs(&dir.join("boundaries"), profile)?;
    }
    let root = dir.join("paired");
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let mut seen = BTreeSet::new();
    let mut turns = BTreeSet::new();
    let mut eligible = true;
    for n in 1..=3 {
        let mut control = None;
        for (mode, image) in ["direct", "yield"].into_iter().zip(TURN_IMAGES) {
            let id = format!("{mode}-{n}");
            let raw = read_receipt(&root, &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("turn image")?
                .matches_pilot(loader, image));
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, "stock")?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
            let rows = phases(serial, mode, &key)?;
            let (total, worst, times) = summarize(&rows);
            let ipc = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
            let budget = post::direct_budget(&key[0], &ipc.1)?;
            let pass = ["publication", "batch", "combined"]
                .iter()
                .all(|k| cost[k]["within_cost_target"] == true);
            if let Some((base, limit)) = control {
                eligible &= pass && total <= base && worst <= limit;
            } else {
                control = Some((total, worst));
            }
            println!("TURN {id} {times} {budget} costs={pass}");
            ensure!(turns.insert(rows), "duplicate turns");
            remember_capture(&mut seen, key, serial)?;
        }
    }
    println!("TURN_PILOT_ELIGIBLE {eligible}");
    Ok(())
}

#[test]
fn turn_records_cover_measured_work() -> Result<()> {
    let mut log = String::from("[child-spawn-parent] lab turn direct\n");
    for i in 1..=100 {
        log.push_str(&format!(
            "peer-ipc {i} 1 2\nturn-ticks {i} 4 2 12 3\nbatch-ticks {i} 3 4\n"
        ));
    }
    let key = [(vec![2; 100], vec![3; 100]), (vec![3; 100], vec![4; 100])];
    let valid = phases(&log, "direct", &key)?;
    let (total, max, _) = summarize(&valid);
    ensure!(total == 2100 && max == 14);
    ensure!(phases(&log, "yield", &key).is_err());
    for bad in [
        "",
        "turn-ticks 2 4 2 12 3\n",
        "turn-ticks 1 4 2 11 3\n",
        "turn-ticks 1 4 2 12 3 0\n",
        "turn-ticks 1 4 0 12 3\n",
        "turn-ticks 1 4 2 18446744073709551615 3\n",
    ] {
        ensure!(phases(
            &log.replacen("turn-ticks 1 4 2 12 3\n", bad, 1),
            "direct",
            &key
        )
        .is_err());
    }
    ensure!(phases(&(log + "turn-ticks 101 4 2 12 3\n"), "direct", &key).is_err());
    Ok(())
}

fn validate_reclaim(rows: &[Row], elapsed: u64) -> Result<()> {
    // Same wait_start. Reclaim is sampled after probing and revocation,
    // before the independent final teardown timestamp.
    let [_, admission, probe, teardown] = *rows.get(49).context("missing silent child")?;
    let probed = admission.checked_add(probe).context("probe overflow")?;
    ensure!(
        admission >= 2 * HZ && elapsed >= probed && elapsed - probed <= teardown,
        "reclaim outside silent generation teardown"
    );
    Ok(())
}

#[test]
fn silent_reclaim_covers_pre_probe_timeout() -> Result<()> {
    let mut rows = vec![[1, 1, 1, 1]; 50];
    rows[49] = [5, 2 * HZ, 42, 9];
    validate_reclaim(&rows, 2 * HZ + 47)?;
    for offset in [41, 52] {
        ensure!(validate_reclaim(&rows, 2 * HZ + offset).is_err());
    }
    rows[49][1] -= 1;
    ensure!(validate_reclaim(&rows, 2 * HZ + 47).is_err());
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-frozen-child-replay"]
fn frozen_child() -> Result<()> {
    use crate::cmd_test::{
        check_child_authority, check_fixed_pressure, check_rx_checkpoints,
        check_serial_child_timeout, live_trace_schedule,
        qualification::trace_series::{
            boot_sections, framed_serial, verified_serial, FROZEN_IMAGES,
        },
    };
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    ensure!(fs::read_to_string(root.join("refused.rc"))? == "2\n");
    let refused = read_transcript(&root.join("refused.gz"))?;
    let (serial, verdict) = boot_sections(&refused)?;
    ensure!(trace_image::parse(&refused)
        .context("missing refused image")?
        .matches_pilot(loader, FROZEN_IMAGES[3]));
    ensure!(verdict == "FAIL [board=qemu_virt_aarch64]: missing, misplaced or conflicting serial isolation evidence");
    ensure!(check_rx_checkpoints(serial, false).is_err());
    check_rx_checkpoints(
        &serial.replace("[child-spawn-parent] lab turn frozen\n", ""),
        false,
    )?;
    ensure!(verified_serial(&refused).is_err());
    let mut seen = BTreeSet::new();
    let mut turns = BTreeSet::new();
    for (name, index) in [
        ("frozen1", 0),
        ("control1", 1),
        ("control2", 1),
        ("frozen2", 0),
        ("silent", 2),
        ("stock", 3),
    ] {
        ensure!(fs::read_to_string(root.join(format!("{name}.rc")))? == "0\n");
        let raw = read_transcript(&root.join(format!("{name}.gz")))?;
        let image = if index == 3 {
            "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87"
        } else {
            FROZEN_IMAGES[index]
        };
        ensure!(trace_image::parse(&raw)
            .context("missing image")?
            .matches_pilot(loader, image));
        let serial = framed_serial(&raw)?;
        if index == 3 {
            let (cost, key) = measurements(&raw, Profile::Paired)?;
            remember_capture(&mut seen, key, serial)?;
            for lab in FROZEN_IMAGES {
                ensure!(verified_serial(&raw.replace(image, lab)).is_err());
            }
            println!("{}", json!({"boot":name,"cost":cost}));
            continue;
        }
        let silent = index == 2;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, !silent)?;
        verify_idle_slot(serial, !silent)?;
        verify_status_receipt(serial)?;
        live_trace_schedule(serial)?;
        verify_trace_refills(serial)?;
        let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
        let mode = if silent {
            "silent"
        } else if index == 1 {
            "direct"
        } else {
            "frozen"
        };
        let rows = phases(serial, mode, &key)?;
        ensure!(phases(
            &serial.replace("turn-ticks 50 ", "turn-ticks 51 "),
            mode,
            &key
        )
        .is_err());
        if let Some(ticks) = check_serial_child_timeout(serial, silent)? {
            validate_reclaim(&rows, ticks)?;
            verify_rx_writes(&raw, false)?;
            check_rx_checkpoints(serial, false)?;
            ensure!(
                raw.lines()
                    .filter(|line| *line
                        == format!("[xtask:test] lab serial child 50 reclaimed in {ticks} ticks"))
                    .count()
                    == 1
            );
        }
        let (_, _, times) = summarize(&rows);
        println!("{}", json!({"boot":name,"cost":cost,"times":times}));
        ensure!(turns.insert(rows));
        remember_capture(&mut seen, key, serial)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-turn-tag-replay"]
fn replay_turn_tag() -> Result<()> {
    use crate::cmd_test::{batch_record, check_pressure_order, LOG_RECOVERY_MARKERS};
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87";
    let trial = "607a3cafb1e8aedb4e857bf905dd144edc50062066618b30d26eb2d837b4561f";
    let mut seen = BTreeSet::new();
    let counts = screen_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("trial", Some((loader, trial))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    ensure!(counts == [1, 1], "unexpected archived cost counts");
    let read = |name: &str| -> Result<String> {
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "0\n");
        read_transcript(&dir.join(format!("{name}.gz")))
    };
    let raw = read("restored")?;
    ensure!(trace_image::parse(&raw)
        .context("missing restored image")?
        .matches_pilot(loader, stock));
    let serial = framed_serial(&raw)?;
    let (cost, key) = driver_measurements(&raw)?;
    remember_capture(&mut seen, key, serial)?;
    println!("RESTORED {cost}");
    isolation(&read("isolation")?, &[1, 2, 3])?;
    let raw = read("recovery")?;
    let (serial, verdict) = boot_sections(&raw)?;
    ensure!(verdict.starts_with("PASS [board=qemu_virt_aarch64]:"));
    // boot_sections consumes the newline immediately before the footer.
    // Preserve it when the final recovery record ends at that boundary.
    let serial = format!("{serial}\n");
    for marker in LOG_RECOVERY_MARKERS {
        ensure!(
            serial.contains(marker),
            "missing recovery evidence {marker}"
        );
    }
    // All decisions and clock values survive. Change only the producer
    // label of the second record in a pair, including the final pair.
    let raw = read_receipt(&dir.join("paired"), "trial-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pressure_order(serial)?;
    for generation in 1..=100 {
        let record = batch_record(generation);
        let other = record.replace("child_spawn_parent", "operator_session");
        let wrong = serial.replacen(&record, &other, 1);
        ensure!(wrong != serial && check_pressure_order(&wrong).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-yield-words-replay"]
fn yield_words() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{FROZEN_IMAGES, WORD_TURN_IMAGES};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    writer_series(
        &root,
        "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
        "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87",
        [FROZEN_IMAGES[1], WORD_TURN_IMAGES[0], WORD_TURN_IMAGES[1]],
        "words",
        &mut BTreeSet::new(),
    )?;
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-carry-replay"]
fn carry() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::CARRY_IMAGES;
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let [control, first, silent, scalar, quiet] = CARRY_IMAGES;
    let mut seen = BTreeSet::new();
    let mut eligible = false;
    for (dir, mode, images) in [
        (root.clone(), "carry", [control, first, silent]),
        (root.join("scalar"), "scalar", [control, scalar, quiet]),
    ] {
        eligible |= writer_series(
            &dir,
            "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e",
            "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf",
            images,
            mode,
            &mut seen,
        )?;
    }
    if std::env::var_os("CARRY_SCREEN").is_some() {
        ensure!(
            eligible,
            "neither writer passed all paired costs and lifetime checks"
        );
    }
    Ok(())
}

fn writer_series(
    root: &std::path::Path,
    loader: &str,
    stock: &str,
    images: [&str; 3],
    writer: &str,
    seen: &mut BTreeSet<crate::cmd_test::qualification::trace_series::CaptureKey>,
) -> Result<bool> {
    use crate::cmd_test::{
        check_child_authority, check_fixed_pressure, check_rx_checkpoints,
        check_serial_child_timeout, live_trace_schedule,
        qualification::trace_series::{framed_serial, verified_serial},
    };
    let mut totals = std::collections::BTreeMap::new();
    let mut costs_pass = true;
    let quiet = format!("quiet-{writer}");
    let mut lifetimes = BTreeSet::new();
    for name in [
        "trial1", "control1", "control2", "trial2", "trial3", "control3", "silent", "stock",
    ] {
        ensure!(fs::read_to_string(root.join(format!("{name}.rc")))? == "0\n");
        let raw = read_transcript(&root.join(format!("{name}.gz")))?;
        let (mode, image) = match name {
            "silent" => (quiet.as_str(), images[2]),
            "stock" => ("stock", stock),
            n if n.starts_with("control") => ("direct", images[0]),
            _ => (writer, images[1]),
        };
        ensure!(trace_image::parse(&raw)
            .context("missing image")?
            .matches_pilot(loader, image));
        let serial = framed_serial(&raw)?;
        if mode == "stock" {
            let (cost, key) = measurements(&raw, Profile::Paired)?;
            remember_capture(seen, key, serial)?;
            for lab in images {
                ensure!(verified_serial(&raw.replace(image, lab)).is_err());
            }
            println!("TURN {name} {cost}");
            continue;
        }
        let silent = name == "silent";
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, !silent)?;
        verify_idle_slot(serial, !silent)?;
        verify_status_receipt(serial)?;
        live_trace_schedule(serial)?;
        verify_trace_refills(serial)?;
        let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
        let rows = phases(serial, mode, &key)?;
        ensure!(phases(
            &serial.replace("turn-ticks 50 ", "turn-ticks 49 "),
            mode,
            &key
        )
        .is_err());
        if let Some(ticks) = check_serial_child_timeout(serial, silent)? {
            // This trial waits AFTER both arms. Wait start and reclaim
            // are both inside teardown. Earlier freeze trials differ.
            ensure!(ticks >= 2 * HZ && ticks <= rows[49][3]);
            verify_rx_writes(&raw, false)?;
            check_rx_checkpoints(serial, false)?;
            ensure!(
                raw.lines()
                    .filter(|line| *line
                        == format!("[xtask:test] lab serial child 50 reclaimed in {ticks} ticks"))
                    .count()
                    == 1
            );
        }
        let (total, _, times) = summarize(&rows);
        totals.insert(name, total);
        if name.starts_with("trial") {
            costs_pass &= ["publication", "batch", "combined"]
                .iter()
                .all(|k| cost[*k]["within_cost_target"] == true);
        }
        let max = rows.iter().map(|r| r.iter().sum::<u64>()).max().unwrap();
        println!(
            "TURN {name} {}",
            json!({"cost":cost,"times":times,"max":max})
        );
        ensure!(lifetimes.insert(rows));
        remember_capture(seen, key, serial)?;
    }
    let lifetime = (1..=3)
        .all(|i| totals[format!("trial{i}").as_str()] <= totals[format!("control{i}").as_str()]);
    println!("WRITER {writer} costs={costs_pass} lifetime={lifetime}");
    Ok(costs_pass && lifetime)
}

#[test]
#[ignore = "requires make qualification-trace-irq-eight-replay"]
fn irq_eight() -> Result<()> {
    factor_series(false)
}

#[test]
#[ignore = "requires make qualification-trace-ready-irq-replay"]
fn ready_irq() -> Result<()> {
    factor_series(true)
}

fn factor_series(ready: bool) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        boot_sections, verified_serial, CARRY_IMAGES, IRQ_EIGHT_IMAGES, READY_IRQ_IMAGES,
    };
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let mut seen = BTreeSet::new();
    let mut lifetimes = BTreeSet::new();
    let mut eligible = [true; 4];
    let [eight, irq, both] = IRQ_EIGHT_IMAGES;
    let images = if ready {
        READY_IRQ_IMAGES
    } else {
        [CARRY_IMAGES[0], eight, irq, both]
    };
    for round in 1..=3 {
        let mut control = None;
        for (index, (arm, image)) in ["active56", "active8", "irq56", "irq8"]
            .into_iter()
            .zip(images)
            .enumerate()
        {
            let name = format!("{arm}-{round}");
            let refused = ready || index != 0;
            ensure!(
                fs::read_to_string(root.join(format!("{name}.rc")))?
                    == if refused { "2\n" } else { "0\n" }
            );
            let raw = read_transcript(&root.join(format!("{name}.gz")))?;
            ensure!(
                trace_image::parse(&raw)
                    .context("missing image")?
                    .matches_pilot(loader, image),
                "{name} image"
            );
            let (serial, verdict) = boot_sections(&raw)?;
            let (cost, key, rows) = if refused {
                let receipt = format!("[rt] lab serial OPEN {arm}");
                let lab = if ready {
                    Some(receipt.as_str())
                } else {
                    arm.starts_with("irq").then_some(IRQ_BOUND)
                };
                let reduced = arm.ends_with('8');
                let parse = |log: &str| refused_schedule(log, "direct", lab, reduced);
                if ready {
                    let wrong = if arm.starts_with("irq") {
                        arm.replace("irq", "active")
                    } else {
                        arm.replace("active", "irq")
                    };
                    ensure!(parse(
                        &raw.replace(&receipt, &format!("[rt] lab serial OPEN {wrong}"))
                    )
                    .is_err());
                    ensure!(parse(&raw.replace(&format!("{receipt}\n"), "")).is_err());
                }
                ensure!(parse(&format!("{raw}\n[xtask:test] batch timing invalid")).is_err());
                let other = if lab == Some(IRQ_BOUND) {
                    None
                } else {
                    Some(IRQ_BOUND)
                };
                ensure!(refused_schedule(&raw, "direct", other, reduced).is_err());
                ensure!(refused_schedule(&raw, "direct", lab, !reduced).is_err());
                ensure!(
                    parse(&raw.replace(verdict, "FAIL [board=qemu_virt_aarch64]: other")).is_err()
                );
                parse(&raw).with_context(|| name.clone())?
            } else {
                ensure!(verdict.starts_with("PASS [board=qemu_virt_aarch64]:"));
                check_pilot_schedule(serial, "stock")?;
                verify_idle_slot(serial, true)?;
                verify_status_receipt(serial)?;
                let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
                let rows = phases(serial, "direct", &key)?;
                (cost, key, rows)
            };
            ensure!(phases(
                &serial.replace("turn-ticks 50 ", "turn-ticks 49 "),
                "direct",
                &key
            )
            .is_err());
            remember_capture(&mut seen, key, serial)?;
            let (total, _, times) = summarize(&rows);
            ensure!(lifetimes.insert(rows));
            let lifetime_ok = total <= *control.get_or_insert(total);
            let costs_ok = ["publication", "batch", "combined"]
                .iter()
                .all(|k| cost[*k]["within_cost_target"] == true);
            eligible[index] &= costs_ok && lifetime_ok;
            println!(
                "FACTOR {}",
                json!({"name":name,"refused":refused,"cost":cost,"times":times,"ticks":total,"costs_ok":costs_ok,"lifetime_ok":lifetime_ok})
            );
        }
    }
    ensure!(fs::read_to_string(root.join("stock.rc"))? == "0\n");
    let raw = read_transcript(&root.join("stock.gz"))?;
    ensure!(trace_image::parse(&raw)
        .context("missing stock")?
        .matches_pilot(loader, stock));
    let (_, key) = measurements(&raw, Profile::Paired)?;
    remember_capture(&mut seen, key, verified_serial(&raw)?)?;
    for lab in images {
        ensure!(verified_serial(&raw.replace(stock, lab)).is_err());
    }
    if std::env::var_os("TRACE_IRQ_EIGHT_SCREEN").is_some() {
        ensure!(
            eligible[1..].contains(&true),
            "no variant meets all paired cost and lifetime limits across three rounds"
        );
    }
    Ok(())
}

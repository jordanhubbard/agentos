// SPDX-License-Identifier: BSD-2-Clause
//! Preserve the failed RX boot even when make -k continued to other boards.
use super::*;

const INTERLEAVED: &str = "09392d5e87b39096fca651bac5a8f552bc519431d915d8103e848894c2d8e7ff";

#[test]
#[ignore = "requires make qualification-trace-park-poll-replay"]
fn park_poll() -> Result<()> {
    use crate::cmd_test::{
        check_serial_child_timeout,
        qualification::trace_series::{framed_serial, verified_serial, PARK_IMAGES},
    };
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for (name, image, counts) in [
        ("poll1", PARK_IMAGES[0], "12"),
        ("two1", PARK_IMAGES[1], "20 13"),
        ("silent", PARK_IMAGES[2], "82 2"),
        (
            "stock",
            "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87",
            "",
        ),
    ] {
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "0\n");
        let raw = read_transcript(&dir.join(format!("{name}.gz")))?;
        ensure!(trace_image::parse(&raw)
            .context("missing image")?
            .matches_pilot(LOADER, image));
        let serial = framed_serial(&raw)?;
        let marker = format!("lab park-poll {counts}");
        let mut rows = serial.lines().filter(|line| line.contains("park-poll"));
        if counts.is_empty() {
            ensure!(rows.next().is_none());
            measurements(&raw, Profile::Paired)?;
            // Challenge each exclusion separately using the normal control.
            ensure!(verified_serial(&format!("{raw}\nlab park-poll 0")).is_err());
            for lab in PARK_IMAGES {
                ensure!(verified_serial(&raw.replace(image, lab)).is_err());
            }
        } else {
            ensure!(rows.eq([marker.as_str()]));
            ensure!(verified_serial(&raw).is_err());
        }
        let silent = name == "silent";
        let reclaim = check_serial_child_timeout(serial, silent)?;
        if let Some(ticks) = reclaim {
            ensure!(
                raw.lines()
                    .filter(|l| *l
                        == format!("[xtask:test] lab serial child 50 reclaimed in {ticks} ticks"))
                    .count()
                    == 1
            );
            verify_rx_writes(&raw, false)?;
            check_rx_checkpoints(serial, false)?;
        }
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, !silent)?;
        verify_idle_slot(serial, !silent)?;
        verify_status_receipt(serial)?;
        live_trace_schedule(serial)?;
        verify_trace_refills(serial)?;
        let (row, key) = segment_costs(serial, Profile::Paired)?;
        ensure!(summaries_match(&raw, &row));
        remember_capture(&mut seen, key, serial)?;
        println!(
            "{}",
            json!({"boot":name,"early":counts,"reclaim_ticks":reclaim,"costs":row})
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-serial-child-replay"]
fn serial_child_recovery() -> Result<()> {
    use crate::cmd_test::check_serial_child_timeout;
    use crate::cmd_test::qualification::trace_series::{framed_serial, SERIAL_STALL_IMAGE};
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let read = |name: &str| -> Result<String> {
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "0\n");
        read_transcript(&dir.join(format!("{name}.gz")))
    };
    let ordinary = read("ordinary")?;
    record(
        &mut BTreeSet::new(),
        "ordinary",
        &ordinary,
        "f81caf59cb2fba01175179e1b7110969b090191b3d01b6e28c9cc1e63f3553de",
        false,
        false,
    )?;
    let raw = read("silent")?;
    ensure!(trace_image::parse(&raw)
        .context("missing image")?
        .matches_pilot(LOADER, SERIAL_STALL_IMAGE));
    let serial = framed_serial(&raw)?;
    let ticks = check_serial_child_timeout(serial, true)?.context("missing reclaim")?;
    let marker = format!("serial-timeout 50 {ticks}");
    let host = format!("[xtask:test] lab serial child 50 reclaimed in {ticks} ticks");
    ensure!(raw.lines().filter(|line| *line == host).count() == 1);
    ensure!(rx_serial(&raw).is_err());
    ensure!(check_serial_child_timeout(serial, false).is_err());
    ensure!(check_serial_child_timeout(rx_serial(&ordinary)?, true).is_err());
    for changed in [
        serial.replace(&marker, ""),
        serial.replace(&marker, &format!("{marker}\n{marker}")),
        serial.replace(&marker, "serial-timeout 51 125000000"),
        serial.replace(&marker, "serial-timeout 50 124999999"),
        serial.replace(&marker, "serial-timeout 50 187500001"),
        serial.replace(&marker, &format!("{marker} extra")),
        format!("{marker}\n{}", serial.replace(&marker, "")),
    ] {
        ensure!(check_serial_child_timeout(&changed, true).is_err());
    }
    verify_rx_writes(&raw, false)?;
    check_rx_checkpoints(serial, false)?;
    check_child_authority(serial, false)?;
    check_fixed_pressure(serial, false)?;
    verify_idle_slot(serial, false)?;
    verify_status_receipt(serial)?;
    live_trace_schedule(serial)?;
    verify_trace_refills(serial)?;
    let (row, _) = segment_costs(serial, Profile::Paired)?;
    ensure!(summaries_match(&raw, &row));
    println!(
        "{}",
        json!({"boot":"silent","reclaim_ticks":ticks,"costs":row})
    );
    Ok(())
}

fn transfer_gate(seen: &mut BTreeSet<CaptureKey>) -> Result<()> {
    let prior = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec29/cm5-native-transfer");
    for (name, generation, finished, boundary, other) in [
        ("gate", 76, 62_705_203, "signal", "before_signal"),
        ("rx-repeat", 22, 69_285_469, "before_signal", "signal"),
    ] {
        let raw = read_transcript(&prior.join(format!("{name}.gz")))?;
        ensure!(fs::read_to_string(prior.join(format!("{name}.rc")))? == "2\n");
        let verify = |log: &str| rx_failure(log, INTERLEAVED, generation, finished, boundary);
        let report = verify(&raw).with_context(|| name.to_owned())?;
        ensure!(rx_failure(&raw, INTERLEAVED, generation, finished, other).is_err());
        for altered in [
            raw.replacen("lab RX input sent 1\n", "", 1),
            raw.replacen(
                "lab RX input sent 1\n",
                "lab RX input sent 1\nlab RX input sent 2\n",
                1,
            ),
            raw.replace("\"yields\":0", "\"yields\":1"),
            raw.replace("peer-cutoff ", "peer-cutoff 0 "),
            raw.replace(INTERLEAVED, ORDINARY),
            raw.replace(
                &format!("\"first_expired_boundary\":\"{boundary}\""),
                &format!("\"first_expired_boundary\":\"{other}\""),
            ),
        ] {
            ensure!(verify(&altered).is_err(), "{name} accepted altered failure");
        }
        println!("{}", json!({"boot":name,"expired":report}));
    }
    let raw = read_transcript(&prior.join("rx-prior.gz"))?;
    ensure!(fs::read_to_string(prior.join("rx-prior.rc"))? == "0\n");
    record(seen, "rx-prior", &raw, INTERLEAVED, false, false)?;
    Ok(())
}

#[test]
fn serial_rx_expiry_boundaries() -> Result<()> {
    transfer_gate(&mut BTreeSet::new())
}

// The two windows are disjoint in this profile. Their sum measures
// exposure within a generation, not a prediction for another order.
fn window_load(raw: &str) -> Result<Value> {
    let serial = rx_serial(raw)?;
    let (plain, traced) = crate::cmd_test::timing_rows(serial, "window-ticks ")?;
    let (base, published) = crate::cmd_test::timing_rows(serial, "peer-ticks ")?;
    let (_, returned) = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
    let (plain_batch, _) = crate::cmd_test::timing_rows(serial, "batch-ticks ")?;
    let mut joint = Vec::new();
    let mut even = Vec::new();
    for (i, (&p, &t)) in plain.iter().zip(&traced).enumerate() {
        ensure!(p < 62_500_000 && t < 62_500_000);
        joint.push(p + t);
        // Only even generations had a 64-call intervening control.
        if i % 2 == 1 && t + plain_batch[i] >= 62_500_000 {
            even.push(i + 1);
        }
    }
    let (index, total) = joint
        .iter()
        .enumerate()
        .max_by_key(|(_, v)| *v)
        .context("empty windows")?;
    Ok(json!({
        "max_generation": index + 1, "plain": plain[index], "traced": traced[index],
        "sum": total,
        "sum_at_least_one_second": joint.iter().filter(|&&v| v >= 62_500_000).count(),
        "even_traced_plus_plain_batch_at_least_one_second": even,
        "direct_rates": before::direct_rates(&base, &published, &returned)?,
        "direct_crossings": before::direct_crossings(&base, &published, &returned)?,
    }))
}

#[test]
#[ignore = "requires grouped serial RX captures"]
fn yield_window() -> Result<()> {
    window_trials(false)
}

#[test]
#[ignore = "requires grouped serial RX captures and all candidate costs"]
fn yield_window_screen() -> Result<()> {
    window_trials(true)
}

fn window_trials(screen: bool) -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    transfer_gate(&mut seen)?;
    let mut passed = Vec::new();
    let mut missed = Vec::new();
    const STOCK: &str = "ae6590fe975744dc9f4b8870dcd97cbd06e4d95e83c05a84ea40e1e4144c3fe2";
    const YIELD: &str = "07922e209465e396e607d7f535864b6b265cccca5c2ef61eaa8355a3ac150667";
    for (name, image) in [
        ("stock-1", STOCK),
        ("yw-1", YIELD),
        ("yw-2", YIELD),
        ("stock-2", STOCK),
        ("stock-3", STOCK),
        ("yw-3", YIELD),
        (
            "yw-pressure",
            "cdfc627683350f80065631ae211d3293ead8470b2b4a2c1e0b61bcba40899944",
        ),
        (
            "stock-pressure",
            "50c3dd821e3a017ecb4636ff1fe34dec10187e62ea9069bc03826560cf029b4e",
        ),
    ] {
        let raw = read_boot_log(&dir, name, 0)?;
        let row = record(
            &mut seen,
            name,
            &raw,
            image,
            true,
            name.ends_with("pressure"),
        )?;
        let ok = [
            &row["publication"],
            &row["batch"],
            &row["combined"],
            &row["combined"]["window"],
        ]
        .iter()
        .all(|r| r["within_cost_target"] == true);
        if ok {
            passed.push(name);
        } else if name.starts_with("yw-") {
            missed.push(name);
        }
        println!(
            "{}",
            json!({"trial":name,"window_ticks":window_load(&raw)?,"costs_met":ok})
        );
    }
    println!(
        "{}",
        json!({"met_all_limits":passed,"candidate_misses":missed})
    );
    ensure!(
        !screen || missed.is_empty(),
        "candidate missed cost limits on {missed:?}"
    );
    Ok(())
}

fn gate_failure(gate: &str, generation: u64, total: u64) -> Result<Value> {
    ensure!((41..90).contains(&generation));
    rx_failure(gate, ORDINARY, generation, total, "before_signal")
}

fn rx_failure(
    gate: &str,
    image: &str,
    generation: u64,
    total: u64,
    boundary: &str,
) -> Result<Value> {
    const LAUNCH: &str = "[xtask:test] Launching QEMU for board=qemu_virt_aarch64...\n";
    let (prior, _) = gate
        .split_once("[xtask:test] trace-images-v2 ")
        .context("missing image")?;
    ensure!(prior.ends_with(LAUNCH) && gate.matches("trace-images-v2").count() == 1);
    let start = prior.len() - LAUNCH.len();
    let (boot, rest) = gate[start..]
        .split_once("make[1]: ***")
        .context("missing failed target")?;
    ensure!(
        rest.lines()
            .next()
            .is_some_and(|l| l.ends_with(": test-child-spawn] Error 1"))
            && rest
                .lines()
                .skip(1)
                .find(|l| !l.starts_with("make[1]: Leaving directory "))
                .is_some_and(
                    |l| l.starts_with("make: ***") && l.ends_with(": test-serial-rx] Error 2")
                )
    );
    ensure!(trace_image::parse(boot)
        .context("RX image")?
        .matches_pilot(LOADER, image));
    let (serial, _) = boot_sections(boot)?;
    let mut sent = boot.lines().filter(|l| {
        l.starts_with("lab RX")
            || *l == "=== Serial output ==="
            || l.starts_with("[xtask:test] QEMU pid=")
    });
    ensure!(sent
        .next()
        .is_some_and(|s| s.starts_with("[xtask:test] QEMU pid=")));
    // The host injects on batch 10 and 50. The guest checks at 40 and 90.
    ensure!(sent.next() == Some("lab RX input sent 1"));
    if generation >= 50 {
        ensure!(sent.next() == Some("lab RX input sent 2"));
    }
    ensure!(sent.eq(["=== Serial output ==="]));
    let (last, _, Some(report)) = drain_failure(boot).context("invalid deadline record")? else {
        anyhow::bail!("missing deadline breakdown");
    };
    ensure!(
        (10..=90).contains(&generation)
            && generation % 2 == 0
            && u64::from(last) == generation
            && report["generation"] == generation
            && report["finished"] == total
            && report["first_expired_boundary"] == boundary
            && report["yields"] == 0
    );
    let mut events = serial.lines().filter_map(|line| {
        if let Some((kind, _)) = crate::cmd_test::collector_records(line).next() {
            return Some(kind);
        }
        line.trim_start()
            .starts_with("[child-spawn-parent] lab ")
            .then_some(line)
    });
    for n in 1..=generation {
        ensure!(events.next() == Some("peer") && events.next() == Some("batch"));
        if n == 40 {
            ensure!(events.next() == Some("[child-spawn-parent] lab first IRQ payload OK"));
        }
    }
    ensure!(events.next().is_none());
    let diagnostic = drain_diagnostic(serial, DRAIN_FAILURE).context("live diagnostic")?;
    for (key, value) in report.as_object().context("missing fields")? {
        ensure!(&diagnostic[key] == value);
    }
    let ticks = diagnostic["ticks"]
        .as_object()
        .context("missing components")?;
    ensure!(
        ticks
            .values()
            .map(Value::as_u64)
            .collect::<Option<Vec<_>>>()
            .context("bad timing")?
            .iter()
            .sum::<u64>()
            == total
    );
    Ok(diagnostic)
}

fn historical(dir: &Path) -> Result<()> {
    for (source, name, generation, ticks) in [
        ("cm5-tile-reply", "gate", 80, 65_671_095),
        ("cm5-tile-reply", "sologate", 84, 68_864_982),
        ("cm5-retire", "gate", 70, 68_145_783),
    ] {
        let prior = dir.join("..").join(source);
        let raw = read_transcript(&prior.join(format!("{name}.gz")))?;
        ensure!(fs::read_to_string(prior.join(format!("{name}.rc")))? == "2\n");
        let report =
            gate_failure(&raw, generation, ticks).with_context(|| format!("{source}/{name}"))?;
        let irq = "[child-spawn-parent] lab first IRQ payload OK";
        let next = crate::cmd_test::batch_record(41);
        let (prefix, tail) = raw
            .split_once("[xtask:test] trace-images-v2 ")
            .context("missing image")?;
        let moved = tail
            .replacen(irq, "", 1)
            .replacen(&next, &format!("{next}\n{irq}"), 1);
        for changed in [
            moved,
            tail.replace("lab RX input sent 2", "lab RX input sent 1"),
            tail.replace("peer-cutoff ", "peer-cutoff 0 "),
            tail.replace(ORDINARY, ADJACENT),
            tail.replace(": test-serial-rx] Error 2", ": other] Error 2"),
            tail.replace(
                "FAIL [board=qemu_virt_aarch64]",
                "PASS [board=qemu_virt_aarch64]",
            ),
        ] {
            ensure!(gate_failure(
                &format!("{prefix}[xtask:test] trace-images-v2 {changed}"),
                generation,
                ticks
            )
            .is_err());
        }
        println!(
            "{}",
            json!({"boot":format!("{source}/{name}"),"expired":report})
        );
    }
    Ok(())
}

#[test]
#[ignore = "archived failed and successful serial RX captures"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    historical(&dir)?;
    historical_pressure(&dir)?;
    injected(&dir)?;
    let mut seen = BTreeSet::new();
    for name in ["rx-repeat", "rx-prior"] {
        let prior = dir.join("../cm5-retire");
        let raw = read_transcript(&prior.join(format!("{name}.gz")))?;
        ensure!(fs::read_to_string(prior.join(format!("{name}.rc")))? == "0\n");
        record(&mut seen, name, &raw, ORDINARY, false, false)?;
    }
    for (name, image) in [
        ("stock-1", ADJACENT),
        ("space-1", SPACE),
        ("space-2", SPACE),
        ("stock-2", ADJACENT),
        ("stock-3", ADJACENT),
        ("space-3", SPACE),
    ] {
        let raw = read_boot_log(&dir, name, 0)?;
        record(&mut seen, name, &raw, image, true, false)?;
    }
    for (name, image, pressure) in [
        ("stock-pressure", BURST_ADJACENT, true),
        (
            "test-serial-rx-adjacent",
            "32f274a775e1bd3071b8d268d40004ad1d89d10a8cfdef649c4b7f36bd04969e",
            false,
        ),
        (
            "test-serial-rx-pressure-adjacent",
            "1630ef55a3a2b15ec5466117e5ab951a076d34ccbadaaa1b7c142b0b074726ae",
            true,
        ),
        (
            "space-diagnostic",
            "f7bed939147a767c373dfca0c9a1f263edda68361520aa405370de06cfd3bc25",
            true,
        ),
    ] {
        let raw = read_boot_log(&dir, name, 0)?;
        record(&mut seen, name, &raw, image, true, pressure)?;
    }
    Ok(())
}

const SPACE: &str = "02833fa7c5165e81f358835811f2180fbdf143a6f66e7c86dcd20120304e5f16";

// This image predates window-expired. The last visible batch cannot
// identify the arm or generation that exhausted the budget.
fn historical_pressure(dir: &Path) -> Result<()> {
    let raw = read_boot_log(dir, "space-pressure", 2)?;
    let image = "765973dcbfdaa9bcac0c70391d6586bac4a26d5399db1585d2c2d84e836c42b9";
    ensure!(trace_image::parse(&raw)
        .context("pressure image")?
        .matches_pilot(LOADER, image));
    let serial = failure_serial(&raw, WINDOW_FAILURE).context("missing window failure")?;
    let prefix = collector_prefix(serial, WINDOW_FAILURE)?;
    ensure!(prefix.before_failure == 122 && prefix.total == 122);
    ensure!(drain_diagnostic(serial, WINDOW_FAILURE).is_none());
    ensure!(
        !raw.contains("window-expired")
            && !raw.contains("trace drain failure")
            && !raw.lines().any(|line| line.starts_with("lab RX"))
    );
    let mut records = 0;
    let mut receipts = Vec::new();
    for line in serial.lines() {
        records += crate::cmd_test::collector_records(line).count();
        if line.trim_start().starts_with("[child-spawn-parent] lab ") {
            receipts.push((records, line));
        }
    }
    ensure!(
        receipts
            == [
                (80, "[child-spawn-parent] lab TX probe 1"),
                (80, "[child-spawn-parent] lab first IRQ payload OK"),
            ]
    );
    ensure!(check(&raw, true, true).is_err());
    println!(
        "{}",
        json!({"boot":"space-pressure","failed":"window","complete_batches":61,
        "host_burst_complete":false,"timing_available":false})
    );
    Ok(())
}

fn injected(dir: &Path) -> Result<()> {
    for (name, image, failure) in [
        (
            "withheld",
            "eeb3c9282543392e3450f40630f585cc9be412c333ff9e17c93cbe092bc320c5",
            DRAIN_FAILURE,
        ),
        (
            "delay-0",
            "453c3df1bbaffd13eaff52c27aae808f3b890677936fbbb51e9a1bf91a1d2926",
            WINDOW_FAILURE,
        ),
        (
            "delay-1",
            "f58e9fa53be24c0c035b3e02ee088c92664f73936a869b7015c4a271572039cb",
            WINDOW_FAILURE,
        ),
    ] {
        let raw = read_boot_log(dir, name, 2)?;
        ensure!(trace_image::parse(&raw)
            .context("injected image")?
            .matches_pilot(LOADER, image));
        let serial = failure_serial(&raw, failure).context("missing failure")?;
        let row = drain_diagnostic(serial, failure).context("missing diagnosis")?;
        ensure!(row["generation"]==2 && raw.matches("trace drain failure").count()==1 &&
            raw.contains(&format!("\n=====================\n\n[xtask:test] trace drain failure {row}\nFAIL [board=")));
        if failure == DRAIN_FAILURE {
            ensure!(
                drain_failure(&raw).is_some() && row["first_expired_boundary"] == "after_signal"
            );
        } else {
            ensure!(
                row["traced"] == (name == "delay-1")
                    && row["first_expired_boundary"] == "batch_end"
            );
            let line = serial
                .lines()
                .find(|l| l.starts_with("window-expired "))
                .context("no counters")?;
            for bad in [
                "window-expired 2 1 5 5 10",
                "window-expired 2 0 10 62500000 62500001",
                "window-expired 2 2 1 62500000 62500001",
                "window-expired 100 1 1 62500000 62500001",
                "window-expired 2 1 1 62500000 62500001 suffix",
            ] {
                ensure!(drain_diagnostic(&serial.replace(line, bad), failure).is_none());
            }
        }
        println!("{}", json!({"boot":name,"injected":row}));
    }
    Ok(())
}

fn record(
    seen: &mut BTreeSet<CaptureKey>,
    name: &str,
    raw: &str,
    image: &str,
    adjacent: bool,
    pressure: bool,
) -> Result<Value> {
    ensure!(
        trace_image::parse(raw)
            .context("missing image")?
            .matches_pilot(LOADER, image),
        "{name} image mismatch"
    );
    let (row, key) = check(raw, adjacent, pressure).with_context(|| name.to_owned())?;
    let peak = longest(raw, &key, adjacent)?;
    check_mutations(raw, adjacent, pressure)?;
    ensure!(check(raw, !adjacent, pressure).is_err());
    ensure!(check(raw, adjacent, !pressure).is_err());
    remember_capture(seen, key, rx_serial(raw)?)?;
    println!("{}", json!({"boot":name,"costs":row,"longest_ticks":peak}));
    Ok(row)
}

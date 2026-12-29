// SPDX-License-Identifier: BSD-2-Clause
//! Preserve the failed RX boot even when make -k continued to other boards.
use super::*;

fn gate_failure(gate: &str, generation: u64, total: u64) -> Result<Value> {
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
        .matches_pilot(LOADER, ORDINARY));
    let (serial, _) = boot_sections(boot)?;
    let mut sent = boot.lines().filter(|l| {
        l.starts_with("lab RX")
            || *l == "=== Serial output ==="
            || l.starts_with("[xtask:test] QEMU pid=")
    });
    ensure!(sent
        .next()
        .is_some_and(|s| s.starts_with("[xtask:test] QEMU pid=")));
    ensure!(sent.eq([
        "lab RX input sent 1",
        "lab RX input sent 2",
        "=== Serial output ==="
    ]));
    let (last, _, Some(report)) = drain_failure(boot).context("invalid deadline record")? else {
        anyhow::bail!("missing deadline breakdown");
    };
    ensure!(
        (41..90).contains(&generation)
            && generation % 2 == 0
            && u64::from(last) == generation
            && report["generation"] == generation
            && report["finished"] == total
            && report["first_expired_boundary"] == "before_signal"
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
) -> Result<()> {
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
    Ok(())
}

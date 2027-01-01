//! Collect final counters while the powered-off VM still owns its drives.
use super::*;

pub(super) fn no_uart(name: &str) -> bool {
    matches!(
        name,
        "inventory-screen" | "inventory-usb" | "deny-screen" | "write-screen" | "verify-screen"
    )
}

fn screen(run: &Run, qmp: &mut Monitor, name: &str) -> Result<()> {
    // Reviewed 1920x1080 OVMF frames. No serial or guest cues on display-only runs.
    let expected = match name {
        "deny-screen" => "3270956e60cc1cf4ed7ce9ce74284ef7b230be5f2acf3fd9536f6d7120800957",
        "verify-screen" => "7363e7c90cd4ba13c33143099d91b7acbd29b0f122a9b2da61834785b90241e9",
        "write-screen" => "e25cf2150d030457d5673dbe91f064915079d5b7fa94d9e1ee125bdfcf6f91ab",
        "inventory-pc" => "8deac47ad26115609c2deca8473a2fb1391e3984a4b1cd404de8785a9a647ba8",
        "inventory-screen" | "inventory-usb" => {
            "7aca92f4e11ad74c43a3d1f7b8699af18fc46b7efdd3e6ac849dcd2e87f2ef68"
        }
        _ => bail!("unknown display scenario {name}"),
    };
    let screen = run.dir.join(format!("{name}.ppm"));
    let start = Instant::now();
    while start.elapsed()
        < Duration::from_secs(if matches!(name, "write-screen" | "verify-screen") {
            380
        } else {
            45
        })
    {
        sleep(Duration::from_millis(400));
        qmp.call("screendump", json!({"filename":screen}))?;
        if sha256_file(&screen)? == expected {
            let first = start.elapsed();
            sleep(Duration::from_secs(8));
            ensure!(
                qmp.call("query-status", json!({}))?["status"] == "running",
                "{name} powered off too early"
            );
            let later = run.dir.join(format!("{name}-later.ppm"));
            qmp.call("screendump", json!({"filename":later}))?;
            ensure!(sha256_file(&later)? == expected, "{name} display changed");
            return run.event(
                json!({"display":name,"ppm_sha256":expected,"uart":!no_uart(name),
                "first_ms":first.as_millis(),"interval_ms":(start.elapsed()-first).as_millis()}),
            );
        }
    }
    bail!("no matching {name} display")
}

fn row<'a>(rows: &'a Value, id: &str) -> Result<&'a Value> {
    let mut matches = rows
        .as_array()
        .context("missing device rows")?
        .iter()
        .filter(|r| r["device"] == id);
    let r = matches
        .next()
        .with_context(|| format!("missing drive {id}"))?;
    ensure!(matches.next().is_none(), "duplicate drive {id}");
    Ok(r)
}

pub(super) fn observe(
    run: &Run,
    q: &mut Command,
    name: &str,
    parent: &Path,
    targets: usize,
    internal: bool,
) -> Result<()> {
    let path = parent.join(format!("{name}.sock"));
    q.args(["-no-shutdown", "-qmp"])
        .arg(format!("unix:{},server=on,wait=off", path.display()));
    let display = no_uart(name) || name == "inventory-pc";
    if display {
        q.args(["-vga", "none", "-device", "VGA,xres=1920,yres=1080"]);
    }
    let start = Instant::now();
    let mut proc = run.launch(q, name)?;
    let mut qmp = Monitor::open(&path, &mut proc)?;
    if display {
        screen(run, &mut qmp, name)?;
    }
    loop {
        let state = qmp.call("query-status", json!({}))?;
        if state["status"] == "shutdown" {
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(420),
            "firmware failed to power down"
        );
        sleep(Duration::from_millis(100));
    }
    if name == "inventory-usb" {
        let attached = qmp.call(
            "qom-get",
            json!({"path":"/machine/peripheral/adapter","property":"attached"}),
        )?;
        ensure!(attached == true, "USB serial adapter detached");
        run.event(json!({"case":name,"usb_serial_attached":attached}))?;
    }
    let devices = qmp.call("query-block", json!({}))?;
    let counters = qmp.call("query-blockstats", json!({}))?;
    qmp.quit(&mut proc)?;
    let mut ids = vec!["boot".to_owned()];
    if internal {
        ids.extend(["sata".to_owned(), "nvme".to_owned()]);
    }
    ids.extend((0..targets).map(|i| format!("t{i}")));
    for id in ids {
        let device = &row(&devices, &id)?["inserted"];
        ensure!(
            device["ro"] == (id == "boot" || (id == "t0" && name == "readonly")),
            "unexpected mode on {id}"
        );
        let stats = &row(&counters, &id)?["stats"];
        run.event(json!({"case":name,"drive":id,"stats":stats}))?;
        if id == "t0"
            && (name.starts_with("write-")
                || matches!(name, "cut" | "cut-read" | "cut-gap")
                || flush_cut(name).is_some())
        {
            ensure!(
                stats["wr_bytes"].as_u64().is_some_and(|n| n > 0)
                    && stats["wr_operations"].as_u64().is_some_and(|n| n > 0),
                "missing target writes"
            );
            ensure!(
                stats["failed_wr_operations"] == u64::from(name == "cut")
                    && stats["failed_rd_operations"]
                        == u64::from(matches!(name, "cut-read" | "cut-gap" | "read-final")),
                "wrong I/O fault counts"
            );
            verify_flush(name, stats)?;
            if name.starts_with("write-") {
                let bytes = device["image"]["virtual-size"]
                    .as_u64()
                    .context("missing target size")?;
                verify_read_volume(bytes, stats)?;
                run.event(json!({"case":name,"target_bytes":bytes,"body_checked":true}))?;
            }
        } else {
            media::desktop::read_only_stats(&id, stats)?;
            if id == "t0"
                && matches!(
                    name,
                    "verify-pc99" | "verify-pi5b" | "verify-tail" | "verify-screen"
                )
            {
                let bytes = device["image"]["virtual-size"]
                    .as_u64()
                    .context("missing disk size")?;
                ensure!(
                    bytes > 0
                        && stats["rd_bytes"].as_u64().is_some_and(|n| n >= bytes)
                        && stats["failed_rd_operations"] == 0,
                    "incomplete disk scan"
                );
            }
        }
    }
    run.event(json!({"case":name,"shutdown":true,"elapsed_ms":start.elapsed().as_millis()}))
}

// Lower bound only. Firmware probes can add reads. Final host hashes
// independently cover every byte including the boot record.
fn verify_read_volume(bytes: u64, stats: &Value) -> Result<()> {
    let body = bytes.checked_sub(4096).context("short target")?;
    let writes = stats["wr_bytes"].as_u64().context("no write count")?;
    let minimum = body
        .checked_mul(2)
        .and_then(|v| v.checked_add(writes))
        .context("invalid read budget")?;
    ensure!(
        body > 0
            && bytes % 512 == 0
            && writes >= 4096
            && writes <= bytes
            && stats["rd_bytes"].as_u64().is_some_and(|n| n >= minimum),
        "missing full disk readback"
    );
    Ok(())
}

#[test]
fn full_scan_cannot_be_replaced_by_record_reads() {
    let counters = json!({"wr_bytes":8192,"rd_bytes":32768});
    assert!(verify_read_volume(16384, &counters).is_ok());
    for bytes in [0, 4096, 16385, 16896, u64::MAX] {
        assert!(verify_read_volume(bytes, &counters).is_err());
    }
    assert!(verify_read_volume(16384, &json!({"wr_bytes":8192,"rd_bytes":20480})).is_err());
}

fn verify_flush(name: &str, stats: &Value) -> Result<()> {
    let cut = flush_cut(name);
    ensure!(
        stats["failed_flush_operations"] == u64::from(cut.is_some_and(|n| n < 2)),
        "wrong failed flush count"
    );
    if let Some(count) = cut.or_else(|| (name == "write-virtio").then_some(2)) {
        ensure!(
            stats["flush_operations"] == count,
            "wrong completed flush count"
        );
    }
    Ok(())
}

#[test]
fn distinguish_incomplete_flushes() {
    for (name, completed, failed) in [
        ("flush-body", 0, 1),
        ("arm-flush-body", 0, 1),
        ("pc-flush-header", 1, 1),
        ("flush-header", 1, 1),
        ("read-final", 2, 0),
        ("write-virtio", 2, 0),
    ] {
        let mut stats = json!({"flush_operations":completed,"failed_flush_operations":failed});
        assert!(verify_flush(name, &stats).is_ok());
        stats["flush_operations"] = json!(completed + 1);
        assert!(verify_flush(name, &stats).is_err());
        stats["flush_operations"] = json!(completed);
        stats["failed_flush_operations"] = json!(1 - failed);
        assert!(verify_flush(name, &stats).is_err());
    }
    assert!(flush_cut("retry-flush-header").is_none());
}

//! Collect final counters while the powered-off VM still owns its drives.
use super::*;

fn screen(run: &Run, qmp: &mut Monitor, name: &str) -> Result<()> {
    // Reviewed OVMF 1920x1080 framebuffer, including both USB capacities,
    // SATA and NVMe. The display-only probe has no serial port or log cue.
    const EXPECTED: &str = "c395273ce57620d336cf4bb08e06d08e76bb2249587c56db2c9c9ed4ae3002bf";
    let screen = run.dir.join(format!("{name}.ppm"));
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        sleep(Duration::from_millis(400));
        qmp.call("screendump", json!({"filename":screen}))?;
        if sha256_file(&screen)? == EXPECTED {
            return run
                .event(json!({"display":name,"ppm_sha256":EXPECTED,"uart":name=="inventory-pc"}));
        }
    }
    bail!("no matching inventory display")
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
    let display = matches!(name, "inventory-screen" | "inventory-pc");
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

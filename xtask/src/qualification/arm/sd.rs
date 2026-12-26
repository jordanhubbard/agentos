// Exercise the exact removable-media loader. BCM2711 is a negative
// board test. Never substitute this DTB for the Pi 5 firmware DTB.
use super::*;

fn verify(log: &str, case: &str, changed: &str, pi: &provision::PiPin) -> Result<()> {
    let log = log.replace('\r', "");
    ensure!(
        log.ends_with("\nU-Boot> ")
            && ![
                "Starting application",
                "Synchronous Abort",
                "Resetting",
                "AOS Pi 5B selected"
            ]
            .iter()
            .any(|s| log.contains(s)),
        "unexpected Pi jump or reboot"
    );
    let mut tail = log.as_str();
    for marker in [
        "U-Boot 2024.07",
        "RPI 4 Model B (",
        "MMC:   mmc@7e300000: 0",
        "Hit any key to stop autoboot:",
    ] {
        ensure!(
            log.matches(marker).count() == 1,
            "bad SD boot marker {marker}"
        );
        tail = tail.split_once(marker).context("SD boot order")?.1;
    }
    let size = pi.bytes;
    let exact = format!("\n{size} bytes read in ");
    let extended = format!("\n{} bytes read in ", size + 1);
    let (read, reason) = match case {
        "board" => (exact.as_str(), "AOS payload matched\nAOS board refused"),
        "changed" => (exact.as_str(), "AOS hash refused"),
        "extended" => (extended.as_str(), "AOS length refused"),
        "missing" => ("Failed to load 'agentos.img'", "AOS FAT load refused"),
        _ => bail!("unknown SD case"),
    };
    ensure!(
        tail.matches("bytes read in ").count() == usize::from(case != "missing")
            && tail.matches("AOS ").count() == 1 + usize::from(case == "board")
            && tail
                .split_once(read)
                .is_some_and(|(_, rest)| rest.ends_with(&format!("\n{reason}\nU-Boot> ")))
            && log.matches("U-Boot> ").count() == 1,
        "unexpected SD refusal"
    );
    if case == "changed" {
        ensure!(
            tail.contains(&format!(
                "sha256 for 10000000 ... {:x} ==> {changed} != {} ** ERROR **",
                0x10000000 + size - 1,
                pi.payload
            )),
            "missing SD digest comparison"
        );
    }
    Ok(())
}

pub(super) fn test(run: &Run, stage: &Path, pi: &provision::PiPin) -> Result<()> {
    let base = run.dir.join("agentos-pi5b.raw");
    let before = sha256_file(&base)?;
    let dtb = stage.join("u-boot-2024.07/arch/arm/dts/bcm2711-rpi-4-b.dtb");
    let loader = stage.join("readback/u-boot.bin");
    let payload = stage.join("readback/agentos.img");
    ensure!(
        sha256_file(&payload)? == pi.payload
            && Some(sha256_file(&loader)?.as_str()) == pi.sd_loader
            && sha256_file(&loader)? == sha256_file(&stage.join("fw/u-boot.bin"))?,
        "unexpected Pi boot files"
    );
    for case in ["board", "missing", "changed", "extended"] {
        let tmp = private_dir().tempdir()?;
        let disk = tmp.path().join("sd.raw");
        ensure!(fs::copy(&base, &disk)? == 96 << 20, "wrong Pi image size");
        // QEMU SD requires a power of two. Preserve the partition boundaries.
        File::options()
            .write(true)
            .open(&disk)?
            .set_len(128 << 20)?;
        let volume = format!("{}@@1048576", disk.display());
        let mut changed = String::new();
        if case == "missing" {
            run.step(
                "sd-delete",
                Command::new("mdel").args(["-i", &volume, "::agentos.img"]),
                30,
            )?;
        } else if case != "board" {
            let mut data = fs::read(&payload)?;
            if case == "changed" {
                let mid = data.len() / 2;
                data[mid] ^= 1;
            } else {
                data.extend_from_slice(&[0xaa; 512]);
            }
            let path = tmp.path().join("fault.img");
            fs::write(&path, data)?;
            changed = sha256_file(&path)?;
            run.step(
                &format!("sd-write-{case}"),
                Command::new("mcopy")
                    .args(["-o", "-i", &volume])
                    .arg(&path)
                    .arg("::agentos.img"),
                30,
            )?;
        }
        let pin = sha256_file(&disk)?;
        let name = format!("sd-{case}");
        let (serial, _, _) = boot_sd(run, &name, &loader, &dtb, &disk, "raw", None)?;
        verify(&serial, case, &changed, pi)?;
        ensure!(
            sha256_file(&disk)? == pin && sha256_file(&base)? == before,
            "changed SD base"
        );
        run.event(json!({"sd_refusal":case,"machine":"raspi4b","shutdown":"QMP quit","base_sha256":before,"loader_sha256":sha256_file(&loader)?,"dtb_sha256":sha256_file(&dtb)?,"sd_sha256":pin,"executed":false}))?;
    }
    Ok(())
}

#[test]
fn refusal_must_precede_any_jump_and_match_the_case() {
    let text = &format!("U-Boot 2024.07\nRPI 4 Model B (0xb03115)\nMMC:   mmc@7e300000: 0\nHit any key to stop autoboot: 0\n{} bytes read in 600 ms\nAOS payload matched\nAOS board refused\nU-Boot> ", provision::PI.bytes);
    verify(text, "board", "", &provision::PI).unwrap();
    let admission = &provision::ADMISSION;
    assert!(verify(text, "board", "", admission).is_err());
    let short = text.replace(
        &provision::PI.bytes.to_string(),
        &admission.bytes.to_string(),
    );
    verify(&short, "board", "", admission).unwrap();
    assert!(verify(&short, "board", "", &provision::PI).is_err());
    assert!(verify(text, "missing", "", &provision::PI).is_err());
    for bad in [
        text.repeat(2),
        text.replace("RPI 4", "RPI 5"),
        text.replace(" bytes read", "0 bytes read"),
        text.replace("AOS payload matched\n", ""),
        text.replace(
            "600 ms",
            "600 ms\n## Starting application at 0x10000000 ...",
        ),
        text.replace("600 ms", "600 ms\nSynchronous Abort"),
        text.replace("U-Boot> ", ""),
    ] {
        assert!(verify(&bad, "board", "", &provision::PI).is_err());
    }
}

fn boot_sd(
    run: &Run,
    name: &str,
    loader: &Path,
    dtb: &Path,
    disk: &Path,
    format: &str,
    required: Option<u64>,
) -> Result<(String, u64, u64)> {
    let tmp = private_dir().tempdir()?;
    let serial = run.dir.join(format!("{name}.serial"));
    let qmp = tmp.path().join("qmp");
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.args([
        "-M",
        "raspi4b",
        "-accel",
        "tcg",
        "-no-reboot",
        "-nic",
        "none",
        "-display",
        "none",
        "-monitor",
        "none",
        "-serial",
        "null",
        "-serial",
    ])
    .arg(format!("file:{}", serial.display()))
    .arg("-qmp")
    .arg(format!("unix:{},server=on,wait=off", qmp.display()))
    .arg("-kernel")
    .arg(loader)
    .arg("-dtb")
    .arg(dtb)
    .arg("-drive")
    .arg(format!(
        "if=sd,file={},format={format},snapshot=on,id=sdtest",
        disk.display().to_string().replace(',', ",,")
    ));
    let events = tmp.path().join("events");
    let trace = run.dir.join(format!("{name}.trace"));
    fs::write(
        &events,
        "sdcard_normal_command\nsdcard_read_block\nsdcard_write_block\nsdcard_erase\n",
    )?;
    cmd.arg("-trace").arg(format!(
        "events={},file={}",
        events.display().to_string().replace(',', ",,"),
        trace.display().to_string().replace(',', ",,")
    ));
    let mut child = run.launch(&mut cmd, name)?;
    let mut monitor = Monitor::open(&qmp, &mut child)?;
    let start = Instant::now();
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait()?.is_none(),
            "missing {name} refusal"
        );
        let log = fs::read_to_string(&serial)?;
        ensure!(
            log.len() < 65536 && !log.contains("Starting application"),
            "unsafe {name} jump or serial overflow"
        );
        if log.ends_with("U-Boot> ") {
            break;
        }
        sleep(Duration::from_millis(50));
    }

    monitor.call("stop", json!({}))?;
    let devices = monitor.call("query-block", json!({}))?;
    let counters = monitor.call("query-blockstats", json!({}))?;
    monitor.quit(&mut child)?;
    fs::write(
        run.dir.join(format!("{name}-qmp.json")),
        serde_json::to_vec_pretty(&json!({"devices":devices,"stats":counters}))?,
    )?;
    let card = sd_row(&devices)?;
    let stats = &sd_row(&counters)?["stats"];
    media::desktop::no_writes("sdtest", stats)?;
    let bytes = card["inserted"]["image"]["virtual-size"]
        .as_u64()
        .context("unknown SD size")?;
    ensure!(trace.metadata()?.len() < 2 << 20, "oversized SD trace");
    let read = traffic(&fs::read_to_string(&trace)?, bytes, required)?;
    Ok((fs::read_to_string(&serial)?, bytes, read))
}

fn sd_row(rows: &Value) -> Result<&Value> {
    let mut found = rows
        .as_array()
        .context("invalid SD report")?
        .iter()
        .filter(|r| r["device"] == "sdtest");
    let row = found.next().context("missing SD device")?;
    ensure!(found.next().is_none(), "duplicate SD device");
    Ok(row)
}

pub(in super::super) fn export(
    run: &Run,
    disk: &Path,
    dtb: &Path,
    pi: &provision::PiPin,
) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let loader = tmp.path().join("u-boot.bin");
    run.step(
        "export-loader",
        Command::new("mcopy")
            .arg("-i")
            .arg(format!("{}@@1048576", disk.display()))
            .arg("::u-boot.bin")
            .arg(&loader),
        30,
    )?;
    let hash = sha256_file(&loader)?;
    ensure!(
        Some(hash.as_str()) == pi.sd_loader,
        "unexpected exported Pi loader"
    );
    let bytes = disk.metadata()?.len();
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::FileExt;
    let mut payload = vec![0; pi.bytes as usize];
    File::open(disk)?.read_exact_at(&mut payload, PAYLOAD)?;
    ensure!(
        format!("{:x}", Sha256::digest(payload)) == pi.payload,
        "exported Pi extent mismatch"
    );
    let capacity = bytes
        .checked_next_power_of_two()
        .context("SD size overflow")?;
    let overlay = tmp.path().join("test.qcow2");
    run.step(
        "export-overlay",
        Command::new("qemu-img")
            .args(["create", "-f", "qcow2", "-F", "raw", "-b"])
            .arg(disk)
            .arg(&overlay)
            .arg(capacity.to_string()),
        30,
    )?;
    let (log, size, read) = boot_sd(
        run,
        "export-sd",
        &loader,
        dtb,
        &overlay,
        "qcow2",
        Some(pi.bytes),
    )?;
    verify(&log, "board", "", pi)?;
    ensure!(
        size == capacity && read >= pi.bytes,
        "incomplete exported SD read"
    );
    Ok(
        json!({"machine":"raspi4b","source_bytes":bytes,"emulated_bytes":size,"trace_read_bytes":read,"payload_offset":PAYLOAD,"payload_sectors":pi.bytes.div_ceil(512),"trace_sha256":sha256_file(&run.dir.join("export-sd.trace"))?,"write_operations":0,"loader_sha256":hash,"dtb_sha256":sha256_file(dtb)?,"payload_matched":true,"board_refused":true,"pi_payload_executed":false}),
    )
}

#[test]
fn unambiguous_sd_device() {
    let row = json!({"device":"sdtest"});
    assert!(sd_row(&json!([{"device":"other"},row])).is_ok());
    assert!(sd_row(&json!([row, row])).is_err());
    assert!(sd_row(&json!([])).is_err());
}

// Contiguous extent of agentos.img in both guarded Pi FAT layouts.
// Verify its bytes independently before requiring all its SD reads.
const PAYLOAD: u64 = 0x1c1400;

// Generic QMP blockstats can report zero reads on raspi4b. Require
// actual SD commands and sector transfers. Refuse unknown commands.
fn traffic(text: &str, capacity: u64, required: Option<u64>) -> Result<u64> {
    let mut seen = std::collections::BTreeSet::new();
    let mut total = 0;
    let mut commands = 0;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("sdcard_read_block") => {
                ensure!(words.next() == Some("addr"), "missing SD address");
                let hex = words
                    .next()
                    .and_then(|w| w.strip_prefix("0x"))
                    .context("invalid SD address")?;
                let offset = u64::from_str_radix(hex, 16)?;
                ensure!(
                    words.eq(["size", "0x200"])
                        && offset.is_multiple_of(512)
                        && offset.checked_add(512).is_some_and(|n| n <= capacity),
                    "invalid SD read"
                );
                total += 512;
                seen.insert(offset);
            }
            Some("sdcard_normal_command") => {
                let op = words.nth(2).context("missing SD command")?;
                ensure!(
                    matches!(
                        op,
                        "CMD00"
                            | "CMD02"
                            | "CMD03"
                            | "CMD06"
                            | "CMD07"
                            | "CMD08"
                            | "CMD09"
                            | "CMD12"
                            | "CMD16"
                            | "CMD17"
                            | "CMD18"
                    ),
                    "unexpected SD command {op}"
                );
                if matches!(op, "CMD17" | "CMD18") {
                    commands += 1;
                }
            }
            _ => bail!("unexpected SD mutation or trace record"),
        }
    }
    ensure!(
        commands > 0 && seen.contains(&0) && seen.contains(&0x100000),
        "missing MBR or FAT reads"
    );
    if let Some(length) = required {
        ensure!(
            (0..length.div_ceil(512)).all(|i| seen.contains(&(PAYLOAD + i * 512))),
            "missing Pi payload sectors"
        );
    }
    Ok(total)
}

#[test]
fn sd_traffic_rejects_gaps_and_mutations() {
    let base="sdcard_normal_command SD READ_SINGLE_BLOCK/ CMD17 arg 0x0\nsdcard_read_block addr 0x0 size 0x200\nsdcard_read_block addr 0x100000 size 0x200\n";
    let size = 1 << 27;
    assert_eq!(traffic(base, size, None).unwrap(), 1024);
    for bad in [
        "sdcard_write_block",
        "sdcard_erase",
        "sdcard_normal_command SD WRITE_BLOCK/ CMD24",
        "sdcard_read_block addr 0x8000000 size 0x200",
        "sdcard_read_block addr 0x1 size 0x200",
    ] {
        assert!(traffic(&format!("{base}{bad}"), size, None).is_err());
    }
    let mut full = base.to_string();
    for n in 0..provision::PI.bytes.div_ceil(512) {
        if n != 42 {
            full.push_str(&format!(
                "sdcard_read_block addr {:#x} size 0x200\n",
                PAYLOAD + n * 512
            ));
        }
    }
    assert!(traffic(&full, size, Some(provision::PI.bytes)).is_err());
    full.push_str(&format!(
        "sdcard_read_block addr {:#x} size 0x200\n",
        PAYLOAD + 42 * 512
    ));
    assert!(traffic(&full, size, Some(provision::PI.bytes)).is_ok());
}

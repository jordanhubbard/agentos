// Exercise the exact removable-media loader. BCM2711 is a negative
// board test. Never substitute this DTB for the Pi 5 firmware DTB.
use super::*;

fn verify(log: &str, case: &str, changed: &str) -> Result<()> {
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
    let size = provision::PI.bytes;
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
                provision::PI.payload
            )),
            "missing SD digest comparison"
        );
    }
    Ok(())
}

pub(super) fn test(run: &Run, stage: &Path) -> Result<()> {
    let base = run.dir.join("agentos-pi5b.raw");
    let before = sha256_file(&base)?;
    let dtb = stage.join("u-boot-2024.07/arch/arm/dts/bcm2711-rpi-4-b.dtb");
    let loader = stage.join("readback/u-boot.bin");
    let payload = stage.join("readback/agentos.img");
    ensure!(
        sha256_file(&payload)? == provision::PI.payload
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
        .arg(&loader)
        .arg("-dtb")
        .arg(&dtb)
        .arg("-drive")
        .arg(format!(
            "if=sd,file={},format=raw,snapshot=on",
            disk.display().to_string().replace(',', ",,")
        ));
        let mut child = run.launch(&mut cmd, &name)?;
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
        monitor.quit(&mut child)?;
        verify(&fs::read_to_string(&serial)?, case, &changed)?;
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
    verify(text, "board", "").unwrap();
    assert!(verify(text, "missing", "").is_err());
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
        assert!(verify(&bad, "board", "").is_err());
    }
}

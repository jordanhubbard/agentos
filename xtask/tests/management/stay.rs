// SPDX-License-Identifier: BSD-2-Clause
//! One dedicated setup station remains online while the USB moves to the PC.
use super::*;
use std::os::unix::fs::MetadataExt;

fn owns(machine: &mut Vm, held: &File) -> Result<bool> {
    ensure!(machine.0.try_wait()?.is_none());
    let disk = held.metadata()?;
    for fd in fs::read_dir(format!("/proc/{}/fd", machine.0.id()))? {
        match fs::metadata(fd?.path()) {
            Ok(m) if (m.dev(), m.ino()) == (disk.dev(), disk.ino()) => return Ok(true),
            Ok(_) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(false)
}

pub(super) fn observe(
    out: &Path,
    image: &Path,
    held: &File,
    c: &Client,
    machine: &mut Vm,
    monitor: &mut UnixStream,
    boot: &str,
    pin: &str,
) -> Result<()> {
    ensure!(owns(machine, held)? && management_boot(c)? == boot);
    c.command("sync && test -b /dev/sdb")?;
    monitor.write_all(b"device_del pcstick\n")?;
    let start = Instant::now();
    while c.command("test ! -e /sys/block/sdb").is_err() {
        ensure!(start.elapsed().as_secs() < 15, "USB still attached");
        sleep(Duration::from_millis(200));
    }
    if owns(machine, held)? {
        monitor.write_all(b"drive_del pc99\n")?;
    }
    while owns(machine, held)? {
        ensure!(start.elapsed().as_secs() < 20, "manager retains disk");
        sleep(Duration::from_millis(200));
    }
    c.command("insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko")?;
    while c.command("test -c /dev/ttyUSB0").is_err() {
        ensure!(start.elapsed().as_secs() < 30, "missing display channel");
    }
    c.command("agentos-debug AOS-DISPLAY --collect")?;
    let session = c.command("cat /run/console.id")?.trim().to_owned();
    ensure!(session.len() == 36 && session != boot);
    ensure!(resume_console(
        c,
        &session,
        0,
        &json!({"rotations":0,"target_start":0,"discarded_bytes":0})
    )?
    .is_empty());
    let root = || -> Result<()> {
        ensure!(management_boot(c)? == boot && c.command("id -u")?.trim() == "0");
        Ok(())
    };
    root()?;
    display::boot_usb(
        out,
        &image.join("pc99"),
        held,
        pin,
        Some((c, &session, image)),
    )?;
    root()?;
    ensure!(!owns(machine, held)?);
    c.command("rm /root/.ssh/authorized_keys")?;
    c.deny(&c.key, "Permission denied")?;
    fs::write(
        out.join("observer.json"),
        serde_json::to_vec_pretty(
            &json!({"manager":boot,"collector":session,"released":true,"root_before_after":true,"revoked_new_login":true,"physical":false}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "private TAP, two full USB targets and separate PC display"]
fn installed() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(out, UsbMode::Stay, None, false, reboot::LateStatus::Resume)
    })
}

// Use the real archive reader offline. Git does not preserve private modes,
// so place each retained frame in a fresh private directory first.
#[test]
#[ignore = "requires a completed two-frame observer run"]
fn replay() -> Result<()> {
    use anyhow::Context;
    use serde_json::Value;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::PermissionsExt;
    let out = PathBuf::from(env::var("MGMT_RESULT")?);
    let read =
        |file: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(out.join(file))?)?) };
    let observer = read("observer.json")?;
    let frames = read("frames.json")?;
    let display = read("display.json")?;
    display::same_raster(
        display["frame_sha256"].as_str().context("initial raster")?,
        frames.as_array().context("frames")?,
    )?;
    let collector = observer["collector"].as_str().context("collector")?;
    let manager = observer["manager"].as_str().context("manager")?;
    let pins = [
        frames[0]["sent"]["packet_sha256"]
            .as_str()
            .context("first pin")?,
        frames[1]["sent"]["packet_sha256"]
            .as_str()
            .context("second pin")?,
    ];
    ensure!(manager != collector && pins[0] != pins[1]);
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let archive = temp.path().join("capture");
    let ppm = temp.path().join("screen.ppm");
    let mut offset = 0;
    for i in 0..2usize {
        let frame = &frames[i];
        ensure!(frame["index"] == i && frame["stage"] == "usb-runtime");
        let data = fs::read(out.join(format!("usb-runtime-{i}.frame")))?;
        let split = data
            .iter()
            .position(|b| *b == b'\n')
            .ok_or_else(|| anyhow::anyhow!("no header"))?;
        let header: Value = serde_json::from_slice(&data[..split])?;
        let len = data.len() - split - 1;
        ensure!(len == frame["sent"]["bytes"] && header["length"] == len);
        if i == 0 {
            ensure!(header["schema"] == 1 && header["capture"]["target_start"] == 0);
        } else {
            ensure!(header["schema"] == 2 && header["offset"] == offset && header["skipped"] == 0);
        }
        offset += len;
        fs::write(&archive, &data)?;
        fs::set_permissions(&archive, fs::Permissions::from_mode(0o600))?;
        let decode = |id: &str, index: usize| {
            Command::new(env!("CARGO_BIN_EXE_agentos-console"))
                .arg("--extract-display")
                .env("MGMT_ARCHIVE", &archive)
                .env("MGMT_DISPLAY_SHA256", pins[index])
                .env("MGMT_MANAGER", id)
                .env("MGMT_PPM", &ppm)
                .output()
        };
        for failed in [decode(collector, 1 - i)?, decode(manager, i)?] {
            ensure!(failed.status.code() == Some(1) && !ppm.try_exists()?);
        }
        let decoded: Value = serde_json::from_str(&ok(decode(collector, i)?)?)?;
        ensure!(decoded == frame["received"]);
        let bytes = fs::read(&ppm)?;
        ensure!(format!("{:x}", Sha256::digest(&bytes)) == frame["sent"]["ppm_sha256"]);
        let pixels = bytes
            .strip_prefix(b"P6\n1920 1080\n255\n")
            .ok_or_else(|| anyhow::anyhow!("invalid PPM"))?;
        ensure!(pixels.len() == 1920 * 1080 * 3);
        for y in 0..16 {
            for x in 0..512 {
                let pos = (y * 1920 + x) * 3;
                ensure!(
                    pixels[pos..pos + 3]
                        == if x & 8 == 0 {
                            [0, 255, 0]
                        } else {
                            [255, 255, 255]
                        }
                );
            }
        }
        fs::remove_file(&ppm)?;
    }
    Ok(())
}

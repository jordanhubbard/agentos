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
    mode: &UsbMode,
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
    let arm = mode
        .combined()
        .then(|| Arm::attach(c, image, out, monitor, &session))
        .transpose()?;
    if matches!(mode, UsbMode::MenuTargets(_, WrittenProfile::LocalKeys, _)) {
        display::boot_keys(out, &image.join("pc99"), held, pin, c, &session, image)?;
    } else {
        display::boot_usb(
            out,
            &image.join("pc99"),
            held,
            pin,
            Some((c, &session, image)),
        )?;
    }
    root()?;
    if let Some(arm) = arm {
        arm.survive(c, out, monitor, &session)?;
    }
    ensure!(!owns(machine, held)?);
    if matches!(mode, UsbMode::FittedTargets(_)) {
        ensure!(
            c.address == "127.0.0.1"
                && access::verify_installer(c, out, image, mode.control())? == boot
        );
    } else {
        if c.address == "127.0.0.1" {
            access::after(c, out, boot, false)?;
        }
        c.command("rm /root/.ssh/authorized_keys")?;
        c.deny(&c.key, "Permission denied")?;
        if c.address == "127.0.0.1" {
            access::after(c, out, boot, true)?;
        }
    }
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
    let keyed = env::var_os("AOS_EXPECT_PROMPT").as_deref() == Some(std::ffi::OsStr::new("1"));
    ensure!(
        display.get("pc_local_keys") == keyed.then_some(&Value::Bool(true)),
        "wrong expected startup"
    );
    let frames = frames.as_array().context("frames")?;
    let first = usize::from(keyed);
    ensure!(frames.len() == 2 + first);
    if keyed {
        ensure!(display["observed_ms"].as_u64().is_some_and(|ms| ms < 10000));
        for direction in ["sent", "received"] {
            ensure!(frames[0][direction]["ppm_sha256"] == display::ARMED);
        }
    }
    display::same_raster(
        display["frame_sha256"].as_str().context("initial raster")?,
        &frames[first..],
    )?;
    let collector = observer["collector"].as_str().context("collector")?;
    let manager = observer["manager"].as_str().context("manager")?;
    let pins = frames
        .iter()
        .map(|frame| {
            frame["sent"]["packet_sha256"]
                .as_str()
                .context("packet pin")
        })
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        manager != collector
            && pins.iter().collect::<std::collections::HashSet<_>>().len() == pins.len()
    );
    let temp = tempfile::tempdir()?;
    fs::set_permissions(temp.path(), fs::Permissions::from_mode(0o700))?;
    let archive = temp.path().join("capture");
    let ppm = temp.path().join("screen.ppm");
    let mut offset = 0;
    for i in 0..frames.len() {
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
        for failed in [
            decode(collector, (i + 1) % pins.len())?,
            decode(manager, i)?,
        ] {
            ensure!(failed.status.code() == Some(1) && !ppm.try_exists()?);
        }
        let decoded: Value = serde_json::from_str(&ok(decode(collector, i)?)?)?;
        ensure!(decoded == frame["received"]);
        let bytes = fs::read(&ppm)?;
        ensure!(format!("{:x}", Sha256::digest(&bytes)) == frame["sent"]["ppm_sha256"]);
        if i < first {
            fs::remove_file(&ppm)?;
            continue;
        }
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

const ARM: &str = "1:AOS-LAB";
const READY: &str = "AOS node management UART ready";

struct Arm {
    dir: PathBuf,
    session: String,
    machine: Vm,
}

fn wait_device(c: &Client, cmd: &str) -> Result<()> {
    let start = Instant::now();
    while !c.noninteractive(&c.key, cmd, &[])?.status.success() {
        ensure!(start.elapsed().as_secs() < 10, "{cmd}");
        sleep(Duration::from_millis(100));
    }
    Ok(())
}

impl Arm {
    fn attach(
        c: &Client,
        image: &Path,
        out: &Path,
        monitor: &mut UnixStream,
        display: &str,
    ) -> Result<Self> {
        let dir = image.join("arm-observer");
        fs::create_dir(&dir)?;
        prepare_inputs(&dir)?;
        monitor.write_all(
            b"device_add usb-serial,id=armbridge,always-plugged=on,chardev=probe,serial=AOS-LAB\n",
        )?;
        wait_device(c, "test -c /dev/ttyUSB1")?;
        dual_console::deny(
            c,
            "agentos-debug AOS-DISPLAY --collect 1",
            "unexpected USB identity",
        )?;
        c.command("agentos-debug AOS-LAB --collect 1")?;
        let (session, empty) = dual_console::frame(c, out, ARM, "a0", None)?;
        ensure!(empty.is_empty() && session != display);
        dual_console::deny(
            c,
            &format!("aos-capture --usb 1 AOS-LAB {display} 0"),
            "different management boot",
        )?;
        dual_console::deny(
            c,
            &format!("aos-capture {session} 0"),
            "different management boot",
        )?;
        let mut machine = console_arm(&dir, &out.join("arm.log"))?;
        dual_console::wait_uart(&dir.join("uart"), READY, &mut machine)?;
        Ok(Self {
            dir,
            session,
            machine,
        })
    }

    fn survive(
        mut self,
        c: &Client,
        out: &Path,
        monitor: &mut UnixStream,
        display: &str,
    ) -> Result<()> {
        let uart = self.dir.join("uart");
        let check_boot = |index: usize, vm: &mut Vm| -> Result<usize> {
            let (id, data) = dual_console::frame(
                c,
                out,
                ARM,
                &format!("a{index}"),
                Some(&out.join(format!("a{}", index - 1))),
            )?;
            let raw = fs::read(&uart)?;
            if c.address == "127.0.0.1" {
                access::stream(c, out, index, &self.session, display)?;
            }
            fs::write(out.join(format!("arm-{index}.uart")), &raw)?;
            ensure!(
                vm.0.try_wait()?.is_none()
                    && id == self.session
                    && raw == data
                    && String::from_utf8_lossy(&raw).matches(READY).count() == 1,
                "Arm boot {index} or session mismatch"
            );
            Ok(raw.len())
        };
        let first = check_boot(1, &mut self.machine)?;
        monitor.write_all(b"device_del screenbridge\n")?;
        wait_device(c, "test ! -e /dev/ttyUSB0 && test -c /dev/ttyUSB1")?;
        dual_console::deny(c, "aos-capture", "collector unavailable")?;
        drop(self.machine);
        fs::remove_file(&uart)?;
        let mut second = console_arm(&self.dir, &out.join("reboot.log"))?;
        dual_console::wait_uart(&uart, READY, &mut second)?;
        sleep(Duration::from_secs(1));
        let next = check_boot(2, &mut second)?;
        fs::write(
            out.join("combined.json"),
            serde_json::to_vec_pretty(&json!({
                "arm":self.session,"display":display,"arm_bytes":[first,next],
                "display_disconnected":true,"cross_session_denied":true,"pi_executed":false
            }))?,
        )?;
        Ok(())
    }
}

#[test]
#[ignore = "requires fitted private manager, Arm virt and separate USB display"]
fn combined() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Combined,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "requires combined USB handoff receipts"]
fn arm_archive() -> Result<()> {
    use anyhow::Context;
    use serde_json::Value;
    let dir = PathBuf::from(env::var("MGMT_RESULT")?);
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?) };
    let observer = read("observer.json")?;
    let combined = read("combined.json")?;
    let id = combined["arm"].as_str().context("Arm session")?;
    ensure!(
        id.len() == 36
            && id != observer["collector"]
            && id != observer["manager"]
            && combined["display"] == observer["collector"]
            && combined["display_disconnected"] == true
            && combined["cross_session_denied"] == true
            && combined["pi_executed"] == false
            && read("result.json")?["pi_executed"] == false,
        "invalid combined session"
    );
    let mut offset = 0;
    let mut lengths = Vec::new();
    for i in 0..=2 {
        let frame = fs::read(dir.join(format!("a{i}")))?;
        let mut parts = frame.splitn(2, |b| *b == b'\n');
        let header: Value = serde_json::from_slice(parts.next().context("header")?)?;
        let bytes = parts.next().context("missing frame boundary")?;
        let mut expected = json!({"schema":1,"boot_id":id,"length":bytes.len(),
            "capture":{"rotations":0,"target_start":0,"discarded_bytes":0}});
        if i == 0 {
            ensure!(bytes.is_empty());
        } else {
            expected["schema"] = json!(2);
            expected["offset"] = json!(offset);
            expected["skipped"] = json!(0);
            let uart = fs::read(dir.join(format!("arm-{i}.uart")))?;
            ensure!(bytes == uart, "Arm {i} differs from QEMU serial");
            let text = std::str::from_utf8(bytes)?;
            let (boot, _) = text.split_once(READY).context("missing UART readiness")?;
            ensure!(
                text.matches(READY).count() == 1
                    && boot.contains("AOS node admission ready")
                    && boot.contains("Microkit Monitor started!")
                    && !text.contains("MON|ERROR")
            );
            lengths.push(bytes.len());
        }
        ensure!(header == expected, "Arm {i} session or continuity mismatch");
        offset += bytes.len();
    }
    ensure!(combined["arm_bytes"] == json!(lengths));
    Ok(())
}

// Replay the loopback evidence separately from the TAP carrier-loss gate.
#[test]
#[ignore = "requires the monitored installer archive and independent disk pins"]
fn monitored_archive() -> Result<()> {
    use serde_json::Value;
    let dir = PathBuf::from(env::var("MGMT_RESULT")?);
    let read =
        |file: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?) };
    let result = read("result.json")?;
    ensure!(
        result["passed"] == true
            && result["direct"] == false
            && result["physical"] == false
            && result["pi_executed"] == false
            && !dir.join("link.json").try_exists()?,
        "unexpected transport or scope"
    );
    let (pc, pi) = expected_usb_sizes()?;
    let pin = env::var("PC99_SHA256")?;
    let expected = json!({"pc99":{"bytes":pc,"sha256":pin},"pi5b":{"bytes":pi,"sha256":env::var("PI5B_SHA256")?}});
    ensure!(result["disks"] == expected, "wrong disk pair");
    check_attached(&fs::read_to_string(dir.join("attached"))?, &expected)?;
    require_no_com(&fs::read_to_string(dir.join("ports"))?)?;
    ensure!(fs::read(dir.join("usb"))? == b"1\nAOS-SETUP\n");
    let observer = read("observer.json")?;
    let manager = fs::read_to_string(dir.join("manager.id"))?;
    ensure!(
        manager.len() == 36
            && observer["manager"] == manager
            && observer["physical"] == false
            && observer["released"] == true
            && observer["root_before_after"] == true
            && observer["revoked_new_login"] == true,
        "manager continuity or disk release missing"
    );
    let display = read("display.json")?;
    ensure!(
        display["pc_sha256"] == pin
            && display["bars"] == 64
            && display["serial"] == false
            && display["network"] == false
            && display["physical"] == false,
        "wrong PC display"
    );
    replay()?;
    arm_archive()
}

fn target_archive(dir: &Path, profile: WrittenProfile) -> Result<()> {
    use serde_json::Value;
    let read =
        |file: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?) };
    let result = read("result.json")?;
    let access = read("access.json")?;
    let display = read("display.json")?;
    let observer = read("observer.json")?;
    let control = profile == WrittenProfile::PiControl;
    ensure!(
        result["pi_uart_control"] == control && access["pi_uart_control"] == control,
        "unexpected UART authority in installer archive"
    );
    ensure!(
        result["passed"] == true
            && result["same_inodes_checked"] == true
            && result["physical"] == false
            && result["pi_executed"] == false
    );
    ensure!([
        "root_pty",
        "menu_cancel",
        "revoked",
        "wrong_host_denied",
        "wrong_operator_denied"
    ]
    .iter()
    .all(|&k| access[k] == true));
    ensure!(
        observer["released"] == true
            && observer["root_before_after"] == true
            && observer["revoked_new_login"] == true
            && observer["manager"].is_string()
            && observer["manager"] == access["boot"]
    );
    ensure!(
        display["pc_sha256"].is_string()
            && display["pc_sha256"] == result["disks"]["pc99"]["sha256"]
            && display["serial"] == false
            && display["bars"] == 64
    );
    profile.check_report(&read("targets.json")?)
}

#[test]
#[ignore = "requires diagnostic SSH writes and observer archive"]
fn diagnostic_targets_archive() -> Result<()> {
    target_archive(
        Path::new(&env::var("MGMT_RESULT")?),
        WrittenProfile::Diagnostic,
    )?;
    replay()
}

#[test]
#[ignore = "requires Pi control SSH writes and observer archive"]
fn control_targets_archive() -> Result<()> {
    target_archive(
        Path::new(&env::var("MGMT_RESULT")?),
        WrittenProfile::PiControl,
    )?;
    replay()
}

#[test]
fn written_targets_bind_uart_authority_to_partition_reader_and_payload() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01");
    let diagnostic = root.join("ssh-target-readback/final");
    let control = root.join("ssh-control-readback/live");
    for (dir, other, profile, wrong) in [
        (
            &diagnostic,
            &control,
            WrittenProfile::Diagnostic,
            WrittenProfile::PiControl,
        ),
        (
            &control,
            &diagnostic,
            WrittenProfile::PiControl,
            WrittenProfile::Diagnostic,
        ),
    ] {
        target_archive(dir, profile)?;
        ensure!(target_archive(dir, wrong).is_err());
        let read = |dir: &Path, name: &str| -> Result<serde_json::Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let targets = read(dir, "targets.json")?;
        let crossed = read(other, "targets.json")?;
        ensure!(profile.check_report(&crossed).is_err());
        for field in ["fat_sha256", "reader_sha256", "payload_sha256"] {
            let mut changed = targets.clone();
            changed["pi5b"][field] = crossed["pi5b"][field].clone();
            ensure!(profile.check_report(&changed).is_err());
        }
        // Even consistent forged labels must not turn one image into the other.
        let tmp = tempfile::tempdir()?;
        for file in [
            "result.json",
            "access.json",
            "display.json",
            "observer.json",
            "targets.json",
        ] {
            let mut report = read(dir, file)?;
            if matches!(file, "result.json" | "access.json") {
                report["pi_uart_control"] = (wrong == WrittenProfile::PiControl).into();
            }
            fs::write(tmp.path().join(file), serde_json::to_vec(&report)?)?;
        }
        ensure!(target_archive(tmp.path(), wrong)
            .unwrap_err()
            .to_string()
            .contains("written targets disagree"));
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! The actual manager FTDI driver carries all commands and replies.
use super::*;
use std::io::{BufRead, BufReader, Read};
#[path = "usb_placement.rs"]
mod placement;

const ID: &str = "bbca5132000000000000000000000001";

fn start(c: &Client) -> Result<Vm> {
    let mut ssh = Command::new("/usr/bin/timeout");
    ssh.args(["-k", "2", "50", "ssh"]);
    c.pinned(&mut ssh, &c.key, &[]);
    let child = Vm(ssh
        .arg(format!("aos-usb-progress --start {ID} AOS-LAB"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?);
    ready(child)
}

fn ready(mut child: Vm) -> Result<Vm> {
    let mut line = String::new();
    BufReader::new(child.0.stderr.as_mut().unwrap()).read_line(&mut line)?;
    ensure!(line == "WAITING FOR PRIMARY\n", "{line}");
    Ok(child)
}

fn verify(out: &Path, wire: &[u8]) -> Result<()> {
    ensure!(wire.len() >= 6 * 39);
    let (boot, replies) = wire.split_at(wire.len() - 6 * 39);
    ensure!(
        boot.ends_with(b"\r\nAOS-PORT-1\r\n")
            && boot.windows(19).any(|p| p == b"AOS payload matched")
    );
    primary::verify_progress(out, replies)
}

#[test]
#[ignore = "private fitted control installer and primary Arm release"]
fn exercise() -> Result<()> {
    exercise_mode(Mode::Direct)
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Direct,
    Submit,
    Enrolled,
    Portable,
    Recovery,
    Interrupt,
    ManagerLoss,
}

fn exercise_mode(mode: Mode) -> Result<()> {
    report("MGMT_RESULT", |out| run(out, mode, None))
}

pub(crate) fn installed(out: &Path, disk: &Path, held: &File) -> Result<String> {
    fs::create_dir(out)?;
    run(out, Mode::Submit, Some((disk, held)))?;
    let row: serde_json::Value = serde_json::from_slice(&fs::read(out.join("submitted.json"))?)?;
    Ok(row["manager"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("missing USB manager"))?
        .to_owned())
}

fn run(out: &Path, mode: Mode, installed: Option<(&Path, &File)>) -> Result<()> {
    ensure!(env::var("SSH_RECHECK_FIT")? == "1");
    let tmp = tempfile::tempdir_in("/var/tmp")?;
    let image = tmp.path().join("image");
    let prefix = if installed.is_some() {
        "USB_INSTALLER"
    } else {
        "INSTALLER"
    };
    let (setup, host) = stage_enrolled_from(tmp.path(), &image, prefix)?;
    let target = image.join("arm");
    fs::create_dir(&target)?;
    let inputs = PathBuf::from(env::var("PRIMARY_OUT")?);
    let firmware = "virtboot/u-boot.bin";
    copy_input(&inputs.join(firmware), &target.join("boot.bin"), 96 << 20)?;
    check(&target.join("boot.bin"), primary::pin(firmware))?;
    let name = "qemu_virt_aarch64.raw";
    let disk = target.join("disk.raw");
    if let Some((path, held)) = installed {
        // Same private filesystem. Never fall back to a release copy.
        fs::hard_link(path, &disk)?;
        installed_arm::verify(held, &disk, primary::pin(name))?;
        fs::write(
            out.join("identity.json"),
            serde_json::to_vec(&installed_arm::identity(&disk)?)?,
        )?;
    } else {
        copy_input(&inputs.join(name), &disk, 96 << 20)?;
        check(&disk, primary::pin(name))?;
    }
    let portable = matches!(mode, Mode::Portable | Mode::Recovery);
    let (c, mut cmd) = manager_with_console(tmp.path(), &image, true, false, portable)?;
    let mut machine = vm(&mut cmd, &out.join("qemu.log"))?;
    ensure!(menu_matches(
        &wait_screen(&c, "Select a board")?,
        true,
        false
    ));
    let mut monitor = UnixStream::connect(image.join("monitor"))?;
    if portable {
        check_no_com(out, &image, &c)?;
    }
    load_adapter(&c)?;
    let reject = |command: &str, reason: &str| -> Result<()> {
        let reply = c.noninteractive(&c.key, command, &[])?;
        ensure!(
            matches!(reply.status.code(), Some(1 | 2))
                && reply.stdout.is_empty()
                && String::from_utf8_lossy(&reply.stderr).contains(reason),
            "{reply:?}"
        );
        println!("refused {reason}");
        Ok(())
    };
    let request = format!("aos-usb-progress --start {ID} AOS-LAB");
    reject(
        "aos-usb-progress --start invalid AOS-LAB",
        "invalid Arm request ID",
    )?;
    reject(
        &format!("aos-usb-progress --start {ID} wrong"),
        "unexpected USB identity",
    )?;
    for (input, reason) in [
        ("\r\nAOS-PORT-1\r\n", "missing hash marker"),
        ("AOS hash refused", "payload refused"),
        (
            "\r\nAOS payload matched\r\n\r\nAOS payload matched\r\n",
            "duplicate hash marker",
        ),
    ] {
        let mut fake = UnixStream::connect(image.join("probe"))?;
        let mut child = start(&c)?;
        fake.write_all(input.as_bytes())?;
        let mut err = String::new();
        child.0.stderr.take().unwrap().read_to_string(&mut err)?;
        ensure!(
            child.0.wait()?.code() == Some(1) && err.contains(reason),
            "{err}"
        );
        fake.set_nonblocking(true)?;
        ensure!(matches!(fake.read(&mut [0;1]),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
        println!("no command after {reason}");
    }
    let placement = (mode != Mode::Direct)
        .then(|| placement::Session::new(out, &c, mode))
        .transpose()?;
    let mut child = match &placement {
        Some(session) => session.submit()?,
        None => start(&c)?,
    };
    let held = if matches!(mode, Mode::Interrupt | Mode::Recovery) {
        let dir = File::open(out.join("journal"))?;
        dir.try_lock()?;
        Some(dir)
    } else {
        None
    };
    reject("agentos-debug AOS-LAB", "console busy")?;
    reject(&request, "operator busy")?;
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.current_dir(&target).args(
            "-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -chardev socket,id=uart,path=../probe,logfile=wire.tx -serial chardev:uart -bios boot.bin -drive if=none,id=media,format=raw,readonly=on,file=disk.raw -device virtio-blk-pci,drive=media".split_whitespace());
    if mode == Mode::ManagerLoss {
        let mut arm = vm_input(
            cmd.args(["-S", "-monitor", "stdio"]),
            &out.join("arm.log"),
            Stdio::piped(),
        )?;
        let result = placement.as_ref().unwrap().cut(
            &mut machine,
            &mut arm,
            &mut child,
            &target.join("wire.tx"),
        )?;
        check(&image.join("installer.raw"), &setup)?;
        check(
            &target.join("disk.raw"),
            primary::pin("qemu_virt_aarch64.raw"),
        )?;
        tmp.close()?;
        fs::write(out.join("result.json"), serde_json::to_vec_pretty(&result)?)?;
        return Ok(());
    }
    let mut arm = vm(cmd.args(["-monitor", "none"]), &out.join("arm.log"))?;
    let status = child.0.wait()?;
    let mut stderr = String::new();
    child.0.stderr.take().unwrap().read_to_string(&mut stderr)?;
    fs::copy(target.join("wire.tx"), out.join("wire.tx"))?;
    let mut data = Vec::new();
    child.0.stdout.take().unwrap().read_to_end(&mut data)?;
    if let Some(session) = &placement {
        if held.is_some() {
            ensure!(
                status.code() == Some(1)
                    && data.is_empty()
                    && stderr.contains("journal completion unconfirmed")
                    && stderr.contains("journal writer unavailable"),
                "{status} {stderr}"
            );
            fs::write(out.join("interruption.txt"), &stderr)?;
        } else {
            ensure!(status.success(), "{status} {stderr}");
        }
        drop(held);
        data = session.reconcile(&data)?;
    } else {
        ensure!(status.success(), "{status} {stderr}");
    }
    let receipt: serde_json::Value = serde_json::from_slice(&data)?;
    let lookup = placement
        .as_ref()
        .map(|s| s.lookup())
        .unwrap_or_else(|| ID.into());
    ensure!(
        receipt["request"] == lookup
            && receipt["retired"] == 1
            && receipt["epoch"] == 2
            && receipt["seq"] == 6
    );
    fs::write(
        out.join("placement.json"),
        serde_json::to_vec_pretty(&json!({"receipt":receipt}))?,
    )?;
    let wire = fs::read(out.join("wire.tx"))?;
    verify(out, &wire)?;
    let inspected = c.command(&format!("aos-usb-progress --inspect {lookup}"))?;
    if placement.is_some() {
        ensure!(serde_json::from_str::<serde_json::Value>(&inspected)? == receipt);
    } else {
        ensure!(inspected.as_bytes() == data);
    }
    reject(
        "aos-usb-progress --inspect aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "Arm claim unconfirmed",
    )?;
    reject(&request, "progress admission unavailable")?;
    ensure!(arm.0.try_wait()?.is_none() && fs::read(target.join("wire.tx"))? == wire);
    arm.0.kill()?;
    arm.0.wait()?;
    poweroff(&mut machine, &mut monitor)?;
    if let Some(session) = placement {
        session.offline(&receipt)?;
    }
    if let Some((_, held)) = installed {
        installed_arm::verify(held, &disk, primary::pin(name))?;
    }
    check(&image.join("installer.raw"), &setup)?;
    tmp.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"physical":false,"pi_executed":false,"host_pub_sha256":host,"installer_sha256":setup,"replies":6,"request":ID}),
        )?,
    )?;
    Ok(())
}

// Drive only the first STATUS on a separate setup boot. Never present
// this injected peer as evidence of a successful Arm execution.
#[test]
#[ignore = "private control installer and injected invalid USB response"]
fn uncertain() -> Result<()> {
    report("MGMT_RESULT", |out| {
        ensure!(env::var("SSH_RECHECK_FIT")? == "1");
        let tmp = tempfile::tempdir_in("/var/tmp")?;
        let image = tmp.path().join("image");
        let (setup, _) = stage_enrolled(tmp.path(), &image)?;
        let (c, mut cmd) = manager_vm(tmp.path(), &image, true, false)?;
        let mut machine = vm(&mut cmd, &out.join("qemu.log"))?;
        ensure!(menu_matches(
            &wait_screen(&c, "Select a board")?,
            true,
            false
        ));
        let mut monitor = UnixStream::connect(image.join("monitor"))?;
        load_adapter(&c)?;
        let mut peer = UnixStream::connect(image.join("probe"))?;
        peer.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut child = start(&c)?;
        peer.write_all(b"\r\nAOS payload matched\r\n\r\nAOS-PORT-1\r\n")?;
        let mut req = [0; 8];
        peer.read_exact(&mut req)?;
        ensure!(req == [1, 1, 3, 0, 0, 0, 0, 3], "{req:?}");
        peer.write_all(&[0; 39])?;
        let mut err = String::new();
        child.0.stderr.take().unwrap().read_to_string(&mut err)?;
        ensure!(
            child.0.wait()?.code() == Some(1)
                && err.contains("invalid response, execution uncertain"),
            "{err}"
        );
        ensure!(child.0.stdout.take().unwrap().read(&mut [0; 1])? == 0);
        for op in [format!("--start {ID} AOS-LAB"), format!("--inspect {ID}")] {
            let result = c.noninteractive(&c.key, &format!("aos-usb-progress {op}"), &[])?;
            ensure!(
                result.status.code() == Some(1)
                    && result.stdout.is_empty()
                    && String::from_utf8_lossy(&result.stderr)
                        .contains("previous exchange uncertain, fence target before recovery"),
                "{result:?}"
            );
        }
        peer.set_nonblocking(true)?;
        ensure!(matches!(peer.read(&mut [0;1]),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
        poweroff(&mut machine, &mut monitor)?;
        check(&image.join("installer.raw"), &setup)?;
        tmp.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"physical":false,"injected":true,"installer_sha256":setup,"request":req,"replay_denied":true,"inspection_denied":true}),
            )?,
        )?;
        Ok(())
    })
}

#[test]
fn replay() -> Result<()> {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/usb-progress");
    let live = evidence.join("live");
    let wire = fs::read(live.join("wire.tx"))?;
    verify(&live, &wire)?;
    let record = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(evidence.join(name))?)?)
    };
    let success = record("live/result.json")?;
    let failed = record("uncertain/result.json")?;
    ensure!(
        success["passed"] == true
            && success["physical"] == false
            && success["pi_executed"] == false
            && success["request"] == ID
            && success["replies"] == 6
            && success["installer_sha256"]
                .as_str()
                .is_some_and(|s| s.len() == 64)
            && failed
                == json!({"passed":true,"injected":true,"physical":false,"installer_sha256":success["installer_sha256"],"request":[1,1,3,0,0,0,0,3],"replay_denied":true,"inspection_denied":true})
    );
    let job = record("live/placement.json")?;
    ensure!(
        job["receipt"]["request"] == ID
            && job["receipt"]["retired"] == 1
            && job["receipt"]["epoch"] == 2
            && job["receipt"]["seq"] == 6
    );
    ensure!(verify(&live, &wire[..wire.len() - 1]).is_err());
    for i in 0..6 {
        let mut bad = wire.clone();
        let offset = bad.len() - (6 - i) * 39;
        // Retain the XOR while changing state or an independently logged count.
        bad[offset + if i < 2 { 3 } else { 6 }] ^= 1;
        bad[offset + 38] ^= 1;
        ensure!(verify(&live, &bad).is_err());
    }
    Ok(())
}

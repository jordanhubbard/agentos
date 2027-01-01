// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::os::unix::{fs::OpenOptionsExt, io::AsRawFd};
const READY: &[u8] = b"\r\nAOS-PORT-1\r\n";

fn raw(path: &str) -> Result<File> {
    ensure!(path.starts_with("/dev/pts/"));
    let f = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY | libc::O_NOFOLLOW)
        .open(path)?;
    let fd = f.as_raw_fd();
    // Configure only the slave created by this private QEMU.
    unsafe {
        let mut t = std::mem::MaybeUninit::uninit();
        ensure!(libc::tcgetattr(fd, t.as_mut_ptr()) == 0);
        let mut t = t.assume_init();
        libc::cfmakeraw(&mut t);
        t.c_iflag = 0;
        ensure!(
            libc::cfsetspeed(&mut t, libc::B115200) == 0
                && libc::tcsetattr(fd, libc::TCSANOW, &t) == 0
        );
    }
    Ok(f)
}

fn refused(mut bridge: Vm, log: &Path, why: &str) -> Result<()> {
    let start = Instant::now();
    while bridge.0.try_wait()?.is_none() {
        ensure!(start.elapsed().as_secs() < 8, "bridge stayed up");
        sleep(Duration::from_millis(50));
    }
    let text = fs::read_to_string(log)?;
    ensure!(
        bridge.0.wait()?.code() == Some(1) && text.contains(why),
        "expected {why}, got {text}"
    );
    Ok(())
}

fn verify_wire(out: &Path, bytes: &[u8]) -> Result<()> {
    ensure!(bytes.len() == 14 * 39);
    let log = fs::read_to_string(out.join("node.jsonl"))?;
    let mut replies = bytes.chunks_exact(39);
    for line in log.lines() {
        let entry: serde_json::Value = serde_json::from_str(line)?;
        if entry["local_refusal"] == true {
            continue;
        }
        let r = replies
            .next()
            .ok_or_else(|| anyhow::anyhow!("extra SSH reply"))?;
        let counters: Vec<_> = r[6..38]
            .chunks_exact(8)
            .map(|w| u64::from_le_bytes(w.try_into().unwrap()))
            .collect();
        let v = &entry["reply"];
        ensure!(
            r[0] == 1
                && r.iter().fold(0, |x, y| x ^ y) == 0
                && v["seq"] == r[1]
                && v["result"] == r[2]
                && v["active"] == r[3]
                && v["epoch"] == r[4]
                && v["retired"] == r[5]
                && v["counters"] == json!(counters),
            "SSH/wire mismatch"
        );
    }
    ensure!(replies.next().is_none(), "extra wire reply");
    Ok(())
}

fn trial(out: &Path, bad: bool) -> Result<usize> {
    fs::create_dir(out)?;
    let tmp = tempfile::tempdir_in("/var/tmp")?;
    boot(out, tmp.path(), bad, None)
}

fn pin(name: &str) -> &'static str {
    include_str!("../../../boards/rpi5/primary.sha256")
        .lines()
        .filter_map(|l| l.split_once("  "))
        .find(|p| p.1 == name)
        .unwrap()
        .0
}

fn boot(out: &Path, dir: &Path, bad: bool, installed: Option<&File>) -> Result<usize> {
    prepare_manager_inputs(dir)?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let images = PathBuf::from(env::var("PRIMARY_OUT")?);
    let disk = if bad {
        "bad.raw"
    } else {
        "qemu_virt_aarch64.raw"
    };
    for (name, local) in [(disk, "disk.raw"), ("virtboot/u-boot.bin", "boot.bin")] {
        if local == "disk.raw" {
            if let Some(held) = installed {
                ensure!(!bad);
                installed_arm::verify(held, &dir.join(local), pin(name))?;
                continue;
            }
        }
        let pin = pin(name);
        let staged = dir.join(local);
        copy_input(&images.join(name), &staged, 96 * 1024 * 1024)?;
        check(&staged, pin)?;
    }
    let (admin, client, _, _) = start_manager(repo, out, dir, "arm-runtime", "arm-installer")?;
    let mut target=vm(Command::new("qemu-system-aarch64").current_dir(dir).args(
 "-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none -S -qmp unix:late.qmp,server=on,wait=off -chardev pty,id=primary,logfile=wire.tx -serial chardev:primary -bios boot.bin -drive if=none,id=media,format=raw,readonly=on,file=disk.raw -device virtio-blk-pci,drive=media".split_whitespace()),&out.join("target.log"))?;
    let start = Instant::now();
    while !dir.join("late.qmp").exists() {
        ensure!(target.0.try_wait()?.is_none() && start.elapsed().as_secs() < 5);
        sleep(Duration::from_millis(50));
    }
    let mut qmp = qmp_reader(dir, true)?;
    let devices = qmp(Some(json!({"execute":"query-chardev"})))?;
    let pty = devices
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["label"] == "primary")
        .unwrap()["filename"]
        .as_str()
        .unwrap()
        .strip_prefix("pty:")
        .unwrap();
    let spawn = |pid: u32, log: &Path| {
        vm_input(
            Command::new(env!("CARGO_BIN_EXE_agentos-primary"))
                .env("MGMT_PID", pid.to_string())
                .env("MGMT_OUT", dir.join("arm-runtime")),
            log,
            raw(pty)?.into(),
        )
    };
    if bad {
        let log = out.join("wrong.log");
        refused(
            spawn(std::process::id(), &log)?,
            &log,
            "wrong management peer",
        )?;
    }
    let log = out.join("bridge.log");
    let mut bridge = Some(spawn(admin.0.id(), &log)?);
    qmp(Some(json!({"execute":"cont"})))?;
    drop(qmp);
    let read = || -> Result<Vec<u8>> {
        let got = client.noninteractive(&client.key, "cat /run/target", &[])?;
        ensure!(got.status.success());
        Ok(got.stdout)
    };
    let start = Instant::now();
    let console = loop {
        let got = read()?;
        fs::write(out.join("console"), &got)?;
        if got.ends_with(if bad { b"AOS hash refused" } else { READY }) {
            break got;
        }
        ensure!(
            start.elapsed().as_secs() < 25
                && target.0.try_wait()?.is_none()
                && (bad || bridge.as_mut().unwrap().0.try_wait()?.is_none()),
            "no expected console ending"
        );
        sleep(Duration::from_millis(150));
    };
    if bad {
        refused(bridge.take().unwrap(), &log, "payload refused")?;
        ensure!(
            !fs::read_to_string(&log)?.contains("primary handoff")
                && !console.windows(READY.len()).any(|s| s == READY)
        );
    } else {
        ensure!(console.windows(19).any(|s| s == b"AOS payload matched"));
        lifecycle(&client, out, None, false)?;
        ensure!(read()? == console, "binary traffic in console");
        client.command("rm /root/.ssh/authorized_keys")?;
        client.deny(&client.key, "Permission denied")?;
    }
    if let Some(proc) = &mut bridge {
        ensure!(
            proc.0.try_wait()?.is_none(),
            "bridge exited before target shutdown"
        );
    }
    qmp_reader(dir, true)?(Some(json!({"execute":"quit"})))?;
    let quit = Instant::now();
    while target.0.try_wait()?.is_none() {
        ensure!(quit.elapsed().as_secs() < 5, "target quit timeout");
        sleep(Duration::from_millis(25));
    }
    ensure!(target.0.wait()?.success());
    if !bad {
        refused(bridge.take().unwrap(), &log, "guard disconnected")?;
    }
    let wire = fs::read(dir.join("wire.tx"))?;
    fs::write(out.join("wire.tx"), &wire)?;
    ensure!(wire.starts_with(&console));
    if !bad {
        verify_wire(out, &wire[console.len()..])?;
        let mut altered = wire[console.len()..].to_vec();
        // Change a counter with valid XOR to test the independent SSH comparison.
        altered[6] ^= 1;
        altered[38] ^= 1;
        ensure!(verify_wire(out, &altered).is_err());
    }
    Ok(console.len())
}

#[test]
#[ignore = "requires pinned single UART media and management VM"]
fn handoff() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let failure = trial(&out.join("damaged"), true)?;
        let bytes = trial(&out.join("good"), false)?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"physical":false,"replies":14,"console_bytes":bytes,"refusal_bytes":failure,"revoked":true,"disconnect":true}),
            )?,
        )?;
        Ok(())
    })
}

// Component injections only. No guest or authorization result follows.
#[test]
fn framing() -> Result<()> {
    use std::io::Read;
    use std::os::unix::{fs::PermissionsExt, net::UnixListener};
    fn accept(listener: &UnixListener) -> Result<std::os::unix::net::UnixStream> {
        let mut p = libc::pollfd {
            fd: listener.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        ensure!(
            unsafe { libc::poll(&mut p, 1, 2000) } == 1,
            "missing connection"
        );
        let s = listener.accept()?.0;
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        Ok(s)
    }
    for fault in [
        "early",
        "duplicate",
        "unsolicited",
        "request",
        "partial",
        "response",
    ] {
        let tmp = tempfile::tempdir_in("/var/tmp")?;
        let root = tmp.path();
        fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
        let channel = UnixListener::bind(root.join("channel"))?;
        let control = UnixListener::bind(root.join("control"))?;
        control.set_nonblocking(true)?;
        let mut tty = uart::Terminal::open()?;
        let path = fs::read_link(format!("/proc/self/fd/{}", tty.slave.as_raw_fd()))?;
        let log = root.join("bridge.log");
        let proc = vm_input(
            Command::new(env!("CARGO_BIN_EXE_agentos-primary"))
                .env("MGMT_PID", std::process::id().to_string())
                .env("MGMT_OUT", root),
            &log,
            raw(path.to_str().unwrap())?.into(),
        )?;
        let mut diagnostic = accept(&channel)?;
        let matched = b"\r\nAOS payload matched\r\n";
        if fault != "early" {
            tty.master.write_all(matched)?;
        }
        if fault == "duplicate" {
            tty.master.write_all(matched)?;
        }
        tty.master.write_all(READY)?;
        if matches!(fault, "early" | "duplicate") {
            refused(proc, &log, "hash marker")?;
            ensure!(control.accept().unwrap_err().kind() == std::io::ErrorKind::WouldBlock);
            continue;
        }
        let mut ctl = accept(&control)?;
        let mut prelude = vec![0; matched.len() + READY.len()];
        diagnostic.read_exact(&mut prelude)?;
        ensure!(prelude == [&matched[..], READY].concat());
        let status = [1, 1, 3, 0, 0, 0, 0, 3];
        let reason = match fault {
            "unsolicited" => {
                tty.master.write_all(b"reboot")?;
                "unexpected traffic"
            }
            "partial" => {
                ctl.write_all(&status[..7])?;
                "frame timeout"
            }
            "request" => {
                let mut bad = status;
                bad[5] = 1;
                bad[7] ^= 1;
                ctl.write_all(&bad)?;
                "invalid request"
            }
            _ => {
                ctl.write_all(&status)?;
                let mut p = libc::pollfd {
                    fd: tty.master.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                ensure!(unsafe { libc::poll(&mut p, 1, 2000) } == 1);
                let mut sent = [0; 8];
                tty.master.read_exact(&mut sent)?;
                ensure!(sent == status);
                let mut reply = [0; 39];
                reply[..3].copy_from_slice(&[1, 2, 4]);
                reply[38] = 7;
                tty.master.write_all(&reply)?;
                "invalid reply"
            }
        };
        refused(proc, &log, reason)?;
        ensure!(ctl.read(&mut [0])? == 0);
        let mut p = libc::pollfd {
            fd: tty.master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        ensure!(
            unsafe { libc::poll(&mut p, 1, 0) } == 0,
            "unexpected target request"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires private setup disk and QEMU KVM"]
fn keyboard() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let tmp = tempfile::tempdir_in("/var/tmp")?;
        let dir = tmp.path();
        let installer = env::var("INSTALLER_SHA256")?;
        let image = dir.join("installer.raw");
        copy_input(
            &PathBuf::from(env::var("INSTALLER_OUT")?).join("installer.raw"),
            &image,
            128 << 20,
        )?;
        check(&image, &installer)?;
        let arm = pin("qemu_virt_aarch64.raw");
        let boards = [
            (
                "pc99",
                installed_arm::PC_BYTES,
                "1",
                "/dev/sdb",
                installed_pc::DISK,
            ),
            ("arm-virt", installed_arm::SIZE, "2", "/dev/sdc", arm),
        ];
        let screens = out.join("keyboard");
        fs::create_dir(&screens)?;
        let held = local::write_by_keyboard(&screens, dir, &installer, boards)?;
        let disk = dir.join("disk.raw");
        installed_arm::verify(&held[0], &dir.join("pc99"), installed_pc::DISK)?;
        installed_arm::verify(&held[1], &dir.join("arm-virt"), arm)?;
        fs::rename(dir.join("arm-virt"), &disk)?;
        let runtime = out.join("runtime");
        fs::create_dir(&runtime)?;
        let bytes = boot(&runtime, dir, false, Some(&held[1]))?;
        installed_arm::verify(&held[1], &disk, arm)?;
        installed_arm::verify(&held[0], &dir.join("pc99"), installed_pc::DISK)?;
        check(&image, &installer)?;
        drop(held);
        tmp.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"installer":installer,"arm":arm,"pc":installed_pc::DISK,"same_disks":true,"arm_replies":14,"console_bytes":bytes,"physical":false,"pc_boot":false}),
            )?,
        )?;
        Ok(())
    })
}

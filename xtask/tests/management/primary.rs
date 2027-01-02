// SPDX-License-Identifier: BSD-2-Clause
use super::*;
#[path = "primary/loss.rs"]
pub(super) mod loss;
#[derive(Clone, Copy)]
enum Loss<'a> {
    None,
    Cut(&'a Path, Policy),
    Replace(&'a Path),
}
#[derive(Clone, Copy, PartialEq)]
enum Policy {
    Observe,
    Fence,
    Bridge,
}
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

pub(super) fn verify_progress(out: &Path, frames: &[u8]) -> Result<()> {
    let record: serde_json::Value = serde_json::from_slice(&fs::read(out.join("placement.json"))?)?;
    let receipt = &record["receipt"];
    let mut last = [0; 4];
    for (i, r) in frames.chunks_exact(39).enumerate() {
        let done = u8::from(i >= 4);
        ensure!(
            r[..6]
                == [
                    1,
                    i as u8 + 1,
                    4,
                    u8::from((1..=3).contains(&i)),
                    1 + done,
                    done
                ]
                && r.iter().fold(0, |a, b| a ^ b) == 0,
            "bad progress frame {i}"
        );
        let words: [u64; 4] = std::array::from_fn(|j| {
            u64::from_le_bytes(r[6 + 8 * j..14 + 8 * j].try_into().unwrap())
        });
        ensure!(words[1] == 0 && words[3] == 0 && words[0] >= last[0] && words[2] >= last[2]);
        match i {
            0 => ensure!(words == [0; 4]),
            2 => ensure!(receipt["before"] == words[0]),
            3 => ensure!(receipt["after"] == words[0] && words[0] > last[0] && words[0] >= 4096),
            4 | 5 => ensure!(receipt["stopped"] == json!(words)),
            _ => {}
        }
        last = words;
    }
    Ok(())
}

fn verify_wire(out: &Path, bytes: &[u8], paired: bool) -> Result<()> {
    ensure!(bytes.len() == 14 * 39);
    let log = fs::read_to_string(out.join("node.jsonl"))?;
    let tail = if paired {
        verify_progress(out, &bytes[..6 * 39])?;
        &bytes[6 * 39..]
    } else {
        bytes
    };
    let mut replies = tail.chunks_exact(39);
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
    boot(out, tmp.path(), bad, None, None, Loss::None)
}

pub(super) fn pin(name: &str) -> &'static str {
    include_str!("../../../boards/rpi5/primary.sha256")
        .lines()
        .filter_map(|l| l.split_once("  "))
        .find(|p| p.1 == name)
        .unwrap()
        .0
}

fn boot(
    out: &Path,
    dir: &Path,
    bad: bool,
    installed: Option<&File>,
    scenario: Option<installed_pc::Scenario>,
    loss: Loss<'_>,
) -> Result<usize> {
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
    let (mut admin, client, _, _) = start_manager(repo, out, dir, "arm-runtime", "arm-installer")?;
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
    // Hold the same private slave across manager loss. Never reopen a
    // recycled PTY name after the bridge dies.
    let port = raw(pty)?;
    let spawn = |pid: u32, log: &Path| {
        vm_input(
            Command::new(env!("CARGO_BIN_EXE_agentos-primary"))
                .env("MGMT_PID", pid.to_string())
                .env("MGMT_OUT", dir.join("arm-runtime")),
            log,
            port.try_clone()?.into(),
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
    let witness = matches!(loss, Loss::Cut(..)).then_some(port);
    let watchdog = if matches!(loss, Loss::Cut(_, Policy::Fence | Policy::Bridge)) {
        Some(xtask::manager_fence::arm_with_bridge(
            &mut admin.0,
            &mut target.0,
            &mut bridge.as_mut().unwrap().0,
        )?)
    } else {
        None
    };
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
    } else if let Loss::Cut(root, policy) = loss {
        ensure!(console.windows(19).any(|s| s == b"AOS payload matched"));
        loss::cut(
            root,
            out,
            dir,
            &client,
            &mut admin,
            &mut target,
            bridge.take().unwrap(),
            &console,
            witness.unwrap(),
            watchdog,
            policy == Policy::Bridge,
        )?;
        if policy != Policy::Observe {
            // Already reaped by the supervisor. No QMP quit fallback.
            return Ok(console.len());
        }
    } else {
        if let Loss::Replace(keys) = loss {
            loss::challenge(out, keys, &client)?;
        }
        ensure!(console.windows(19).any(|s| s == b"AOS payload matched"));
        let placed = if let Some(mode) = scenario {
            Some(installed_pc::run_pc(
                repo,
                out,
                dir,
                &client,
                &mut target,
                mode,
                None,
                None,
            )?)
        } else {
            None
        };
        lifecycle(&client, out, placed, false)?;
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
    if !bad && !matches!(loss, Loss::Cut(..)) {
        refused(bridge.take().unwrap(), &log, "guard disconnected")?;
    }
    let wire = fs::read(dir.join("wire.tx"))?;
    fs::write(out.join("wire.tx"), &wire)?;
    ensure!(wire.starts_with(&console));
    if matches!(loss, Loss::Cut(..)) {
        loss::verify_survival(out, &wire, &console)?;
        fs::write(
            out.join("fence.json"),
            serde_json::to_vec(&json!({"pid":target.0.id(),"qmp_quit":true,"exit":0}))?,
        )?;
    } else if !bad {
        verify_wire(out, &wire[console.len()..], scenario.is_some())?;
        let mut altered = wire[console.len()..].to_vec();
        // Change a counter with valid XOR to test the independent SSH comparison.
        for index in [0, 2, 3, 4, 5, 13] {
            let base = index * 39;
            altered[base + 6] ^= 1;
            altered[base + 38] ^= 1;
            ensure!(verify_wire(out, &altered, scenario.is_some()).is_err());
            altered[base + 6] ^= 1;
            altered[base + 38] ^= 1;
        }
    }
    if matches!(loss, Loss::Replace(_)) {
        history::kill_manager(&mut admin, out, "arm-runtime")?;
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
    report("MGMT_RESULT", |out| install(out, Install::Arm))
}

#[test]
#[ignore = "requires private primary installer and both runtime managers"]
fn pair() -> Result<()> {
    report("MGMT_RESULT", |out| install(out, Install::Pair))
}

#[test]
#[ignore = "installed PC99 with host CPU and KVM, Arm virt under TCG"]
fn host_pair() -> Result<()> {
    report("MGMT_RESULT", |out| install(out, Install::HostPair))
}

fn pressure_pin() -> &'static str {
    include_str!("../../../boards/installer/pc-pressure.sha256")
        .trim_end()
        .strip_suffix("  agentos-pc99.raw")
        .unwrap()
}

#[test]
#[ignore = "keyboard install with the separately pinned KVM pressure client"]
fn pressure_pair() -> Result<()> {
    report("MGMT_RESULT", |out| install(out, Install::PressurePair))
}

#[test]
#[ignore = "keyboard installed pair and a separate fitted SSH setup disk"]
fn usb_pair() -> Result<()> {
    report("MGMT_RESULT", |out| install(out, Install::UsbPair))
}

#[test]
#[ignore = "requires private keyboard media and disposable manager VMs"]
fn manager_loss() -> Result<()> {
    report("MGMT_RESULT", |out| {
        install(out, Install::Loss(Policy::Observe))
    })
}

#[test]
#[ignore = "local pidfd fence on private QEMU children"]
fn auto_fence() -> Result<()> {
    report("MGMT_RESULT", |out| {
        install(out, Install::Loss(Policy::Fence))
    })
}

#[test]
#[ignore = "kill only the owned bridge during active Arm placement"]
fn bridge_loss() -> Result<()> {
    report("MGMT_RESULT", |out| {
        install(out, Install::Loss(Policy::Bridge))
    })
}

enum Install {
    Arm,
    Pair,
    HostPair,
    PressurePair,
    UsbPair,
    Loss(Policy),
}

fn install(out: &Path, plan: Install) -> Result<()> {
    let host = matches!(plan, Install::HostPair | Install::PressurePair);
    let pc_pin = if matches!(plan, Install::PressurePair) {
        pressure_pin()
    } else {
        installed_pc::DISK
    };
    let paired = !matches!(plan, Install::Arm);
    let policy = match plan {
        Install::Loss(p) => Some(p),
        _ => None,
    };
    let crash = policy.is_some();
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
        ("pc99", installed_arm::PC_BYTES, "1", "/dev/sdb", pc_pin),
        ("arm-virt", installed_arm::SIZE, "2", "/dev/sdc", arm),
    ];
    let screens = out.join("keyboard");
    fs::create_dir(&screens)?;
    let held = local::write_by_keyboard(&screens, dir, &installer, boards)?;
    let disk = dir.join("disk.raw");
    installed_arm::verify(&held[0], &dir.join("pc99"), pc_pin)?;
    installed_arm::verify(&held[1], &dir.join("arm-virt"), arm)?;
    if matches!(plan, Install::UsbPair) {
        record_identity(&screens, dir, "pc99", "arm-virt")?;
    }
    fs::rename(dir.join("arm-virt"), &disk)?;
    let runtime = out.join("runtime");
    fs::create_dir(&runtime)?;
    let pc = if paired {
        let path = dir.join("installed.raw");
        fs::rename(dir.join("pc99"), &path)?;
        installed_arm::verify(&held[0], &path, pc_pin)?;
        path
    } else {
        dir.join("pc99")
    };
    let bytes = if let Some(policy) = policy {
        loss::run(&runtime, dir, &held, policy)?
    } else {
        boot(
            &runtime,
            dir,
            false,
            Some(&held[1]),
            paired.then_some(if host {
                installed_pc::Scenario::HostBoth
            } else {
                installed_pc::Scenario::Both
            }),
            Loss::None,
        )?
    };
    installed_arm::verify(&held[1], &disk, arm)?;
    installed_arm::verify(&held[0], &pc, pc_pin)?;
    let mut managers = std::collections::BTreeSet::new();
    if crash {
        for file in ["cut/cut.json", "arm-reconciled.json", "reconciled.json"] {
            let row: serde_json::Value = serde_json::from_slice(&fs::read(runtime.join(file))?)?;
            ensure!(
                managers.insert(row["manager"].as_str().unwrap().to_owned()),
                "reused manager"
            );
        }
    } else if paired {
        let cold = tempfile::tempdir_in(dir)?;
        let cold_out = out.join("second");
        fs::create_dir(&cold_out)?;
        for (i, (name, path, digest)) in [("installed.raw", &pc, pc_pin), ("disk.raw", &disk, arm)]
            .into_iter()
            .enumerate()
        {
            let dest = cold.path().join(name);
            fs::rename(path, &dest)?;
            installed_arm::verify(&held[i], &dest, digest)?;
        }
        boot(
            &cold_out,
            cold.path(),
            false,
            Some(&held[1]),
            Some(if host {
                installed_pc::Scenario::HostDiscard
            } else {
                installed_pc::Scenario::Discard
            }),
            Loss::None,
        )?;
        for run in [&runtime, &cold_out] {
            for file in ["reconciled.json", "arm-reconciled.json"] {
                let result: serde_json::Value = serde_json::from_slice(&fs::read(run.join(file))?)?;
                ensure!(
                    managers.insert(result["manager"].as_str().unwrap().to_owned()),
                    "reused manager"
                );
            }
        }
        installed_arm::verify(&held[0], &cold.path().join("installed.raw"), pc_pin)?;
        installed_arm::verify(&held[1], &cold.path().join("disk.raw"), arm)?;
        if matches!(plan, Install::UsbPair) {
            let disk = cold.path().join("disk.raw");
            let usb = usb_boot::usb_progress::installed(&out.join("usb"), &disk, &held[1])?;
            ensure!(managers.insert(usb), "reused USB manager");
            installed_arm::verify(&held[0], &cold.path().join("installed.raw"), pc_pin)?;
            installed_arm::verify(&held[1], &disk, arm)?;
            record_identity(&cold_out, cold.path(), "installed.raw", "disk.raw")?;
        }
        cold.close()?;
    }
    check(&image, &installer)?;
    drop(held);
    tmp.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"installer":installer,"arm":arm,"pc":pc_pin,"same_disks":true,"arm_replies":14,"console_bytes":bytes,"physical":false,"pc_boot":paired,"withheld_reconciled":paired && !crash,"automatic_fence":matches!(policy,Some(Policy::Fence | Policy::Bridge)),"manager_loss":crash && policy!=Some(Policy::Bridge),"managers":managers}),
        )?,
    )?;
    Ok(())
}

// Cross-check the archived controller results against the two target streams.
// This checks consistency only. It cannot authenticate a historical capture.
#[test]
fn placement_replay() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/primary-placement");
    replay_pair(&root)?;
    Ok(())
}

fn record_identity(out: &Path, dir: &Path, pc: &str, arm: &str) -> Result<()> {
    let ids = json!({
        "pc": installed_arm::identity(&dir.join(pc))?,
        "arm": installed_arm::identity(&dir.join(arm))?
    });
    ensure!(ids["pc"] != ids["arm"]);
    fs::write(out.join("identity.json"), serde_json::to_vec(&ids)?)?;
    Ok(())
}

fn replay_pair(root: &Path) -> Result<std::collections::BTreeSet<String>> {
    let mut boots = std::collections::BTreeSet::new();
    let mut requests = std::collections::BTreeSet::new();
    for (stage, lost) in [("runtime", false), ("second", true)] {
        let run = root.join(stage);
        let read = |name: &str| -> Result<serde_json::Value> {
            Ok(serde_json::from_slice(&fs::read(run.join(name))?)?)
        };
        let pc = read("pc.json")?;
        let arm = read("placement.json")?;
        let p = &pc["placement"];
        if lost {
            let targets: serde_json::Value =
                serde_json::from_slice(&unpack(&run, "targets.json.gz")?)?;
            let interval: serde_json::Value =
                serde_json::from_slice(&unpack(&run, "arm-interval.json.gz")?)?;
            for submission in [&targets, &interval] {
                ensure!(
                    submission["status"] == 0
                        && submission["stdout_bytes"] == 0
                        && submission["arm_pid"] == pc["arm_pid"]
                );
            }
            ensure!(
                targets["pc_pid"] == pc["pc_pid"]
                    && interval["boot"] == arm["manager"]
                    && interval["request"] == arm["receipt"]["request"]
            );
        }
        ensure!(
            pc["arm_manager"] == arm["manager"]
                && pc["reply_discarded"] == lost
                && pc["duplicate_refused"] == true
                && pc["revoked"] == true
        );
        for (job, kind, file) in [
            (p, "pc99", "reconciled.json"),
            (&arm, "arm", "arm-reconciled.json"),
        ] {
            let manager = job["manager"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("manager"))?;
            let id = job["receipt"]["request"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("request"))?;
            ensure!(
                manager.len() == 36
                    && boots.insert(manager.to_string())
                    && id.len() == 32
                    && requests.insert(id.to_string())
            );
            let mut expected = read(file)?;
            ensure!(expected["members"] == 2 && expected["job"] == format!("{kind}-reconcile"));
            if !lost {
                expected["job"] = json!(if kind == "pc99" {
                    "pc99-survivor"
                } else {
                    "arm-progress"
                });
            }
            ensure!(*job == expected);
        }
        let pc_tx = unpack(&run, "pc.serial.gz")?;
        pc_receipt(p, &pc_tx)?;
        let tx = fs::read(run.join("wire.tx"))?;
        let console = unpack(&run, "console.gz")?;
        ensure!(console.ends_with(READY) && tx.starts_with(&console));
        let bytes = &tx[console.len()..];
        verify_wire(&run, bytes, true)?;
        ensure!(verify_wire(&run, &bytes[1..], true).is_err());
        for i in [0, 2, 3, 4, 5, 13] {
            let mut corrupt = bytes.to_vec();
            corrupt[39 * i + 6] ^= 1;
            corrupt[39 * i + 38] ^= 1;
            ensure!(verify_wire(&run, &corrupt, true).is_err());
        }
    }
    Ok(boots)
}

fn same_pair(
    first: &serde_json::Value,
    last: &serde_json::Value,
    usb: &serde_json::Value,
) -> Result<()> {
    for name in ["arm", "pc"] {
        let _: [u64; 2] = serde_json::from_value(first[name].clone())?;
    }
    ensure!(first == last && first["arm"] == *usb && first["pc"] != *usb);
    Ok(())
}

#[test]
fn installed_usb_replay() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/installed-usb-pair/live");
    let read = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(root.join(name))?)?)
    };
    let start = read("keyboard/identity.json")?;
    let end = read("second/identity.json")?;
    let link = read("usb/identity.json")?;
    same_pair(&start, &end, &link)?;
    ensure!(same_pair(&start, &end, &start["pc"]).is_err());
    let mut swapped = end.clone();
    swapped["pc"] = link.clone();
    ensure!(same_pair(&start, &swapped, &link).is_err());

    let summary = read("result.json")?;
    let keyboard = read("keyboard/result.json")?;
    let kit = include_str!("../../../docs/qualification/jan01/primary-install/SHA256SUMS");
    let installer = kit.lines().next().unwrap().split_once("  ").unwrap().0;
    ensure!(
        summary["passed"] == true
            && summary["physical"] == false
            && summary["same_disks"] == true
            && summary["withheld_reconciled"] == true
            && summary["pc_boot"] == true
            && summary["arm_replies"] == 14
            && summary["installer"] == installer
            && keyboard["installer"] == installer
            && keyboard["passed"] == true
            && keyboard["physical"] == false
    );
    let targets = keyboard["targets"]
        .as_array()
        .ok_or_else(|| anyhow::anyhow!("targets"))?;
    ensure!(targets.len() == 2);
    for (row, (name, field, size, hash)) in targets.iter().zip([
        ("pc99", "pc", installed_arm::PC_BYTES, installed_pc::DISK),
        (
            "arm-virt",
            "arm",
            installed_arm::SIZE,
            pin("qemu_virt_aarch64.raw"),
        ),
    ]) {
        ensure!(
            row["board"] == name
                && row["bytes"] == size
                && row["cancel_wr_bytes"] == 0
                && row["read"].as_u64().is_some_and(|v| v >= size * 3)
                && row["written"].as_u64().is_some_and(|v| v > 0)
                && row["sha256"] == hash
                && summary[field] == hash
        );
    }
    let mut boots = replay_pair(&root)?;
    let job = read("usb/submitted.json")?;
    let fifth = job["manager"]
        .as_str()
        .ok_or_else(|| anyhow::anyhow!("missing USB boot"))?;
    ensure!(
        fifth.len() == 36 && boots.insert(fifth.to_owned()) && summary["managers"] == json!(boots)
    );
    Ok(())
}

fn pc_receipt(p: &serde_json::Value, pc_tx: &[u8]) -> Result<()> {
    let text = String::from_utf8_lossy(pc_tx).replace('\r', "");
    let tick = p["receipt"]["challenge"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("challenge"))?;
    let prompt = format!("[rt] PC99 admission challenge=0x{tick:016x}\n");
    let (_, tail) = text
        .split_once(&prompt)
        .ok_or_else(|| anyhow::anyhow!("wrong challenge"))?;
    ensure!(
        tail.starts_with("[rt] PC99 admission granted\n")
            && tail
                .matches("PC99 survivor calls=32 page intact suspended slots removed unmapped")
                .count()
                == 1
            && p["receipt"]["calls"] == 32
            && p["receipt"]["retired"] == true
    );
    Ok(())
}

#[path = "primary/host.rs"]
mod host;

fn unpack(dir: &Path, name: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let raw = fs::read(dir.join(name))?;
    let mut reader = flate2::bufread::GzDecoder::new(raw.as_slice());
    let mut data = Vec::new();
    (&mut reader).take(65537).read_to_end(&mut data)?;
    ensure!(reader.get_ref().is_empty() && data.len() <= 65536);
    Ok(data)
}

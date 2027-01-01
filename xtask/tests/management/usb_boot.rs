// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::os::unix::net::UnixStream;

fn install(c: &Client, serial: &str, board: &str, target: &str, confirm: &str) -> Result<Output> {
    use std::io::{BufRead, BufReader, Read};
    let mut ssh = Command::new("/usr/bin/timeout");
    ssh.args(["-k", "2", "900", "ssh"]);
    c.pinned(&mut ssh, &c.key, &["-tt"]);
    let mut p = Vm(ssh
        .arg("/bin/agentos-install")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?);
    let mut input = p.0.stdin.take().unwrap();
    let mut log = Vec::new();
    let mut stream = BufReader::new(p.0.stdout.take().unwrap().take(16384));
    let expected = format!("Type WRITE AOS-{serial}");
    for (prompt, reply) in [
        ("Select a board", board),
        ("path or press Enter to cancel", target),
        (expected.as_str(), confirm),
    ] {
        loop {
            let start = log.len();
            ensure!(
                stream.read_until(b'\n', &mut log)? != 0,
                "prompt {prompt}: {}",
                String::from_utf8_lossy(&log)
            );
            if String::from_utf8_lossy(&log[start..])
                .trim_end()
                .ends_with(prompt)
            {
                break;
            }
        }
        writeln!(input, "{reply}")?;
    }
    stream.read_to_end(&mut log)?;
    let mut stderr = Vec::new();
    p.0.stderr.take().unwrap().read_to_end(&mut stderr)?;
    Ok(Output {
        status: p.0.wait()?,
        stdout: log,
        stderr,
    })
}

fn qualify(out: &Path, gateway: bool, scenario: Option<installed_pc::Scenario>) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let pair = scenario.is_some();
    let history = scenario == Some(installed_pc::Scenario::Journal);
    if history {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(out.join("journal"))?;
    }
    let inputs = root.join("sources");
    let mut evidence = json!({});
    if pair {
        ensure!(
            env::var_os("INSTALLER_PRIVATE_EXPORT").is_none(),
            "emulator only"
        );
        fs::create_dir(&inputs)?;
        prepare_inputs(&inputs)?;
        let pc = inputs.join("pc99.raw");
        copy_input(
            Path::new(&env::var("PC99_ADMIT_DISK")?),
            &pc,
            installed_arm::PC_BYTES,
        )?;
        check(&pc, installed_pc::DISK)?;
        let pin = include_str!("../../../boards/qemu-aarch64/admission.sha256")
            .lines()
            .find_map(|l| l.strip_suffix("  admission/port.raw"))
            .unwrap();
        fs::rename(inputs.join("port.raw"), inputs.join("arm-virt.raw"))?;
        evidence = json!({
            "pc99":{"bytes":installed_arm::PC_BYTES,"sha256":installed_pc::DISK},
            "arm-virt":{"bytes":installed_arm::SIZE,"sha256":pin}
        });
    }
    for name in ["operator", "wrong"] {
        ok(Command::new("ssh-keygen")
            .current_dir(root)
            .args(["-q", "-t", "ed25519", "-N", "", "-f", name])
            .output()?)?;
    }
    let image = root.join("image");
    let build = Command::new("make")
        .current_dir(repo)
        .args([
            "GUEST_OS=none",
            if pair {
                "installer-usb-admission"
            } else {
                "installer-usb"
            },
        ])
        .env("MGMT_PUB", root.join("operator.pub"))
        .env("INSTALLER_OUT", &image)
        .env("USB_ADMISSION_INPUT", &inputs)
        .output()?;
    fs::write(out.join("build.stdout"), &build.stdout)?;
    fs::write(out.join("build.stderr"), &build.stderr)?;
    ok(build)?;
    if !pair {
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(image.join("provision.json"))?)?;
        evidence = receipt["evidence"].clone();
    }
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let c = Client {
        port,
        key: root.join("operator"),
        pin: root.join("pin"),
    };
    fs::write(
        &c.pin,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(image.join("host.pub"))?
        ),
    )?;
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(&image).args("-machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on".split_whitespace())
        .args(["-serial","file:serial","-monitor","unix:monitor,server=on,wait=off","-nic",&format!("user,restrict=on,hostfwd=tcp:127.0.0.1:{port}-:22,model=e1000")]);
    if gateway {
        q.args([
            "-chardev",
            "socket,id=probe,path=probe,server=on,wait=off",
            "-device",
            "usb-serial,id=adapter,always-plugged=on,chardev=probe,serial=AOS-LAB",
        ]);
    }
    let mut held = Vec::new();
    let boards = if pair {
        [
            ("pc99", installed_arm::PC_BYTES, "1", "/dev/sdb"),
            ("arm-virt", installed_arm::SIZE, "2", "/dev/sdc"),
        ]
    } else {
        // The virtual disks model independently supplied hardware, never
        // derive their expected capacities from the receipt under test.
        let (pc, pi) = match (env::var_os("PC99_BYTES"), env::var_os("PI5B_BYTES")) {
            (None, None) => (8_000_000_000, 16_000_000_000),
            (Some(_), Some(_)) => (
                env::var("PC99_BYTES")?.parse::<u64>()?,
                env::var("PI5B_BYTES")?.parse::<u64>()?,
            ),
            _ => anyhow::bail!("supply both expected capacities"),
        };
        ensure!((66 << 20..=128u64 << 30).contains(&pc) && pc.is_multiple_of(512));
        ensure!((96 << 20..=128u64 << 30).contains(&pi) && pi.is_multiple_of(512));
        [("pc99", pc, "1", "/dev/sdb"), ("pi5b", pi, "2", "/dev/sdc")]
    };
    for (b, size, _, _) in boards {
        ensure!(
            evidence[b]["bytes"] == size,
            "{b} capacity differs from test disk"
        );
        let handle = File::create_new(image.join(b))?;
        handle.set_len(size)?;
        held.push(handle);
        q.args([
            "-drive",
            &format!("if=none,id={b},file={b},format=raw"),
            "-device",
            &format!("usb-storage,drive={b},serial=AOS-{b},removable=on"),
        ]);
    }
    let mut machine = vm(&mut q, &out.join("qemu.log"))?;
    let start = Instant::now();
    let screen = |marker: &str| -> Result<String> {
        let start = Instant::now();
        loop {
            let s = c.command("cat /dev/vcs1 | tr -s ' '").unwrap_or_default();
            if s.contains(marker) {
                return Ok(s);
            }
            ensure!(start.elapsed().as_secs() < 60, "missing {marker}: {s}");
            sleep(Duration::from_millis(400));
        }
    };
    let menu = screen("Select a board")?;
    fs::write(out.join("menu"), &menu)?;
    let ready = start.elapsed().as_millis();
    let modules = c.command("cat /proc/modules")?;
    fs::write(out.join("modules"), &modules)?;
    for name in ["e1000", "phylink", "realtek", "r8169"] {
        ensure!(
            modules.lines().any(|row| {
                let mut fields = row.split_whitespace();
                fields.next() == Some(name) && fields.nth(3) == Some("Live")
            }),
            "missing live module {name}"
        );
    }
    let firmware = c.command("cd /lib/firmware && LC_ALL=C sha256sum rtl_nic/*.fw")?;
    let notice = c.command("cat /lib/firmware/LICENCE.r8169")?;
    fs::write(out.join("notice"), &notice)?;
    ensure!(notice.trim() == include_str!("../../../tools/management/LICENCE.r8169").trim());
    fs::write(out.join("firmware"), &firmware)?;
    ensure!(
        firmware.trim() == include_str!("../../../tools/management/menu-firmware.sha256").trim(),
        "incorrect firmware"
    );
    let serial = fs::read_to_string(image.join("serial"))?;
    fs::write(out.join("serial"), &serial)?;
    ensure!(
        serial.contains("AOS-SETUP")
            && menu.contains(if pair {
                "Arm virt admission"
            } else {
                "Raspberry Pi 5B"
            })
            && menu.contains("QEMU ONLY") == pair
            && menu.contains("Raspberry Pi") == !pair
    );
    let mut monitor = UnixStream::connect(image.join("monitor"))?;
    if gateway {
        debug_console(&c, &image, out, &mut monitor)?;
    }
    monitor.write_all(b"sendkey 1\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let selection = screen("Enter whole target path")?;
    fs::write(out.join("selection"), &selection)?;
    ensure!(selection.contains("/dev/sdb") && selection.contains(&boards[0].1.to_string()));
    monitor.write_all(b"sendkey ret\n")?;
    screen("Session ended")?;
    c.deny(&root.join("wrong"), "Permission denied")?;
    ensure!(c.command("id")?.contains("uid=0(root)"));
    let cancel = install(&c, "pc99", "1", "/dev/sdb", "")?;
    fs::write(out.join("cancel"), &cancel.stdout)?;
    ensure!(
        cancel.status.code() == Some(1)
            && String::from_utf8_lossy(&cancel.stdout).contains("Stopped: cancelled")
    );
    ok(Command::new("cmp")
        .args(["-n", &boards[0].1.to_string(), "/dev/zero"])
        .arg(image.join("pc99"))
        .output()?)?;
    for (b, _, choice, path) in boards {
        let result = install(&c, b, choice, path, &format!("WRITE AOS-{b}"))?;
        fs::write(out.join(b), &result.stdout)?;
        ensure!(ok(result)?.contains("Verified full disk SHA-256"));
    }
    fs::write(out.join("audit"), c.command("logread")?)?;
    monitor.write_all(b"sendkey p\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let stop = Instant::now();
    while machine.0.try_wait()?.is_none() {
        ensure!(stop.elapsed().as_secs() < 15);
        sleep(Duration::from_millis(200));
    }
    ensure!(machine.0.wait()?.success());
    for (b, _, _, _) in boards {
        check(&image.join(b), evidence[b]["sha256"].as_str().unwrap())?;
    }
    ok(Command::new("sha256sum")
        .current_dir(&image)
        .args(["-c", "SHA256SUMS"])
        .output()?)?;
    fs::copy(image.join("SHA256SUMS"), out.join("SHA256SUMS"))?;
    if let Some(mode) = scenario {
        // Remove all staging sources before either runtime starts. Only the
        // virtual USB outputs can provide the two systems' backing disks.
        fs::remove_file(inputs.join("pc99.raw"))?;
        fs::remove_file(inputs.join("arm-virt.raw"))?;
        let mut identities = File::create_new(out.join("disk-identity.jsonl"))?;
        let mut verify = |phase: &str| -> Result<()> {
            use std::os::unix::fs::MetadataExt;
            for ((b, _, _, _), handle) in boards.iter().zip(&held) {
                let path = inputs.join(if *b == "pc99" {
                    "installed.raw"
                } else {
                    "port.raw"
                });
                installed_arm::verify(handle, &path, evidence[*b]["sha256"].as_str().unwrap())?;
                let stat = handle.metadata()?;
                writeln!(
                    identities,
                    "{}",
                    json!({"phase":phase,"role":b,"dev":stat.dev(),"ino":stat.ino(),"bytes":stat.len(),"sha256":evidence[*b]["sha256"]})
                )?;
            }
            Ok(())
        };
        fs::rename(image.join("pc99"), inputs.join("installed.raw"))?;
        fs::rename(image.join("arm-virt"), inputs.join("port.raw"))?;
        verify("before")?;
        run_with_ready(
            repo,
            out,
            &inputs,
            "arm-runtime",
            "arm-installer",
            Media::Standard,
            |arm, vm| {
                Ok(Some(installed_pc::run_pc(
                    repo,
                    out,
                    &inputs,
                    arm,
                    vm,
                    mode,
                    Some(&c.key),
                )?))
            },
        )?;
        verify("after")?;
    }
    drop(held);
    // Explicit private export only after the firmware boot, disk checks
    // and shutdown. Never include either secret in qualification receipts.
    if let Some(export) = env::var_os("INSTALLER_PRIVATE_EXPORT") {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let dest = PathBuf::from(export);
        ensure!(dest.is_absolute());
        fs::DirBuilder::new().mode(0o700).create(&dest)?;
        for (src, name) in [
            (root, "operator"),
            (root, "operator.pub"),
            (&image, "host.pub"),
            (&image, "installer.raw"),
            (&image, "provision.json"),
            (&image, "SHA256SUMS"),
        ] {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dest.join(name))?;
            std::io::copy(&mut File::open(src.join(name))?, &mut file)?;
            file.sync_all()?;
        }
        ok(Command::new("sha256sum")
            .current_dir(&dest)
            .args(["-c", "SHA256SUMS"])
            .output()?)?;
    }
    dir.close()?;
    if history {
        history::offline(out)?;
    }
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"ready_ms":ready,"elapsed_ms":start.elapsed().as_millis(),"disks":evidence,"placement":pair,"same_inodes_checked":pair,"offline_history":history,"discarded_replies":scenario==Some(installed_pc::Scenario::Discard),"physical":false,"pi_executed":false}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "private UEFI USB installer with two disposable USB disks"]
fn boot() -> Result<()> {
    report("MGMT_RESULT", |out| qualify(out, false, None))
}

#[test]
#[ignore = "requires both pinned admission disks and two independent managers"]
fn pair() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify(out, false, Some(installed_pc::Scenario::Both))
    })
}

#[test]
#[ignore = "lose placement responses on both USB-installed targets"]
fn discard() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify(out, false, Some(installed_pc::Scenario::Discard))
    })
}

#[test]
#[ignore = "lose operator output and both managers after USB installation"]
fn journal() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify(out, false, Some(installed_pc::Scenario::Journal))
    })
}

// Offline checks only. The live runner holds the target files across both
// launches and checks their actual digests before writing these observations.
fn disk_rows(text: &str) -> Result<()> {
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    ensure!(rows.len() == 4);
    let arm_pin = include_str!("../../../boards/qemu-aarch64/admission.sha256")
        .lines()
        .find_map(|l| l.strip_suffix("  admission/port.raw"))
        .unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for (i, (role, bytes, pin)) in [
        ("pc99", installed_arm::PC_BYTES, installed_pc::DISK),
        ("arm-virt", installed_arm::SIZE, arm_pin),
    ]
    .into_iter()
    .enumerate()
    {
        let dev = rows[i]["dev"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing device"))?;
        let ino = rows[i]["ino"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing inode"))?;
        ensure!(ino > 0 && seen.insert((dev, ino)));
        for (offset, phase) in [(0, "before"), (2, "after")] {
            ensure!(
                rows[i + offset]
                    == json!({"phase":phase,"role":role,"dev":dev,"ino":ino,"bytes":bytes,"sha256":pin})
            );
        }
    }
    Ok(())
}

#[test]
fn admission_history() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/usb-pair");
    for run in ["normal", "discard", "journal"] {
        let text = fs::read_to_string(dir.join(run).join("disk-identity.jsonl"))?;
        disk_rows(&text)?;
        let mut rows: Vec<serde_json::Value> = text
            .lines()
            .map(serde_json::from_str)
            .collect::<std::result::Result<_, _>>()?;
        let encode = |rows: &[serde_json::Value]| {
            rows.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        };
        ensure!(disk_rows(&encode(&rows[..3])).is_err());
        let old = rows[2]["ino"].clone();
        rows[2]["ino"] = json!(0);
        ensure!(disk_rows(&encode(&rows)).is_err());
        rows[2]["ino"] = old;
        rows[1]["sha256"] = rows[0]["sha256"].clone();
        rows[3]["sha256"] = rows[0]["sha256"].clone();
        ensure!(disk_rows(&encode(&rows)).is_err());
    }
    history::replay(&dir.join("journal"), true)
}

#[test]
#[ignore = "requires a valid private provision receipt and archives"]
fn reject_inputs() -> Result<()> {
    let lab = tempfile::tempdir()?;
    let root = lab.path();
    let source = root.join("original");
    copy_input(Path::new(&env::var("BOOT_RECEIPT")?), &source, 1 << 20)?;
    let original: serde_json::Value = serde_json::from_slice(&fs::read(source)?)?;
    let size = original["evidence"]["pc99"]["bytes"].as_u64().unwrap();
    let changed = if size == (128u64 << 30) {
        size - 512
    } else {
        size + 512
    };
    for (field, value, reason) in [
        (
            "bytes",
            json!(changed),
            "installer capacity differs from frame",
        ),
        (
            "archive_sha256",
            json!("0".repeat(64)),
            "source digest mismatch",
        ),
        ("archive_bytes", json!(0), "invalid archive length"),
        ("sha256", json!("0".repeat(64)), "pc99 whole disk mismatch"),
        ("disk_id", json!("wrong"), "pc99 disk ID mismatch"),
        ("pipe", serde_json::Value::Null, "expected regular receipt"),
    ] {
        let stage = root.join(field);
        fs::create_dir_all(stage.join("rootfs/etc"))?;
        let input = stage.join("bad.json");
        if field == "pipe" {
            ok(Command::new("mkfifo").arg(&input).output()?)?;
        } else {
            let mut bad = original.clone();
            bad["evidence"]["pc99"][field] = value;
            fs::write(&input, serde_json::to_vec(&bad)?)?;
        }
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .args(["qualify", "installer-inputs"])
            .env("BOOT_RECEIPT", &input)
            .env("USB_STAGE", &stage)
            .output()?;
        let err = String::from_utf8_lossy(&result.stderr);
        ensure!(
            result.status.code() == Some(1)
                && err.lines().any(|line| line == format!("Error: {reason}")),
            "{field}: {err}"
        );
        ensure!(
            !stage.join("provision.json").try_exists()?
                && !stage.join("rootfs/etc/pc99.info").try_exists()?
        );
        println!("{}", json!({"mutation": field, "rejected":reason}));
    }
    Ok(())
}

#[test]
#[ignore = "USB management gateway to separate Arm target"]
fn gateway() -> Result<()> {
    report("MGMT_RESULT", |out| qualify(out, true, None))
}

fn debug_console(c: &Client, image: &Path, out: &Path, monitor: &mut UnixStream) -> Result<()> {
    use std::io::{BufRead, BufReader};
    c.command("insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko")?;
    sleep(Duration::from_millis(500));
    let reject = |serial: &str, reason: &str| -> Result<()> {
        let r = c.noninteractive(&c.key, &format!("agentos-debug {serial}"), &[])?;
        let msg = String::from_utf8(r.stderr)?;
        fs::write(out.join(format!("reject-{serial}")), &msg)?;
        ensure!(
            r.status.code() == Some(1) && r.stdout.is_empty() && msg.contains(reason),
            "{msg}"
        );
        Ok(())
    };
    fs::write(out.join("driver"),c.command("ls -l /sys/class/tty/ttyUSB* /dev/ttyUSB*; ls -l /sys/bus/usb/devices; dmesg | tail -30")?)?;
    reject("wrong", "unexpected USB identity")?;
    reject("AOS-LAB", "no console data")?;
    let target = image.join("target");
    fs::create_dir(&target)?;
    prepare_inputs(&target)?;
    for unplug in [false, true] {
        if unplug {
            monitor_boots(c, &target, out, monitor)?;
        }
        let label = if unplug { "detach" } else { "capture" };
        let mut ssh = Command::new("/usr/bin/timeout");
        ssh.args(["-k", "2", "18", "ssh"]);
        c.pinned(&mut ssh, &c.key, &[]);
        let mut child = Vm(ssh
            .arg("agentos-debug AOS-LAB")
            .stdin(Stdio::null())
            .stdout(File::create(out.join(label))?)
            .stderr(Stdio::piped())
            .spawn()?);
        let mut reader = BufReader::new(child.0.stderr.take().unwrap());
        let mut line = String::new();
        reader.read_line(&mut line)?;
        ensure!(line == "READY\n", "{line}");
        let mut arm = None;
        if unplug {
            monitor.write_all(b"device_del adapter\n")?;
        } else {
            arm = Some(console_arm(&target, &out.join("arm.log"))?);
        }
        let status = child.0.wait()?;
        reader.read_line(&mut line)?;
        fs::write(out.join(format!("{label}.log")), &line)?;
        let data = fs::read(out.join(label))?;
        if unplug {
            ensure!(
                status.code() == Some(1) && line.contains("console disconnected"),
                "{line}"
            );
        } else {
            ensure!(
                status.success() && arm.as_mut().unwrap().0.try_wait()?.is_none(),
                "{line}"
            );
            let uart = fs::read(target.join("uart"))?;
            fs::write(out.join("uart"), &uart)?;
            ensure!(data == uart, "USB {} UART {}", data.len(), uart.len());
            let text = String::from_utf8_lossy(&data);
            ensure!(
                text.contains("AOS node admission ready")
                    && text.contains("AOS node management UART ready")
            );
        }
    }
    ensure!(c.command("id -u")?.trim() == "0");
    Ok(())
}
fn console_arm(target: &Path, log: &Path) -> Result<Vm> {
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.current_dir(target).args("-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none -chardev socket,id=uart,path=../probe,logfile=uart -serial chardev:uart -serial null -bios port-boot.bin -drive if=none,id=media,format=raw,readonly=on,file=port.raw -device virtio-blk-pci,drive=media".split_whitespace());
    vm(&mut cmd, log)
}

// No SSH command remains connected during either target boot.
fn monitor_boots(c: &Client, target: &Path, out: &Path, monitor: &mut UnixStream) -> Result<()> {
    let status = json!({"rotations":0,"target_start":0,"discarded_bytes":0});
    let start = || -> Result<String> {
        c.command("agentos-debug AOS-LAB --collect")?;
        let id = c.command("cat /run/console.id")?.trim().to_string();
        ensure!(id.len() == 36 && id.bytes().all(|x| x.is_ascii_hexdigit() || x == b'-'));
        ensure!(resume_console(c, &id, 0, &status)?.is_empty());
        Ok(id)
    };
    let denied = |cmd: &str, msg: &str, label: &str| -> Result<()> {
        let r = c.noninteractive(&c.key, cmd, &[])?;
        let error = String::from_utf8(r.stderr)?;
        fs::write(out.join(label), &error)?;
        ensure!(
            r.status.code() == Some(1) && r.stdout.is_empty() && error.contains(msg),
            "{cmd}: {error}"
        );
        Ok(())
    };
    let id = start()?;
    denied("agentos-debug AOS-LAB", "console busy", "busy")?;
    let mut combined = Vec::new();
    let mut session = id.clone();
    for i in 1..=3 {
        if i == 3 {
            c.command("kill -9 $(pidof agentos-debug)")?;
            denied("aos-capture", "collector unavailable", "dead")?;
            session = start()?;
            ensure!(id != session);
            denied(
                &format!("aos-capture {id} 0"),
                "different management boot",
                "stale",
            )?;
            combined.clear();
        }
        let path = target.join("uart");
        fs::remove_file(&path)?;
        let mut arm = console_arm(target, &out.join(format!("arm{i}.log")))?;
        let launched = Instant::now();
        loop {
            ensure!(
                arm.0.try_wait()?.is_none() && launched.elapsed().as_secs() < 20,
                "boot {i}"
            );
            if String::from_utf8_lossy(&fs::read(&path).unwrap_or_default())
                .contains("AOS node management UART ready")
            {
                break;
            }
            sleep(Duration::from_millis(100));
        }
        sleep(Duration::from_millis(350));
        drop(arm);
        let uart = fs::read(path)?;
        fs::write(out.join(format!("uart{i}")), &uart)?;
        let captured = resume_console(c, &session, combined.len(), &status)?;
        fs::write(out.join(format!("capture{i}")), &captured)?;
        ensure!(
            uart == captured && String::from_utf8_lossy(&uart).contains("AOS node admission ready"),
            "boot {i}: uart {} received {}",
            uart.len(),
            captured.len()
        );
        let previous = out.join("frame1");
        let archive = archive_read(
            c,
            (i == 2).then_some(previous.as_path()),
            &out.join(format!("frame{i}")),
        )?;
        ensure!(archive == uart, "client archive {i}");
        combined.extend_from_slice(&uart);
        ensure!(resume_console(c, &session, 0, &status)? == combined);
    }
    // Disconnect the actual background reader, then reattach for the
    // independent foreground unplug test. No automatic reopen on hotplug.
    monitor.write_all(b"device_del adapter\n")?;
    let wait_device = |cmd: &str| -> Result<()> {
        let before = Instant::now();
        while !c.noninteractive(&c.key, cmd, &[])?.status.success() {
            ensure!(before.elapsed().as_secs() < 10, "{cmd}");
            sleep(Duration::from_millis(100));
        }
        Ok(())
    };
    wait_device("test ! -e /dev/ttyUSB0")?;
    denied("aos-capture", "collector unavailable", "unplugged")?;
    monitor.write_all(
        b"device_add usb-serial,id=adapter,always-plugged=on,chardev=probe,serial=AOS-LAB\n",
    )?;
    wait_device("test -c /dev/ttyUSB0")?;
    denied("aos-capture", "collector unavailable", "reattached")?;
    fs::write(
        out.join("sessions.json"),
        serde_json::to_vec(
            &json!({"sessions":[id,session],"boots":[2,1],"stale_denied":true,"busy_denied":true,"loss_detected":true}),
        )?,
    )?;
    Ok(())
}

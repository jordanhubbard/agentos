// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use xtask::cmd_test::qualification::{WrittenPair, WrittenProfile};
#[path = "access.rs"]
mod access;
#[path = "dual_console.rs"]
mod dual_console;
#[path = "ssh_fit.rs"]
mod ssh_fit;
#[path = "stay.rs"]
mod stay;
#[path = "usb_progress.rs"]
pub(super) mod usb_progress;
use std::os::unix::net::UnixStream;

fn install(
    c: &Client,
    serial: &str,
    board: &str,
    target: &str,
    confirm: &str,
    control: bool,
) -> Result<Output> {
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
        if control && prompt == "Select a board" {
            ensure!(
                menu_matches(&String::from_utf8_lossy(&log), true, false),
                "missing remote control warning"
            );
        }
        if control && board == "2" && prompt == "path or press Enter to cancel" {
            ensure!(
                String::from_utf8_lossy(&log).contains("The UART grants control without login."),
                "missing UART warning before disk selection"
            );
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
    qualify_inner(
        out,
        if gateway {
            UsbMode::Gateway
        } else {
            UsbMode::Build
        },
        scenario,
        false,
        reboot::LateStatus::Resume,
    )
}

pub(super) fn expected_usb_sizes() -> Result<(u64, u64)> {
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
    xtask::media_transfer::capacities(pc, pi)
}

// Preserve the exact two-line format per board, including the final newline.
// Linux block size counters use 512-byte sectors even on 4K media.
fn check_attached(manifest: &str, expected: &serde_json::Value) -> Result<()> {
    use anyhow::Context;
    let mut rows = manifest.split_inclusive('\n');
    for board in ["pc99", "pi5b"] {
        let pin = expected[board]["sha256"]
            .as_str()
            .context("target digest")?;
        let bytes = expected[board]["bytes"].as_u64().context("target size")?;
        ensure!(
            rows.next() == Some(format!("{pin}\t{bytes}\n").as_str()),
            "{board} embedded digest or capacity differs from expected target"
        );
        ensure!(
            bytes.is_multiple_of(512) && rows.next() == Some(format!("{}\n", bytes / 512).as_str()),
            "{board} attached capacity differs from expected target"
        );
    }
    ensure!(rows.next().is_none(), "unexpected target metadata");
    Ok(())
}

#[test]
fn attached_pair() -> Result<()> {
    let expected = json!({"pc99":{"sha256":"a","bytes":8000000000u64},
        "pi5b":{"sha256":"b","bytes":16000000000u64}});
    let good = "a\t8000000000\n15625000\nb\t16000000000\n31250000\n";
    check_attached(good, &expected)?;
    for bad in [
        good.replace("a", "b"),
        good.replace("b", "a"),
        good.replace("8000000000", "8000000512"),
        good.replace("16000000000", "16000000512"),
        good.replace("15625000", "15625001"),
        good.replace("31250000", "31249999"),
        good.trim_end().to_string(),
        format!("{good}\n"),
    ] {
        ensure!(check_attached(&bad, &expected).is_err());
    }
    Ok(())
}

#[derive(Clone, Copy)]
enum PairImage {
    Original,
    Console,
    Rebuilt,
    Source,
}

impl PairImage {
    fn manifest(self) -> &'static str {
        match self {
            Self::Original => {
                include_str!("../../../docs/qualification/jan01/pair-keyboard/build.sha256")
            }
            Self::Console => {
                include_str!("../../../docs/qualification/jan02/pair-display/build.sha256")
            }
            Self::Rebuilt => {
                include_str!("../../../docs/qualification/jan02/repeat-media/build.sha256")
            }
            Self::Source => {
                include_str!("../../../docs/qualification/jan02/source-keyboard/build.sha256")
            }
        }
    }
}

enum UsbMode {
    Persist,
    PersistLocal,
    PersistMedia(PairImage),
    Replace,
    Build,
    Gateway,
    PiControl,
    ExportControl,
    FittedControl,
    Enrolled,
    FittedLoopback,
    FittedTargets(WrittenProfile),
    MenuTargets(WrittenPair, WrittenProfile, serde_json::Value),
    MonitoredLoopback,
    MonitoredControl,
    NoCom,
    Stay,
    Combined,
}

impl UsbMode {
    fn control(&self) -> bool {
        if let Self::MenuTargets(pair, ..) = self {
            return pair.pi_control();
        }
        matches!(
            self,
            Self::PiControl
                | Self::ExportControl
                | Self::FittedControl
                | Self::MonitoredControl
                | Self::FittedTargets(WrittenProfile::PiControl)
        )
    }
    fn monitored(&self) -> bool {
        matches!(
            self,
            Self::MonitoredLoopback | Self::MonitoredControl | Self::MenuTargets(..)
        )
    }
    fn targets(&self) -> Option<WrittenPair> {
        match self {
            Self::MenuTargets(pair, ..) => Some(*pair),
            Self::FittedTargets(profile) => Some((*profile).into()),
            _ => None,
        }
    }
    fn combined(&self) -> bool {
        self.monitored() || matches!(self, Self::Combined)
    }
}

// This specific offline build was checked against the admission initrd
// allowlist. Never accept the caller's own manifest as an authority.
fn stage_pair_media(profile: PairImage, media: &Path, image: &Path, inputs: &Path) -> Result<()> {
    ensure!(
        media.is_absolute()
            && media.symlink_metadata()?.is_dir()
            && fs::read_dir(media)?.count() == 2,
        "expected only setup and Arm firmware"
    );
    let sums = profile.manifest();
    let setup = sums.strip_suffix("  installer.raw\n").unwrap();
    let firmware = include_str!("../../../boards/qemu-aarch64/admission.sha256")
        .lines()
        .find_map(|l| l.strip_suffix("  admission/port-boot.bin"))
        .unwrap();
    fs::create_dir(image)?;
    for (name, dir, limit, pin) in [
        ("installer.raw", image, 128 << 20, setup),
        ("port-boot.bin", inputs, 16 << 20, firmware),
    ] {
        let target = dir.join(name);
        copy_input(&media.join(name), &target, limit)?;
        check(&target, pin)?;
    }
    fs::write(image.join("SHA256SUMS"), sums)?;
    Ok(())
}

fn qualify_inner(
    out: &Path,
    mode: UsbMode,
    scenario: Option<installed_pc::Scenario>,
    cold: bool,
    late: reboot::LateStatus,
) -> Result<()> {
    ensure!(!cold || scenario == Some(installed_pc::Scenario::Journal));
    let fence = late == reboot::LateStatus::Fence;
    ensure!(
        !fence
            || (cold
                && env::var_os("AOS_QUEUE_AUDIT").is_some()
                && env::var_os("AOS_PORT_AUDIT").is_some()
                && env::var_os("AOS_LATE_TX").is_none()
                && env::var_os("AOS_LATE_UART").is_none())
    );
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let received = matches!(mode, UsbMode::PersistMedia(_));
    let keyboard = received || matches!(mode, UsbMode::PersistLocal);
    let image = root.join("image");
    let persist = keyboard || matches!(mode, UsbMode::Persist);
    let inspect_first = persist && env::var_os("PAIR_DEBUG_PHASE").is_some();
    if inspect_first {
        ensure!(
            saved::debug_phase()? == saved::Phase::Before,
            "after-pc requires a saved pair"
        );
        ensure!(scenario == Some(installed_pc::Scenario::Journal));
        ensure!(saved::debug_duration()?.is_some());
    }
    if keyboard {
        ensure!(
            env::var_os("MGMT_PUB").is_none(),
            "local setup forbids enrollment"
        );
    }
    let replace = matches!(mode, UsbMode::Replace);
    let gateway = matches!(mode, UsbMode::Gateway);
    let monitored = mode.monitored();
    let combined = mode.combined();
    let postflight = mode.targets().is_some();
    let stay = postflight || combined || matches!(mode, UsbMode::Stay);
    let control = mode.control();
    if control {
        ensure!(
            scenario.is_none()
                && env::var_os("INSTALLER_PRIVATE_EXPORT").is_some()
                    == matches!(mode, UsbMode::ExportControl),
            "Pi control export requires a dedicated private enrollment"
        );
        if postflight || matches!(mode, UsbMode::FittedControl | UsbMode::MonitoredControl) {
            ensure!(env::var("SSH_RECHECK_FIT")? == "1");
        }
        ensure!(
            env::var_os("MGMT_PUB").is_none(),
            "control qualification uses its own operator"
        );
    }
    let no_com = control || stay || matches!(mode, UsbMode::NoCom);
    let direct = matches!(
        mode,
        UsbMode::Enrolled | UsbMode::NoCom | UsbMode::Stay | UsbMode::Combined
    );
    let enrolled = postflight
        || direct
        || monitored
        || matches!(mode, UsbMode::FittedLoopback | UsbMode::FittedControl);
    let pair = scenario.is_some();
    let history = scenario == Some(installed_pc::Scenario::Journal);
    if persist {
        ensure!(history && !cold && env::var_os("AOS_PC99_DISPLAY").is_none());
    }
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
        if let UsbMode::PersistMedia(profile) = mode {
            stage_pair_media(
                profile,
                Path::new(&env::var("QEMU_PAIR_MEDIA")?),
                &image,
                &inputs,
            )?;
            prepare_manager_inputs(&inputs)?;
        } else {
            prepare_inputs(&inputs)?;
            let pc = inputs.join("pc99.raw");
            copy_input(
                Path::new(&env::var("PC99_ADMIT_DISK")?),
                &pc,
                installed_arm::PC_BYTES,
            )?;
            check(&pc, installed_pc::DISK)?;
            fs::rename(inputs.join("port.raw"), inputs.join("arm-virt.raw"))?;
        }
        let pin = include_str!("../../../boards/qemu-aarch64/admission.sha256")
            .lines()
            .find_map(|l| l.strip_suffix("  admission/port.raw"))
            .unwrap();
        evidence = json!({
            "pc99":{"bytes":installed_arm::PC_BYTES,"sha256":installed_pc::DISK},
            "arm-virt":{"bytes":installed_arm::SIZE,"sha256":pin}
        });
    }
    for name in ["operator", "wrong"] {
        if keyboard || (enrolled && name == "operator") {
            continue;
        }
        ok(Command::new("ssh-keygen")
            .current_dir(root)
            .args(["-q", "-t", "ed25519", "-N", "", "-f", name])
            .output()?)?;
    }
    if enrolled {
        ensure!(!pair && env::var_os("INSTALLER_PRIVATE_EXPORT").is_none());
        let (raw, host) = stage_enrolled(root, &image)?;
        fs::write(
            image.join("SHA256SUMS"),
            format!("{raw}  installer.raw\n{host}  host.pub\n"),
        )?;
        let (pc, pi) = expected_usb_sizes()?;
        for (name, bytes, key) in [("pc99", pc, "PC99_SHA256"), ("pi5b", pi, "PI5B_SHA256")] {
            let hash = env::var(key)?;
            ensure!(hash.len() == 64 && hash.bytes().all(|x| x.is_ascii_hexdigit()));
            evidence[name] = json!({"bytes":bytes,"sha256":hash});
        }
        if let UsbMode::MenuTargets(_, _, receipt) = &mode {
            WrittenPair::check_menu_disks(receipt, &evidence)?;
        }
    } else if !received {
        let mut make = Command::new("make");
        if !keyboard {
            make.env("MGMT_PUB", root.join("operator.pub"));
        }
        let build = make
            .current_dir(repo)
            .args([
                "GUEST_OS=none",
                if keyboard {
                    "installer-usb-admission-local"
                } else if pair {
                    "installer-usb-admission"
                } else if control {
                    "installer-usb-pi-control"
                } else {
                    "installer-usb"
                },
            ])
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
    }
    let boards = if pair {
        [
            ("pc99", installed_arm::PC_BYTES, "1", "/dev/sdb"),
            ("arm-virt", installed_arm::SIZE, "2", "/dev/sdc"),
        ]
    } else {
        let (pc, pi) = expected_usb_sizes()?;
        [("pc99", pc, "1", "/dev/sdb"), ("pi5b", pi, "2", "/dev/sdc")]
    };
    let (held, start, ready, setup_key) = if keyboard {
        for file in [
            "host.pub",
            "rootfs/bin/dropbear",
            "rootfs/etc/hostkey",
            "rootfs/root/.ssh",
        ] {
            ensure!(
                !image.join(file).try_exists()?,
                "unexpected installer SSH material"
            );
        }
        let sums = fs::read_to_string(image.join("SHA256SUMS"))?;
        let pin = sums
            .strip_suffix("  installer.raw\n")
            .ok_or_else(|| anyhow::anyhow!("unexpected setup manifest"))?;
        check(&image.join("installer.raw"), pin)?;
        let screens = out.join("keyboard");
        fs::create_dir(&screens)?;
        let start = Instant::now();
        let held = local::write_by_keyboard(
            &screens,
            &image,
            pin,
            boards.map(|(b, size, k, path)| {
                (b, size, k, path, evidence[b]["sha256"].as_str().unwrap())
            }),
        )?;
        (held, start, None, None)
    } else {
        let (c, mut q) = manager_with_console(root, &image, gateway, direct, no_com)?;
        if stay {
            q.args([
                "-chardev",
                "socket,id=display,path=channel,server=on,wait=off",
                "-device",
                "usb-serial,id=screenbridge,always-plugged=on,chardev=display,serial=AOS-DISPLAY",
            ]);
        }
        if combined {
            q.args(["-chardev", "socket,id=probe,path=probe,server=on,wait=off"]);
        }
        let mut held = Vec::new();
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
                &format!(
                    "usb-storage,drive={b},serial=AOS-{b},removable=on{}",
                    if stay && b == "pc99" {
                        ",id=pcstick"
                    } else {
                        ""
                    }
                ),
            ]);
        }
        if replace {
            ensure!(!pair && env::var_os("INSTALLER_PRIVATE_EXPORT").is_none());
            for name in ["old", "new"] {
                File::create_new(image.join(name))?.set_len(boards[0].1)?;
                q.args([
                    "-drive",
                    &format!("if=none,id={name},file={name},format=raw"),
                ]);
            }
            q.args([
                "-device",
                "usb-storage,id=changing,drive=old,serial=AOS-reused,removable=on",
            ]);
        }
        let mut machine = vm(&mut q, &out.join("qemu.log"))?;
        let start = Instant::now();
        let screen = |marker: &str| wait_screen(&c, marker);
        let menu = screen("Select a board")?;
        fs::write(out.join("menu"), &menu)?;
        let ready = start.elapsed().as_millis();
        ensure!(menu_matches(&menu, control, pair), "unexpected setup menu");
        if !control {
            c.command("test ! -e /bin/aos-usb-progress")?;
        }
        let observer = if stay {
            let id = management_boot(&c)?;
            if monitored {
                fs::write(out.join("manager.id"), &id)?;
                access::before(&c, &image, &id)?;
            }
            Some(id)
        } else {
            None
        };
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
            firmware.trim()
                == include_str!("../../../tools/management/menu-firmware.sha256").trim(),
            "incorrect firmware"
        );
        if no_com {
            check_no_com(out, &image, &c)?;
        } else {
            let serial = fs::read_to_string(image.join("serial"))?;
            fs::write(out.join("serial"), &serial)?;
            ensure!(serial.contains("AOS-SETUP"));
        }
        let mut monitor = UnixStream::connect(image.join("monitor"))?;
        if enrolled || control {
            // Compare BOTH image declarations and attached disk sizes with
            // independent expectations before sending any installer input.
            let manifest = c.command(concat!(
                "cat /etc/pc99.info && cat /sys/block/sdb/size && ",
                "cat /etc/pi5b.info && cat /sys/block/sdc/size"
            ))?;
            fs::write(out.join("attached"), &manifest)?;
            check_attached(&manifest, &evidence)?;
        }
        if direct {
            exercise_link(&c, out, &mut monitor)?;
        }
        if gateway {
            debug_console(&c, &image, out, &mut monitor)?;
        }
        monitor.write_all(b"sendkey 1\n")?;
        sleep(Duration::from_millis(300));
        monitor.write_all(b"sendkey ret\n")?;
        let selection = screen("Enter whole target path")?;
        fs::write(out.join("selection"), &selection)?;
        ensure!(selection.contains("/dev/sdb") && selection.contains(&boards[0].1.to_string()));
        if replace {
            replacement(&c, &mut monitor, &selection, boards[0].1, out)?;
        } else {
            monitor.write_all(b"sendkey ret\n")?;
            screen("Session ended")?;
        }
        c.deny(&root.join("wrong"), "Permission denied")?;
        ensure!(c.command("id")?.contains("uid=0(root)"));
        // A pasted path must not also authorize the pending disk write.
        let queued = install(&c, "pc99", "1", "/dev/sdb\nWRITE AOS-pc99", "", control)?;
        fs::write(out.join("queued"), &queued.stdout)?;
        let transcript = String::from_utf8_lossy(&queued.stdout);
        ensure!(
            transcript
                .split_once("agentOS diagnostic installation")
                .is_some_and(|(prior, _)| prior.lines().any(|line| line == "WRITE AOS-pc99")),
            "missing pre-prompt confirmation echo"
        );
        ensure!(
            queued.status.code() == Some(1)
                && transcript.contains("Stopped: cancelled")
                && !transcript.contains("Checking for blank media"),
            "queued confirmation accepted or cancellation missing"
        );
        let cancel = install(&c, "pc99", "1", "/dev/sdb", "", control)?;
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
            let result = install(&c, b, choice, path, &format!("WRITE AOS-{b}"), control)?;
            fs::write(out.join(b), &result.stdout)?;
            let text = ok(result)?;
            ensure!(text.contains("Verified full disk SHA-256"));
        }
        fs::write(out.join("audit"), c.command("logread")?)?;
        if let Some(boot) = observer {
            stay::observe(
                &mode,
                out,
                &image,
                &held[0],
                &c,
                &mut machine,
                &mut monitor,
                &boot,
                evidence["pc99"]["sha256"].as_str().unwrap(),
            )?;
        } else if control {
            access::verify_installer(&c, out, &image, true)?;
        }
        poweroff(&mut machine, &mut monitor)?;
        if replace {
            for name in ["old", "new"] {
                ok(Command::new("cmp")
                    .args(["-n", &boards[0].1.to_string(), "/dev/zero"])
                    .arg(image.join(name))
                    .output()?)?;
            }
        }
        (held, start, Some(ready), Some(c.key))
    };
    for (b, _, _, _) in boards {
        check(&image.join(b), evidence[b]["sha256"].as_str().unwrap())?;
    }
    ok(Command::new("sha256sum")
        .current_dir(&image)
        .args(["-c", "SHA256SUMS"])
        .output()?)?;
    fs::copy(image.join("SHA256SUMS"), out.join("SHA256SUMS"))?;
    if let Some(profile) = mode.targets() {
        use anyhow::Context;
        // Keep the original write descriptors open. Only expose the two
        // disk names to the shared target checks, never operator material.
        let disks = tempfile::tempdir_in(root)?;
        for name in ["pc99", "pi5b"] {
            fs::hard_link(image.join(name), disks.path().join(name))?;
        }
        let targets = local::verify_written(
            profile,
            out,
            &disks,
            &held,
            (boards[0].1, boards[1].1),
            evidence["pc99"]["sha256"].as_str().context("PC pin")?,
            evidence["pi5b"]["sha256"].as_str().context("Pi pin")?,
        )?;
        disks.close()?;
        if let UsbMode::MenuTargets(_, selected, receipt) = &mode {
            WrittenPair::check_installed(receipt, *selected, &targets)?;
        }
        fs::write(
            out.join("targets.json"),
            serde_json::to_vec_pretty(&targets)?,
        )?;
    } else if no_com && !stay {
        display::boot_usb(
            out,
            &image.join("pc99"),
            &held[0],
            evidence["pc99"]["sha256"].as_str().unwrap(),
            None,
        )?;
    }
    if let Some(mode) = scenario {
        // Remove all staging sources before either runtime starts. Only the
        // virtual USB outputs can provide the two systems' backing disks.
        for source in ["pc99.raw", "arm-virt.raw"] {
            let path = inputs.join(source);
            if !received {
                fs::remove_file(&path)?;
            }
            ensure!(!path.try_exists()?);
        }
        let mut identities = File::create_new(out.join("disk-identity.jsonl"))?;
        let mut verify = |inputs: &Path, phase: &str| -> Result<()> {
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
        verify(&inputs, "before")?;
        let placement = run_with_tcg(
            repo,
            out,
            &inputs,
            "arm-runtime",
            "arm-installer",
            Media::Standard,
            Tcg::Default,
            late,
            |arm, vm| {
                let mut run = || {
                    Ok(Some(installed_pc::run_pc(
                        repo,
                        out,
                        &inputs,
                        arm,
                        vm,
                        if inspect_first {
                            installed_pc::Scenario::InspectFirstBoot
                        } else {
                            mode
                        },
                        setup_key.as_deref(),
                        None,
                    )?))
                };
                if late == reboot::LateStatus::Short {
                    saved::progress::pause(&inputs, out, run)
                } else {
                    run()
                }
            },
        );
        if persist
            && placement
                .as_ref()
                .is_err_and(|err| err.is::<saved::progress::Short>())
        {
            saved::progress::record_install(out)?;
        }
        placement?;
        ensure!(
            late != reboot::LateStatus::Short,
            "expected short admission"
        );
        verify(&inputs, "after")?;
        if persist {
            // Move exactly the USB outputs and the target firmware. Never
            // preserve manager initrds, enrollment files or SSH key trees.
            let pending = out.join("pending-media");
            fs::create_dir(&pending)?;
            for name in ["installed.raw", "port.raw", "port-boot.bin"] {
                fs::rename(inputs.join(name), pending.join(name))?;
                File::open(pending.join(name))?.sync_all()?;
            }
            verify(&pending, "saved")?;
            let firmware = include_str!("../../../boards/qemu-aarch64/admission.sha256")
                .lines()
                .find_map(|l| l.strip_suffix("  admission/port-boot.bin"))
                .unwrap();
            check(&pending.join("port-boot.bin"), firmware)?;
            fs::rename(&pending, out.join("media"))?;
        }
        if cold {
            history::offline(out)?;
            let next = root.join("new");
            let results = out.join("restart");
            fs::create_dir(&results)?;
            fs::create_dir(&next)?;
            prepare_manager_inputs(&next)?;
            for file in ["installed.raw", "port.raw", "port-boot.bin"] {
                fs::rename(inputs.join(file), next.join(file))?;
            }
            let pin = include_str!("../../../boards/qemu-aarch64/admission.sha256")
                .lines()
                .find_map(|l| l.strip_suffix("  admission/port-boot.bin"))
                .unwrap();
            check(&next.join("port-boot.bin"), pin)?;
            verify(&next, "restart-before")?;
            let prior = restart::Prior {
                root: out,
                source: restart::Previous::InProcess { keys: &inputs },
            };
            run_with_ready(
                repo,
                &results,
                &next,
                "arm-runtime",
                "arm-installer",
                Media::Standard,
                |arm, vm| {
                    Ok(Some(installed_pc::run_pc(
                        repo,
                        &results,
                        &next,
                        arm,
                        vm,
                        installed_pc::Scenario::Both,
                        setup_key.as_deref(),
                        Some(&prior),
                    )?))
                },
            )?;
            verify(&next, "restart-after")?;
        }
        identities.sync_all()?;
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
    if cold {
        restart::finish(out)?;
    } else if history {
        history::offline(out)?;
    }
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"pi_uart_control":control,"persistent_pair":persist,"keyboard":keyboard,"received_media":received,"replacement_checked":replace,"direct":direct,"cold_restart":cold,"fenced_pending_status":fence,"ready_ms":ready,"elapsed_ms":start.elapsed().as_millis(),"disks":evidence,"placement":pair,"same_inodes_checked":pair || postflight,"offline_history":history,"discarded_replies":scenario==Some(installed_pc::Scenario::Discard),"physical":false,"pi_executed":false}),
        )?,
    )?;
    Ok(())
}

// Keep the old path, model, capacity and serial. Only the kernel's disk
// sequence distinguishes the newly attached drive from the listed one.
fn replacement(
    c: &Client,
    monitor: &mut UnixStream,
    selection: &str,
    bytes: u64,
    out: &Path,
) -> Result<()> {
    let diskseq = "cat /sys/block/sdd/diskseq";
    let old = c.command(diskseq)?.trim().parse::<u64>()?;
    ensure!(
        selection.contains(&format!("/dev/sdd {bytes} bytes USB AOS-reused seq {old} ")),
        "old candidate missing: {selection}"
    );
    monitor.write_all(b"device_del changing\n")?;
    let start = Instant::now();
    while c.command("test ! -e /sys/block/sdd").is_err() {
        ensure!(start.elapsed().as_secs() < 15, "device did not disappear");
        sleep(Duration::from_millis(200));
    }
    monitor.write_all(
        b"device_add usb-storage,id=replaced,drive=new,serial=AOS-reused,removable=on\n",
    )?;
    let next = loop {
        if let Ok(value) = c.command(diskseq) {
            break value.trim().parse::<u64>()?;
        }
        ensure!(start.elapsed().as_secs() < 30, "replacement missing");
        sleep(Duration::from_millis(250));
    };
    ensure!(old != next);
    let inventory = c.command(&format!("agentos-write --inspect /dev/sdd {next} {bytes}"))?;
    fs::write(out.join("replacement"), &inventory)?;
    ensure!(
        inventory.split_whitespace().collect::<Vec<_>>().join(" ")
            == format!("/dev/sdd {bytes} bytes USB AOS-reused seq {next}")
    );
    for key in ["slash", "d", "e", "v", "slash", "s", "d", "d", "ret"] {
        writeln!(monitor, "sendkey {key} 40")?;
        sleep(Duration::from_millis(140));
    }
    let refused = wait_screen(c, "Stopped: disk changed since listing")?;
    fs::write(out.join("refused"), &refused)?;
    ensure!(!refused.contains("Type WRITE") && !refused.contains("Checking for blank media"));
    sleep(Duration::from_secs(3));
    monitor.write_all(b"sendkey i\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let listing = wait_screen(c, "Inventory complete")?;
    fs::write(out.join("inventory"), &listing)?;
    ensure!(
        listing.contains(&format!(
            "/dev/sdd {bytes} bytes USB AOS-reused seq {next} "
        )) && listing.contains("AOS-SETUP")
            && listing.contains("read-only")
            && listing.contains("AOS-pi5b")
    );
    for (seq, size, reason) in [
        (old, bytes, "disk changed since listing"),
        (next, bytes + 512, "capacity changed since listing"),
    ] {
        let refused = c.noninteractive(
            &c.key,
            &format!("agentos-write --inspect /dev/sdd {seq} {size}"),
            &[],
        )?;
        ensure!(
            refused.status.code() == Some(1)
                && refused.stdout.is_empty()
                && String::from_utf8_lossy(&refused.stderr).contains(reason),
            "unexpected inspection response {refused:?}"
        );
    }
    let fresh = install(c, "reused", "1", "/dev/sdd", "", false)?;
    fs::write(out.join("fresh-cancel"), &fresh.stdout)?;
    let prompt = String::from_utf8_lossy(&fresh.stdout);
    ensure!(
        fresh.status.code() == Some(1)
            && prompt.contains(&format!("USB AOS-reused  seq {next}"))
            && prompt.contains("Stopped: cancelled")
            && !prompt.contains("Checking for blank media")
    );
    Ok(())
}

#[test]
#[ignore = "install from pinned offline pair media without either source disk"]
fn persist_media() -> Result<()> {
    persist_received(PairImage::Original)
}

fn persist_received(profile: PairImage) -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::PersistMedia(profile),
            Some(installed_pc::Scenario::Journal),
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "install the saved QEMU pair by USB keyboard without setup SSH"]
fn persist_local() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::PersistLocal,
            Some(installed_pc::Scenario::Journal),
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "retain installed QEMU targets for a separate boot"]
fn persist() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Persist,
            Some(installed_pc::Scenario::Journal),
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "requires two extra disposable USB drives"]
fn replace() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Replace,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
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
    check_disk_phases(text, &["before", "after"])
}

pub(super) fn check_disk_phases(text: &str, phases: &[&str]) -> Result<()> {
    let rows: Vec<serde_json::Value> = text
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<_, _>>()?;
    ensure!(rows.len() == phases.len() * 2);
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
        for (index, phase) in phases.iter().enumerate() {
            let offset = index * 2;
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
    debug_probe(c, image, out, monitor, true)
}
fn load_adapter(c: &Client) -> Result<()> {
    c.command("insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko")?;
    sleep(Duration::from_millis(500));
    c.command("test -c /dev/ttyUSB0")?;
    Ok(())
}
fn debug_probe(
    c: &Client,
    image: &Path,
    out: &Path,
    monitor: &mut UnixStream,
    pressure: bool,
) -> Result<()> {
    use std::io::{BufRead, BufReader};
    load_adapter(c)?;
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
        if unplug && !pressure {
            break;
        }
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
    usb_pressure(c, &target.join("../probe"), out, &session, combined.len())?;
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

// Feed opaque bytes to the same FTDI device after the independent target
// exits. These are host-generated pressure bytes, not guest boot evidence.
fn usb_pressure(c: &Client, probe: &Path, out: &Path, id: &str, base: usize) -> Result<()> {
    use anyhow::Context;
    const SEG: usize = 1 << 20;
    ensure!((1..SEG - 512).contains(&base));
    let mut socket = UnixStream::connect(probe)?;
    socket.set_write_timeout(Some(Duration::from_secs(30)))?;
    let mut data = Vec::new();
    for block in 0u32..9 * 1024 + 1 {
        data.extend(block.to_le_bytes());
        data.extend((4..1024).map(|i| (i ^ block) as u8));
    }
    let dir = out.join("pressure");
    fs::create_dir(&dir)?;
    let origin = out.join("frame3");
    let mut prior = origin.clone();
    let mut cursor = base;
    c.command("kill -STOP $(pidof agentos-debug)")?;
    socket.write_all(&data[..512])?;
    let paused = c.noninteractive(&c.key, "aos-capture", &[])?;
    c.command("kill -CONT $(pidof agentos-debug)")?;
    fs::write(out.join("paused"), &paused.stderr)?;
    ensure!(
        paused.status.code() == Some(1)
            && paused.stdout.is_empty()
            && String::from_utf8_lossy(&paused.stderr).contains("collector unavailable"),
        "paused collector supplied a snapshot"
    );
    let mut rows = File::create_new(out.join("pressure.jsonl"))?;
    for (i, end) in [base + 512, SEG, SEG + 1, 2 * SEG + 41, 3 * SEG + 173]
        .into_iter()
        .enumerate()
    {
        let start = Instant::now();
        if i != 0 {
            socket.write_all(&data[cursor - base..end - base])?;
        }
        let sent_us = start.elapsed().as_micros();
        let expected = wait_usb_end(c, end)?;
        let drained_us = start.elapsed().as_micros();
        let path = dir.join(format!("{i:03}"));
        let body = archive_read(c, Some(&prior), &path)?;
        ensure!(
            body == data[cursor - base..end - base],
            "USB pressure mismatch at {cursor}..{end}"
        );
        let frame = fs::read(&path)?;
        let header: serde_json::Value =
            serde_json::from_slice(frame.split(|b| *b == b'\n').next().unwrap())?;
        ensure!(
            header
                == json!({"schema":2,"boot_id":id,"length":end-cursor,"capture":expected,"offset":cursor,"skipped":0})
        );
        writeln!(
            rows,
            "{}",
            json!({"from":cursor,"end":end,"sent_us":sent_us,"observed_us":drained_us,"bytes_checked":body.len(),"capture":expected})
        )?;
        prior = path;
        cursor = end;
    }
    let late = out.join("late");
    let body = archive_read(c, Some(&origin), &late)?;
    ensure!(body == data[2 * SEG - base..cursor - base]);
    let frame = fs::read(late)?;
    let header: serde_json::Value =
        serde_json::from_slice(frame.split(|b| *b == b'\n').next().unwrap())?;
    ensure!(
        header["offset"] == 2 * SEG
            && header["skipped"] == 2 * SEG - base
            && header["length"] == cursor - 2 * SEG
    );
    writeln!(rows, "{}", json!({"delayed_reader":header}))?;
    // No per-segment synchronization in this phase. The watcher must
    // sample inside the stream, not just before and after the write.
    let watch = out.join("watch");
    let mut child = watch_start(c, Some(&prior), &watch, &c.pin)?;
    let end = cursor + 6 * SEG;
    let start = Instant::now();
    socket.write_all(&data[cursor - base..end - base])?;
    let sent_us = start.elapsed().as_micros();
    wait_usb_end(c, end)?;
    let drained_us = start.elapsed().as_micros();
    ensure!(child.0.wait()?.success());
    let sample = watch.join("001");
    let mut frame = fs::read(&sample)?;
    let h: serde_json::Value =
        serde_json::from_slice(frame.split(|b| *b == b'\n').next().unwrap())?;
    let from = usize::try_from(h["offset"].as_u64().context("sample offset")?)?;
    let len = usize::try_from(h["length"].as_u64().context("sample length")?)?;
    ensure!(
        from >= cursor && from < end && len > 0 && len < end - from,
        "expected mid-stream capture: {h}"
    );
    let next = from + len;
    let watched = watch_finish(child, &watch, &[&[], &data[from - base..next - base]])?;
    let pin = watched[1]["archive_sha256"]
        .as_str()
        .context("watch digest")?;
    let audit = audit_watch(&watch, Some(&prior), 2, pin, true)?;
    ensure!(
        audit["start"] == cursor
            && audit["next"] == next
            && audit["captured"] == len
            && audit["skipped"] == from - cursor
            && audit["boot_id"] == id
    );
    let altered = tempfile::tempdir()?;
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(altered.path(), fs::Permissions::from_mode(0o700))?;
    fs::copy(watch.join("000"), altered.path().join("000"))?;
    fs::copy(&sample, altered.path().join("001"))?;
    ensure!(audit_watch(altered.path(), Some(&prior), 2, pin, true)? == audit);
    *frame.last_mut().unwrap() ^= 1;
    fs::write(altered.path().join("001"), frame)?;
    audit_watch(altered.path(), Some(&prior), 2, pin, false)?;
    fs::copy(&sample, altered.path().join("001"))?;
    ensure!(audit_watch(altered.path(), Some(&prior), 2, pin, true)? == audit);

    let suffix = out.join("suffix");
    let body = archive_read(c, Some(&sample), &suffix)?;
    let retained = (end - 1) / SEG * SEG - SEG;
    let offset = next.max(retained);
    ensure!(body == data[offset - base..end - base]);
    let frame = fs::read(suffix)?;
    let tail: serde_json::Value =
        serde_json::from_slice(frame.split(|b| *b == b'\n').next().unwrap())?;
    ensure!(
        tail["offset"] == offset
            && tail["skipped"] == offset - next
            && tail["length"] == end - offset
            && tail["boot_id"] == id
    );
    writeln!(
        rows,
        "{}",
        json!({"burst_bytes":end-cursor,"sent_us":sent_us,"observed_us":drained_us,"watch":audit,"suffix":tail,"altered_denied":true})
    )?;
    Ok(())
}
pub(super) fn wait_usb_end(c: &Client, end: usize) -> Result<serde_json::Value> {
    const SEG: usize = 1 << 20;
    let start = Instant::now();
    let rotations = (end - 1) / SEG;
    let at = rotations * SEG;
    let lost = at.saturating_sub(SEG);
    let expected = json!({"rotations":rotations,"target_start":at,"discarded_bytes":lost});
    loop {
        let status = capture_status(c)?;
        let bytes: usize = c.command("wc -c </run/target")?.trim().parse()?;
        ensure!(bytes <= SEG);
        if status == expected && bytes == end - at {
            break;
        }
        ensure!(
            start.elapsed().as_secs() < 60,
            "end {end}: stalled at {status}, {bytes} active bytes"
        );
        sleep(Duration::from_millis(150));
    }
    Ok(expected)
}
fn manager_vm(root: &Path, image: &Path, gateway: bool, direct: bool) -> Result<(Client, Command)> {
    manager_with_console(root, image, gateway, direct, false)
}
fn manager_with_console(
    root: &Path,
    image: &Path,
    gateway: bool,
    direct: bool,
    no_com: bool,
) -> Result<(Client, Command)> {
    let (port, address, host, nic) = if direct {
        direct_link()?
    } else {
        let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
        (
            port,
            "127.0.0.1",
            format!("[127.0.0.1]:{port}"),
            format!("user,restrict=on,hostfwd=tcp:127.0.0.1:{port}-:22,model=e1000"),
        )
    };
    let c = Client {
        address,
        port,
        key: root.join("operator"),
        pin: root.join("pin"),
    };
    fs::write(
        &c.pin,
        format!("{host} {}", fs::read_to_string(image.join("host.pub"))?),
    )?;
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(image).args("-machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on".split_whitespace())
        .args(["-serial",if no_com { "none" } else { "file:serial" },"-monitor","unix:monitor,server=on,wait=off","-nic",&nic]);
    if gateway {
        q.args([
            "-chardev",
            "socket,id=probe,path=probe,server=on,wait=off",
            "-device",
            "usb-serial,id=adapter,always-plugged=on,chardev=probe,serial=AOS-LAB",
        ]);
    }
    Ok((c, q))
}
fn wait_screen(c: &Client, marker: &str) -> Result<String> {
    let start = Instant::now();
    loop {
        let s = c.command("cat /dev/vcs1 | tr -s ' '").unwrap_or_default();
        if s.contains(marker) {
            return Ok(s);
        }
        ensure!(start.elapsed().as_secs() < 60, "missing {marker}: {s}");
        sleep(Duration::from_millis(400));
    }
}
fn poweroff(machine: &mut Vm, monitor: &mut UnixStream) -> Result<()> {
    monitor.write_all(b"sendkey p\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let stop = Instant::now();
    while machine.0.try_wait()?.is_none() {
        ensure!(stop.elapsed().as_secs() < 15);
        sleep(Duration::from_millis(200));
    }
    ensure!(machine.0.wait()?.success());
    Ok(())
}

#[test]
#[ignore = "requires a private enrolled Linux USB export and two trusted digests"]
fn exported_gateway() -> Result<()> {
    report("MGMT_RESULT", |out| gateway_profile(out, false))
}

#[test]
#[ignore = "fitted private control setup with independent Arm console"]
fn control_gateway() -> Result<()> {
    ensure!(env::var("SSH_RECHECK_FIT")? == "1" && env::var_os("AOS_EXPORT_TAP").is_none());
    report("MGMT_RESULT", |out| gateway_profile(out, true))
}

fn gateway_profile(out: &Path, control: bool) -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let image = root.join("image");
    let (raw, host) = stage_enrolled(root, &image)?;
    let direct = env::var_os("AOS_EXPORT_TAP").is_some();
    let (c, mut q) = manager_vm(root, &image, true, direct)?;
    let mut machine = vm(&mut q, &out.join("qemu.log"))?;
    let menu = wait_screen(&c, "Select a board")?;
    ensure!(menu_matches(&menu, control, false), "wrong gateway profile");
    fs::write(out.join("menu"), menu)?;
    let mut monitor = UnixStream::connect(image.join("monitor"))?;
    if direct {
        exercise_link(&c, out, &mut monitor)?;
    }
    debug_console(&c, &image, out, &mut monitor)?;
    poweroff(&mut machine, &mut monitor)?;
    check(&image.join("installer.raw"), &raw)?;
    dir.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec(
            &json!({"passed":true,"pi_uart_control":control,"direct":direct,"installer_sha256":raw,"host_pub_sha256":host,"scratch_removed":true,"physical":false,"writable_disks":0}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "two USB-installed targets, manager loss and a second cold boot"]
fn restart() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Build,
            Some(installed_pc::Scenario::Journal),
            true,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "cold recovery after fencing a stopped target with queued STATUS"]
fn fence() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Build,
            Some(installed_pc::Scenario::Journal),
            true,
            reboot::LateStatus::Fence,
        )
    })
}

// The only non-loopback interface must be an unattached TAP in a separate
// network namespace. Never let the enrolled image join a host bridge.
fn direct_link() -> Result<(u16, &'static str, String, String)> {
    ensure!(
        env::var("AOS_PARENT_NET")?.starts_with("net:[")
            && fs::read_link("/proc/self/ns/net")? != Path::new(&env::var("AOS_PARENT_NET")?),
        "private network namespace required"
    );
    let ips = ok(Command::new("/usr/sbin/ip")
        .args(["-j", "-d", "addr", "show"])
        .output()?)?;
    let links: Vec<serde_json::Value> = serde_json::from_str(&ips)?;
    ensure!(links.len() == 2 && links[0]["ifname"] == "lo");
    let tap = &links[1];
    ensure!(
        tap["ifname"] == "aoslab"
            && tap["master"].is_null()
            && tap["linkinfo"]["info_kind"] == "tun"
            && tap["linkinfo"]["info_data"]["type"] == "tap"
            && tap["linkinfo"]["info_data"]["multi_queue"] == false
            && tap["operstate"] == "DOWN"
            && tap["addr_info"][0]["local"] == "10.0.2.1"
            && tap["addr_info"][0]["prefixlen"] == 24,
        "expected isolated aoslab TAP"
    );
    Ok((
        22,
        "10.0.2.15",
        "10.0.2.15".into(),
        "tap,id=wire,ifname=aoslab,script=no,downscript=no,model=e1000".into(),
    ))
}

fn exercise_link(c: &Client, out: &Path, monitor: &mut UnixStream) -> Result<()> {
    let probe = || -> Result<(String, u64, String)> {
        let s=c.command("echo \"$SSH_CONNECTION\"; id -u; cat /proc/sys/kernel/random/boot_id /sys/class/net/eth0/carrier /sys/class/net/eth0/carrier_down_count")?;
        let f: Vec<_> = s.split_whitespace().collect();
        ensure!(
            f.len() == 8
                && f[0] == "10.0.2.1"
                && f[1].parse::<u16>()? > 0
                && f[2..5] == ["10.0.2.15", "22", "0"]
                && f[5].len() == 36
                && f[6] == "1",
            "direct SSH witness {s:?}"
        );
        Ok((f[5].to_owned(), f[7].parse()?, s))
    };
    let (boot, losses, before) = probe()?;
    fs::write(out.join("before"), &before)?;
    monitor.write_all(b"set_link wire off\n")?;
    sleep(Duration::from_millis(800));
    let failed = c.ssh(&c.key, "id -u")?;
    let reason = String::from_utf8(failed.stderr)?;
    fs::write(out.join("offline"), &reason)?;
    ensure!(
        failed.status.code() == Some(255)
            && failed.stdout.is_empty()
            && (reason.contains("Connection timed out") || reason.contains("No route to host")),
        "unexpected outage: {reason}"
    );
    monitor.write_all(b"set_link wire on\n")?;
    wait_screen(c, "Select a board")?;
    let (next, count, after) = probe()?;
    ensure!(
        boot == next && count == losses + 1,
        "carrier or boot mismatch {before:?} / {after:?}"
    );
    fs::write(
        out.join("link.json"),
        serde_json::to_vec_pretty(
            &json!({"before":before,"offline":reason,"after":after,"boot":boot,"carrier_losses":count-losses}),
        )?,
    )?;
    Ok(())
}

fn stage_enrolled(root: &Path, image: &Path) -> Result<(String, String)> {
    stage_enrolled_from(root, image, "INSTALLER")
}

fn stage_enrolled_from(root: &Path, image: &Path, prefix: &str) -> Result<(String, String)> {
    let (source, host) = stage_pinned(root, image, prefix)?;
    if env::var_os("SSH_RECHECK_FIT").is_none() {
        return Ok((source, host));
    }
    let size = env::var("SETUP_BYTES")?.parse::<u64>()?;
    local::fit_setup::capacity(size)?;
    let pin = env::var("SSH_SETUP_SHA256")?;
    ensure!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()));
    let disk = image.join("installer.raw");
    let base = root.join("base.raw");
    fs::rename(&disk, &base)?;
    copy_input(Path::new(&env::var("SSH_SETUP_RAW")?), &disk, size)?;
    check(&disk, &pin)?;
    local::fit_setup::verify_fit(&base, &disk, size)?;
    Ok((pin, host))
}
fn stage_pinned(root: &Path, image: &Path, prefix: &str) -> Result<(String, String)> {
    use std::os::unix::fs::PermissionsExt;
    let source = PathBuf::from(env::var(format!("{prefix}_OUT"))?);
    let raw = env::var(format!("{prefix}_SHA256"))?;
    let host = env::var(format!("{prefix}_HOST_SHA256"))?;
    ensure!(source.is_absolute() && raw.len() == 64 && host.len() == 64);
    // Never expose the export directory to QEMU or trust checksums
    // supplied alongside it. Stage regular files under a private parent.

    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;

    fs::create_dir(image)?;
    for (file, limit, pin) in [
        ("installer.raw", 128 << 20, &raw),
        ("host.pub", 4096, &host),
    ] {
        copy_input(&source.join(file), &image.join(file), limit)?;
        check(&image.join(file), pin)?;
    }
    let key = root.join("operator");
    copy_input(&source.join("operator"), &key, 16384)?;
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600))?;

    Ok((raw, host))
}

#[test]
#[ignore = "isolated TAP with a pinned USB and two disposable full-size targets"]
fn enrolled_write() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::Enrolled,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "pinned fitted SSH setup and both written targets without a COM port"]
fn fitted_targets() -> Result<()> {
    fitted_written(WrittenProfile::Diagnostic)
}

#[test]
#[ignore = "private SSH setup with unauthenticated Pi UART control, QEMU only"]
fn fitted_control_targets() -> Result<()> {
    fitted_written(WrittenProfile::PiControl)
}

fn fitted_written(profile: WrittenProfile) -> Result<()> {
    fitted_check(UsbMode::FittedTargets(profile))
}

#[test]
#[ignore = "fresh monitored diagnostic SSH installation from the menu"]
fn menu_diagnostic() -> Result<()> {
    menu_written(WrittenProfile::Diagnostic)
}

#[test]
#[ignore = "fresh monitored Pi control SSH installation from the menu"]
fn menu_control() -> Result<()> {
    menu_written(WrittenProfile::PiControl)
}

#[test]
#[ignore = "fresh private SSH setup with local HP keys"]
fn menu_keys() -> Result<()> {
    menu_written(WrittenProfile::LocalKeys)
}

fn menu_written(profile: WrittenProfile) -> Result<()> {
    let receipt = PathBuf::from(
        env::var_os("BOOT_RECEIPT").ok_or_else(|| anyhow::anyhow!("missing provision receipt"))?,
    );
    let (pair, report) = WrittenPair::menu_input(&receipt, profile)?;
    fitted_check(UsbMode::MenuTargets(pair, profile, report))
}

fn fitted_check(mode: UsbMode) -> Result<()> {
    ensure!(env::var("SSH_RECHECK_FIT")? == "1");
    report("MGMT_RESULT", |out| {
        qualify_inner(out, mode, None, false, reboot::LateStatus::Resume)
    })
}

#[test]
#[ignore = "pinned fitted SSH setup with QEMU loopback and two virtual USB disks"]
fn fitted_loopback() -> Result<()> {
    ensure!(env::var("SSH_RECHECK_FIT")? == "1");
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::FittedLoopback,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "fitted SSH setup, COM-free PC display, Arm virt serial and restricted QEMU forwarding"]
fn monitored_loopback() -> Result<()> {
    ensure!(env::var("SSH_RECHECK_FIT")? == "1");
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::MonitoredLoopback,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

fn require_no_com(ports: &str) -> Result<()> {
    let mut rows = ports.lines();
    ensure!(
        rows.next().is_some_and(|h| h.starts_with("serinfo:")),
        "missing serial inventory"
    );
    let mut count = 0;
    for row in rows {
        let mut fields = row.split_whitespace();
        ensure!(
            fields.next() == Some(format!("{count}:").as_str())
                && fields.next() == Some("uart:unknown"),
            "unexpected UART: {row}"
        );
        count += 1;
    }
    ensure!(count == 32, "expected 32 serial slots in the pinned kernel");
    Ok(())
}

#[test]
fn no_com_inventory() {
    let ports = include_str!("../../../docs/qualification/jan01/usb-no-com/first/ports");
    require_no_com(ports).unwrap();
    for bad in [
        String::new(),
        "serinfo:1.0\n".to_owned(),
        ports.lines().take(32).collect::<Vec<_>>().join("\n"),
        ports.replace("1: uart:unknown", "1: uart:16550A"),
        ports.replace("1: uart", "2: uart"),
    ] {
        assert!(require_no_com(&bad).is_err());
    }
}

#[test]
#[ignore = "fitted installer on isolated TAP without a COM port"]
fn no_com_write() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(out, UsbMode::NoCom, None, false, reboot::LateStatus::Resume)
    })
}

#[test]
#[ignore = "fitted USB with COM1 enabled as a negative control"]
fn com_control() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let scratch = tempfile::tempdir()?;
        let root = scratch.path();
        let image = root.join("image");
        let (pin, _) = stage_enrolled(root, &image)?;
        let (client, mut q) = manager_vm(root, &image, false, false)?;
        let mut machine = vm(&mut q, &out.join("qemu.log"))?;
        wait_screen(&client, "Select a board")?;
        let ports = client.command("cat /proc/tty/driver/serial")?;
        fs::write(out.join("ports"), &ports)?;
        let serial = fs::read_to_string(image.join("serial"))?;
        fs::write(out.join("serial"), &serial)?;
        ensure!(serial.contains("AOS-SETUP"));
        ensure!(ports.lines().any(|row| row.starts_with("0: uart:16550A ")));
        let refusal = require_no_com(&ports).unwrap_err().to_string();
        ensure!(refusal.starts_with("unexpected UART: 0: uart:16550A "));
        let mut monitor = UnixStream::connect(image.join("monitor"))?;
        poweroff(&mut machine, &mut monitor)?;
        check(&image.join("installer.raw"), &pin)?;
        scratch.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "passed":true, "physical":false, "installer":pin, "refusal":refusal
            }))?,
        )?;
        Ok(())
    })
}

fn menu_matches(menu: &str, control: bool, pair: bool) -> bool {
    if control {
        return !pair
            && menu.contains("Pi 5B UART control (rpi5b_2gb)")
            && menu.contains("Anyone on the debug UART can start and stop agents. No login.")
            && !menu.contains("QEMU ONLY")
            && !menu.contains("Raspberry Pi 5B");
    }
    menu.contains(if pair {
        "Arm virt admission"
    } else {
        "Raspberry Pi 5B"
    }) && menu.contains("QEMU ONLY") == pair
        && menu.contains("Raspberry Pi") == !pair
        && !menu.contains("Pi 5B UART control")
}

#[test]
fn pi_control_menu_cannot_lose_its_warning() {
    let label = "Pi 5B UART control (rpi5b_2gb)";
    let menu = format!("{label}\nAnyone on the debug UART can start and stop agents. No login.");
    assert!(menu_matches(&menu, true, false));
    assert!(!menu_matches(label, true, false));
    assert!(!menu_matches(&menu, false, false));
    assert!(!menu_matches(&menu, true, true));
    assert!(!menu_matches("Raspberry Pi 5B", true, false));
}

#[test]
#[ignore = "private Pi control SSH setup and two disposable USB drives"]
fn pi_control() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::PiControl,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "explicit private enrollment with fresh credentials"]
fn export_control() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::ExportControl,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}
#[test]
#[ignore = "pinned fitted Pi control installer, loopback only"]
fn fitted_control() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::FittedControl,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}

#[test]
#[ignore = "fitted UART control installer with monitored PC and Arm virt"]
fn monitored_control() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::MonitoredControl,
            None,
            false,
            reboot::LateStatus::Resume,
        )
    })
}
fn check_no_com(out: &Path, image: &Path, c: &Client) -> Result<()> {
    let ports = c.command("cat /proc/tty/driver/serial")?;
    fs::write(out.join("ports"), &ports)?;
    require_no_com(&ports)?;
    ensure!(!image.join("serial").try_exists()?);
    let inventory =
        c.command("cat /sys/block/sda/ro && cat /sys/block/sda/device/../../../../serial")?;
    fs::write(out.join("usb"), &inventory)?;
    ensure!(
        inventory == "1\nAOS-SETUP\n",
        "wrong boot drive: {inventory:?}"
    );
    Ok(())
}

#[test]
#[ignore = "private control manager and installed PC UEFI fixture"]
fn consent_display() -> Result<()> {
    report("MGMT_RESULT", |out| {
        ensure!(env::var("SSH_RECHECK_FIT")? == "1");
        let root = tempfile::tempdir_in("/var/tmp")?;
        let image = root.path().join("image");
        let (setup, pin) = stage_enrolled(root.path(), &image)?;
        let (c, mut q) = manager_with_console(root.path(), &image, true, false, true)?;
        let mut machine = vm(&mut q, &out.join("manager.log"))?;
        ensure!(menu_matches(
            &wait_screen(&c, "Select a board")?,
            true,
            false
        ));
        check_no_com(out, &image, &c)?;
        let mut monitor = UnixStream::connect(image.join("monitor"))?;
        load_adapter(&c)?;
        let boot = management_boot(&c)?;
        c.command("agentos-debug AOS-LAB --collect")?;
        let collector = c.command("cat /run/console.id")?.trim().to_owned();
        ensure!(collector.len() == 36 && collector != boot);
        ensure!(resume_console(
            &c,
            &collector,
            0,
            &json!({"rotations":0,"target_start":0,"discarded_bytes":0})
        )?
        .is_empty());
        let capture = display::observed_consent(out, &image, &c, &collector)?;
        ensure!(
            management_boot(&c)? == boot && c.command("cat /run/console.id")?.trim() == collector
        );
        c.command("rm /root/.ssh/authorized_keys")?;
        c.deny(&c.key, "Permission denied")?;
        poweroff(&mut machine, &mut monitor)?;
        check(&image.join("installer.raw"), &setup)?;
        root.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"physical":false,"manager":boot,"collector":collector,"setup":setup,"pin":pin,"revoked":true,"capture":capture}),
            )?,
        )?;
        Ok(())
    })
}

#[test]
#[ignore = "pause Arm after the third reply during installation from received media"]
fn short_install() -> Result<()> {
    report("MGMT_RESULT", |out| {
        qualify_inner(
            out,
            UsbMode::PersistMedia(PairImage::Original),
            Some(installed_pc::Scenario::Journal),
            false,
            reboot::LateStatus::Short,
        )
    })
}

#[test]
#[ignore = "requires the separately pinned PC99 and Arm virt console kit"]
fn persist_console() -> Result<()> {
    persist_received(PairImage::Console)
}

#[test]
#[ignore = "requires the reproducible PC99 and Arm virt console kit"]
fn persist_rebuilt() -> Result<()> {
    persist_received(PairImage::Rebuilt)
}

#[test]
#[ignore = "requires the source-built PC99 and Arm virt keyboard kit"]
fn persist_source() -> Result<()> {
    persist_received(PairImage::Source)
}

#[test]
#[ignore = "requires the original and console pair media, no VM launch"]
fn pair_media_profiles() -> Result<()> {
    let original = PathBuf::from(env::var("QEMU_PAIR_ORIGINAL")?);
    let console = PathBuf::from(env::var("QEMU_PAIR_MEDIA")?);
    let stage = |profile, source: &Path| -> Result<()> {
        let scratch = tempfile::tempdir()?;
        let image = scratch.path().join("image");
        stage_pair_media(profile, source, &image, scratch.path())?;
        ensure!(fs::read_to_string(image.join("SHA256SUMS"))? == profile.manifest());
        Ok(())
    };
    let mut kits = vec![
        (PairImage::Original, original),
        (PairImage::Console, console.clone()),
    ];
    for (name, profile) in [
        ("QEMU_PAIR_REBUILT", PairImage::Rebuilt),
        ("QEMU_PAIR_SOURCE", PairImage::Source),
    ] {
        if let Some(path) = env::var_os(name) {
            kits.push((profile, PathBuf::from(path)));
        }
    }
    for (i, (profile, expected)) in kits.iter().enumerate() {
        stage(*profile, expected)?;
        for (j, (_, other)) in kits.iter().enumerate() {
            if i != j {
                let err = stage(*profile, other).unwrap_err().to_string();
                ensure!(err.contains("hash mismatch") && err.contains("installer.raw"));
            }
        }
    }
    // Modify only fresh copies. Never change the supplied kits.
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    copy_input(
        &console.join("installer.raw"),
        &dir.join("installer.raw"),
        128 << 20,
    )?;
    let firmware = dir.join("port-boot.bin");
    fs::write(&firmware, b"wrong firmware")?;
    let err = stage(PairImage::Console, dir).unwrap_err().to_string();
    ensure!(err.contains("hash mismatch") && err.contains("port-boot.bin"));
    fs::remove_file(&firmware)?;
    std::os::unix::fs::symlink(console.join("port-boot.bin"), &firmware)?;
    ensure!(stage(PairImage::Console, dir).is_err());
    fs::write(dir.join("SHA256SUMS"), PairImage::Console.manifest())?;
    ensure!(stage(PairImage::Console, dir)
        .unwrap_err()
        .to_string()
        .contains("expected only setup"));
    Ok(())
}

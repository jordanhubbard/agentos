//! ARM diagnostic media and the separate native agentOS QEMU boot pair.
use super::*;
mod cost;
pub(super) mod port;
pub(super) mod sd;
// The outer SDK builds PC99. Microkit also consults MICROKIT_SDK for
// board metadata even when its executable was selected by absolute path.
fn arm_microkit(stage: &Path) -> Command {
    let sdk = stage.join("microkit-sdk-2.3.1");
    let mut tool = Command::new(sdk.join("bin/microkit"));
    tool.env("MICROKIT_SDK", sdk);
    tool
}

const AUDIT: &str =
    "agentOS ARM audit first=135 last=150 overwritten=134 tenants=denied mutation=denied";

const NODE: &[&str] = &[
    "AOS node admission ready",
    "AOS node resumed=1",
    "AOS node private IPC flood replies>=4096",
    "AOS node eviction complete",
    "AOS node resumed=2",
    "AOS node cross-write fault retired=2",
    "AOS node frozen replies=",
    "AOS node PASS capacity=1 progress>=3 retired=2 stable=4096",
];

fn counters(log: &str) -> Result<(u64, u64)> {
    let (before, _) = log
        .split_once("AOS node resumed=1")
        .context("no first admission")?;
    for service in ["a_service", "b_service"] {
        ensure!(
            before
                .matches(&format!("PD '{service}' is now passive!"))
                .count()
                == 1,
            "missing passive transition"
        );
    }
    let line = log
        .lines()
        .find_map(|line| line.strip_prefix("AOS node frozen replies="))
        .context("missing counters")?;
    let (a, b) = line
        .split_once(" denied=")
        .context("missing denial count")?;
    let replies = a.parse::<u32>()? as u64;
    let denied = b.parse::<u32>()? as u64;
    ensure!(
        replies >= 4096 && (replies + 3..=replies + 4).contains(&denied),
        "invalid service counters"
    );
    Ok((replies, denied))
}

fn boot(run: &Run, name: &str, overgrant: Option<&str>) -> Result<()> {
    let start = Instant::now();
    let (mut child, mut q, _sockets) = launch(run, name, overgrant, false, false, None, None)?;
    q.quit(&mut child)?;
    run.event(json!({"boot":name,"elapsed_ms":start.elapsed().as_millis(),"shutdown":"QMP quit"}))
}

pub(super) fn launch(
    run: &Run,
    name: &str,
    overgrant: Option<&str>,
    control: bool,
    io: bool,
    seed: Option<(PathBuf, String)>,
    disk: Option<(&Path, Option<&str>)>,
) -> Result<RunningBoard> {
    launch_board(run, name, overgrant, control, io, seed, disk, None)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn launch_board(
    run: &Run,
    name: &str,
    overgrant: Option<&str>,
    control: bool,
    io: bool,
    seed: Option<(PathBuf, String)>,
    disk: Option<(&Path, Option<&str>)>,
    remote: Option<&Path>,
) -> Result<RunningBoard> {
    let serial = run.dir.join(format!("{name}.serial"));
    let sockets = private_dir().tempdir()?;
    let path = sockets.path().join("qmp");
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.args([
        "-machine",
        "virt,virtualization=on,secure=off,highmem=off",
        "-cpu",
        "cortex-a57",
        "-accel",
        "tcg",
        "-m",
        "2G",
        "-smp",
        "1",
        "-nodefaults",
        "-display",
        "none",
        "-monitor",
        "none",
        "-serial",
    ])
    .arg(format!("file:{}", serial.display()))
    .arg("-qmp")
    .arg(format!("unix:{},server=on,wait=off", path.display()));
    let mut markers = vec![
        "agentOS ARM observer ready",
        "agentOS ARM stopped reader=1 writer=2",
        "agentOS ARM worker entered",
        "agentOS ARM spinner stopped samples=3",
        "agentOS ARM retired epoch=1 replay=denied forge=denied",
        "agentOS ARM worker stopped id=4 write fault",
        "agentOS ARM successor epoch=2 clean=4096 stale=denied replay=denied",
        AUDIT,
        "agentOS ARM qemu_virt_aarch64 PASS calls=128 denied=2 lost=1",
    ];
    if name == "pressure" {
        markers.insert(3, "agentOS ARM collector observed sample=0");
    }
    if matches!(name, "node" | "node-fat") {
        markers = NODE.to_vec();
    }
    if matches!(name, "crash" | "raw" | "service-crash") {
        let (attempt, outcome) = if name == "crash" {
            (
                "AOS node first cross-write attempt",
                "AOS node cross-write fault retired=1",
            )
        } else if name == "service-crash" {
            (
                "AOS node service cross-write attempt",
                "AOS node service fault retired=1",
            )
        } else {
            (
                "AOS node first raw status attempt",
                "AOS node fault route status retired=1",
            )
        };
        markers = vec![
            "AOS node admission ready",
            "AOS node resumed=1",
            attempt,
            outcome,
            "AOS node resumed=2",
            "AOS node cross-write fault retired=2",
            "AOS node frozen replies=4096 denied=4099",
            "AOS node PASS quarantine=1 successor=2 stable=4096",
        ];
    }
    let expected_read;
    if matches!(
        name,
        "fat" | "node-fat" | "missing" | "changed" | "extended"
    ) {
        cmd.arg("-bios")
            .arg(run.dir.join("virtboot.bin"))
            .arg("-drive")
            .arg(format!(
                "if=none,id=media,format=raw,readonly=on,file={}",
                run.dir
                    .join(format!("{name}.raw"))
                    .display()
                    .to_string()
                    .replace(',', ",,")
            ))
            .args(["-device", "virtio-blk-pci,drive=media"]);
        let size = fs::metadata(run.dir.join("diagnostic.img"))?.len();
        expected_read = format!("\n{} bytes read in ", size + u64::from(name == "extended"));
        if matches!(name, "fat" | "node-fat") {
            markers.splice(
                0..0,
                [
                    "U-Boot 2024.07",
                    expected_read.as_str(),
                    "AOS payload matched",
                    "## Starting application at 0x70000000",
                    "LDR|INFO|CPU0: jumping to kernel",
                ],
            );
        } else if name == "missing" {
            markers = vec![
                "U-Boot 2024.07",
                "Failed to load 'agentos.img'",
                "AOS FAT load refused",
                "\n=> ",
            ];
        } else {
            let rejection = if name == "changed" {
                "AOS hash refused"
            } else {
                "AOS length refused"
            };
            markers = vec!["U-Boot 2024.07", expected_read.as_str(), rejection, "\n=> "];
        }
    } else if name == "native" || disk.is_some() {
        let mut net = String::from("user,id=net0,restrict=on");
        if let Some(dir) = remote {
            ensure!(
                name == "native"
                    && control
                    && !io
                    && disk.is_none()
                    && seed.is_none()
                    && !dir.as_os_str().as_encoded_bytes().contains(&b','),
                "invalid remote profile"
            );
            cmd.args([
                "-drive",
                &format!(
                    "if=none,id=hd0,format=raw,cache=none,file=nbd:unix:{}",
                    dir.join("guest-block").display()
                ),
                "-device",
                "virtio-blk-device,drive=hd0,write-cache=off,bus=virtio-mmio-bus.8",
                "-chardev",
                &format!("socket,id=peer,path={}", dir.join("guest-http").display()),
            ]);
            net.push_str(",guestfwd=tcp:10.0.2.100:80-chardev:peer");
        } else if io {
            ensure!(control, "managed I/O requires CC");
            let disk = sockets.path().join("guest.raw");
            ensure!(
                !disk.as_os_str().as_encoded_bytes().contains(&b','),
                "invalid disk path"
            );
            if let Some((src, digest)) = seed {
                provision::snapshot(&src, &disk, 64 << 20, &digest)?;
                File::open(&disk)?.sync_all()?;
                run.event(json!({"restored_disk":digest,"bytes":64<<20}))?;
            } else {
                File::create_new(&disk)?.set_len(64 << 20)?;
            }
            cmd.args([
                "-drive",
                &format!(
                    "if=none,id=hd0,format=raw,cache=writethrough,file={}",
                    disk.display()
                ),
                "-device",
                "virtio-blk-device,drive=hd0,write-cache=off,bus=virtio-mmio-bus.8",
                "-chardev",
                &format!(
                    "socket,id=peer,path={},server=on,wait=off",
                    sockets.path().join("http").display()
                ),
            ]);
            net.push_str(",guestfwd=tcp:10.0.2.100:80-chardev:peer");
        }
        cmd.args(["-global", "virtio-mmio.force-legacy=off", "-chardev"])
            .arg(if control {
                format!(
                    "socket,id=cc,path={},server=on,wait=off",
                    sockets.path().join("cc").display()
                )
            } else {
                "null,id=cc".into()
            })
            .args([
                "-device",
                "virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0",
                "-device",
                "virtserialport,bus=vser0.0,chardev=cc,name=cc.0,nr=1",
                "-netdev",
                &net,
                "-device",
                "virtio-net-device,netdev=net0,bus=virtio-mmio-bus.16,ctrl_vq=off,mq=off",
            ]);
        if let Some((dir, _)) = disk {
            ensure!(
                !dir.as_os_str().as_encoded_bytes().contains(&b','),
                "invalid boot disk configuration"
            );
            cmd.arg("-bios")
                .arg(dir.join("armvirt.bin"))
                .arg("-drive")
                .arg(format!(
                    "if=none,id=media,format=raw,readonly=on,file={}",
                    dir.join("armvirt.raw").display()
                ))
                .args(["-device", "virtio-blk-pci,drive=media"]);
        } else {
            cmd.arg("-device")
                .arg(format!(
                    "loader,file={}/loader.elf,cpu-num=0",
                    run.dir.display()
                ))
                .arg("-device")
                .arg(format!(
                    "loader,file={}/agentos.img,addr=0x48000000",
                    run.dir.display()
                ));
        }
        markers = vec![
            "[rt] boot manifest OK: signature verified",
            "[log_drain] ready",
            "ring self-check: PASS",
            "[cc_pd] VirtIO serial ready",
            "agentOS boot complete",
        ];
        if let Some((_, refusal)) = disk {
            if let Some(reason) = refusal {
                markers = vec!["U-Boot 2024.07", reason, "\n=> "];
                if name.starts_with("loader-") {
                    markers.insert(1, "AOS native.img matched");
                }
            } else {
                markers.splice(
                    ..0,
                    [
                        "U-Boot 2024.07",
                        "AOS native.img matched",
                        "AOS loader.elf matched",
                        "## Starting application at 0x44000000",
                        "agentOS loader",
                        "MMU enabled, jumping to seL4",
                    ],
                );
            }
        }
    } else {
        cmd.arg("-device").arg(format!(
            "loader,file={}/{name}.img,addr=0x70000000,cpu-num=0,force-raw=on",
            run.dir.display()
        ));
    }
    if let Some(failure) = overgrant {
        if name == "miswired" {
            markers = vec!["AOS node admission ready", "AOS node resumed=1", failure];
        } else if name == "exposed" {
            markers = vec![
                "AOS node admission ready",
                "AOS node unexpected fault FAILED",
                failure,
            ];
        } else if name == "audit-denied" {
            markers.truncate(7);
            markers.push(failure);
        } else {
            markers.truncate(if name == "overfresh" { 5 } else { 1 });
            markers.extend([failure, "agentOS ARM probe FAILED"]);
        }
    }
    let start = Instant::now();
    let mut first_tick = None;
    let mut timing = cost::Timing::default();
    if name == "cost" {
        markers.truncate(4);
        markers.push("audit-cost end");
    }
    let mut child = run.launch(&mut cmd, name)?;
    let q = Monitor::open(&path, &mut child)?;
    loop {
        let bytes = fs::read(&serial)?;
        let log = String::from_utf8_lossy(&bytes);
        if matches!(
            name,
            "node" | "node-fat" | "exposed" | "miswired" | "crash" | "raw" | "service-crash"
        ) {
            ensure!(
                !log.contains("unexecuted reply")
                    && !log.contains("escalation FAILED")
                    && (name != "miswired" || !log.contains("AOS node eviction"))
                    && (name != "exposed" || !log.contains("AOS node resumed=")),
                "bad admission trace"
            );
        }
        if name == "cost" {
            timing.observe(&log, start.elapsed())?;
        }
        if let Some((_, refusal)) = disk {
            if refusal.is_some() {
                ensure!(
                    ![
                        "AOS loader.elf matched",
                        "Starting application",
                        "agentOS loader",
                        "[rt]"
                    ]
                    .iter()
                    .any(|s| log.contains(s))
                        && (name.starts_with("loader-") || !log.contains("AOS native.img matched")),
                    "ran rejected disk"
                );
            } else {
                ensure!(
                    !log.contains("refused") && !log.contains("\n=> "),
                    "disk boot refused"
                );
            }
        }
        ensure!(
            ![
                "digest MISMATCH",
                "Kernel panic",
                "MON|ERROR",
                "fault attribution FAILED"
            ]
            .iter()
            .any(|x| log.contains(x))
                && if overgrant.is_some() {
                    !log.contains(" PASS ")
                        && if name == "audit-denied" {
                            !log.contains(AUDIT) && !log.contains("probe FAILED")
                        } else if name == "overfresh" {
                            !log.contains("worker stopped id=4")
                                && !log.contains("successor epoch=")
                        } else {
                            !log.contains("stopped reader=")
                        }
                } else {
                    !log.contains("FAILED")
                },
            "failure on {name}"
        );
        if matches!(name, "missing" | "changed" | "extended") {
            ensure!(
                (name != "missing" || !log.contains("bytes read in"))
                    && ![
                        "AOS payload matched",
                        "Starting application",
                        "LDR|",
                        "agentOS ARM"
                    ]
                    .iter()
                    .any(|s| log.contains(s)),
                "boot after invalid payload: {name}"
            );
        }
        if matches!(name, "starvation" | "audit-starvation") {
            ensure!(
                !log.contains("worker entered")
                    && !log.contains(" PASS ")
                    && !log.contains("spinner stopped")
                    && start.elapsed() < Duration::from_secs(10),
                "unexpected full-budget behavior"
            );
            let ticks = log
                .matches(if name == "starvation" {
                    "ARM spinner tick"
                } else {
                    "ARM collector batch=4096"
                })
                .count();
            if ticks > 0 {
                ensure!(
                    log.contains("agentOS ARM stopped reader=1 writer=2"),
                    "missing faults"
                );
                let (since, previous) = first_tick.get_or_insert((Instant::now(), ticks));
                if since.elapsed() >= Duration::from_secs(2) && ticks > *previous {
                    run.event(json!({"profile":name,"starved_ms":since.elapsed().as_millis(),"ticks":ticks}))?;
                    break;
                }
                *previous = ticks;
            }
        } else if markers.iter().all(|m| log.contains(m)) {
            if matches!(name, "fat" | "node-fat") {
                // Loader reports the current EL at entry and during MMU setup.
                let (_, body) = log
                    .split_once("## Starting application")
                    .context("no jump")?;
                let (loader, _) = body.split_once("jumping to kernel").context("no kernel")?;
                ensure!(
                    loader.matches("CurrentEL=EL2").count() == 2
                        && loader.matches("CurrentEL=").count() == 2,
                    "unexpected loader privilege"
                );
            }
            if matches!(
                name,
                "node" | "node-fat" | "crash" | "raw" | "service-crash"
            ) {
                let (replies, denied) = counters(&log)?;
                run.event(json!({"flood":name,"replies":replies,"denied":denied,"pending":denied-replies-3}))?;
            }
            if name != "native" || disk.is_some() {
                let mut tail = log.as_ref();
                for marker in &markers {
                    ensure!(log.matches(marker).count() == 1, "repeated {marker}");
                    // The higher-priority reader can observe event 150 before
                    // the successor prints its last line after the reply.
                    if name == "pressure" && marker.contains("successor epoch=") {
                        ensure!(tail.contains(marker), "early successor");
                        continue;
                    }
                    tail = tail
                        .split_once(marker)
                        .context("unexpected diagnostic order")?
                        .1;
                }
            }
            if matches!(
                name,
                "diagnostic"
                    | "fat"
                    | "pressure"
                    | "node"
                    | "node-fat"
                    | "exposed"
                    | "miswired"
                    | "crash"
                    | "raw"
                    | "service-crash"
            ) {
                ensure!(start.elapsed() < Duration::from_secs(5), "late worker");
                if name == "pressure" {
                    run.event(json!({"pressure_ms":start.elapsed().as_millis()}))?;
                }
            }
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(90) && child.0.try_wait()?.is_none(),
            "missing {name} evidence"
        );
        sleep(Duration::from_millis(if name == "cost" { 1 } else { 100 }));
    }
    if name == "cost" {
        run.event(timing.report()?)?;
    }
    Ok((child, q, sockets))
}

fn firmware_boot(run: &Run, name: &str) -> Result<()> {
    let original = run.dir.join("agentos-pi5b.raw");
    let before = sha256_file(&original)?;
    let payload = run.dir.join("diagnostic.img");
    let missing = run.dir.join("missing.raw");
    let fat = run.dir.join(format!("{name}.raw"));
    fs::copy(&original, &missing)?;
    run.step(
        "remove-payload",
        Command::new("mdel")
            .arg("-i")
            .arg(format!("{}@@1048576", missing.display()))
            .arg("::agentos.img"),
        30,
    )?;
    fs::copy(&missing, &fat)?;
    let volume = format!("{}@@1048576", fat.display());
    run.step(
        "install-virt",
        Command::new("mcopy")
            // Match the board media build for FAT creation and modification times.
            .env("SOURCE_DATE_EPOCH", "1720396800")
            .env("TZ", "UTC")
            .args(["-i", &volume])
            .arg(&payload)
            .arg("::agentos.img"),
        30,
    )?;
    let readback = run.dir.join("virt-readback.img");
    run.step(
        "read-virt",
        Command::new("mcopy")
            .args(["-i", &volume, "::agentos.img"])
            .arg(&readback),
        30,
    )?;
    ensure!(
        sha256_file(&readback)? == sha256_file(&payload)?,
        "virt payload mismatch"
    );
    boot(run, name, None)?;
    boot(run, "missing", None)?;
    for name in ["changed", "extended"] {
        let mut data = fs::read(&payload)?;
        if name == "changed" {
            let middle = data.len() / 2;
            data[middle] ^= 1;
        } else {
            // The read limit should expose exactly one extra byte.
            data.extend_from_slice(&[0xaa; 512]);
        }
        let path = run.dir.join(format!("{name}.img"));
        fs::write(&path, data)?;
        let disk = run.dir.join(format!("{name}.raw"));
        fs::copy(&missing, &disk)?;
        run.step(
            &format!("install-{name}"),
            Command::new("mcopy")
                .arg("-i")
                .arg(format!("{}@@1048576", disk.display()))
                .arg(path)
                .arg("::agentos.img"),
            30,
        )?;
        boot(run, name, None)?;
    }
    ensure!(before == sha256_file(&original)?, "changed Pi image");
    run.event(json!({"pi_unchanged":before,"virt_firmware":sha256_file(&run.dir.join("virtboot.bin"))?,"virt_payload":sha256_file(&payload)?}))
}

// Compare every reported slot, including the raw fault routes. A hostile
// program need not restrict itself to the channels exposed by libmicrokit.
fn admission_cnodes(report: &str) -> Result<bool> {
    reviewed_cnodes(report, include_str!("../../../boards/rpi5/admission.caps"))
}

fn reviewed_cnodes(report: &str, expected: &str) -> Result<bool> {
    const START: &str = "# CNode Details";
    const END: &str = "# Architecture Specific Details";
    ensure!(
        report.matches(START).count() == 1 && report.matches(END).count() == 1,
        "missing or ambiguous CNode report"
    );
    let start = report.find(START).context("no CNodes")?;
    let end = report.find(END).context("no report boundary")?;
    ensure!(start < end, "reversed report sections");
    Ok(report[start..end + END.len()]
        .lines()
        .map(str::trim_end)
        .eq(expected.lines()))
}

#[test]
fn detect_authority_drift() {
    let caps = include_str!("../../../boards/rpi5/admission.caps");
    assert!(admission_cnodes(caps).unwrap());
    assert!(!admission_cnodes(&caps.replace("0x4000000000000001", "0x8000000000000000")).unwrap());
    assert!(!admission_cnodes(&caps.replace("Write, Grant Reply", "Write, Grant")).unwrap());
    assert!(admission_cnodes(&caps.repeat(2)).is_err());
    assert!(admission_cnodes("# CNode Details").is_err());
}

pub(super) fn admission(run: &Run) -> Result<Value> {
    let stage = private_dir().tempdir()?;
    let dir = stage.path();
    run.step(
        "prepare",
        Command::new("make")
            .arg("-C")
            .arg(dir)
            .arg("-f")
            .arg(run.root.join("boards/rpi5/media.mk"))
            .arg("admission"),
        1800,
    )?;
    run.step(
        "expose",
        Command::new("make")
            .arg("-f")
            .arg(run.root.join("boards/rpi5/admission.mk"))
            .args(["exposed", "TARGET=qemu_virt_aarch64"])
            .arg(format!("SDK={}/microkit-sdk-2.3.1", dir.display()))
            .arg(format!("OUT={}/exposed", dir.display())),
        60,
    )?;
    for (from, to) in [
        ("qemu_virt_aarch64/agentos.img", "node.img"),
        ("qemu_virt_aarch64/agentos.img", "diagnostic.img"),
        ("qemu_virt_aarch64/report.txt", "node-report.txt"),
        ("rpi5b_2gb/report.txt", "pi5b-report.txt"),
        ("inputs-built.sha256", "inputs-built.sha256"),
        ("pi.raw", "agentos-pi5b.raw"),
        ("virtboot/u-boot.bin", "virtboot.bin"),
        ("exposed/agentos.img", "exposed.img"),
    ] {
        fs::copy(dir.join(from), run.dir.join(to))?;
    }
    // Only the negative image restores a direct worker-to-manager PPC.
    let system = fs::read_to_string(run.root.join("boards/rpi5/admission.system"))?;
    let from = r#"<end pd="a_service" id="0"/>"#;
    ensure!(
        system.matches(from).count() == 1,
        "ambiguous private service channel"
    );
    let wrong = run.dir.join("miswired.system");
    fs::write(
        &wrong,
        system.replace(from, r#"<end pd="manager" id="1"/>"#),
    )?;
    run.step(
        "compose-miswired",
        arm_microkit(dir)
            .arg(wrong)
            .arg("--search-path")
            .arg(dir.join("qemu_virt_aarch64"))
            .args(["--board", "qemu_virt_aarch64", "--config", "debug", "-o"])
            .arg(run.dir.join("miswired.img"))
            .arg("-r")
            .arg(run.dir.join("miswired.txt")),
        60,
    )?;
    for (file, expected) in [
        ("node-report.txt", true),
        ("pi5b-report.txt", true),
        ("miswired.txt", false),
    ] {
        let path = run.dir.join(file);
        let matched = admission_cnodes(&fs::read_to_string(&path)?)?;
        ensure!(matched == expected, "unexpected CNode layout for {file}");
        run.event(json!({"report":file,"reviewed_cnodes":matched,"sha256":sha256_file(&path)?}))?;
    }
    for case in ["crash", "raw", "service-crash"] {
        let out = dir.join(case);
        run.step(
            &format!("build-{case}"),
            Command::new("make")
                .arg("-f")
                .arg(run.root.join("boards/rpi5/admission.mk"))
                .args([case, "TARGET=qemu_virt_aarch64"])
                .arg(format!("SDK={}/microkit-sdk-2.3.1", dir.display()))
                .arg(format!("OUT={}", out.display())),
            60,
        )?;
        ensure!(
            admission_cnodes(&fs::read_to_string(out.join("report.txt"))?)?,
            "{case} CNode mismatch"
        );
        let unchanged = if case == "service-crash" {
            "first.elf"
        } else {
            "service.elf"
        };
        for elf in ["manager.elf", unchanged, "second.elf"] {
            ensure!(
                sha256_file(&out.join(elf))?
                    == sha256_file(&dir.join("qemu_virt_aarch64").join(elf))?,
                "fault test changed {elf}"
            );
        }
        fs::copy(out.join("agentos.img"), run.dir.join(format!("{case}.img")))?;
        boot(run, case, None)?;
    }
    boot(run, "node", None)?;
    boot(run, "miswired", Some("AOS node private IPC FAILED"))?;
    boot(run, "exposed", Some("AOS node premature execution FAILED"))?;
    firmware_boot(run, "node-fat")?;
    port::test(run, dir)?;
    fs::copy(
        dir.join("u-boot-2024.07/arch/arm/dts/bcm2711-rpi-4-b.dtb"),
        run.dir.join("raspi4b.dtb"),
    )?;
    sd::test(run, dir, &provision::ADMISSION)?;
    let mut hashes = File::create_new(run.dir.join("SHA256SUMS"))?;
    for file in [
        "node.img",
        "raspi4b.dtb",
        "virtboot.bin",
        "node-fat.raw",
        "port.img",
        "port.raw",
        "port-boot.bin",
        "agentos-pi5b.raw",
    ] {
        writeln!(hashes, "{}  {file}", sha256_file(&run.dir.join(file))?)?;
    }
    Ok(json!({"local_slots":1,"qemu_workers":2,"network_membership":false,"pi_boot":false}))
}

pub(super) fn test(run: &Run) -> Result<Value> {
    run.make(
        "native-build",
        &[
            "gate-aarch64",
            "BOARD=qemu_virt_aarch64",
            "GUEST_OS=none",
            "AGENTOS_REMAP_PATHS=1",
        ],
    )?;
    for name in ["loader.elf", "agentos.img"] {
        fs::copy(
            run.root.join("_build/qemu_virt_aarch64").join(name),
            run.dir.join(name),
        )?;
    }
    boot(run, "native", None)?;
    let stage = private_dir().tempdir()?;
    run.step(
        "prepare",
        Command::new("make")
            .arg("-C")
            .arg(stage.path())
            .arg("-f")
            .arg(run.root.join("boards/rpi5/media.mk")),
        1800,
    )?;
    for (src, dst) in [
        ("pi.raw", "agentos-pi5b.raw"),
        (
            "u-boot-2024.07/arch/arm/dts/bcm2711-rpi-4-b.dtb",
            "raspi4b.dtb",
        ),
        ("qemu_virt_aarch64/agentos.img", "diagnostic.img"),
        ("rpi5b_2gb/report.txt", "pi5b-report.txt"),
        ("inputs-built.sha256", "inputs-built.sha256"),
        ("u-boot-2024.07/.config", "uboot.config"),
        ("virtboot/.config", "virtboot.config"),
        ("virtboot/u-boot.bin", "virtboot.bin"),
    ] {
        fs::copy(stage.path().join(src), run.dir.join(dst))?;
    }
    boot(run, "diagnostic", None)?;
    firmware_boot(run, "fat")?;
    sd::test(run, stage.path(), &provision::PI)?;
    // Recompose only the QEMU binaries. Keep all controls off the FAT.
    let original = fs::read_to_string(run.root.join("boards/rpi5/probe.system"))?;
    run.step(
        "build-pressure",
        Command::new("make")
            .arg("-f")
            .arg(run.root.join("boards/rpi5/probe.mk"))
            .args(["pressure", "TARGET=qemu_virt_aarch64"])
            .arg(format!("SDK={}/microkit-sdk-2.3.1", stage.path().display()))
            .arg(format!("OUT={}/qemu_virt_aarch64", stage.path().display())),
        60,
    )?;
    let reader = r#"name="collector" priority="97" budget="1000" period="10000">
        <program_image path="collector.elf"/>"#;
    for (name, from, to, failure) in [
        (
            "pressure",
            reader,
            r#"name="collector" priority="100" budget="1000" period="10000">
        <program_image path="pressure.elf"/>"#,
            None,
        ),
        (
            "audit-starvation",
            reader,
            r#"name="collector" priority="100" budget="10000" period="10000">
        <program_image path="pressure.elf"/>"#,
            None,
        ),
        (
            "audit-denied",
            r#"<end pd="observer" id="2"/>"#,
            r#"<end pd="observer" id="3"/>"#,
            Some("agentOS ARM audit FAILED"),
        ),
        ("starvation", r#"budget="2000""#, r#"budget="10000""#, None),
        (
            "overfresh",
            r#"<program_image path="worker.elf"/>"#,
            r#"<program_image path="worker.elf"/><map mr="fresh" vaddr="0x4003000" perms="rw"/>"#,
            Some("agentOS ARM successor write FAILED"),
        ),
        (
            "overread",
            r#"<program_image path="reader.elf"/>"#,
            r#"<program_image path="reader.elf"/><map mr="private" vaddr="0x4000000" perms="r"/>"#,
            Some("agentOS ARM private read FAILED"),
        ),
        (
            "overwrite",
            r#"mr="sentinel" vaddr="0x4001000" perms="r""#,
            r#"mr="sentinel" vaddr="0x4001000" perms="rw""#,
            Some("agentOS ARM read-only write FAILED"),
        ),
    ] {
        ensure!(
            original.matches(from).count() == 1,
            "ambiguous probe layout"
        );
        let config = run.dir.join(format!("{name}.system"));
        fs::write(&config, original.replace(from, to))?;
        run.step(
            &format!("compose-{name}"),
            arm_microkit(stage.path())
                .arg(config)
                .arg("--search-path")
                .arg(stage.path().join("qemu_virt_aarch64"))
                .args(["--board", "qemu_virt_aarch64", "--config", "debug", "-o"])
                .arg(run.dir.join(format!("{name}.img")))
                .arg("-r")
                .arg(run.dir.join(format!("{name}.txt"))),
            60,
        )?;
        boot(run, name, failure)?;
    }
    run.step(
        "build-cost",
        Command::new("make")
            .arg("-f")
            .arg(run.root.join("boards/rpi5/probe.mk"))
            .args(["cost", "TARGET=qemu_virt_aarch64"])
            .arg(format!("SDK={}/microkit-sdk-2.3.1", stage.path().display()))
            .arg(format!("OUT={}/bench", stage.path().display())),
        60,
    )?;
    fs::copy(
        stage.path().join("bench/cost.img"),
        run.dir.join("cost.img"),
    )?;
    boot(run, "cost", None)?;
    let mut hashes = File::create_new(run.dir.join("SHA256SUMS"))?;
    for file in [
        "agentos.img",
        "loader.elf",
        "diagnostic.img",
        "agentos-pi5b.raw",
    ] {
        writeln!(hashes, "{}  {file}", sha256_file(&run.dir.join(file))?)?;
    }
    Ok(
        json!({"qemu":["agentos.img with loader.elf","diagnostic.img","virt U-Boot FAT boot"],"fat_refusals":["missing","changed","extended"],"overgrants_detected":["read","write","cpu","successor-page"],"worker_epochs":[1,2],"audit":{"first":135,"last":150,"overwritten":134,"unauthorized_channel_refused":true},"sd_refusals":["board","missing","changed","extended"],"pi5b":"Pi 4B refusal, physical Pi 5B boot pending"}),
    )
}

// Offline evidence intake only. A serial transcript cannot authenticate
// the physical board, medium or operator.
pub(super) fn capture(run: &Run) -> Result<Value> {
    let asset = std::env::var("PI5_ASSET").context("blocked: missing PI5_ASSET")?;
    let path =
        PathBuf::from(std::env::var_os("PI5_CAPTURE").context("blocked: missing PI5_CAPTURE")?);
    use std::io::Read;
    const LIMIT: u64 = 16 << 20;
    use std::os::unix::fs::OpenOptionsExt;
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        !asset.trim().is_empty() && meta.is_file() && meta.len() < LIMIT,
        "need asset and bounded serial file"
    );
    let mut data = Vec::new();
    file.take(LIMIT).read_to_end(&mut data)?;
    ensure!(data.len() as u64 == meta.len(), "capture changed size");
    let copy = run.dir.join("hardware.serial");
    fs::write(&copy, &data)?;
    let profile = match std::env::var("PI5_PROFILE") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "probe".to_owned(),
        Err(e) => return Err(e.into()),
    };
    check_capture(std::str::from_utf8(&data)?, &profile)?;
    Ok(
        json!({"asset":asset,"profile":profile,"scope":"offline serial syntax only","physical_boot_tested":false,"sha256":sha256_file(&copy)?}),
    )
}

fn check_capture(log: &str, profile: &str) -> Result<()> {
    let mut markers = vec![
        "U-Boot 2024.07",
        "RPI 5 Model B (",
        "AOS payload matched",
        "AOS Pi 5B selected",
        "## Starting application at 0x10000000",
    ];
    let probe = [
        "agentOS ARM observer ready",
        "agentOS ARM stopped reader=1 writer=2",
        "agentOS ARM worker entered",
        "agentOS ARM spinner stopped samples=3",
        "agentOS ARM retired epoch=1 replay=denied forge=denied",
        "agentOS ARM worker stopped id=4 write fault",
        "agentOS ARM successor epoch=2 clean=4096 stale=denied replay=denied",
        AUDIT,
        "agentOS ARM rpi5b_2gb PASS calls=128 denied=2 lost=1",
    ];
    match profile {
        "probe" => {
            ensure!(
                !log.contains("AOS node "),
                "mixed admission and probe capture"
            );
            markers.extend(probe);
        }
        "admission" => {
            ensure!(
                !log.contains("agentOS ARM ")
                    && log.matches("U-Boot ").count() == 1
                    && log.matches("## Starting application").count() == 1
                    && log.matches("RPI ").count() == 1
                    && log.matches(" bytes read in ").count() == 1,
                "mixed boot"
            );
            let length = format!("{} bytes read in ", provision::ADMISSION.bytes);
            let (before, body) = log
                .split_once("## Starting application at 0x10000000 ...")
                .context("missing exact jump")?;
            ensure!(
                before
                    .split_once("RPI 5 Model B (")
                    .and_then(|(_, s)| s.split_once("AOS payload matched"))
                    .is_some_and(|(s, _)| s.lines().any(|l| l.starts_with(&length))),
                "wrong admission payload length"
            );
            ensure!(
                before
                    .lines()
                    .filter(|l| l.contains("AOS "))
                    .eq(["AOS payload matched", "AOS Pi 5B selected"]),
                "unexpected firmware records"
            );
            let (replies, denied) = counters(body)?;
            let counts = format!("AOS node frozen replies={replies} denied={denied}");
            let expected = NODE
                .iter()
                .map(|&m| if m.ends_with('=') { counts.as_str() } else { m });
            ensure!(
                body.lines().filter(|l| l.contains("AOS ")).eq(expected),
                "unexpected node records"
            );
            markers.extend_from_slice(NODE);
        }
        _ => bail!("expected PI5_PROFILE=probe or admission"),
    }
    let mut rest = log;
    for marker in markers {
        ensure!(
            log.matches(marker).count() == 1,
            "missing or repeated {marker}"
        );
        rest = rest.split_once(marker).context("wrong boot order")?.1;
    }
    let lower = log.to_ascii_lowercase();
    ensure!(
        ![
            "qemu",
            "failed",
            "panic",
            "exception",
            "kernel abort",
            "refused"
        ]
        .iter()
        .any(|s| lower.contains(s)),
        "emulated or failed boot"
    );
    Ok(())
}

#[test]
fn pi_admission_capture_is_profile_specific() {
    // Parser fixture only. No physical origin is inferred.
    let sample = concat!(
        "U-Boot 2024.07\nRPI 5 Model B (fixture)\n2825196 bytes read in 600 ms\n",
        "AOS payload matched\nAOS Pi 5B selected\n## Starting application at 0x10000000 ...\n",
        "AOS node admission ready\nPD 'a_service' is now passive!\nPD 'b_service' is now passive!\n",
        "AOS node resumed=1\nAOS node private IPC flood replies>=4096\n",
        "AOS node eviction complete\nAOS node resumed=2\nAOS node cross-write fault retired=2\n",
        "AOS node frozen replies=4096 denied=4100\nAOS node PASS capacity=1 progress>=3 retired=2 stable=4096\n"
    );
    check_capture(sample, "admission").unwrap();
    check_capture(
        &sample.replace("4100", "4099").replace('\n', "\r\n"),
        "admission",
    )
    .unwrap();
    for profile in ["probe", "unknown"] {
        assert!(check_capture(sample, profile).is_err());
    }
    for bad in [
        sample.repeat(2),
        sample.replace("2825196", "2825197"),
        sample.replace("denied=4100", "denied=4101"),
        sample.replace("4096 denied=4100", "4095 denied=4098"),
        sample.replace("a_service", "b_service"),
        sample.replace("resumed=1", "resumed=10"),
        sample.replace("Model B", "Model A"),
        sample.replace("0x10000000", "0x70000000"),
        sample.replace("stable=4096", "stable=40960"),
        sample.replace("AOS node eviction complete\n", ""),
        format!("{sample}agentOS ARM observer ready"),
        format!("{sample}QEMU"),
        format!("{sample}panic"),
        format!("{sample}AOS board refused"),
    ] {
        assert!(check_capture(&bad, "admission").is_err(), "{bad}");
    }
}

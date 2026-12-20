//! ARM diagnostic media and the separate native agentOS QEMU boot pair.
use super::*;

fn boot(run: &Run, name: &str, overgrant: Option<&str>) -> Result<()> {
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
        "agentOS ARM qemu_virt_aarch64 PASS calls=128 denied=2 lost=1",
    ];
    if name == "native" {
        cmd.args([
            "-global",
            "virtio-mmio.force-legacy=off",
            "-chardev",
            "null,id=cc",
            "-device",
            "virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0",
            "-device",
            "virtserialport,bus=vser0.0,chardev=cc,name=cc.0,nr=1",
            "-netdev",
            "user,id=net0,restrict=on",
            "-device",
            "virtio-net-device,netdev=net0,bus=virtio-mmio-bus.16,ctrl_vq=off,mq=off",
            "-device",
        ])
        .arg(format!(
            "loader,file={}/loader.elf,cpu-num=0",
            run.dir.display()
        ))
        .arg("-device")
        .arg(format!(
            "loader,file={}/agentos.img,addr=0x48000000",
            run.dir.display()
        ));
        markers = vec![
            "[rt] boot manifest OK: signature verified",
            "[log_drain] ready",
            "ring self-check: PASS",
            "[cc_pd] VirtIO serial ready",
            "agentOS boot complete",
        ];
    } else {
        cmd.arg("-device").arg(format!(
            "loader,file={}/{name}.img,addr=0x70000000,cpu-num=0,force-raw=on",
            run.dir.display()
        ));
    }
    if let Some(failure) = overgrant {
        markers = vec![
            "agentOS ARM observer ready",
            failure,
            "agentOS ARM probe FAILED",
        ];
    }
    let start = Instant::now();
    let mut child = run.launch(&mut cmd, name)?;
    let mut q = Monitor::open(&path, &mut child)?;
    loop {
        let bytes = fs::read(&serial)?;
        let log = String::from_utf8_lossy(&bytes);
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
                    !log.contains(" PASS ") && !log.contains("stopped reader=")
                } else {
                    !log.contains("FAILED")
                },
            "failure on {name}"
        );
        if markers.iter().all(|m| log.contains(m)) {
            if name != "native" {
                let mut tail = log.as_ref();
                for marker in &markers {
                    ensure!(log.matches(marker).count() == 1, "repeated {marker}");
                    tail = tail
                        .split_once(marker)
                        .context("unexpected diagnostic order")?
                        .1;
                }
            }
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(90) && child.0.try_wait()?.is_none(),
            "missing {name} evidence"
        );
        sleep(Duration::from_millis(100));
    }
    q.quit(&mut child)?;
    run.event(json!({"boot":name,"elapsed_ms":start.elapsed().as_millis(),"shutdown":"QMP quit"}))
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
        ("qemu_virt_aarch64/agentos.img", "diagnostic.img"),
        ("rpi5b_2gb/report.txt", "pi5b-report.txt"),
        ("inputs-built.sha256", "inputs-built.sha256"),
        ("u-boot-2024.07/.config", "uboot.config"),
    ] {
        fs::copy(stage.path().join(src), run.dir.join(dst))?;
    }
    boot(run, "diagnostic", None)?;
    // Recompose the same QEMU binaries with one excessive grant each.
    // Never use either negative configuration when constructing the FAT.
    let original = fs::read_to_string(run.root.join("boards/rpi5/probe.system"))?;
    for (name, from, to, failure) in [
        (
            "overread",
            r#"<program_image path="reader.elf"/>"#,
            r#"<program_image path="reader.elf"/><map mr="private" vaddr="0x4000000" perms="r"/>"#,
            "agentOS ARM private read FAILED",
        ),
        (
            "overwrite",
            r#"mr="sentinel" vaddr="0x4001000" perms="r""#,
            r#"mr="sentinel" vaddr="0x4001000" perms="rw""#,
            "agentOS ARM read-only write FAILED",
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
            Command::new(stage.path().join("microkit-sdk-2.3.1/bin/microkit"))
                .arg(config)
                .arg("--search-path")
                .arg(stage.path().join("qemu_virt_aarch64"))
                .args(["--board", "qemu_virt_aarch64", "--config", "debug", "-o"])
                .arg(run.dir.join(format!("{name}.img")))
                .arg("-r")
                .arg(run.dir.join(format!("{name}.txt"))),
            60,
        )?;
        boot(run, name, Some(failure))?;
    }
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
        json!({"qemu":["agentos.img with loader.elf","diagnostic.img"],"overgrants_detected":["read","write"],"pi5b":"FAT readback only, physical boot pending"}),
    )
}

// Offline evidence intake only. A serial transcript cannot authenticate
// the physical board, medium or operator.
pub(super) fn capture(run: &Run) -> Result<Value> {
    let asset = std::env::var("PI5_ASSET").context("blocked: missing PI5_ASSET")?;
    let path =
        PathBuf::from(std::env::var_os("PI5_CAPTURE").context("blocked: missing PI5_CAPTURE")?);
    let meta = fs::metadata(&path)?;
    ensure!(
        !asset.trim().is_empty() && meta.is_file() && meta.len() < 16 << 20,
        "need asset and bounded serial file"
    );
    let data = fs::read(path)?;
    let copy = run.dir.join("hardware.serial");
    fs::write(&copy, &data)?;
    let log = String::from_utf8_lossy(&data);
    let markers = [
        "U-Boot 2024.07",
        "agentOS ARM observer ready",
        "agentOS ARM stopped reader=1 writer=2",
        "agentOS ARM rpi5b_2gb PASS calls=128 denied=2 lost=1",
    ];
    let mut rest = log.as_ref();
    for marker in markers {
        ensure!(
            log.matches(marker).count() == 1,
            "missing or repeated {marker}"
        );
        rest = rest.split_once(marker).context("wrong boot order")?.1;
    }
    let lower = log.to_ascii_lowercase();
    ensure!(
        !["qemu", "failed", "panic", "exception", "kernel abort"]
            .iter()
            .any(|s| lower.contains(s)),
        "emulated or failed boot"
    );
    Ok(json!({"asset":asset,"scope":"offline serial syntax only","sha256":sha256_file(&copy)?}))
}

//! ARM diagnostic media and the separate native agentOS QEMU boot pair.
use super::*;

fn boot(run: &Run, native: bool) -> Result<()> {
    let name = if native { "native" } else { "diagnostic" };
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
        "agentOS ARM qemu_virt_aarch64 PASS calls=128 denied=2 lost=1",
    ];
    if native {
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
            "loader,file={}/diagnostic.img,addr=0x70000000,cpu-num=0,force-raw=on",
            run.dir.display()
        ));
    }
    let start = Instant::now();
    let mut child = run.launch(&mut cmd, name)?;
    let mut q = Monitor::open(&path, &mut child)?;
    loop {
        let bytes = fs::read(&serial)?;
        let log = String::from_utf8_lossy(&bytes);
        ensure!(
            !["FAILED", "digest MISMATCH", "Kernel panic", "MON|ERROR"]
                .iter()
                .any(|x| log.contains(x)),
            "failure on {name}"
        );
        if markers.iter().all(|m| log.contains(m)) {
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
    boot(run, true)?;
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
    boot(run, false)?;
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
        json!({"qemu":["agentos.img with loader.elf","diagnostic.img"],"pi5b":"FAT readback only, physical boot pending"}),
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

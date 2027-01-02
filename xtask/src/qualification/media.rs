use super::super::{sel4_sdk_path, tamper_bundle_pd_byte, wait_for_x86_reduced_smoke};
use super::*;

mod admission;
pub(super) mod desktop;

const FIRMWARE: &str = "agentOS UEFI: loading seL4 and root module";
const BOARD: &str = "x86_64_generic";

fn packaging(tool: &str) -> Command {
    let mut cmd = Command::new(tool);
    cmd.env("SOURCE_DATE_EPOCH", "1720396800").env("TZ", "UTC");
    cmd
}

// Install into a newly created regular file only. No block device argument,
// loop mount, firmware variable write or root privilege is involved.
fn install(run: &Run, stage: &Path) -> Result<PathBuf> {
    let disk = run.dir.join("agentos-pc99.raw");
    File::create_new(&disk)?.set_len(66 * 1024 * 1024)?;
    run.step(
        "partition",
        // Fixed IDs are for this disposable diagnostic only. Never use
        // them as machine identities or for production data partitions.
        packaging("sgdisk")
            .args(["-n", "1:2048:+64M", "-t", "1:ef00"])
            .args([
                "-U",
                "101e2307-5510-42d4-8f80-bcaddd0479d2",
                "-u",
                "1:b821a989-3b23-43f7-aea8-7a8c90957033",
            ])
            .arg(&disk),
        30,
    )?;
    populate(
        run,
        stage,
        "disk",
        &format!("{}@@1048576", disk.display()),
        true,
    )?;
    run.step(
        "verify-gpt",
        Command::new("sgdisk").arg("-v").arg(&disk),
        30,
    )?;
    Ok(disk)
}

fn populate(run: &Run, stage: &Path, name: &str, esp: &str, fat32: bool) -> Result<()> {
    let efi = run.dir.join(format!("{name}.efi"));
    let mut grub = packaging("grub-mkstandalone");
    grub.args(["-O", "x86_64-efi", "--locales=", "--fonts=", "-o"])
        .arg(&efi);
    for file in [
        "boot/grub/grub.cfg",
        "boot/sel4_32.elf",
        "boot/root_task.elf",
    ] {
        grub.arg(format!("{file}={}", stage.join(file).display()));
    }
    run.step(&format!("{name}-standalone"), &mut grub, 120)?;
    let mut format = packaging("mformat");
    format.args(["-i", esp, "-N", "0x414f5335"]);
    if fat32 {
        format.args(["-T", "131072", "-F"]);
    }
    run.step(&format!("{name}-format"), format.arg("::"), 30)?;
    run.step(
        &format!("{name}-mkdir"),
        packaging("mmd").args(["-i", esp, "::/EFI", "::/EFI/BOOT"]),
        30,
    )?;
    run.step(
        &format!("{name}-install"),
        packaging("mcopy")
            .args(["-i", esp])
            .arg(efi)
            .arg("::/EFI/BOOT/BOOTX64.EFI"),
        30,
    )
}
fn pack(run: &Run, stage: &Path, name: &str) -> Result<PathBuf> {
    let iso = run.dir.join(format!("{name}.iso"));
    // grub-mkrescue generated a random FAT serial even with a fixed epoch.
    // Build the ESP explicitly and expose it via both GPT and El Torito.
    let tree = private_dir().tempdir()?;
    let esp = tree.path().join("efi.img");
    File::create_new(&esp)?.set_len(16 * 1024 * 1024)?;
    populate(
        run,
        stage,
        name,
        esp.to_str().context("non-UTF8 ESP path")?,
        false,
    )?;
    run.step(
        name,
        packaging("xorriso")
            .args([
                "-as",
                "mkisofs",
                // Normalize Rock Ridge metadata independently of the builder.
                "-uid",
                "0",
                "-gid",
                "0",
                "-file-mode",
                "0644",
                "-dir-mode",
                "0755",
                "-V",
                "AGENTOS",
                "-e",
                "efi.img",
                "-no-emul-boot",
                "--protective-msdos-label",
                "-efi-boot-part",
                "--efi-boot-image",
                "-o",
            ])
            .arg(&iso)
            .args([
                "--modification-date=2024070800000000",
                "--set_all_file_dates",
                "2024070800000000",
            ])
            .arg(tree.path()),
        120,
    )?;
    run.event(json!({"iso":name,"sha256":sha256_file(&iso)?}))?;
    Ok(iso)
}

fn check(text: &str, denied: Option<&str>) -> Result<()> {
    let (_, boot) = text
        .split_once(FIRMWARE)
        .context("no GRUB menu execution")?;
    check_root(boot, denied, PcMedia::Foundation)
}

const IPC_SEQUENCE: [&str; 5] = [
    "] pc99_ipc: vspace...",
    "[rt] awaiting PC99 service report",
    "[rt] PC99 IPC unavailable=32 version=32 range=64 client suspended endpoints removed",
    "[rt] boot complete",
    "[rt] parking on fault_ep",
];

const DENIALS: [&str; 2] = [
    "[rt] PC99 deleted slot retry reported InvalidCapability",
    "[rt] PC99 unmapped user write denied",
];

const READY: &str = "[rt] PC99 survivor page ready";
const FIRST: &str = "[rt] PC99 pressure first_us=";
const REMAINING: &str = "[rt] PC99 pressure remaining_us=";
const TICKS: &str = "[rt] PC99 survivor ticks=";
const DONE: &str = "[rt] PC99 survivor calls=32 page intact suspended slots removed unmapped";

fn reading(boot: &str, prefix: &str) -> Result<u64> {
    let value = boot
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .and_then(|word| word.strip_prefix("0x"))
        .context("missing PC99 measurement")?;
    ensure!(
        value.len() == 16 && value.bytes().all(|b| b.is_ascii_hexdigit()),
        "bad counter"
    );
    Ok(u64::from_str_radix(value, 16)?)
}

const RECLAIM: &str = "[rt] PC99 reclaimed stale and log denied calls=32 ticks=";
const GENERATION: &str = "[rt] PC99 generation=";
const BADGE: &str = "[rt] PC99 retry badge=";
const PORT: &str = "[rt] PC99 IN 0x3ff denied GP at ";

fn check_recycle(boot: &str) -> Result<()> {
    let mut tail = boot;
    let survivor = "] pc99_survivor: vspace...";
    for key in [
        IPC_SEQUENCE[0],
        IPC_SEQUENCE[1],
        GENERATION,
        DENIALS[0],
        BADGE,
        DENIALS[1],
        RECLAIM,
    ] {
        ensure!(boot.matches(key).count() == 3, "wrong count for {key}");
    }
    for key in [
        survivor,
        PORT,
        IPC_SEQUENCE[2],
        IPC_SEQUENCE[3],
        IPC_SEQUENCE[4],
    ] {
        ensure!(boot.matches(key).count() == 1, "wrong count for {key}");
    }
    for g in 0..3 {
        tail = tail
            .split_once(IPC_SEQUENCE[0])
            .context("missing client")?
            .1;
        if g == 0 {
            tail = tail.split_once(survivor).context("missing survivor")?.1;
        }
        ensure!(
            reading(tail, GENERATION)? == g && reading(tail, BADGE)? == 0x6000 + g,
            "stale generation or badge"
        );
        let ticks = reading(tail, RECLAIM)?;
        ensure!((1..(1u64 << 32)).contains(&ticks), "late generation");
        for key in [GENERATION, IPC_SEQUENCE[1], DENIALS[0], BADGE, DENIALS[1]] {
            tail = tail.split_once(key).context("out of order reclamation")?.1;
        }
        if g == 2 {
            ensure!(reading(tail, PORT)? != 0, "missing I/O fault address");
            tail = tail.split_once(PORT).context("missing I/O denial")?.1;
        }
        tail = tail.split_once(RECLAIM).context("missing reclamation")?.1;
    }
    for key in &IPC_SEQUENCE[2..] {
        tail = tail
            .split_once(key)
            .context("missing completion after reclamation")?
            .1;
    }
    Ok(())
}

fn check_service(boot: &str, profile: PcMedia) -> Result<()> {
    ensure!(
        !boot.contains("service report rejected"),
        "rejected service report"
    );
    let mut tail = boot;
    if profile == PcMedia::Recycle {
        return check_recycle(boot);
    }
    ensure!(
        !boot.contains(GENERATION)
            && !boot.contains(RECLAIM)
            && !boot.contains(BADGE)
            && !boot.contains(PORT),
        "unexpected recreation"
    );
    let mut sequence = IPC_SEQUENCE.to_vec();
    if profile == PcMedia::Survive {
        sequence.splice(1..1, ["] pc99_survivor: vspace...", READY]);
        sequence.splice(
            4..4,
            [DENIALS[0], FIRST, DENIALS[1], REMAINING, TICKS, DONE],
        );
        let first = reading(boot, FIRST)?;
        let remaining = reading(boot, REMAINING)?;
        ensure!(
            first > 0
                && remaining > 0
                && first
                    .checked_add(remaining)
                    .is_some_and(|total| total > 1000),
            "missing budget exhaustion"
        );
        ensure!(
            (1..(1u64 << 32)).contains(&reading(boot, TICKS)?),
            "late survivor"
        );
    } else if profile == PcMedia::Revoke {
        sequence.splice(2..2, DENIALS);
    } else {
        ensure!(
            !DENIALS.iter().any(|line| boot.contains(line)),
            "unexpected denial profile"
        );
    }
    if profile != PcMedia::Survive {
        ensure!(
            !boot.contains("PC99 survivor") && !boot.contains("PC99 pressure"),
            "unexpected survivor"
        );
    }
    for marker in sequence {
        ensure!(
            boot.matches(marker).count() == 1,
            "missing or ambiguous {marker}"
        );
        tail = tail
            .split_once(marker)
            .context("out of order service witness")?
            .1;
    }
    Ok(())
}

fn check_root(boot: &str, denied: Option<&str>, profile: PcMedia) -> Result<()> {
    let ipc = profile != PcMedia::Foundation;
    if let Some(pd) = denied {
        ensure!(
            boot.contains(&format!(
                "[rt] pd {pd}: ELF digest MISMATCH against signed manifest; refusing boot"
            )) && !boot.contains("[rt] pd started ok")
                && !boot.contains("[rt] boot complete"),
            "tamper refusal missing or contradicted"
        );
    } else {
        ensure!(
            boot.contains("[rt] boot manifest OK: signature verified")
                && boot.matches("[rt] pd started ok").count()
                    == match profile {
                        PcMedia::Foundation => 5,
                        PcMedia::Survive => 7,
                        PcMedia::Recycle => 9,
                        _ => 6,
                    }
                && boot.contains("[rt] boot complete")
                && !boot.contains("[rt] FAULT")
                && boot.contains("[rt] parking on fault_ep"),
            "incomplete root boot"
        );
        for pd in [
            "nameserver",
            "log_drain",
            "block_pd",
            "entropy_pd",
            "fault_handler",
        ] {
            ensure!(boot.contains(&format!("] {pd}: vspace...")), "missing {pd}");
        }
        if ipc {
            check_service(boot, profile)?;
        }
    }
    Ok(())
}

fn marker(ppm: &[u8], width: usize, full_hd: bool) -> Result<bool> {
    let (header, w, h) = if full_hd {
        ("P6\n1920 1080\n255\n", 1920, 1080)
    } else {
        ("P6\n1024 768\n255\n", 1024, 768)
    };
    let pixels = ppm
        .strip_prefix(header.as_bytes())
        .context("unexpected QEMU scanout mode")?;
    ensure!(pixels.len() == w * h * 3, "invalid QMP dump length");
    Ok(pixels.chunks_exact(w * 3).take(16).all(|row| {
        row.chunks_exact(3).take(512).enumerate().all(|(x, rgb)| {
            rgb == if (x / width) % 2 == 0 {
                [0, 255, 0]
            } else {
                [255, 255, 255]
            }
        })
    }))
}

const KEY_PROMPT: &str = "8a12efc26dc65bad092a4ab3d84e73757fc67207fffe74d692d6a1564e2a72ea";
const KEY_REFUSAL: &str = "cef529c5f814eb693cb25c4636914195791e25ec72509798288812d04961d1c0";

struct Trial {
    profile: PcMedia,
    tap: bool,
    display_only: bool,
    cpu: &'static str,
}

fn trial(mode: &str) -> Result<Trial> {
    let profile = match mode {
        "desktop-refuse-usb" | "desktop-grant-usb" | "desktop-port" | "desktop-usb"
        | "desktop-optical" | "survive-port" | "survive-usb" | "survive-optical" => {
            PcMedia::Survive
        }
        "recycle-port" | "recycle-usb" | "recycle-optical" => PcMedia::Recycle,
        "revoke-port" | "revoke-usb" | "revoke-optical" => PcMedia::Revoke,
        "ipc-port" | "ipc-usb" | "ipc-optical" => PcMedia::Service,
        "amd-port" | "amd-usb" | "installed" | "optical" | "usb" | "headless"
        | "desktop-negative" | "negative" => PcMedia::Foundation,
        _ => bail!("unknown PC99 trial {mode}"),
    };
    let tap = mode.ends_with("-port");
    let display_only = mode.ends_with("-usb");
    let cpu = if mode.starts_with("desktop-") {
        "EPYC-Milan-v2"
    } else if tap || display_only {
        "EPYC-Rome-v2"
    } else {
        "max"
    };
    Ok(Trial {
        profile,
        tap,
        display_only,
        cpu,
    })
}

pub(super) fn boot(run: &Run, iso: &Path, mode: &str, denied: Option<&str>) -> Result<()> {
    let start = Instant::now();
    let (mut child, mut qmp, sockets) = launch(run, iso, mode, denied)?;
    if mode == "desktop-refuse-usb" {
        child.finish(8)?;
        return run.event(
            json!({"boot":mode,"shutdown":"firmware","elapsed_ms":start.elapsed().as_millis()}),
        );
    }
    if mode == "desktop-usb" {
        desktop::verify(run, &mut qmp, &mut child, sockets.path())?;
    } else {
        qmp.quit(&mut child)?;
    }
    let Trial {
        tap,
        display_only,
        cpu,
        ..
    } = trial(mode)?;
    if display_only {
        return run.event(json!({"boot":mode,"cpu":cpu,"uart":false,"debugcon":false, "elapsed_ms":start.elapsed().as_millis(),"shutdown":"QMP quit"}));
    }
    validate_serial(&run.dir.join(format!("{mode}.serial")), mode, denied)?;
    run.event(json!({"boot":mode,"cpu":cpu,"uart":!tap,"rejected_pd":denied,"elapsed_ms":start.elapsed().as_millis(),"shutdown":"QMP quit"}))
}

pub(super) fn launch(
    run: &Run,
    iso: &Path,
    mode: &str,
    denied: Option<&str>,
) -> Result<RunningBoard> {
    let sockets = private_dir().tempdir()?;
    let path = sockets.path().join("qmp");
    let serial = run.dir.join(format!("{mode}.serial"));
    let keys = matches!(mode, "desktop-refuse-usb" | "desktop-grant-usb");
    let full_hd = mode.starts_with("desktop-");
    let Trial {
        profile,
        tap,
        display_only,
        cpu,
    } = trial(mode)?;
    let ipc = profile != PcMedia::Foundation;
    let width = match profile {
        PcMedia::Revoke => 16,
        PcMedia::Survive => 8,
        PcMedia::Recycle => 4,
        PcMedia::Service => 32,
        PcMedia::Foundation => 64,
    };
    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.args([
        "-machine",
        if keys {
            "q35,accel=tcg,i8042=off"
        } else {
            "q35,accel=tcg"
        },
        "-cpu",
        cpu,
        "-m",
        if full_hd { "8G" } else { "2G" },
        "-display",
        "none",
        "-monitor",
        "none",
        "-no-reboot",
        "-nic",
        "none",
        "-serial",
    ]);
    if display_only {
        cmd.arg("none");
    } else if tap {
        // No 16550 or interrupt. Observe writes to the data register alone.
        // GRUB has no serial terminal in this mode.
        cmd.args(["none", "-chardev"])
            .arg(format!("file,id=tap,path={}", serial.display()))
            .args(["-device", "isa-debugcon,iobase=0x3f8,chardev=tap"]);
    } else {
        cmd.arg(format!("file:{}", serial.display()));
    }
    if full_hd {
        cmd.args([
            "-smp",
            "cpus=8,sockets=1,cores=4,threads=2",
            "-vga",
            "none",
            "-device",
            "VGA,xres=1920,yres=1080",
        ]);
    }
    if mode == "desktop-usb" {
        desktop::attach(&mut cmd, sockets.path())?;
    }
    if mode == "headless" {
        cmd.args(["-vga", "none"]);
    }
    cmd.arg("-qmp")
        .arg(format!("unix:{},server=on,wait=off", path.display()))
        .args([
            "-drive",
            "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
            "-drive",
            "if=pflash,format=raw,snapshot=on,file=/usr/share/OVMF/OVMF_VARS_4M.fd",
        ]);
    if mode == "installed" || tap {
        cmd.arg("-drive").arg(format!(
            "if=ide,format=raw,snapshot=on,file={}",
            iso.display()
        ));
    } else if mode == "usb" || display_only {
        cmd.args(["-device", "qemu-xhci", "-drive"])
            .arg(format!(
                "if=none,id=stick,format=raw,readonly=on,file={}",
                iso.display()
            ))
            .args([
                "-device",
                if full_hd {
                    "usb-storage,drive=stick,bootindex=3"
                } else {
                    "usb-storage,drive=stick,bootindex=1"
                },
            ]);
    } else {
        cmd.arg("-cdrom").arg(iso);
    }
    if keys {
        cmd.args(["-device", "usb-kbd"]);
    }
    let start = Instant::now();
    let mut child = run.launch(&mut cmd, mode)?;
    let mut qmp = Monitor::open(&path, &mut child)?;
    if display_only {
        let probe = sockets.path().join("probe.ppm");
        let mut armed = false;
        loop {
            ensure!(
                start.elapsed() < Duration::from_secs(120),
                "no display-only startup"
            );
            sleep(Duration::from_millis(250));
            qmp.call("screendump", json!({"filename":probe}))?;
            if keys {
                let hash = sha256_file(&probe)?;
                if hash == KEY_REFUSAL {
                    ensure!(
                        armed && mode == "desktop-refuse-usb",
                        "unexpected firmware refusal"
                    );
                    run.event(json!({"mode":mode,"refused":hash}))?;
                    return Ok((child, qmp, sockets));
                }
                if !armed && hash == KEY_PROMPT {
                    armed = true;
                    run.event(json!({"mode":mode,"armed":hash}))?;
                    let keys: &[&str] = if mode == "desktop-refuse-usb" {
                        &["f6"]
                    } else {
                        &["f10", "f6"]
                    };
                    for key in keys {
                        qmp.call(
                            "send-key",
                            json!({"keys":[{"type":"qcode","data":key}],"hold-time":80}),
                        )?;
                        sleep(Duration::from_millis(280));
                    }
                }
            }
            // Firmware changes resolution several times during startup.
            if marker(&fs::read(&probe)?, width, full_hd).unwrap_or(false) {
                ensure!(
                    !keys || (armed && mode == "desktop-grant-usb"),
                    "unexpected diagnostic startup"
                );
                run.event(json!({"first_marker_ms":start.elapsed().as_millis(),"mode":mode}))?;
                break;
            }
        }
        sleep(Duration::from_secs(if full_hd { 4 } else { 2 }));
    } else if ipc {
        loop {
            let log = fs::read_to_string(&serial)?;
            if log.contains("[rt] parking on fault_ep") || log.contains("service report rejected") {
                break;
            }
            ensure!(
                child.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(60),
                "no service diagnostic completion"
            );
            sleep(Duration::from_millis(100));
        }
        sleep(Duration::from_secs(2));
    } else if denied.is_some() {
        while !fs::read_to_string(&serial)?.contains("digest MISMATCH") {
            ensure!(
                child.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(120),
                "no digest refusal"
            );
            sleep(Duration::from_millis(200));
        }
        sleep(Duration::from_secs(2));
    } else {
        wait_for_x86_reduced_smoke(&serial, Duration::from_secs(120), &mut child.0)?;
    }
    if mode != "headless" {
        let path = run.dir.join(format!("{mode}.ppm"));
        qmp.call("screendump", json!({"filename":path}))?;
        let pixels = fs::read(&path)?;
        let visible = marker(&pixels, width, full_hd)?;
        if denied.is_some() {
            ensure!(
                !marker(&pixels, 32, full_hd)?
                    && !marker(&pixels, 16, full_hd)?
                    && !marker(&pixels, 8, full_hd)?
                    && !marker(&pixels, 4, full_hd)?,
                "service marker on refused image"
            );
        }
        run.event(json!({"scanout":mode,"marker":visible,"full_hd":full_hd,"ppm_sha256":sha256_file(&path)?}))?;
        ensure!(
            visible == denied.is_none(),
            "{mode} unexpected startup pattern"
        );
    }
    if display_only {
        return Ok((child, qmp, sockets));
    }
    validate_serial(&serial, mode, denied)?;
    Ok((child, qmp, sockets))
}

fn validate_serial(serial: &Path, mode: &str, denied: Option<&str>) -> Result<()> {
    let Trial { profile, tap, .. } = trial(mode)?;
    let text = fs::read_to_string(&serial)?;
    ensure!(
        text.contains("[rt] display marker written") == (mode != "headless" && denied.is_none()),
        "{mode} marker status mismatch"
    );
    if mode == "headless" {
        ensure!(
            text.contains("[rt] display marker unavailable"),
            "missing serial fallback"
        );
    }
    if tap || profile != PcMedia::Foundation {
        if !tap {
            ensure!(text.contains(FIRMWARE), "no GRUB menu execution");
        }
        ensure!(text.contains("[rt] root_task_main:"), "missing root entry");
        check_root(&text, None, profile)?;
    } else {
        check(&text, denied)?;
    }
    Ok(())
}

pub(super) fn exercise(run: &Run, profile: PcMedia) -> Result<Value> {
    build_profile(run, profile, false, false)
}

pub(super) fn admit(run: &Run, skip: bool) -> Result<Value> {
    build_profile(run, PcMedia::Survive, true, skip)
}

fn build_profile(run: &Run, profile: PcMedia, admit: bool, skip: bool) -> Result<Value> {
    let desktop = match std::env::var("AOS_PC99_DISPLAY") {
        Err(std::env::VarError::NotPresent) => false,
        Ok(mode) if mode == "1080p" && profile == PcMedia::Survive => true,
        _ => bail!("1080p requires PC99 survivor"),
    };
    let ipc = profile != PcMedia::Foundation;
    let recycle = profile == PcMedia::Recycle;
    let survive = recycle || profile == PcMedia::Survive;
    let revoke = survive || profile == PcMedia::Revoke;
    run.make(
        "build",
        &[
            "build",
            "TARGET_ARCH=x86_64",
            "GUEST_OS=none",
            "AGENTOS_REMAP_PATHS=1",
            "AGENTOS_PC99_MARKER=1",
            if skip {
                "PC99_ADMIT_SKIP=1"
            } else {
                "PC99_ADMIT_SKIP=0"
            },
            if admit {
                "PC99_ADMIT=1"
            } else {
                "PC99_ADMIT=0"
            },
            if ipc { "PC99_IPC=1" } else { "PC99_IPC=0" },
            if recycle {
                "PC99_RECYCLE=1"
            } else {
                "PC99_RECYCLE=0"
            },
            if survive {
                "PC99_SURVIVE=1"
            } else {
                "PC99_SURVIVE=0"
            },
            if revoke {
                "PC99_REVOKE=1"
            } else {
                "PC99_REVOKE=0"
            },
        ],
    )?;
    let stage = run.dir.join("stage");
    fs::create_dir_all(stage.join("boot/grub"))?;
    let kernel = sel4_sdk_path()?.join("board/x86_64_generic/release/elf/sel4_32.elf");
    let root = run.root.join("_build/x86_64_generic/root_task.elf");
    fs::copy(&kernel, stage.join("boot/sel4_32.elf"))?;
    let module = stage.join("boot/root_task.elf");
    let original = sha256_file(&root)?;
    if desktop {
        // Debug line tables change even when edits affect only Arm code.
        // Keep the full build for symbolization and pin the shipped bytes.
        run.step(
            "desktop-module",
            Command::new("llvm-objcopy")
                .arg("--strip-debug")
                .arg(&root)
                .arg(&module),
            30,
        )?;
        ensure!(sha256_file(&root)? == original, "developer ELF changed");
        run.event(json!({"desktop_debug_source":original}))?;
    } else {
        fs::copy(&root, &module)?;
    }
    let mut cfg = fs::read_to_string(run.root.join("boot/iso/boot/grub/grub.cfg"))?;
    if desktop {
        let original = "set gfxpayload=1024x768x32,auto";
        ensure!(
            cfg.matches(original).count() == 1,
            "unexpected display configuration"
        );
        cfg = cfg.replace(original, "set gfxpayload=1920x1080x32,1024x768x32,auto");
    }
    fs::write(stage.join("boot/grub/grub.cfg"), cfg)?;
    run.event(
        json!({"kernel":sha256_file(&kernel)?,"module":sha256_file(&module)?,
        "ovmf":sha256_file(Path::new("/usr/share/OVMF/OVMF_CODE_4M.fd"))?,
        "qemu":output(Command::new("qemu-system-x86_64").arg("--version"))?,
        "grub":output(Command::new("grub-mkstandalone").arg("--version"))?,
        "xorriso":output(Command::new("xorriso").arg("-version"))?}),
    )?;
    if admit {
        return admission::exercise(run, &install(run, &stage)?, skip);
    }
    let image = pack(run, &stage, "agentos-pc99")?;
    if survive {
        boot(
            run,
            &image,
            if desktop {
                "desktop-optical"
            } else if recycle {
                "recycle-optical"
            } else {
                "survive-optical"
            },
            None,
        )?;
    } else if revoke {
        boot(run, &image, "revoke-optical", None)?;
    } else if ipc {
        boot(run, &image, "ipc-optical", None)?;
    } else {
        boot(run, &image, "optical", None)?;
        boot(run, &image, "usb", None)?;
        boot(run, &image, "headless", None)?;
    }
    let disk = install(run, &stage)?;
    let hash = sha256_file(&disk)?;
    if survive {
        boot(
            run,
            &disk,
            if desktop {
                "desktop-port"
            } else if recycle {
                "recycle-port"
            } else {
                "survive-port"
            },
            None,
        )?;
        boot(
            run,
            &disk,
            if desktop {
                "desktop-usb"
            } else if recycle {
                "recycle-usb"
            } else {
                "survive-usb"
            },
            None,
        )?;
    } else if revoke {
        boot(run, &disk, "revoke-port", None)?;
        boot(run, &disk, "revoke-usb", None)?;
    } else if ipc {
        boot(run, &disk, "ipc-port", None)?;
        boot(run, &disk, "ipc-usb", None)?;
    } else {
        boot(run, &disk, "installed", None)?;
        boot(run, &disk, "amd-port", None)?;
        boot(run, &disk, "amd-usb", None)?;
    }
    if recycle {
        let elf = run.root.join("_build/x86_64_generic/pc99_survivor.elf");
        let disassembly = output(
            Command::new("objdump")
                .args(["-d", "--disassemble=pc99_in"])
                .arg(&elf),
        )?;
        let mut lines = disassembly.lines();
        let label = lines
            .find_map(|line| line.strip_suffix(" <pc99_in>:"))
            .context("no IN probe")?;
        let ip = u64::from_str_radix(label, 16)?;
        let mut insn = lines.next().context("no IN opcode")?.split_whitespace();
        ensure!(
            insn.next() == Some(format!("{ip:x}:").as_str()) && insn.next() == Some("ec"),
            "expected IN AL,DX"
        );
        for mode in ["recycle-optical", "recycle-port"] {
            let trace = fs::read_to_string(run.dir.join(format!("{mode}.serial")))?;
            ensure!(
                reading(&trace, PORT)? == ip,
                "unexpected I/O fault location"
            );
        }
        run.event(json!({"pc99_in":ip,"opcode":"ec","pd_sha256":sha256_file(&elf)?}))?;
    }
    ensure!(sha256_file(&disk)? == hash, "base disk changed during boot");
    fs::write(
        run.dir.join("SHA256SUMS"),
        format!(
            "{}  agentos-pc99.iso\n{hash}  agentos-pc99.raw\n",
            sha256_file(&image)?
        ),
    )?;
    // Never mutate build outputs, even on interruption.
    let copy = run.dir.join("_build").join(BOARD);
    fs::create_dir_all(&copy)?;
    fs::copy(&module, copy.join("root_task.elf"))?;
    let (pd, bad) = tamper_bundle_pd_byte(&run.dir, BOARD)?;
    fs::copy(&bad.0, stage.join("boot/root_task.elf"))?;
    let tampered = pack(run, &stage, "negative-do-not-deploy")?;
    fs::remove_dir_all(stage)?;
    boot(
        run,
        &tampered,
        if desktop {
            "desktop-negative"
        } else {
            "negative"
        },
        Some(&pd),
    )?;
    Ok(
        json!({"image":image,"sha256":sha256_file(&image)?,"disk":disk,"disk_sha256":hash,"service_ipc":ipc,"slot_and_write_denial":revoke,"survivor":survive,"recycle":recycle,"scope":"PC99 QEMU UEFI DVD, USB and GPT disk diagnostic","rejected_pd":pd}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_written_pc_disks() -> Result<()> {
        use std::io::Read;
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/jan01/keyboard-readback");
        let scratch = tempfile::tempdir()?;
        for profile in ["compact", "large"] {
            let dir = root.join(profile);
            let read = |name: &str| -> Result<Vec<u8>> {
                let mut bytes = Vec::new();
                flate2::read::GzDecoder::new(File::open(dir.join(name))?)
                    .take(7 << 20)
                    .read_to_end(&mut bytes)?;
                ensure!(bytes.len() < 7 << 20);
                Ok(bytes)
            };
            let serial = scratch.path().join(profile);
            fs::write(&serial, read("desktop-port.serial.gz")?)?;
            validate_serial(&serial, "desktop-port", None)?;
            for name in ["desktop-port.ppm.gz", "desktop-usb.ppm.gz"] {
                let mut pixels = read(name)?;
                ensure!(marker(&pixels, 8, true)?);
                // A single changed pixel inside the survivor pattern must fail.
                let first = pixels.len() - 1920 * 1080 * 3;
                pixels[first] ^= 1;
                ensure!(!marker(&pixels, 8, true)?);
            }
        }
        Ok(())
    }

    #[test]
    fn recycle_requires_three_distinct_ordered_generations() {
        let mut lines = Vec::new();
        for g in 0..3 {
            lines.push(IPC_SEQUENCE[0].to_owned());
            if g == 0 {
                lines.push("] pc99_survivor: vspace...".to_owned());
            }
            lines.extend([
                format!("{GENERATION}0x{g:016x}"),
                IPC_SEQUENCE[1].to_owned(),
                DENIALS[0].to_owned(),
                format!("{BADGE}0x{:016x}", 0x6000 + g),
                DENIALS[1].to_owned(),
            ]);
            if g == 2 {
                lines.push(format!("{PORT}0x00000000004001ef"));
            }
            lines.push(format!("{RECLAIM}0x0000000000000100"));
        }
        lines.extend(IPC_SEQUENCE[2..].iter().map(|s| s.to_string()));
        let log = lines.join("\n");
        let valid = |s: &str| check_service(s, PcMedia::Recycle).is_ok();
        assert!(valid(&log));
        assert!(check_service(&log, PcMedia::Survive).is_err());
        for i in 0..lines.len() {
            let mut missing = lines.clone();
            missing.remove(i);
            assert!(!valid(&missing.join("\n")));
            assert!(!valid(&format!("{log}\n{}", lines[i])));
            if i > 0 {
                let mut reversed = lines.clone();
                reversed.swap(i - 1, i);
                assert!(!valid(&reversed.join("\n")));
            }
        }
        for (from, to) in [
            ("6001", "6000"),
            ("0002", "0001"),
            ("0100", "0000"),
            ("0000000000000100", "0000000100000000"),
        ] {
            assert!(!valid(&log.replacen(from, to, 1)));
        }
    }

    #[test]
    fn service_witness_requires_one_ordered_completion() {
        let log = IPC_SEQUENCE.join("\n");
        assert!(check_service(&log, PcMedia::Service).is_ok());
        for marker in IPC_SEQUENCE {
            assert!(check_service(&log.replace(marker, ""), PcMedia::Service).is_err());
            assert!(check_service(&format!("{log}\n{marker}"), PcMedia::Service).is_err());
        }
        let mut reversed = IPC_SEQUENCE;
        reversed.swap(2, 3);
        assert!(check_service(&reversed.join("\n"), PcMedia::Service).is_err());
        assert!(check_service(
            &format!("{log}\n[rt] PC99 service report rejected"),
            PcMedia::Service
        )
        .is_err());
    }
    #[test]
    fn denial_profile_requires_both_witnesses_in_order() {
        let mut lines = IPC_SEQUENCE.to_vec();
        lines.splice(2..2, DENIALS);
        let log = lines.join("\n");
        assert!(check_service(&log, PcMedia::Revoke).is_ok());
        assert!(check_service(&log, PcMedia::Service).is_err());
        for line in DENIALS {
            assert!(check_service(&log.replace(line, ""), PcMedia::Revoke).is_err());
            assert!(check_service(&format!("{log}\n{line}"), PcMedia::Revoke).is_err());
        }
        lines.swap(2, 3);
        assert!(check_service(&lines.join("\n"), PcMedia::Revoke).is_err());
    }
    #[test]
    fn survivor_requires_two_intervals_and_bounded_response() {
        let mut lines = IPC_SEQUENCE.to_vec();
        lines.splice(1..1, ["] pc99_survivor: vspace...", READY]);
        lines.splice(
            4..4,
            [DENIALS[0], FIRST, DENIALS[1], REMAINING, TICKS, DONE],
        );
        let log = lines
            .join("\n")
            .replace("_us=", "_us=0x0000000000000200")
            .replace("ticks=", "ticks=0x0000000000002000");
        let valid = |s: &str| check_service(s, PcMedia::Survive).is_ok();
        assert!(valid(&log));
        assert!(check_service(&log, PcMedia::Revoke).is_err());
        for line in lines {
            assert!(!valid(&log.replace(line, "")));
            assert!(!valid(&format!("{log}\n{line}")));
        }
        for bad in ["0", "0000000000000000", "0000000100000000", "xyz"] {
            assert!(!valid(&log.replace("0000000000002000", bad)));
        }
        assert!(!valid(&log.replace("0200", "01f4")));
        assert!(!valid(
            &log.replace("0200", "ffff")
                .replace("000000000000ffff", "ffffffffffffffff")
        ));
        assert!(!valid(
            &log.replace(FIRST, "TEMP")
                .replace(REMAINING, FIRST)
                .replace("TEMP", REMAINING)
        ));
    }
    #[test]
    fn rejection_must_precede_any_domain() {
        let s = format!(
            "{FIRMWARE}\n[rt] pd x: ELF digest MISMATCH against signed manifest; refusing boot"
        );
        assert!(check(&s, Some("x")).is_ok());
        assert!(check(&s, Some("y")).is_err());
        assert!(check(&(s + "\n[rt] pd started ok"), Some("x")).is_err());
        assert!(check("[rt] boot complete", None).is_err());
    }
}

// Offline serial review only. The operator owns the console and power cycle.
pub(super) fn capture(run: &Run) -> Result<Value> {
    let asset = std::env::var("PC99_ASSET")
        .context("blocked: supply PC99_ASSET after authorized cold boot")?;
    let path =
        PathBuf::from(std::env::var_os("PC99_CAPTURE").context("blocked: missing PC99_CAPTURE")?);
    let stat = fs::metadata(&path)?;
    ensure!(
        !asset.trim().is_empty() && stat.is_file() && stat.len() < 16 * 1024 * 1024,
        "need asset and bounded serial file"
    );
    let data = fs::read(&path)?;
    let copy = run.dir.join("hardware.serial");
    fs::write(&copy, &data)?;
    let text = String::from_utf8_lossy(&data);
    ensure!(
        !text.contains("QEMU") && text.matches(FIRMWARE).count() == 1,
        "emulated or ambiguous capture"
    );
    let profile = service_media()?;
    let ipc = profile != PcMedia::Foundation;
    check_root(text.split_once(FIRMWARE).unwrap().1, None, profile)?;
    Ok(
        json!({"scope":"offline serial syntax only, asset and media require independent verification","asset":asset,"sha256":sha256_file(&copy)?,"service_ipc":ipc,"slot_and_write_denial":matches!(profile,PcMedia::Revoke|PcMedia::Survive),"survivor":profile==PcMedia::Survive}),
    )
}

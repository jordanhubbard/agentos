//! Removable UEFI installer qualification. All writable drives originate
//! here as private regular files. No external target selector.
use super::*;
mod monitor;
mod verify;

const KIT: &str = "ca6d753093d7ab9140d860bb247e343d145e6706e83cedabc41924281b22419c";
const TURNOVER_KIT: &str = "99c8fa4b211c39fa7dc3cd455a84b056d3a6bb30148d6fc2e15011fb0174dd48";
const AUDIT_KIT: &str = "5f600a2dd5ac6321869cd33bc728bbd08340c188f138de9ac50a222cd94c5f41";
const PRESSURE_KIT: &str = "c41ac2f44a0500533b8e76807a5730c9281905233ad661a18f2070279188c5b6";
pub(super) const ADMISSION_KIT: &str =
    "16d2f39f609ffb6289e8291f58bc52c82435f9369f1a5f526fdb6aae6522d27c";
// Reviewed v0.9.0 diagnostics only. This is the SHA256SUMS digest
// of one specific kit, including its provision receipt and GPT identity.
const RELEASE_KIT: &str = "063b4df74840c5a1fc9efc10ad1cf2e80420af86258d01728fbf9476ab1c133a";
// Private QEMU rehearsal of the compact survivor and unchanged Pi 5B
// disk. The manifest includes this specific pair's provision receipt.
pub(super) const COMPACT_KIT: &str =
    "18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0";
const HEADERS: &str = "b03f559d7c9f21d2bf5fb1bc6e84da1e98345abe49f062a80d81255e73f280f8";
struct Layout {
    pc: u64,
    pi: u64,
    pc_sha: String,
    pi_sha: String,
}

fn path(key: &str) -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os(key).with_context(|| format!("set {key}"))?)
            .canonicalize()?,
    )
}

fn pack(dir: &Path, board: &str, size: u64) -> Result<()> {
    let raw = dir.join(format!("{board}.raw"));
    capture(
        &dir.join(format!("agentos-{board}.raw.zst")),
        &raw,
        size,
        true,
    )?;
    let mut input = std::io::BufReader::new(File::open(raw)?);
    let mut out = File::create_new(dir.join(format!("{board}.bin")))?;
    // The PC image has a 64 MiB ESP and backup GPT. The Pi disk
    // contains a 95 MiB FAT. Keep the two ranges disjoint on small media.
    let head = size.min(96 * MIB);
    let tail = head.max((size - MIB) & !4095);
    for range in [0..head, tail..size] {
        input.seek(SeekFrom::Start(range.start))?;
        for offset in range.step_by(4096) {
            let mut block = [0u8; 4096];
            input.read_exact(&mut block[..(size - offset).min(4096) as usize])?;
            if block != [0; 4096] {
                out.write_all(&offset.to_le_bytes())?;
                out.write_all(&block)?;
            }
        }
    }
    Ok(())
}

fn build(run: &Run, dir: &Path, mode: Option<&Layout>) -> Result<PathBuf> {
    let source = dir.join("headers.tar.gz");
    let archive = path("GNU_EFI_SOURCE")?;
    snapshot(&archive, &source, 228876, HEADERS)?;
    run.step(
        "headers",
        Command::new("tar")
            .arg("-xzf")
            .arg(&source)
            .args(["--strip-components=1", "-C"])
            .arg(dir),
        30,
    )?;
    let asm = dir.join("payload.s");
    ensure!(
        !dir.to_string_lossy().contains(['"', '\\', '\n', ',']),
        "invalid staging path"
    );
    if let Some(layout) = mode {
        pack(dir, "pc99", layout.pc)?;
        pack(dir, "pi5b", layout.pi)?;
        let mut a = File::create_new(&asm)?;
        writeln!(a, ".section .rdata,\"dr\"")?;
        for (name, board) in [("pc", "pc99"), ("pi", "pi5b")] {
            writeln!(a,".balign 8\n.global {name}, {name}_end\n{name}:\n.incbin \"{}/{board}.bin\"\n{name}_end:",dir.display())?;
        }
    }
    compile(run, dir, mode, Program::Standard)
}

enum Program {
    Standard,
    Fault,
    Verify,
}

fn compile(run: &Run, dir: &Path, mode: Option<&Layout>, kind: Program) -> Result<PathBuf> {
    let asm = dir.join("payload.s");
    let pci_fault_test = matches!(kind, Program::Fault);
    let program = if matches!(kind, Program::Verify) {
        "verify"
    } else if mode.is_some() {
        "install"
    } else {
        "inventory"
    };
    let image = dir.join(if pci_fault_test {
        "private-pci-fault.img".into()
    } else {
        format!("{program}.img")
    });
    File::create_new(&image)?.set_len(64 * MIB)?;
    run.step(
        "installer-format",
        Command::new("mformat")
            .env("SOURCE_DATE_EPOCH", "1720396800")
            .env("TZ", "UTC")
            .arg("-i")
            .arg(&image)
            .args(["-F", "-N", "42424242", "::"]),
        30,
    )?;
    run.step(
        "installer-path",
        Command::new("mmd")
            .env("SOURCE_DATE_EPOCH", "1720396800")
            .env("TZ", "UTC")
            .arg("-i")
            .arg(&image)
            .args(["::EFI", "::EFI/BOOT"]),
        30,
    )?;
    for (arch, loader) in [("x86_64", "BOOTX64.EFI"), ("aarch64", "BOOTAA64.EFI")] {
        let target = format!("--target={arch}-windows-gnu");
        let object = dir.join(format!("{arch}.obj"));
        let data = dir.join(format!("{arch}-data.obj"));
        let efi = dir.join(loader);
        let inc = dir.join("inc");
        let mut cc = Command::new("clang");
        if pci_fault_test {
            cc.arg("-DAOS_PRIVATE_PCI_FAULT_TEST");
        }
        if let Some(layout) = mode {
            cc.arg(format!("-DPC_SIZE={}ULL", layout.pc))
                .arg(format!("-DPI_SIZE={}ULL", layout.pi))
                .arg(format!("-DPC_SHA=\"{}\"", layout.pc_sha))
                .arg(format!("-DPI_SHA=\"{}\"", layout.pi_sha));
        }
        cc.arg(&target)
            .args([
                "-ffreestanding",
                "-fshort-wchar",
                "-Wall",
                "-Werror",
                "-O2",
                "-I",
            ])
            .arg(&inc)
            .arg("-I")
            .arg(inc.join(arch));
        if arch == "x86_64" {
            cc.arg("-mno-red-zone");
        }
        run.step(
            &format!("{program}-{arch}"),
            cc.args(["-c", &format!("boards/installer/{program}.c"), "-o"])
                .arg(&object),
            60,
        )?;
        if mode.is_some() {
            run.step(
                &format!("data-{arch}"),
                Command::new("clang")
                    .arg(&target)
                    .arg("-c")
                    .arg(&asm)
                    .arg("-o")
                    .arg(&data),
                60,
            )?;
        }
        run.step(
            &format!("link-{arch}"),
            Command::new("lld-link")
                .args([
                    "/subsystem:efi_application",
                    "/entry:efi_main",
                    "/nodefaultlib",
                    "/timestamp:0",
                ])
                .arg(format!("/out:{}", efi.display()))
                .arg(&object)
                .args(mode.map(|_| &data)),
            60,
        )?;
        run.step(
            &format!("copy-{arch}"),
            Command::new("mcopy")
                .env("SOURCE_DATE_EPOCH", "1720396800")
                .env("TZ", "UTC")
                .arg("-i")
                .arg(&image)
                .arg(&efi)
                .arg("::EFI/BOOT/"),
            30,
        )?;
        run.event(json!({"loader":loader,"sha256":sha256_file(&efi)?}))?;
    }
    Ok(image)
}

// Return the number of successful guest flushes before the injected EIO.
fn flush_cut(name: &str) -> Option<u64> {
    match name {
        "flush-body" | "arm-flush-body" => Some(0),
        "flush-header" | "pc-flush-header" => Some(1),
        "read-final" => Some(2),
        _ => None,
    }
}

fn launch(
    run: &Run,
    image: &Path,
    arm: bool,
    name: &str,
    targets: &[&Path],
    want: &str,
) -> Result<()> {
    let (arch, board, cpu, fw, base) = if arm {
        ("aarch64", "virt", "cortex-a57", path("AAVMF_DIR")?, "AAVMF")
    } else {
        (
            "x86_64",
            "q35",
            "EPYC-Milan-v2",
            PathBuf::from("/usr/share/OVMF"),
            "OVMF",
        )
    };
    let mut q = Command::new(format!("qemu-system-{arch}"));
    #[cfg(target_os = "linux")]
    if arm {
        crate::arm_efi::select_poll_backend(&mut q);
    }
    q.args([
        "-machine",
        board,
        "-accel",
        "tcg",
        "-cpu",
        cpu,
        "-m",
        "1024",
        "-display",
        "none",
        "-monitor",
        "none",
        "-serial",
        if monitor::no_uart(name) {
            "none"
        } else {
            "stdio"
        },
        "-nic",
        "none",
        "-no-reboot",
    ]);
    for (kind, mode) in [("CODE", "readonly=on"), ("VARS", "snapshot=on")] {
        let file = fw.join(format!("{base}_{kind}{}.fd", if arm { "" } else { "_4M" }));
        ensure!(
            file.is_file() && !file.to_string_lossy().contains(','),
            "invalid firmware path"
        );
        q.arg("-drive").arg(format!(
            "if=pflash,format=raw,{mode},file={}",
            file.display()
        ));
    }
    q.arg("-drive")
        .arg(format!(
            "if=none,id=boot,format=raw,readonly=on,file={}",
            image.display()
        ))
        .args([
            "-device",
            "qemu-xhci,id=xhci",
            "-device",
            "usb-storage,bus=xhci.0,drive=boot,bootindex=1",
        ]);
    let inventory = name.starts_with("inventory-");
    let adapter = image.with_file_name("adapter.raw");
    if name == "inventory-usb" {
        q.arg("-chardev")
            .arg(format!("file,id=usbconsole,path={}", adapter.display()))
            .args([
                "-device",
                "usb-serial,id=adapter,bus=xhci.0,chardev=usbconsole,always-plugged=on",
            ]);
    }
    let usb = inventory
        || name.starts_with("verify-")
        || name.starts_with("write-") && name != "write-virtio"
        || matches!(name, "absent" | "stale" | "size" | "ambiguous" | "occupied");
    let with_sentinels = usb && !arm && (inventory || name.starts_with("write-"));
    let parent = image.parent().context("missing disk directory")?;
    if with_sentinels {
        for (id, device) in [
            ("sata", "ide-hd,bus=ide.0,drive=sata,bootindex=4"),
            ("nvme", "nvme,drive=nvme,serial=LABONLY,bootindex=5"),
        ] {
            let file = parent.join(format!("{name}-{id}"));
            fresh(&file, "", 64 * MIB)?;
            q.arg("-drive")
                .arg(format!(
                    "if=none,id={id},format=raw,file={}",
                    file.display()
                ))
                .args(["-device", device]);
        }
    }
    for (i, file) in targets.iter().enumerate() {
        ensure!(
            file.symlink_metadata()?.is_file() && file.parent() == image.parent(),
            "private drives only"
        );
        let mut source = file.display().to_string();
        if let Some(before) = flush_cut(name) {
            // Only arm on the first write. A firmware probe before that
            // cannot consume the injected error. The last case faults the read after both flushes.
            let state = 2 + before;
            let (event, op) = if before == 2 {
                ("read_aio", "read")
            } else {
                ("flush_to_disk", "flush")
            };
            let rule = file.with_extension("rules");
            fs::write(
                &rule,
                format!(
                    r#"[set-state]
event = "write_aio"
state = "1"
new_state = "2"
[set-state]
event = "flush_to_disk"
state = "2"
new_state = "3"
[set-state]
event = "flush_to_disk"
state = "3"
new_state = "4"
[inject-error]
event = "{event}"
state = "{state}"
iotype = "{op}"
once = "on"
errno = "5"
immediately = "on"
"#
                ),
            )?;
            source = format!("blkdebug:{}:{source}", rule.display());
        }
        if matches!(name, "cut" | "cut-read" | "cut-gap") {
            let rule = file.with_extension("rules");
            // Arm after body writes. Restrict the operation explicitly
            // because enrollment is reread before the final write.
            let op = if name == "cut" { "write" } else { "read" };
            // LBA 128 is in the zero gap between the GPT and ESP.
            let sector = if name == "cut-gap" { 128 } else { 0 };
            fs::write(&rule,format!("[inject-error]\nevent = \"write_aio\"\nsector = \"{sector}\"\niotype = \"{op}\"\nerrno = \"5\"\nimmediately = \"on\"\n"))?;
            source = format!("blkdebug:{}:{source}", rule.display());
        }
        let mode = if name == "readonly" { "on" } else { "off" };
        q.arg("-drive")
            .arg(format!(
                "if=none,id=t{i},format=raw,readonly={mode},file={source}"
            ))
            .arg("-device")
            .arg(format!(
                "{},drive=t{i},bootindex={}",
                match name {
                    "deny-sata" | "deny-screen" | "verify-sata" => "ide-hd,bus=ide.0",
                    "deny-nvme" => "nvme,serial=LABONLY",
                    _ if usb => "usb-storage,bus=xhci.0",
                    _ => "virtio-blk-pci",
                },
                i + 2
            ));
    }
    monitor::observe(run, &mut q, name, parent, targets.len(), with_sentinels)?;
    if with_sentinels {
        for id in ["sata", "nvme"] {
            let file = parent.join(format!("{name}-{id}"));
            let mut drive = File::open(&file)?;
            ensure!(drive.metadata()?.len() == 64 * MIB, "{id} size changed");
            let mut data = vec![0; MIB as usize];
            for _ in 0..64 {
                drive.read_exact(&mut data)?;
                ensure!(data.iter().all(|&x| x == 0), "{id} contents changed");
            }
            run.event(json!({"unchanged":id,"case":name,"bytes":64*MIB}))?;
        }
    }
    let log = fs::read(run.dir.join(format!("{name}.log")))?;
    let log = String::from_utf8_lossy(&log);
    if monitor::no_uart(name) {
        if name == "inventory-usb" {
            let bytes = adapter.symlink_metadata()?;
            ensure!(
                bytes.is_file() && bytes.len() == 0,
                "unexpected USB serial data"
            );
            run.event(json!({"case":name,"usb_serial_bytes":bytes.len()}))?;
        }
        ensure!(!log.contains("AOS "), "unexpected serial output");
        return Ok(());
    }
    if name.starts_with("verify-") {
        ensure!(
            log.contains(" disk matches") == want.ends_with(" disk matches"),
            "unexpected verification status"
        );
    }
    if inventory {
        let mode = console_mode(&log)?;
        run.event(json!({"case":name,"serial_handles":1,"transport":"other","text_columns":mode.0,"text_rows":mode.1}))?;
        ensure!(
            log.contains("USB bytes=101187072 block=512"),
            "missing USB target"
        );
        if !arm {
            ensure!(
                log.contains("SATA bytes=67108864 block=512")
                    && log.contains("NVMe bytes=67108864 block=512"),
                "missing internal geometry"
            );
        }
    }
    ensure!(
        log.contains("AOS flushed body verified")
            == (want.ends_with(" readback passed - persistence unverified")
                || matches!(name, "cut" | "cut-read")
                || flush_cut(name).is_some_and(|n| n > 0))
            && log.contains(want)
            && !log.contains(" committed")
            && log.contains(" readback passed")
                == want.ends_with(" readback passed - persistence unverified"),
        "missing {want} in {name}"
    );
    run.event(json!({"firmware":base,"case":name,"observed":want}))
}

fn fresh(file: &Path, tag: &str, size: u64) -> Result<()> {
    let mut disk = File::create_new(file)?;
    disk.set_len(size)?;
    disk.write_all(tag.as_bytes())?;
    disk.sync_all()?;
    Ok(())
}

fn faults(run: &Run, dir: &Path, release: &Path, fixture: &Path, layout: &Layout) -> Result<()> {
    let pc = format!("agentOS blank v1 pc99 {}", layout.pc_sha);
    let pi = format!("agentOS blank v1 pi5b {}", layout.pi_sha);
    let stale = format!("agentOS blank v1 pc99 {}", layout.pi_sha);
    for (name, tag, size, reason) in [
        ("deny-sata", pc.as_str(), layout.pc, "AOS transport refused"),
        ("deny-nvme", &pc, layout.pc, "AOS transport refused"),
        ("deny-virtio", &pc, layout.pc, "AOS transport refused"),
        ("deny-arm-virtio", &pi, layout.pi, "AOS transport refused"),
        ("flush-body", pc.as_str(), layout.pc, "AOS flush failed"),
        (
            "flush-header",
            &pi,
            layout.pi,
            "AOS header flush failed - disk uncertain",
        ),
        ("arm-flush-body", &pi, layout.pi, "AOS flush failed"),
        (
            "pc-flush-header",
            &pc,
            layout.pc,
            "AOS header flush failed - disk uncertain",
        ),
        (
            "read-final",
            &pc,
            layout.pc,
            "AOS final header mismatch - disk uncertain",
        ),
        ("absent", "", layout.pc, "AOS no enrollment"),
        ("stale", &stale, layout.pc, "AOS no enrollment"),
        ("size", &pc, layout.pc - 512, "AOS geometry refused"),
        ("readonly", &pc, layout.pc, "AOS read-only target"),
        ("ambiguous", &pi, layout.pi, "AOS ambiguous target"),
        ("occupied", &pc, layout.pc, "AOS nonempty target"),
        ("cut-gap", &pc, layout.pc, "AOS body verification failed"),
        ("cut-read", &pc, layout.pc, "AOS enrollment changed"),
        ("cut", &pc, layout.pc, "AOS header failed"),
    ] {
        let target = dir.join(name);
        let check = dir.join(format!("{name}.original"));
        for file in [&target, &check] {
            fresh(file, tag, size)?;
            if name == "occupied" {
                let mut f = File::options().write(true).open(file)?;
                f.seek(SeekFrom::Start(10 * MIB))?;
                f.write_all(&[1])?;
            }
        }
        let mut targets = vec![target.as_path()];
        let other = dir.join("other");
        if name == "ambiguous" {
            fresh(&other, &pi, layout.pi)?;
            targets.push(&other);
        }
        let arm = matches!(
            name,
            "ambiguous" | "flush-header" | "arm-flush-body" | "deny-arm-virtio"
        );
        let image = if flush_cut(name).is_some()
            || matches!(name, "cut" | "cut-read" | "cut-gap" | "readonly")
        {
            fixture
        } else {
            release
        };
        launch(run, image, arm, name, &targets, reason)?;
        if matches!(name, "cut" | "cut-read" | "cut-gap") || flush_cut(name).is_some() {
            let mut first = [0; 4096];
            File::open(&target)?.read_exact(&mut first)?;
            let mut original = [0; 4096];
            File::open(&check)?.read_exact(&mut original)?;
            if flush_cut(name).is_some_and(|n| n > 0) {
                let visible = disk_hash(run, &target, name)?;
                let pin = if arm { &layout.pi_sha } else { &layout.pc_sha };
                ensure!(
                    first != original && visible == *pin,
                    "missing visible unconfirmed header"
                );
                run.event(json!({"case":name,"visible_sha256":visible,"commit_confirmed":false}))?;
            } else {
                ensure!(first == original, "cut committed header");
                run.event(json!({"case":name,"enrollment_intact":true}))?;
            }
            run.step(
                &format!("{name}-copy"),
                Command::new("cp")
                    .arg("--sparse=always")
                    .arg(&target)
                    .arg(&check),
                90,
            )?;
            launch(
                run,
                image,
                arm,
                &format!("retry-{name}"),
                &targets,
                if flush_cut(name).is_some_and(|n| n > 0) {
                    "AOS no enrollment"
                } else {
                    "AOS nonempty target"
                },
            )?;
        }
        for (i, disk) in targets.iter().enumerate() {
            run.step(
                &format!("unchanged-{name}-{i}"),
                Command::new("qemu-img")
                    .args(["compare", "-f", "raw", "-F", "raw"])
                    .arg(&check)
                    .arg(disk),
                90,
            )?;
        }
    }
    Ok(())
}

pub(super) fn test(
    run: &Run,
    dir: &Path,
    receipt: &Value,
    digest: &str,
    verify_only: bool,
) -> Result<Value> {
    ensure!(
        matches!(
            digest,
            KIT | TURNOVER_KIT
                | AUDIT_KIT
                | PRESSURE_KIT
                | ADMISSION_KIT
                | RELEASE_KIT
                | COMPACT_KIT
        ),
        "installer requires a reviewed diagnostic kit manifest"
    );
    if verify_only {
        ensure!(
            matches!(
                digest,
                PRESSURE_KIT | ADMISSION_KIT | RELEASE_KIT | COMPACT_KIT
            ),
            "verifier requires reviewed desktop kit"
        );
        return verify::check(run, dir, receipt);
    }
    qualify(run, dir, receipt)
}

pub(super) fn sized(run: &Run, input: &Path) -> Result<Value> {
    ensure!(
        service_media()? == PcMedia::Survive,
        "expected survivor media"
    );
    let provision = run.child("source")?;
    let pair = provision_pair(&provision, input)?;
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    copy_reader(&input.join("arm/virtboot.bin"), &dir.join("virtboot.bin"))?;
    for board in ["pc99", "pi5b"] {
        let name = format!("agentos-{board}.raw.zst");
        snapshot(
            &provision.dir.join("boot-disks").join(&name),
            &dir.join(name),
            pair[board]["archive_bytes"]
                .as_u64()
                .context("missing archive size")?,
            pair[board]["archive_sha256"]
                .as_str()
                .context("missing archive hash")?,
        )?;
    }
    qualify(
        run,
        dir,
        &json!({"schema":1,"suite":"provision","passed":true,"error":null,"evidence":pair}),
    )
}

fn qualify(run: &Run, dir: &Path, receipt: &Value) -> Result<Value> {
    let (pc, pc_sha) = provision_record(receipt, "pc99")?;
    let (pi, pi_sha) = provision_record(receipt, "pi5b")?;
    ensure!(
        receipt["evidence"]["pc99"]["fat_sha256"]
            .as_str()
            .is_some_and(desktop_fat),
        "expected desktop FAT"
    );
    let layout = Layout {
        pc,
        pc_sha,
        pi,
        pi_sha,
    };
    let private = run.child("pci-fixture")?;
    let image = build(run, dir, Some(&layout))?;
    let fixture = compile(&private, dir, Some(&layout), Program::Fault)?;
    run.event(
        json!({"usb_writer":sha256_file(&image)?,"private_pci_fixture":sha256_file(&fixture)?}),
    )?;
    for name in ["deny-screen", "write-screen"] {
        let file = dir.join(name);
        let tag = format!("agentOS blank v1 pc99 {}", layout.pc_sha);
        fresh(&file, &tag, pc)?;
        let before = disk_hash(run, &file, name)?;
        launch(run, &image, false, name, &[&file], "")?;
        let expected = if name == "deny-screen" {
            &before
        } else {
            &layout.pc_sha
        };
        let after = disk_hash(run, &file, &format!("{name}-after"))?;
        ensure!(after == *expected, "unexpected disk after {name}");
        run.event(json!({"case":name,"final_sha256":after}))?;
    }
    faults(run, dir, &image, &fixture, &layout)?;
    let mut proof = json!({"physical_write":false,"physical_boot_tested":false,"cluster_installer":false,"power_loss_durability_verified":false});
    for (label, board, bytes, arm) in [
        ("pc99", "pc99", pc, false),
        ("pi5b-usb", "pi5b", pi, false),
        ("pi5b", "pi5b", pi, true),
        ("virtio", "pi5b", pi, true),
    ] {
        let file = dir.join(format!("installed-{label}"));
        let (size, pin) = provision_record(receipt, board)?;
        fresh(&file, &format!("agentOS blank v1 {board} {pin}"), bytes)?;
        launch(
            run,
            if label == "virtio" { &fixture } else { &image },
            arm,
            &format!("write-{label}"),
            &[&file],
            &format!("AOS {board} readback passed - persistence unverified"),
        )?;
        let hash = disk_hash(run, &file, label)?;
        ensure!(size == bytes && hash == pin, "installed disk mismatch");
        if label != board {
            proof[label] = json!({"bytes":bytes,"sha256":hash});
            continue;
        }
        let (id, fat) = inspect_disk(run, &file, board == "pc99", bytes)?;
        ensure!(
            receipt["evidence"][board]["fat_sha256"] == fat,
            "partition mismatch"
        );
        proof[board] = json!({"bytes":bytes,"sha256":hash,"id":id,"fat_sha256":fat});
        if board == "pc99" {
            exercise_pc(run, &file, &fat)?;
        } else {
            pi_readback(run, &dir.join("virtboot.bin"), &file, &fat)?;
        }
    }
    let out = run.dir.join("install.img");
    let hash = sha256_file(&image)?;
    snapshot(&image, &out, 64 * MIB, &hash)?;
    proof["installer_sha256"] = json!(hash);
    Ok(proof)
}

pub(super) fn inventory(run: &Run) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let image = build(run, dir, None)?;
    for name in [
        "inventory-usb",
        "inventory-screen",
        "inventory-pc",
        "inventory-arm",
    ] {
        let target = dir.join(name);
        fresh(&target, "inventory sentinel", 101187072)?;
        launch(
            run,
            &image,
            name == "inventory-arm",
            name,
            &[&target],
            "AOS inventory complete",
        )?;
        let original = dir.join(format!("{name}.original"));
        fresh(&original, "inventory sentinel", 101187072)?;
        run.step(
            &format!("compare-{name}"),
            Command::new("qemu-img")
                .args(["compare", "-f", "raw", "-F", "raw"])
                .arg(&original)
                .arg(&target),
            60,
        )?;
    }
    let hash = sha256_file(&image)?;
    snapshot(&image, &run.dir.join("inventory.img"), 64 * MIB, &hash)?;
    Ok(
        json!({"inventory_sha256":hash,"display_match":true,"physical_boot_tested":false,"physical_write":false}),
    )
}

// Require the complete report on the actual UART. Firmware may prepend
// console escape sequences to the title. Do not accept unrelated fragments.
fn console_mode(log: &str) -> Result<(u32, u32)> {
    let mut reports = log.split("agentOS firmware disk inventory (no writes)");
    reports.next();
    let mut lines = reports.next().context("missing inventory title")?.lines();
    ensure!(
        reports.next().is_none()
            && lines.next() == Some("")
            && lines.next() == Some("Firmware Serial I/O handles=1 other"),
        "unexpected serial inventory"
    );
    let (cols, rows) = lines
        .next()
        .and_then(|s| s.strip_prefix("Console text="))
        .and_then(|s| s.strip_suffix("  Check serial output separately."))
        .and_then(|s| s.split_once('x'))
        .context("missing console mode")?;
    let mode = (cols.parse::<u32>()?, rows.parse::<u32>()?);
    ensure!(
        mode.0 > 0 && mode.1 > 0 && lines.any(|s| s == "AOS inventory complete"),
        "incomplete console inventory"
    );
    Ok(mode)
}

#[test]
fn inventory_requires_console_witness() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/efi-console");
    for case in ["pc", "arm", "screen", "usb"] {
        let raw = fs::read(base.join(format!("inventory-{case}.log.gz")))?;
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(raw.as_slice()).read_to_end(&mut bytes)?;
        let log = String::from_utf8_lossy(&bytes);
        if matches!(case, "screen" | "usb") {
            ensure!(console_mode(&log).is_err());
            continue;
        }
        let (cols, rows) = console_mode(&log)?;
        let text = format!("Console text={cols}x{rows}");
        for (field, replacement) in [
            ("handles=1 other", "handles=0"),
            ("handles=1 other", "handles=1 USB"),
            ("handles=1 other", "handles=unknown"),
            (text.as_str(), "Console text=0x56"),
            (text.as_str(), "Console text=240x0"),
            (text.as_str(), "Console text=unknown"),
            ("AOS inventory complete", "AOS inventory aborted"),
        ] {
            let changed = log.replace(field, replacement);
            ensure!(
                changed != log && console_mode(&changed).is_err(),
                "{case} accepted {replacement}"
            );
        }
        ensure!(console_mode(&format!("{log}{log}")).is_err());
    }
    Ok(())
}

//! Fixed desktop release and QEMU virt companion. Never open a block device.
use super::*;

const ARM: &str = "c44f68ae35fd9ade546c764b63047560846414b7b677788fe56efb52ec2b84b9";
const BIOS: &str = "32e8c3860a76803ce4ae69c3be5ab864eb7189887b269401512505d5e635ae33";

// Reviewed NBWfvm / zpq2Mm releases. The kit cannot select its own
// digest, paths or profile. Never run its Make recipe.
const MANAGED_LOADER: &str = "7a1f6df3dedb6b15f74cd4906ed605b32ac99e0d96b9cf25ba02c21fee18d42c";
const MANAGED_IMAGE: &str = "a8c02fe51bd3c168a26623bedf5c62997bf6c92e175bf77a99874d38cd393ae0";

pub(in super::super) fn archive() -> Result<Option<PathBuf>> {
    let selected = std::env::var_os("ARMVIRT_BOOT_DIR").map(PathBuf::from);
    if let Some(dir) = &selected {
        ensure!(
            std::env::var_os("PC99_INSTALLED").is_some(),
            "ARM archive requires installed PC disk"
        );
        ensure!(
            dir.symlink_metadata()?.is_dir(),
            "expected ARM archive directory"
        );
    }
    Ok(selected)
}

pub(in super::super) fn managed_pins() -> [String; 2] {
    [MANAGED_LOADER.into(), MANAGED_IMAGE.into()]
}

fn replay(run: &Run, src: &Path, dir: &Path, managed: bool) -> Result<()> {
    let release = if managed {
        [
            (
                "armvirt.bin",
                1055792,
                "9339af421424e45372277b0e5c62ab44dd814a13f0a0c1e63fd6185382150df2",
            ),
            (
                "armvirt.raw",
                96 * MIB,
                "a4857451f9a2f4a4fe61c6d95b5db5611b18eb924df77694da0c38346bdb642a",
            ),
            (
                "armvirt.config",
                44790,
                "13924a11d9189a68ec74dc365f571101ddc63763c81c7146b0ede334370fd32f",
            ),
            ("loader.elf", 89456, MANAGED_LOADER),
            ("agentos.img", 81453520, MANAGED_IMAGE),
        ]
    } else {
        [
            ("armvirt.bin", 1058808, BIOS),
            ("armvirt.raw", 96 * MIB, ARM),
            (
                "armvirt.config",
                44777,
                "e2d5583deae1266e2f2da7deb597a783f54fbe0b4d0bbe411db9be7f7a10321e",
            ),
            (
                "loader.elf",
                88960,
                "31c2f873a748ef6cc2937867191c9afc8ecc832fbe0c59c1d2aa5b30d3afde09",
            ),
            (
                "agentos.img",
                7281944,
                "0ca9e54050190c6075ea4e3eb70eca87149f1324073a1f380383d065d94b69e3",
            ),
        ]
    };
    for (name, len, pin) in release {
        snapshot(&src.join(name), &dir.join(name), len, pin)
            .with_context(|| format!("invalid archive member {name}"))?;
    }
    fs::copy(dir.join("armvirt.config"), run.dir.join("armvirt.config"))?;
    run.event(json!({"verified_arm_archive":if managed {"NBWfvm"}else{"zpq2Mm"}}))
}

pub(in super::super) struct Disks {
    pub(in super::super) stage: tempfile::TempDir,
    pin: String,
    arm: String,
    bios: String,
}

impl Disks {
    pub(in super::super) fn check(&self, run: &Run) -> Result<()> {
        self.verify(run, "after-restart")
    }

    pub(in super::super) fn verify(&self, run: &Run, stage: &str) -> Result<()> {
        let dir = self.stage.path();
        ensure!(
            disk_hash(run, &dir.join("pc99.raw"), stage)? == self.pin,
            "installed desktop digest mismatch"
        );
        ensure!(
            sha256_file(&dir.join("armvirt.bin"))? == self.bios
                && sha256_file(&dir.join("armvirt.raw"))? == self.arm,
            "ARM disk or firmware changed"
        );
        run.event(json!({"stage":stage,"pc99":self.pin,"armvirt":self.arm,"uboot":self.bios}))
    }
}

pub(in super::super) fn prepare(
    run: &Run,
    pair: Option<&Path>,
    pc: &Path,
    managed: Option<&[String; 2]>,
) -> Result<Disks> {
    ensure!(
        service_media()? == PcMedia::Survive
            && std::env::var("AOS_PC99_DISPLAY").as_deref() == Ok("1080p"),
        "expected desktop survivor"
    );
    let stage = private_dir().tempdir()?;
    let dir = stage.path();
    let archive = archive()?;
    if let Some(src) = &archive {
        replay(run, src, dir, managed.is_some())?;
    }
    let disk = dir.join("pc99.raw");
    let pin = if std::env::var_os("AOS_INSTALLED_COMPACT").is_some() {
        let pin = kit::compact_pc(pc, &disk)?;
        run.event(json!({"compact_manifest":efi::COMPACT_KIT,"pc99":pin}))?;
        pin
    } else {
        let pin = std::env::var("PC99_INSTALLED_SHA256")
            .context("set PC99_INSTALLED_SHA256 from trusted build receipt")?;
        ensure!(
            pin.len() == 64
                && pin
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
            "invalid desktop pin"
        );
        capture(pc, &disk, 8_000_000_000, false)?;
        pin
    };
    ensure!(
        disk_hash(run, &disk, "input")? == pin,
        "installed desktop digest mismatch"
    );
    inspect_disk(run, &disk, true, 8_000_000_000)?;
    if archive.is_none() {
        build_arm(run, dir, pair, managed)?;
    }
    finish(run, stage, pin, managed.is_some())
}

fn build_arm(
    run: &Run,
    dir: &Path,
    pair: Option<&Path>,
    managed: Option<&[String; 2]>,
) -> Result<()> {
    let sources = PathBuf::from(std::env::var_os("ARM_INPUTS").context("set ARM_INPUTS")?);
    snapshot(
        &sources.join("boot.tar.gz"),
        &dir.join("boot.tar.gz"),
        34684157,
        "b7f6137acc89e4a939075600de3a04cc3a8602fa936194c27bd9a14005bc61fd",
    )?;
    let mut make = Command::new("make");
    make.arg("-C")
        .arg(dir)
        .arg("-f")
        .arg(run.root.join("boards/qemu-aarch64/native.mk"));
    if let Some([loader, image]) = managed {
        let src = run.root.join("_build/qemu_virt_aarch64");
        // Link layout can vary across local builds. Bind the firmware to
        // the private bytes, keeping both reads inside disjoint RAM ranges.
        for (file, tag, limit, digest) in [
            ("agentos.img", "i", 88 * MIB, image),
            ("loader.elf", "l", MIB, loader),
        ] {
            let path = src.join(file);
            let bytes = path.symlink_metadata()?.len();
            ensure!((1..=limit).contains(&bytes), "invalid managed {file} size");
            snapshot(&path, &dir.join(file), bytes, digest)?;
            make.arg(format!("managed_{tag}size={bytes:x}"))
                .arg(format!("managed_{tag}max={:x}", bytes + 1));
            run.event(json!({"managed_file":file,"bytes":bytes,"sha256":digest}))?;
        }
        make.arg("managed=1")
            .arg(format!("managed_image={image}"))
            .arg(format!("managed_loader={loader}"));
    } else {
        let pair = pair.context("set PAIR_INPUT")?;
        cluster_arm(&pair.join("arm/agentos.img"), &dir.join("agentos.img"))?;
        snapshot(
            &pair.join("arm/loader.elf"),
            &dir.join("loader.elf"),
            88960,
            "31c2f873a748ef6cc2937867191c9afc8ecc832fbe0c59c1d2aa5b30d3afde09",
        )?;
    }
    run.step("build-armvirt", &mut make, 600)?;
    fs::copy(dir.join("virtboot/.config"), run.dir.join("armvirt.config"))?;
    Ok(())
}

fn finish(run: &Run, stage: tempfile::TempDir, pin: String, managed: bool) -> Result<Disks> {
    let dir = stage.path();
    let len = dir.join("armvirt.bin").symlink_metadata()?.len();
    ensure!((1..=4 * MIB).contains(&len), "firmware size");
    let bios = copy_source(&dir.join("armvirt.bin"), &run.dir.join("armvirt.bin"), len)?;
    let arm = copy_source(
        &dir.join("armvirt.raw"),
        &run.dir.join("armvirt.raw"),
        96 * MIB,
    )?;
    ensure!(
        managed || (bios == BIOS && arm == ARM),
        "unexpected companion build"
    );
    run.event(json!({"stage":"prepared","pc99":pin,"armvirt":arm,"uboot":bios,"managed":managed}))?;
    for (target, source) in [("native.img", "agentos.img"), ("loader.elf", "loader.elf")] {
        for (fault, reason) in [
            ("missing", "AOS load refused"),
            ("changed", "AOS hash refused"),
            ("extended", "AOS size refused"),
        ] {
            let name = format!("{}-{fault}", target.split('.').next().unwrap());
            let bad = private_dir().tempdir()?;
            let raw = bad.path().join("armvirt.raw");
            fs::copy(dir.join("armvirt.raw"), &raw)?;
            fs::copy(dir.join("armvirt.bin"), bad.path().join("armvirt.bin"))?;
            let mut edit = Command::new(if fault == "missing" { "mdel" } else { "mcopy" });
            edit.arg("-i").arg(format!("{}@@1048576", raw.display()));
            if fault != "missing" {
                let mut data = fs::read(dir.join(source))?;
                if fault == "changed" {
                    data[0] ^= 1;
                } else {
                    data.push(1);
                }
                let path = bad.path().join("bad");
                fs::write(&path, data)?;
                edit.arg("-o").arg(path);
            }
            run.step(
                &format!("inject-{name}"),
                edit.arg(format!("::{target}")),
                30,
            )?;
            let (mut child, mut monitor, _sockets) = arm::launch(
                run,
                &name,
                None,
                false,
                false,
                None,
                Some((bad.path(), Some(reason))),
            )?;
            monitor.quit(&mut child)?;
            run.event(json!({"rejected":name,"reason":reason,"shutdown":"QMP quit"}))?;
        }
    }
    Ok(Disks {
        stage,
        pin,
        arm,
        bios,
    })
}

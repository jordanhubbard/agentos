//! Portable, local-only diagnostic disks. No paths in transported metadata
//! are interpreted. The manifest detects copy errors. It cannot authenticate a sender.
use super::*;
use sha2::{Digest, Sha256};

const FILES: [&str; 4] = [
    "agentos-pc99.raw.zst",
    "agentos-pi5b.raw.zst",
    "provision.json",
    "virtboot.bin",
];

fn manifest(dir: &Path) -> Result<String> {
    let mut text = String::new();
    for file in FILES {
        text.push_str(&format!("{}  {file}\n", sha256_file(&dir.join(file))?));
    }
    Ok(text)
}

fn small(path: &Path) -> Result<Vec<u8>> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "expected regular kit metadata"
    );
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    ensure!(file.metadata()?.is_file(), "unexpected kit metadata type");
    let mut data = Vec::new();
    file.take(MIB + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= MIB as usize, "oversized kit metadata");
    Ok(data)
}

// Snapshot before decoding. Bound compressed files independently of disk
// capacity: at most a 96 MiB diagnostic image followed by sparse zeroes.
fn acquire(src: &Path, dest: &Path, pin: Option<&str>) -> Result<(Value, String, &'static PiPin)> {
    ensure!(src.symlink_metadata()?.is_dir(), "expected kit directory");
    let sums = small(&src.join("SHA256SUMS"))?;
    let digest = format!("{:x}", Sha256::digest(&sums));
    if let Some(expected) = pin {
        ensure!(expected == digest, "kit manifest pin mismatch");
    }
    let data = small(&src.join("provision.json"))?;
    let receipt: Value = serde_json::from_slice(&data)?;
    check_profile(&receipt)?;
    File::create_new(dest.join("provision.json"))?.write_all(&data)?;
    copy_reader(&src.join("virtboot.bin"), &dest.join("virtboot.bin"))?;
    let pi = pi_profile(
        receipt["evidence"]["pi5b"]["fat_sha256"]
            .as_str()
            .context("missing Pi FAT")?,
        &sha256_file(&dest.join("virtboot.bin"))?,
    )?;
    for board in ["pc99", "pi5b"] {
        provision_record(&receipt, board)?;
        let record = &receipt["evidence"][board];
        let file = format!("agentos-{board}.raw.zst");
        let size = record["archive_bytes"].as_u64().context("archive length")?;
        ensure!(
            (1..=128 * MIB).contains(&size) && record["archive"] == file,
            "invalid archive record"
        );
        let pin = record["archive_sha256"]
            .as_str()
            .context("archive digest")?;
        snapshot(&src.join(&file), &dest.join(&file), size, pin)?;
    }
    ensure!(sums == manifest(dest)?.as_bytes(), "kit manifest mismatch");
    Ok((receipt, digest, pi))
}

// Authenticate both archives in private scratch before decoding even one.
pub(super) fn compact_pc(src: &Path, disk: &Path) -> Result<String> {
    let stage = private_dir().tempdir()?;
    let (receipt, _, _) = acquire(src, stage.path(), Some(efi::COMPACT_KIT))?;
    let (bytes, pin) = provision_record(&receipt, "pc99")?;
    ensure!(bytes == 8_000_000_000, "unexpected compact disk capacity");
    capture(
        &stage.path().join("agentos-pc99.raw.zst"),
        disk,
        bytes,
        true,
    )?;
    Ok(pin)
}

fn check_profile(receipt: &Value) -> Result<()> {
    let fat = receipt["evidence"]["pc99"]["fat_sha256"]
        .as_str()
        .context("missing PC99 partition")?;
    ensure!(
        pc_profile(fat) == Some(PcMedia::Survive),
        "expected survivor kit"
    );
    Ok(())
}

const ARCHIVE: &str = "8532344041876528f5909541fe0daaa35695aef5fda80a99c888e787a43494e8";

pub(super) fn admission(run: &Run, src: &Path) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let archive = dir.join("reviewed.tar");
    snapshot(src, &archive, 5_488_640, ARCHIVE)?;
    run.event(json!({"admission_archive_sha256":ARCHIVE}))?;
    // Only the enrolled bytes reach tar. Ignore inherited option injection.
    run.step(
        "extract-admission",
        Command::new("tar")
            .env_remove("TAR_OPTIONS")
            .args(["--no-same-owner", "--no-same-permissions", "-xf"])
            .arg(&archive)
            .arg("-C")
            .arg(dir)
            .args(["./boot-kit/", "./raspi4b.dtb"]),
        30,
    )?;
    let mut proof = replay(
        run,
        &dir.join("boot-kit"),
        Some(efi::ADMISSION_KIT),
        Some("sd"),
        Some(dir.join("raspi4b.dtb")),
    )?;
    proof["admission_archive_sha256"] = json!(ARCHIVE);
    Ok(proof)
}

pub(super) fn rehearse(
    run: &Run,
    src: &Path,
    pin: Option<&str>,
    export: Option<&str>,
) -> Result<Value> {
    replay(
        run,
        src,
        pin,
        export,
        std::env::var_os("AOS_SD_DTB").map(PathBuf::from),
    )
}

fn replay(
    run: &Run,
    src: &Path,
    pin: Option<&str>,
    export: Option<&str>,
    sd_dtb: Option<PathBuf>,
) -> Result<Value> {
    ensure!(
        matches!(export, None | Some("raw" | "sd" | "efi" | "verify")),
        "expected BOOT_KIT_EXPORT=raw, sd, efi or verify"
    );
    ensure!(
        export.is_none() || pin.is_some(),
        "disk export requires BOOT_KIT_SHA256"
    );
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let (receipt, digest, pi) = acquire(src, dir, pin)?;
    run.event(
        json!({"archive_checksums_verified":true,"manifest_sha256":digest,"pinned":pin.is_some(),"receipt_sha256":sha256_file(&dir.join("provision.json"))?}),
    )?;
    let bios = dir.join("virtboot.bin");
    let dtb = dir.join("raspi4b.dtb");
    if export == Some("sd") {
        ensure!(
            pi.sd_loader.is_some(),
            "SD export requires a guarded Pi profile"
        );
        let source = sd_dtb.context("set AOS_SD_DTB for SD export")?;
        snapshot(
            Path::new(&source),
            &dtb,
            37040,
            "0743349b874cf8e7b6ea9c46a752a0eea73335321d29e5dc3b420240aea18ea5",
        )?;
    }
    if matches!(export, Some("efi" | "verify")) {
        return efi::test(run, dir, &receipt, &digest, export == Some("verify"));
    }
    if export.is_none() {
        return rehearse_pair(run, dir, &receipt, &bios);
    }
    // Stage in the evidence filesystem to publish both files in one rename.
    // The caller never selects a destination or a physical device.
    let stage = private_dir().prefix(".raw-pending-").tempdir_in(&run.dir)?;
    let mut proof = verify_pair(run, dir, &receipt, &bios, stage.path())?;
    if export == Some("sd") {
        let disk = stage.path().join("pi5b.raw");
        let sd = arm::sd::export(run, &disk, &dtb, pi)?;
        ensure!(
            disk_hash(run, &disk, "sd-after")? == proof["pi5b"]["sha256"],
            "SD backing file changed"
        );
        run.event(json!({"export_sd":sd}))?;
        proof["sd"] = sd;
    }
    let mut output = File::create_new(stage.path().join("SHA256SUMS"))?;
    for board in ["pc99", "pi5b"] {
        let (_, hash) = provision_record(&receipt, board)?;
        writeln!(output, "{hash}  {board}.raw")?;
    }
    output.sync_all()?;
    File::open(stage.path())?.sync_all()?;
    let published = run.dir.join("raw-disks");
    fs::rename(stage.path(), &published)?;
    File::open(&run.dir)?.sync_all()?;
    proof["raw_disks"] = json!(published);
    proof["manifest_sha256"] = json!(digest);
    Ok(proof)
}

// This is the original receipt, including the historical build time.
// The current run records its own timing outside the transported kit.
const ENROLLMENT: &[u8] = include_bytes!("compact-enrollment.json");

pub(super) fn rebuild(run: &Run, input: &Path) -> Result<Value> {
    let receipt: Value = serde_json::from_slice(ENROLLMENT)?;
    let stage = private_dir().tempdir_in(&run.dir)?;
    let dir = stage.path();
    copy_reader(&input.join("arm/virtboot.bin"), &dir.join("virtboot.bin"))?;
    for board in ["pc99", "pi5b"] {
        let record = &receipt["evidence"][board];
        let actual = install(
            &run.child(board)?,
            dir,
            input,
            board == "pc99",
            Some(record),
        )?;
        run.event(json!({"rebuilt":board,"record":actual}))?;
        ensure!(&actual == record, "compact {board} enrollment mismatch");
        fs::remove_file(dir.join(format!("agentos-{board}.raw")))?;
    }
    fs::write(dir.join("provision.json"), ENROLLMENT)?;
    fs::write(dir.join("SHA256SUMS"), manifest(dir)?)?;
    let proof = rehearse(&run.child("rehearse")?, dir, Some(efi::COMPACT_KIT), None)?;
    ensure!(proof["survivor"] == true, "missing survivor witness");
    let kit = run.dir.join("boot-kit");
    fs::rename(dir, &kit)?;
    Ok(
        json!({"kit":kit,"manifest_sha256":efi::COMPACT_KIT,"rehearsal":proof,
        "historical_receipt":true,"physical_write":false,"physical_boot_tested":false,
        "cluster_installer":false}),
    )
}

pub(in super::super) fn build(run: &Run) -> Result<Value> {
    ensure!(
        service_media()? == PcMedia::Survive,
        "boot kit requires survivor profile"
    );
    for (key, min) in [("PC99_BYTES", 66 * MIB), ("PI5B_BYTES", 96 * MIB)] {
        capacity(
            &std::env::var(key).with_context(|| format!("set {key}"))?,
            min,
        )?;
    }
    let inputs = run.child("pair")?;
    let admission = match std::env::var("AOS_PI_PROFILE") {
        Ok(value) if value == "compact-admission" => {
            let pair = pair(&inputs, true)?;
            let mut proof = rebuild(run, &inputs.dir)?;
            proof["pair"] = pair;
            return Ok(proof);
        }
        Ok(value) if value == "admission" => true,
        Err(std::env::VarError::NotPresent) => false,
        _ => bail!("unexpected AOS_PI_PROFILE"),
    };
    let board_results = pair(&inputs, admission)?;
    let stage = run.child("provision")?;
    let start = Instant::now();
    let mut disks = provision_pair(&stage, &inputs.dir)?;
    let source = stage.dir.join("boot-disks");
    let pending = run.dir.join("incomplete");
    fs::create_dir(&pending)?;
    for board in ["pc99", "pi5b"] {
        let file = format!("agentos-{board}.raw.zst");
        fs::copy(source.join(&file), pending.join(&file))?;
    }
    copy_reader(
        &inputs.dir.join("arm/virtboot.bin"),
        &pending.join("virtboot.bin"),
    )?;
    disks["bundle"] = json!(".");
    let receipt = json!({"schema":1,"suite":"provision","elapsed_ms":start.elapsed().as_millis(),
        "passed":true,"error":null,"evidence":disks});
    fs::write(
        pending.join("provision.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    fs::write(pending.join("SHA256SUMS"), manifest(&pending)?)?;
    let proof = rehearse(&run.child("rehearse")?, &pending, None, None)?;
    ensure!(proof["survivor"] == true, "missing survivor witness");
    let digest = sha256_file(&pending.join("SHA256SUMS"))?;
    let kit = run.dir.join("boot-kit");
    fs::rename(pending, &kit)?;
    Ok(
        json!({"kit":kit,"manifest_sha256":digest,"pair":board_results,"rehearsal":proof,
        "physical_write":false,"physical_boot_tested":false,"cluster_installer":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compact_enrollment_still_matches_installer_pin() -> Result<()> {
        let receipt: Value = serde_json::from_slice(ENROLLMENT)?;
        check_profile(&receipt)?;
        let mut sums = String::new();
        for (board, size) in [("pc99", 8_000_000_000u64), ("pi5b", 16_000_000_000)] {
            assert_eq!(provision_record(&receipt, board)?.0, size);
            let record = &receipt["evidence"][board];
            let hash = record["archive_sha256"].as_str().unwrap();
            sums.push_str(&format!("{hash}  agentos-{board}.raw.zst\n"));
        }
        let pi = &receipt["evidence"]["pi5b"];
        let reader = PI_PINS
            .iter()
            .find(|p| pi["source_sha256"] == p.disk)
            .unwrap()
            .reader;
        sums.push_str(&format!(
            "{:x}  provision.json\n{reader}  virtboot.bin\n",
            Sha256::digest(ENROLLMENT)
        ));
        assert_eq!(format!("{:x}", Sha256::digest(sums)), efi::COMPACT_KIT);
        Ok(())
    }

    #[test]
    fn reject_unreviewed_archive_before_extraction() -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let dir = tmp.path();
        let run = Run {
            root: dir.to_owned(),
            dir: dir.to_owned(),
            start: Instant::now(),
        };
        let src = dir.join("input.tar");
        let link = dir.join("link.tar");
        let file = File::create_new(&src)?;
        std::os::unix::fs::symlink(&src, &link)?;
        for (path, bytes, reason) in [
            (&link, 5_488_640, "expected regular input"),
            (&src, 5_488_639, "wrong source length"),
            (&src, 5_488_641, "wrong source length"),
            (&src, 5_488_640, "source digest mismatch"),
        ] {
            file.set_len(bytes)?;
            assert_eq!(admission(&run, path).unwrap_err().to_string(), reason);
            assert!(!dir.join("extract-admission.log").exists());
            assert!(!dir.join("raw-disks").exists());
        }
        Ok(())
    }

    #[test]
    fn compact_rejects_unreviewed_manifest_before_disk_creation() -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let disk = tmp.path().join("pc99.raw");
        fs::write(tmp.path().join("SHA256SUMS"), b"replacement")?;
        let error = compact_pc(tmp.path(), &disk).unwrap_err();
        assert_eq!(error.to_string(), "kit manifest pin mismatch");
        assert!(!disk.exists());
        Ok(())
    }

    #[test]
    fn require_pin_before_export() -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let dir = tmp.path();
        let run = Run {
            root: dir.to_owned(),
            dir: dir.to_owned(),
            start: Instant::now(),
        };
        fs::write(dir.join("SHA256SUMS"), b"replacement")?;
        for (pin, mode, message) in [
            (None, "raw", "disk export requires BOOT_KIT_SHA256"),
            (None, "verify", "disk export requires BOOT_KIT_SHA256"),
            (None, "sd", "disk export requires BOOT_KIT_SHA256"),
            (Some(""), "raw", "kit manifest pin mismatch"),
            (
                None,
                "/dev/test",
                "expected BOOT_KIT_EXPORT=raw, sd, efi or verify",
            ),
        ] {
            assert_eq!(
                rehearse(&run, dir, pin, Some(mode))
                    .unwrap_err()
                    .to_string(),
                message
            );
            assert!(!dir.join("raw-disks").exists());
        }
        Ok(())
    }

    #[test]
    fn checked_receipt_requires_survivor_partition() {
        for pin in provision_pins() {
            let receipt = json!({"evidence":{"pc99":{"fat_sha256":pin.fat}}});
            assert_eq!(
                check_profile(&receipt).is_ok(),
                pin.profile == PcMedia::Survive
            );
        }
        assert!(check_profile(&json!({})).is_err());
    }

    #[test]
    fn bounded_regular_metadata_only() -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let path = tmp.path().join("provision.json");
        fs::write(&path, b"{}")?;
        assert_eq!(small(&path)?, b"{}");
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        assert!(small(&link).is_err());
        assert!(small(tmp.path()).is_err());
        File::create(&path)?.set_len(MIB + 1)?;
        assert!(small(&path).is_err());
        Ok(())
    }
}

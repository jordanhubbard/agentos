// SPDX-License-Identifier: BSD-2-Clause
//! Offline EFI slot replacement on the isolated, stopped VM's regular file.
use super::*;
use sha2::{Digest, Sha256};
use std::io::{Read, Seek, SeekFrom};
const OFFSET: usize = 2_083_328;
const SLOT: usize = 3_862_528;

pub(super) fn enabled() -> bool {
    std::env::var_os("AOS_TEST_GRUB").is_some()
}

pub(super) fn build(run: &Run, selection: &str, loader: &Path) -> Result<()> {
    let cache = PathBuf::from(std::env::var_os("AOS_TEST_GRUB").context("missing GRUB cache")?);
    let scratch = private_dir().tempdir()?;
    let mut inputs = Vec::new();
    for (index, line) in include_str!("grub.sha256").lines().enumerate() {
        let (digest, name) = line.split_once("  ").context("bad GRUB pin")?;
        let src = cache.join(name);
        ensure!(src.symlink_metadata()?.is_file(), "invalid GRUB package");
        let pkg = scratch.path().join(name);
        let mut copy = File::create_new(&pkg)?;
        let n = std::io::copy(&mut File::open(src)?.take(8 << 20), &mut copy)?;
        ensure!(
            n < 8 << 20 && sha256_file(&pkg)? == digest,
            "GRUB package mismatch {name}"
        );
        let version = if index < 2 { "2.12" } else { "2.14" };
        run.step(
            &format!("unpack-{index}"),
            Command::new("dpkg-deb")
                .arg("-x")
                .arg(&pkg)
                .arg(scratch.path().join(version)),
            30,
        )?;
        inputs.push(digest);
    }
    ensure!(
        inputs.len() == 4 && selection.matches("aos_disk_boot=1").count() == 1,
        "wrong GRUB inputs"
    );
    for (version, path) in [
        ("2.12", loader.to_owned()),
        ("2.14", run.dir.join("candidate.efi")),
    ] {
        let root = scratch.path().join(version);
        let exe = root.join("usr/bin/grub-mkstandalone");
        let tool = output(Command::new(&exe).arg("--version"))?;
        ensure!(
            tool.contains(&format!("(GRUB) {version}-")),
            "wrong GRUB builder"
        );
        let config = run.dir.join(format!("grub-{version}.cfg"));
        fs::write(
            &config,
            selection.replace(
                "aos_disk_boot=1",
                &format!("aos_disk_boot=1 aos_loader={version}"),
            ),
        )?;
        run.step(
            &format!("loader-{version}"),
            Command::new(&exe)
                .arg("-d")
                .arg(root.join("usr/lib/grub/x86_64-efi"))
                .args([
                    "-O",
                    "x86_64-efi",
                    "--modules=part_msdos ext2 linux",
                    "--locales=",
                    "--fonts=",
                    "-o",
                ])
                .arg(&path)
                .arg(format!("boot/grub/grub.cfg={}", config.display())),
            60,
        )?;
        let size = path.metadata()?.len();
        ensure!(
            (1_000_000..=SLOT as u64).contains(&size),
            "unexpected GRUB image size {size}"
        );
        fs::OpenOptions::new()
            .write(true)
            .open(&path)?
            .set_len(SLOT as u64)?;
        let hash = sha256_file(&path)?;
        fs::write(run.dir.join(format!("grub-{version}.pin")), &hash)?;
        run.event(json!({"loader":version,"tool":tool,"bytes":size,"slot_sha256":hash,"cfg_sha256":sha256_file(&config)?,"packages":inputs}))?;
    }
    fs::copy(run.dir.join("grub-2.12.cfg"), run.dir.join("grub.cfg"))?;
    Ok(())
}

fn image(run: &Run, new: bool) -> Result<Vec<u8>> {
    let (name, version) = if new {
        ("candidate.efi", "2.14")
    } else {
        ("BOOTX64.EFI", "2.12")
    };
    let bytes = fs::read(run.dir.join(name))?;
    let pin = fs::read_to_string(run.dir.join(format!("grub-{version}.pin")))?;
    valid(&bytes, &pin)?;
    Ok(bytes)
}

fn valid(data: &[u8], pin: &str) -> Result<()> {
    ensure!(
        data.len() == SLOT
            && data.starts_with(b"MZ")
            && format!("{:x}", Sha256::digest(data)) == pin,
        "invalid loader slot"
    );
    Ok(())
}

pub(super) fn expect_slot(run: &Run, esp: &mut [u8], stage: &str) -> Result<()> {
    let slot = esp.get_mut(OFFSET..OFFSET + SLOT).context("short ESP")?;
    ensure!(
        slot == image(run, false)?,
        "unexpected original loader layout"
    );
    if stage == "restart" {
        slot.copy_from_slice(&image(run, true)?);
    }
    Ok(())
}

pub(super) fn replace(run: &Run, disk: &Path, upgrade: bool) -> Result<()> {
    // Called only after authenticated S5 and a complete ESP comparison.
    let mut replacement = image(run, upgrade)?;
    let pin = format!("{:x}", Sha256::digest(&replacement));
    if upgrade {
        replacement[SLOT / 2] ^= 1;
        ensure!(
            valid(&replacement, &pin).is_err(),
            "accepted damaged candidate"
        );
        replacement[SLOT / 2] ^= 1;
        run.event(json!({"damaged_loader_refused":true}))?;
    }
    valid(&replacement, &pin)?;
    let mut raw = fs::OpenOptions::new().read(true).write(true).open(disk)?;
    let meta = raw.metadata()?;
    ensure!(meta.is_file(), "regular lab disk required");
    let offset = meta
        .len()
        .checked_sub(128 << 20)
        .context("short EFI disk")?
        + OFFSET as u64;
    let mut current = vec![0; SLOT];
    raw.seek(SeekFrom::Start(offset))?;
    raw.read_exact(&mut current)?;
    ensure!(
        current == image(run, !upgrade)? && current != replacement,
        "wrong incumbent"
    );
    raw.seek(SeekFrom::Start(offset))?;
    raw.write_all(&replacement)?;
    raw.sync_all()?;
    raw.seek(SeekFrom::Start(offset))?;
    raw.read_exact(&mut current)?;
    ensure!(current == replacement, "wrong slot readback");
    run.event(json!({"upgraded":upgrade,"readback":pin,"offset":offset}))
}

pub(in super::super) fn prove(
    key: &Path,
    port: u16,
    known: &Path,
    account: &str,
    deadline: Instant,
) -> Result<()> {
    let version = std::env::var("AOS_GRUB_EXPECT")?;
    ensure!(
        enabled() && matches!(version.as_str(), "2.12" | "2.14"),
        "invalid GRUB trial"
    );
    let child = super::super::seeded_ssh_command(key, port, known, account)
        .arg("cat /proc/cmdline")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let reply =
        super::super::wait_ssh_probe(child, deadline.saturating_duration_since(Instant::now()))?;
    let line = String::from_utf8(reply.stdout)?;
    let markers: Vec<_> = line
        .split_whitespace()
        .filter_map(|word| word.strip_prefix("aos_loader="))
        .collect();
    ensure!(
        reply.status.success() && markers == [version.as_str()],
        "wrong authenticated loader selection"
    );
    println!("authenticated loader {version}");
    Ok(())
}

#[test]
fn wrong_slot_and_corrupt_candidate_preserve_disk() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let run = Run {
        root: dir.path().into(),
        dir: dir.path().into(),
        start: Instant::now(),
    };
    let disk = dir.path().join("disposable.raw");
    let mut raw = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&disk)?;
    raw.set_len(128 << 20)?;
    let mut first = vec![0; SLOT];
    first[..2].copy_from_slice(b"MZ");
    let mut second = first.clone();
    second[SLOT - 1] = 5;
    for (file, version, data) in [
        ("BOOTX64.EFI", "2.12", &first),
        ("candidate.efi", "2.14", &second),
    ] {
        fs::write(dir.path().join(file), data)?;
        fs::write(
            dir.path().join(format!("grub-{version}.pin")),
            format!("{:x}", Sha256::digest(data)),
        )?;
    }
    assert!(replace(&run, &disk, true).is_err());
    raw.seek(SeekFrom::Start(OFFSET as u64))?;
    raw.write_all(&first)?;
    let candidate = dir.path().join("candidate.efi");
    fs::write(&candidate, &first)?;
    assert!(replace(&run, &disk, true).is_err());
    let mut check = vec![0; SLOT];
    raw.seek(SeekFrom::Start(OFFSET as u64))?;
    raw.read_exact(&mut check)?;
    assert_eq!(check, first);
    fs::write(&candidate, &second)?;
    replace(&run, &disk, true)?;
    assert!(replace(&run, &disk, true).is_err());
    replace(&run, &disk, false)?;
    raw.seek(SeekFrom::Start(OFFSET as u64))?;
    raw.read_exact(&mut check)?;
    assert_eq!(check, first);
    Ok(())
}

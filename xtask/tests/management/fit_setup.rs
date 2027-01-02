// SPDX-License-Identifier: BSD-2-Clause
//! Fit the setup drive separately from both diagnostic targets.
use super::*;
use std::io::{Read, Seek, SeekFrom};

const BASE: u64 = 128 << 20;
const START: u64 = 2048;
const SECTORS: u64 = 258048;

pub(crate) fn capacity(size: u64) -> Result<()> {
    ensure!(
        xtask::media_transfer::valid_capacity(size, BASE),
        "setup capacity must be 128 MiB to 128 GiB in whole 512-byte sectors"
    );
    Ok(())
}
fn layout(path: &Path, size: u64, sectors: u64) -> Result<()> {
    ensure!(fs::metadata(path)?.len() == size);
    let report = Command::new("sgdisk")
        .arg("-v")
        .arg(path)
        .env("LC_ALL", "C")
        .output()?;
    // sgdisk can regenerate a bad backup in memory, then exit 0 and
    // print the clean verdict after warnings. Reject that entire report.
    ensure!(report.stderr.is_empty(), "GPT verifier emitted diagnostics");
    let verify = ok(report)?;
    ensure!(
        verify.trim_start().starts_with("No problems found."),
        "GPT verification failed: {verify}"
    );
    let table: Value = serde_json::from_str(&ok(Command::new("sfdisk")
        .arg("--json")
        .arg(path)
        .output()?)?)?;
    let g = &table["partitiontable"];
    let esp = &g["partitions"][0];
    ensure!(
        g["label"] == "gpt"
            && g["unit"] == "sectors"
            && g["sectorsize"] == 512
            && g["firstlba"] == 34
            && g["lastlba"] == size / 512 - 34
            && g["partitions"].as_array().is_some_and(|p| p.len() == 1)
            && esp["start"] == START
            && esp["size"] == sectors
            && esp["type"] == "C12A7328-F81F-11D2-BA4B-00A0C93EC93B",
        "unexpected setup partition layout"
    );
    Ok(())
}

pub(crate) fn prepare(output: &Path, size: u64, source: &Path) -> Result<tempfile::NamedTempFile> {
    capacity(size)?;
    fit_partition(output, size, source, BASE, SECTORS)
}

pub(crate) fn prepare_pc(
    output: &Path,
    size: u64,
    source: &Path,
) -> Result<tempfile::NamedTempFile> {
    let base = xtask::media_capacity::PC99_MIN;
    ensure!(
        xtask::media_capacity::valid_capacity(size, base),
        "invalid PC capacity"
    );
    fit_partition(output, size, source, base, 131072)
}

fn fit_partition(
    output: &Path,
    size: u64,
    source: &Path,
    base: u64,
    sectors: u64,
) -> Result<tempfile::NamedTempFile> {
    layout(source, base, sectors)?;
    let mut new = tempfile::NamedTempFile::new_in(private_parent(output)?)?;
    new.as_file().set_len(size)?;
    // Recreate both tables on zeroed space. Never copy the old backup GPT.
    ok(Command::new("sgdisk")
        .args([
            "-n",
            &format!("1:{START}:{}", START + sectors - 1),
            "-t",
            "1:ef00",
        ])
        .arg(new.path())
        .output()?)?;
    let mut original = File::open(source)?;
    original.seek(SeekFrom::Start(512 * START))?;
    new.seek(SeekFrom::Start(512 * START))?;
    ensure!(std::io::copy(&mut original.take(sectors * 512), &mut new)? == sectors * 512);
    new.as_file().sync_all()?;
    compare_partition(source, new.path(), size, sectors)?;
    Ok(new)
}

pub(crate) fn verify_fit(source: &Path, candidate: &Path, size: u64) -> Result<()> {
    capacity(size)?;
    compare_partition(source, candidate, size, SECTORS)
}

fn compare_partition(source: &Path, candidate: &Path, size: u64, sectors: u64) -> Result<()> {
    layout(candidate, size, sectors)?;
    ok(Command::new("cmp")
        .args(["-i", "1048576:1048576", "-n", &(sectors * 512).to_string()])
        .arg(source)
        .arg(candidate)
        .output()?)
    .map_err(|e| anyhow::anyhow!("setup EFI partition comparison failed: {e}"))?;
    Ok(())
}

fn qualify_fit(out: &Path) -> Result<()> {
    let bytes = env::var("SETUP_BYTES")?.parse::<u64>()?;
    capacity(bytes)?;
    let output = PathBuf::from(env::var("TRANSFER_RAW")?);
    let parent = private_parent(&output)?;
    ensure!(
        !output.try_exists()? && !output.is_symlink(),
        "setup destination exists"
    );
    let scratch = tempfile::tempdir_in(parent)?;
    let root = PathBuf::from(env::var("TRANSFER_DIR")?);
    let [base, pc, pi] = transfer(
        scratch.path(),
        &root,
        &env::var("TRANSFER_SHA256")?,
        usb_boot::expected_usb_sizes()?,
    )?;
    let image = scratch.path().join("installer.raw");
    let new = prepare(&output, bytes, &image)?;
    let pin = ok(Command::new("sha256sum").arg(new.path()).output()?)?
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    ensure!(pin.len() == 64 && pin.bytes().all(|c| c.is_ascii_hexdigit()));
    fs::remove_file(&image)?;
    fs::hard_link(new.path(), &image)?;
    let trial = out.join("keyboard");
    fs::create_dir(&trial)?;
    exercise(&trial, scratch, pin.clone(), pc, pi)?;
    let run: Value = serde_json::from_slice(&fs::read(trial.join("result.json"))?)?;
    ensure!(run["passed"] == true && run["installer"] == pin);
    new.persist_noclobber(&output)?;
    File::open(parent)?.sync_all()?;
    let result = json!({"passed":true,"physical":false,"diagnostic_only":true,"bytes":bytes,"installer":pin,"source":base,"targets":run["targets"]});
    fs::write(out.join("result.json"), serde_json::to_vec_pretty(&result)?)?;
    println!("verified setup image {output:?} {result}");
    Ok(())
}
#[test]
#[ignore = "boot a fitted UEFI setup disk and exercise both targets"]
fn keyboard() -> Result<()> {
    report("MGMT_RESULT", qualify_fit)
}

#[test]
fn sizes() -> Result<()> {
    for n in [0, BASE - 512, BASE + 1, (128u64 << 30) + 512, u64::MAX] {
        ensure!(capacity(n).is_err())
    }
    for n in [BASE, BASE + 512, 128u64 << 30] {
        capacity(n)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires sgdisk and sfdisk on Linux"]
fn corrupt_backup() -> Result<()> {
    use std::os::unix::fs::FileExt;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("test.raw");
    let disk = File::create_new(&path)?;
    disk.set_len(BASE)?;
    ok(Command::new("sgdisk")
        .args(["-n", "1:2048:260095", "-t", "1:ef00"])
        .arg(&path)
        .output()?)?;
    layout(&path, BASE, SECTORS)?;
    disk.write_all_at(b"X", BASE - 512)?;
    ensure!(
        layout(&path, BASE, SECTORS).is_err(),
        "corrupt backup header accepted"
    );
    Ok(())
}

#[test]
#[ignore = "requires sgdisk, sfdisk and cmp on Linux"]
fn distinct_layouts() -> Result<()> {
    use std::os::unix::fs::{FileExt, PermissionsExt};
    let dir = tempfile::tempdir()?;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    let out = dir.path().join("unused.raw");
    for (base, sectors) in [(BASE, SECTORS), (xtask::media_capacity::PC99_MIN, 131072)] {
        let source = dir.path().join(format!("base-{base}"));
        let disk = File::create_new(&source)?;
        disk.set_len(base)?;
        ok(Command::new("sgdisk")
            .args([
                "-n",
                &format!("1:2048:{}", 2048 + sectors - 1),
                "-t",
                "1:ef00",
            ])
            .arg(&source)
            .output()?)?;
        let end = (START + sectors) * 512 - 1;
        disk.write_all_at(b"Z", end)?;
        let size = base + (4 << 20);
        let new = if base == BASE {
            ensure!(prepare_pc(&out, size, &source).is_err());
            prepare(&out, size, &source)?
        } else {
            ensure!(prepare(&out, BASE, &source).is_err());
            prepare_pc(&out, size, &source)?
        };
        let mut previous = [0u8; 512];
        new.as_file().read_exact_at(&mut previous, base - 512)?;
        ensure!(previous == [0; 512], "stale GPT header");
        new.as_file().write_all_at(b"Y", end)?;
        ensure!(
            compare_partition(&source, new.path(), size, sectors).is_err(),
            "last byte mismatch accepted"
        );
        new.as_file().write_all_at(b"Z", end)?;
        compare_partition(&source, new.path(), size, sectors)?;
        new.as_file().write_all_at(b"X", size - 512)?;
        ensure!(
            compare_partition(&source, new.path(), size, sectors).is_err(),
            "invalid backup accepted"
        );
    }
    Ok(())
}

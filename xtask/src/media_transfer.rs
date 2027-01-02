// SPDX-License-Identifier: BSD-2-Clause
//! Private media transfers for keyboard and SSH setup disks.
pub mod ssh;
pub use crate::media_capacity::valid_capacity;
use anyhow::{ensure, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

fn check(path: &Path, pin: &str) -> Result<()> {
    let mut sha = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut sha)?;
    ensure!(
        format!("{:x}", sha.finalize()) == pin,
        "hash mismatch {path:?}"
    );
    Ok(())
}

// Bound every read on the descriptor we inspected. One extra byte lets
// callers reject growth instead of silently accepting the old prefix.
pub(crate) fn bounded_input(input: &Path, limit: u64) -> Result<(std::io::Take<File>, u64)> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let source = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(input)?;
    let meta = source.metadata()?;
    ensure!(
        meta.is_file() && (1..=limit).contains(&meta.len()),
        "invalid management input {input:?}"
    );
    Ok((
        source.take(
            meta.len()
                .checked_add(1)
                .ok_or_else(|| anyhow::anyhow!("management input too large"))?,
        ),
        meta.len(),
    ))
}

// Only consume the private bytes we checked, even if the caller replaces the input.
pub fn copy_input(input: &Path, staged: &Path, limit: u64) -> Result<()> {
    let (mut source, len) = bounded_input(input, limit)?;
    let size = std::io::copy(&mut source, &mut File::create_new(staged)?)?;
    ensure!(size == len, "management input changed length");
    Ok(())
}
pub fn private_parent(output: &Path) -> Result<&Path> {
    use std::os::unix::fs::MetadataExt;
    let parent = output
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing parent directory"))?;
    let meta = parent.symlink_metadata()?;
    // SAFETY: geteuid takes no arguments.
    ensure!(
        output.is_absolute()
            && meta.is_dir()
            && meta.mode() & 0o077 == 0
            && meta.uid() == unsafe { libc::geteuid() },
        "absolute destination in private directory required"
    );
    Ok(parent)
}

pub fn capacities(pc: u64, pi: u64) -> Result<(u64, u64)> {
    // These CLI diagnostics originally came from anyhow's expression rendering.
    // Preserve them verbatim for existing callers.
    ensure!(
        valid_capacity(pc, 66 << 20),
        "Condition failed: `(66 << 20..=128u64 << 30).contains(&pc) && pc.is_multiple_of(512)`"
    );
    ensure!(
        valid_capacity(pi, 96 << 20),
        "Condition failed: `(96 << 20..=128u64 << 30).contains(&pi) && pi.is_multiple_of(512)`"
    );
    Ok((pc, pi))
}

/// Keep the verified setup disk in the qualification harness's fresh private scratch.
pub fn transfer(scratch: &Path, root: &Path, pin: &str, sizes: (u64, u64)) -> Result<[String; 3]> {
    transfer_sized(scratch, root, pin, sizes, BASE)
}

/// Inventory must select its setup size independently of the received manifest.
pub fn transfer_sized(
    scratch: &Path,
    root: &Path,
    pin: &str,
    sizes: (u64, u64),
    setup_bytes: u64,
) -> Result<[String; 3]> {
    ensure!(valid_capacity(setup_bytes, BASE), "invalid setup capacity");
    let sizes = capacities(sizes.0, sizes.1)?;
    let mut setup = File::create_new(scratch.join("installer.raw"))?;
    let pins = decode(
        scratch,
        root,
        pin,
        sizes,
        setup_bytes,
        Some((0, &mut setup)),
    )?;
    check(&scratch.join("installer.raw"), &pins[0])?;
    Ok(pins)
}

const BASE: u64 = 128 << 20;
fn decode(
    scratch: &Path,
    root: &Path,
    pin: &str,
    capacities: (u64, u64),
    setup: u64,
    mut selected: Option<(usize, &mut File)>,
) -> Result<[String; 3]> {
    ensure!(
        root.symlink_metadata()?.is_dir() && fs::read_dir(root)?.count() == 4,
        "expected exactly four transfer files"
    );
    let manifest = scratch.join("media.json");
    copy_input(&root.join("media.json"), &manifest, 16384)?;
    check(&manifest, pin)?;
    let m: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    ensure!(
        m["schema"] == (if setup == BASE { 1 } else { 2 })
            && m["physical"] == false
            && m["keyboard_qemu"] == true
            && m["ssh_enrollment"] == false
            && m["diagnostic_only"] == true
            && m["media"].as_array().is_some_and(|list| list.len() == 3),
        "unexpected transfer profile"
    );
    let mut pins = [String::new(), String::new(), String::new()];
    let inputs = [
        ("agentos-setup-x86_64.raw.zst", setup, BASE),
        ("agentos-pc99.raw.zst", capacities.0, 16 << 20),
        ("agentos-pi5b.raw.zst", capacities.1, 16 << 20),
    ];
    for (index, (name, size, limit)) in inputs.into_iter().enumerate() {
        let row = &m["media"][index];
        ensure!(
            row["name"] == name && row["bytes"] == size,
            "wrong media name or capacity for {name}"
        );
        let hash = |field: &str| -> Result<String> {
            let digest = row[field].as_str().unwrap_or_default();
            ensure!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid digest"
            );
            Ok(digest.to_owned())
        };
        let archive = scratch.join(name);
        copy_input(&root.join(name), &archive, limit)?;
        check(&archive, &hash("packed_sha256")?)?;
        pins[index] = hash("sha256")?;
    }
    for (index, (name, size, _)) in inputs.into_iter().enumerate() {
        let packed = fs::read(scratch.join(name))?;
        ensure!(
            zstd::zstd_safe::find_frame_compressed_size(&packed) == Ok(packed.len())
                && matches!(zstd::zstd_safe::get_frame_content_size(&packed),Ok(Some(n)) if n==size),
            "invalid transfer frame {name}"
        );
        let mut decoder = zstd::Decoder::new(&packed[..])?;
        decoder.window_log_max(23)?;
        let mut stream = decoder.take(size + 1);
        let mut sha = Sha256::new();
        let mut total = 0;
        let mut buf = vec![0; 128 << 10];
        loop {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total += n as u64;
            ensure!(total <= size, "oversized {name}");
            sha.update(&buf[..n]);
            if let Some((which, out)) = &mut selected {
                if *which == index {
                    out.write_all(&buf[..n])?;
                }
            }
        }
        ensure!(
            total == size && format!("{:x}", sha.finalize()) == pins[index],
            "decoded transfer mismatch for {name}"
        );
    }
    Ok(pins)
}

/// Retain exactly the four files checked by the decoder for private export.
/// Dropping the snapshot removes them, including on any validation failure.
pub fn verified_snapshot(
    parent: &Path,
    root: &Path,
    pin: &str,
    sizes: (u64, u64),
    setup: u64,
) -> Result<(tempfile::TempDir, [String; 3])> {
    ensure!(valid_capacity(setup, BASE), "invalid setup capacity");
    let sizes = capacities(sizes.0, sizes.1)?;
    let scratch = tempfile::tempdir_in(parent)?;
    let hashes = decode(scratch.path(), root, pin, sizes, setup, None)?;
    Ok((scratch, hashes))
}

/// Publish one selected regular file after validating all three images.
/// Keep the candidate on the output filesystem for exclusive publication.
pub fn receive(
    root: &Path,
    pin: &str,
    sizes: (u64, u64),
    selection: Option<(&str, &Path)>,
) -> Result<[String; 3]> {
    receive_sized(root, pin, sizes, BASE, selection)
}

/// A fitted transfer must be matched against an independently supplied disk capacity.
pub fn receive_sized(
    root: &Path,
    pin: &str,
    sizes: (u64, u64),
    setup: u64,
    selection: Option<(&str, &Path)>,
) -> Result<[String; 3]> {
    ensure!(valid_capacity(setup, BASE), "invalid setup capacity");
    let sizes = capacities(sizes.0, sizes.1)?;
    let scratch = tempfile::tempdir()?;
    let Some((target, output)) = selection else {
        return decode(scratch.path(), root, pin, sizes, setup, None);
    };
    let which = match target {
        "setup" => 0,
        "pc99" => 1,
        "pi5b" => 2,
        _ => anyhow::bail!("unknown target"),
    };
    publish(output, scratch, |candidate, scratch| {
        let pins = decode(scratch, root, pin, sizes, setup, Some((which, candidate)))?;
        Ok((pins[which].clone(), pins))
    })
}

// Re-read the completed candidate before publishing either kind of setup.
fn publish<T>(
    output: &Path,
    scratch: tempfile::TempDir,
    write: impl FnOnce(&mut File, &Path) -> Result<(String, T)>,
) -> Result<T> {
    let parent = private_parent(output)?;
    ensure!(
        matches!(output.symlink_metadata(),Err(e) if e.kind()==std::io::ErrorKind::NotFound),
        "destination must be absent"
    );
    let mut candidate = tempfile::NamedTempFile::new_in(parent)?;
    let (digest, result) = write(candidate.as_file_mut(), scratch.path())?;
    candidate.as_file().sync_all()?;
    check(candidate.path(), &digest)?;
    scratch.close()?;
    candidate.persist_noclobber(output)?;
    File::open(parent)?.sync_all()?;
    Ok(result)
}

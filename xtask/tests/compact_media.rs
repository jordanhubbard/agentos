// SPDX-License-Identifier: BSD-2-Clause
//! Check private diagnostic inputs without exposing a disk destination.
#![cfg(target_os = "linux")]
#[path = "management/inputs.rs"]
mod inputs;
use anyhow::{ensure, Result};
use inputs::*;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::process::Command;
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
};

const MANIFEST: &str = "18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0";

fn raw_disk(input: impl Read, bytes: u64, pin: &str) -> Result<()> {
    let mut disk = zstd::Decoder::new(input)?.take(bytes.saturating_add(1));
    let mut hash = Sha256::new();
    ensure!(
        std::io::copy(&mut disk, &mut hash)? == bytes,
        "disk length mismatch"
    );
    ensure!(
        format!("{:x}", hash.finalize()) == pin,
        "disk hash mismatch"
    );
    Ok(())
}

fn verify(kit: &Path, writer: &Path) -> Result<serde_json::Value> {
    let tmp = tempfile::Builder::new()
        .prefix("compact-")
        .tempdir_in("/var/tmp")?;
    let dir = tmp.path();
    let manifest = dir.join("SHA256SUMS");
    copy_input(&kit.join("SHA256SUMS"), &manifest, 4096)?;
    check(&manifest, MANIFEST)?;
    // Interpret names only after verifying the fixed manifest on a private copy.
    for line in fs::read_to_string(manifest)?.lines() {
        let (pin, name) = line
            .split_once("  ")
            .ok_or_else(|| anyhow::anyhow!("bad manifest"))?;
        let staged = dir.join(name);
        copy_input(&kit.join(name), &staged, 8 * 1024 * 1024)?;
        check(&staged, pin)?;
    }
    let selected = profile(Some("compact".as_ref()))?;
    stage_writer(dir, writer, &selected)?;
    let receipt: serde_json::Value =
        serde_json::from_reader(File::open(dir.join("provision.json"))?)?;
    let evidence = &receipt["evidence"];
    ensure!(
        receipt["passed"] == true
            && evidence["cluster_installer"] == false
            && evidence["physical_write"] == false
            && evidence["physical_boot_tested"] == false
    );
    for (board, bytes, pin) in [
        ("pc99", 8_000_000_000u64, selected.pc99),
        ("pi5b", 16_000_000_000u64, PI_PIN),
    ] {
        let name = format!("agentos-{board}.raw.zst");
        let disk = &evidence[board];
        ensure!(disk["archive"] == name && disk["bytes"] == bytes && disk["sha256"] == pin);
        raw_disk(File::open(dir.join(name))?, bytes, pin)?;
    }
    tmp.close()?;
    Ok(
        json!({"passed":true, "profile":selected.name, "manifest_sha256":MANIFEST, "writer_sha256":selected.writer,
        "pc99_sha256":selected.pc99,"pi5b_sha256":PI_PIN,"cluster_installer":false,
        "physical_write":false,"physical_boot_tested":false,"scratch_removed":true}),
    )
}

#[test]
#[ignore = "reads the enrolled private kit and EFI writer"]
fn preflight() -> Result<()> {
    let result = verify(
        &PathBuf::from(env::var_os("BOOT_KIT").ok_or_else(|| anyhow::anyhow!("missing BOOT_KIT"))?),
        &PathBuf::from(
            env::var_os("MGMT_WRITER").ok_or_else(|| anyhow::anyhow!("missing MGMT_WRITER"))?,
        ),
    )?;
    println!("COMPACT_MEDIA {result}");
    Ok(())
}

#[test]
fn stream_limits() -> Result<()> {
    let data = b"test disk";
    let encoded = zstd::encode_all(&data[..], 1)?;
    let pin = format!("{:x}", Sha256::digest(data));
    let size = data.len() as u64;
    raw_disk(&encoded[..], size, &pin)?;
    assert!(raw_disk(&encoded[..], size - 1, &pin).is_err());
    assert!(raw_disk(&encoded[..], size + 1, &pin).is_err());
    assert!(raw_disk(&encoded[..], size, "wrong").is_err());
    assert!(raw_disk(&encoded[..encoded.len() - 1], size, &pin).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the compact kit for private fault injection"]
fn substitutions() -> Result<()> {
    use std::os::unix::fs::symlink;
    let kit = PathBuf::from(env::var("BOOT_KIT")?);
    let tmp = tempfile::tempdir_in("/var/tmp")?;
    let dir = tmp.path();
    let writer = dir.join("substitute");
    fs::write(&writer, b"unapproved writer")?;
    for name in [
        "SHA256SUMS",
        "agentos-pc99.raw.zst",
        "agentos-pi5b.raw.zst",
        "virtboot.bin",
        "provision.json",
    ] {
        copy_input(&kit.join(name), &dir.join(name), 8 * 1024 * 1024)?;
    }
    let refused = |leaf: &str| -> Result<()> {
        let error = verify(dir, &writer).unwrap_err().to_string();
        ensure!(
            error.contains("hash mismatch") && error.contains(leaf),
            "{error}"
        );
        Ok(())
    };
    refused("verified.raw")?;
    for leaf in [
        "SHA256SUMS",
        "provision.json",
        "agentos-pi5b.raw.zst",
        "agentos-pc99.raw.zst",
    ] {
        let file = dir.join(leaf);
        let original = fs::read(&file)?;
        fs::write(&file, b"replaced")?;
        refused(leaf)?;
        fs::write(&file, original)?;
    }
    let path = dir.join("SHA256SUMS");
    fs::remove_file(&path)?;
    symlink(kit.canonicalize()?.join("SHA256SUMS"), &path)?;
    let err = verify(dir, &writer).unwrap_err();
    ensure!(
        err.downcast_ref::<std::io::Error>()
            .and_then(|e| e.raw_os_error())
            == Some(libc::ELOOP)
    );
    fs::remove_file(&path)?;
    ensure!(Command::new("mkfifo").arg(&path).status()?.success());
    ensure!(verify(dir, &writer)
        .unwrap_err()
        .to_string()
        .contains("invalid management input"));
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Snapshot pinned optional Linux installer drivers before assembling the initrd.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use xtask::media_transfer::{copy_input, private_parent};

const MODULES: &str = include_str!("../../../tools/management/menu-modules.sha256");
const FIRMWARE: &str = include_str!("../../../tools/management/menu-firmware.sha256");
const LIMIT: u64 = 4 << 20;

fn unpack(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut decoder = zstd::Decoder::new(bytes)?;
    decoder.window_log_max(23)?;
    let mut raw = Vec::new();
    decoder.take(LIMIT + 1).read_to_end(&mut raw)?;
    ensure!((1..=LIMIT as usize).contains(&raw.len()), "driver size");
    Ok(raw)
}

fn stage(root: &Path, out: &Path, kernel: &str, role: &str) -> Result<()> {
    ensure!(root.is_absolute(), "absolute MGMT_DRIVER_ROOT required");
    ensure!(!kernel.is_empty() && !kernel.contains('/') && kernel != ".." && kernel != ".");
    let local = match role {
        "usb-local" => true,
        "usb-menu" | "usb-admission" | "export" => false,
        _ => anyhow::bail!("unknown driver role"),
    };
    let scratch = tempfile::tempdir_in(private_parent(out)?)?;
    let mut files = Vec::new();
    for (manifest, firmware) in [(MODULES, false), (FIRMWARE, true)] {
        for line in manifest.lines() {
            let (pin, name) = line.split_once("  ").context("driver manifest")?;
            if local && (firmware || !name.starts_with("hid/")) {
                continue;
            }
            let relative = if firmware {
                format!("firmware/{name}.zst")
            } else {
                format!("modules/{kernel}/kernel/drivers/{name}")
            };
            let saved = scratch.path().join(files.len().to_string());
            copy_input(&root.join(&relative), &saved, LIMIT).with_context(|| relative.clone())?;
            let compressed = fs::read(saved)?;
            // The firmware manifest pins the payload. Modules pin the archive.
            let raw = if firmware {
                let raw = unpack(&compressed).with_context(|| relative.clone())?;
                ensure!(
                    format!("{:x}", Sha256::digest(&raw)) == pin,
                    "firmware mismatch {name}"
                );
                raw
            } else {
                ensure!(
                    format!("{:x}", Sha256::digest(&compressed)) == pin,
                    "module mismatch {name}"
                );
                unpack(&compressed)?
            };
            let file = if role == "export" {
                (PathBuf::from(relative), compressed)
            } else if firmware {
                (Path::new("firmware").join(name), raw)
            } else {
                (
                    Path::new("modules").join(Path::new(name).file_stem().context("module name")?),
                    raw,
                )
            };
            files.push(file);
        }
    }
    scratch.close()?;
    fs::create_dir(out)?;
    for (name, bytes) in files {
        let path = out.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        File::create_new(path)?.write_all(&bytes)?;
    }
    Ok(())
}

fn main() -> Result<()> {
    let [root, out, kernel, role]: [String; 4] = std::env::args()
        .skip(1)
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected root output kernel role"))?;
    stage(Path::new(&root), Path::new(&out), &kernel, &role)
}

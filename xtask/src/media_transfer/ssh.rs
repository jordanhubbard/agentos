// SPDX-License-Identifier: BSD-2-Clause
//! Emit a single compressed disk, never a recursive copy of an enrollment.
use super::{bounded_input, private_parent, valid_capacity};
use crate::media_capacity::SETUP_MIN;
use anyhow::{ensure, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    io::{self, Read, Seek},
    path::{Path, PathBuf},
};

#[derive(Deserialize)]
struct Receipt {
    schema: u32,
    passed: bool,
    diagnostic_only: bool,
    physical: bool,
    installed_ssh: bool,
    pi_executed: bool,
    pi_uart_control: bool,
    installer: PathBuf,
    setup_bytes: u64,
    sha256: String,
}

pub fn export(menu: &Path, pin: &str, control: bool, dest: &Path) -> Result<String> {
    let parent = private_parent(dest)?;
    let (mut input, len) = bounded_input(&menu.join("result.json"), 16384)?;
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == len && format!("{:x}", Sha256::digest(&bytes)) == pin,
        "different SSH menu receipt"
    );
    let r: Receipt = serde_json::from_slice(&bytes)?;
    let disk = menu.join("ssh-setup.raw");
    ensure!(
        r.schema == 1
            && r.passed
            && r.diagnostic_only
            && !r.physical
            && !r.installed_ssh
            && !r.pi_executed
            && r.pi_uart_control == control
            && disk.is_absolute()
            && r.installer == disk,
        "unexpected SSH menu profile or path"
    );
    ensure!(
        valid_capacity(r.setup_bytes, SETUP_MIN),
        "invalid setup size"
    );
    let (mut source, size) = bounded_input(&disk, r.setup_bytes)?;
    ensure!(size == r.setup_bytes, "wrong setup length");
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    let mut encoder = zstd::Encoder::new(tmp.as_file_mut(), 3)?;
    encoder.include_checksum(true)?;
    encoder.set_pledged_src_size(Some(size))?;
    ensure!(
        io::copy(&mut source, &mut encoder)? == size,
        "setup length changed"
    );
    let file = encoder.finish()?;
    file.rewind()?;
    let mut decoded = zstd::Decoder::new(&mut *file)?.take(size + 1);
    let mut raw = Sha256::new();
    ensure!(
        io::copy(&mut decoded, &mut raw)? == size && format!("{:x}", raw.finalize()) == r.sha256,
        "setup digest mismatch"
    );
    file.rewind()?;
    let mut packed = Sha256::new();
    io::copy(file, &mut packed)?;
    tmp.persist_noclobber(dest)?;
    Ok(format!("{:x}", packed.finalize()))
}

// SPDX-License-Identifier: BSD-2-Clause
use anyhow::{ensure, Result};
use std::{
    fs::{self, File},
    path::Path,
    process::{Command, Output},
};
pub(super) const PI_PIN: &str = "492a97559791ea31be34d00caaf527cb798153193de69c83c4028788858b9516";
pub(super) fn ok(o: Output) -> Result<String> {
    ensure!(
        o.status.success(),
        "{} {}",
        o.status,
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(String::from_utf8(o.stdout)?)
}
pub(super) fn check(file: &Path, pin: &str) -> Result<()> {
    ensure!(
        ok(Command::new("sha256sum").arg(file).output()?)?
            .split_whitespace()
            .next()
            == Some(pin),
        "hash mismatch {:?}",
        file
    );
    Ok(())
}
pub(super) struct Profile {
    pub(super) name: &'static str,
    pub(super) compressed: Option<&'static str>,
    pub(super) writer: &'static str,
    pub(super) pc99: &'static str,
}

pub(super) fn profile(name: Option<&std::ffi::OsStr>) -> Result<Profile> {
    match name {
        None => Ok(Profile {
            name: "admission",
            compressed: Some("4bb3ccc3b79688654cae4f96073cda44dab5b06ed37d5200b53d99d098494039"),
            writer: "9d90b909804135997c3f15cc4f991a3cc4e19e6f7eca954ac327e5ab0914521a",
            pc99: "3c62703491e451ea0ead1ef2dc7649593b985ff7595870ce07ea930571d00131",
        }),
        Some(value) if value == "release09" => Ok(Profile {
            name: "release09",
            compressed: None,
            writer: "4ed34476f944d13c053575057e225c1ef88fdf638ee97e2fc2758e2c734f31a6",
            pc99: "c77ffbca6e47a35f6e6863ba04244146817ea21ef4e13aa5e490ee99dfd45b01",
        }),
        Some(value) if value == "compact" => Ok(Profile {
            name: "compact",
            compressed: None,
            writer: "831944365d3cb6050afa56a0200eac77ef84acdb17e82b702ffa704263552ede",
            pc99: "96cf2c8abd6a48794d6fd4d7f0b8e431dead5a8825a3f7b14339cfc52f1daa9a",
        }),
        _ => anyhow::bail!("unknown MGMT_PROFILE"),
    }
}

// Only consume the private bytes we checked, even if the caller replaces the input.
pub(super) fn copy_input(input: &Path, staged: &Path, limit: u64) -> Result<()> {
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
    let size = std::io::copy(
        &mut source.take(meta.len() + 1),
        &mut File::create_new(staged)?,
    )?;
    ensure!(size == meta.len(), "management input changed length");
    Ok(())
}

pub(super) fn stage_writer(dir: &Path, writer: &Path, profile: &Profile) -> Result<()> {
    let staged = dir.join("input");
    let raw = dir.join("verified.raw");
    copy_input(writer, &staged, 64 * 1024 * 1024)?;
    if let Some(pin) = profile.compressed {
        check(&staged, pin)?;
        ok(Command::new("zstd")
            .arg("-d")
            .arg(&staged)
            .arg("-o")
            .arg(&raw)
            .output()?)?;
    } else {
        fs::rename(&staged, &raw)?;
    }
    check(&raw, profile.writer)?;
    fs::rename(raw, dir.join("writer.img"))?;
    Ok(())
}

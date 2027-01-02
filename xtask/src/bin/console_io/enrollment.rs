// SPDX-License-Identifier: BSD-2-Clause
//! Private operator credentials shared by the console and USB job clients.
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(super) fn input(path: &Path, limit: u64) -> Result<File> {
    let f = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let m = f.metadata()?;
    ensure!(
        m.is_file()
            && m.uid() == unsafe { libc::geteuid() }
            && m.mode() & 0o077 == 0
            && (1..=limit).contains(&m.len()),
        "expected private regular input"
    );
    Ok(f)
}

pub(super) fn credentials(dir: &str, pin: &str) -> Result<(PathBuf, String)> {
    let root = Path::new(dir);
    let key = root.join("operator");
    xtask::media_transfer::private_parent(&key)?;
    ensure!(
        root.canonicalize()? == root
            && dir
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)),
        "use a canonical operator path without SSH expansion characters"
    );
    let mut bytes = vec![];
    input(&root.join("host.pub"), 4096)?
        .take(4097)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 4096 && format!("{:x}", Sha256::digest(&bytes)) == pin,
        "host.pub digest mismatch"
    );
    Ok((key, String::from_utf8(bytes)?))
}

pub(super) fn known_hosts(key: &Path, text: &str, name: &str) -> Result<tempfile::NamedTempFile> {
    let mut fields = text.split_ascii_whitespace();
    ensure!(
        text.lines().count() == 1 && fields.next() == Some("ssh-ed25519"),
        "expected one Ed25519 host key"
    );
    let data = fields.next().unwrap_or_default();
    ensure!(
        data.len() == 68
            && data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b)),
        "malformed host key"
    );
    // The directory and its owner are trusted through the OpenSSH reopen.
    input(key, 16384)?;
    let mut hosts = tempfile::NamedTempFile::new_in("/tmp")?;
    writeln!(hosts, "{name} ssh-ed25519 {data}")?;
    hosts.flush()?;
    Ok(hosts)
}

pub(super) fn endpoint(loopback: Option<u16>) -> Result<(&'static str, u16)> {
    ensure!(loopback != Some(0), "invalid port");
    Ok(match loopback {
        Some(port) => ("127.0.0.1", port),
        None => ("10.0.2.15", 22),
    })
}

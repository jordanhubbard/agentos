// SPDX-License-Identifier: BSD-2-Clause
//! Offline Linux CM5 quorum v3 job data. The operator fences both endpoints
//! and authenticates the digest independently of the byte stream.
#[cfg(not(target_os = "linux"))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("requires Linux")
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    linux::run()
}

#[cfg(target_os = "linux")]
mod linux {
    use anyhow::{ensure, Context, Result};
    use sha2::{Digest, Sha256};
    use std::{
        ffi::CString,
        fs::{self, File, OpenOptions},
        io::{self, Read, Write},
        os::unix::fs::{MetadataExt, OpenOptionsExt},
        path::Path,
    };

    const NAME: &str = "members.quorum.v3";
    const MAGIC: &[u8; 8] = b"CM5Q3V01";
    const ROSTER: usize = 288;
    const TILE: usize = 32 + 8192 * 4;
    const HEADER: usize = 16 + ROSTER;
    const MAX: usize = HEADER + 48 * TILE;

    fn tile(i: usize) -> String {
        format!("map-{}-offset-{}.tile", 1 + i / 24, (i % 24) * 8192)
    }
    fn hash(bytes: &[u8]) -> String {
        format!("{:x}", Sha256::digest(bytes))
    }
    fn private(path: &Path, dir: bool) -> Result<File> {
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(
                libc::O_NOFOLLOW | libc::O_NONBLOCK | if dir { libc::O_DIRECTORY } else { 0 },
            )
            .open(path)?;
        let m = f.metadata()?;
        ensure!(
            m.uid() == unsafe { libc::geteuid() }
                && m.mode() & 0o077 == 0
                && (dir || (m.is_file() && m.nlink() == 1)),
            "expected private directory or unshared regular file"
        );
        Ok(f)
    }
    fn validate(data: &[u8], job: &str) -> Result<u64> {
        ensure!(
            data.len() >= HEADER && &data[..8] == MAGIC,
            "invalid header"
        );
        let mask = u64::from_le_bytes(data[8..16].try_into()?);
        ensure!(
            mask >> 48 == 0 && data.len() == HEADER + mask.count_ones() as usize * TILE,
            "invalid stream length or bitmap"
        );
        // checkpoint.c roster_checksum includes the terminating NUL.
        let sum = Sha256::new()
            .chain_update(NAME)
            .chain_update([0])
            .chain_update(&data[48..HEADER])
            .finalize();
        ensure!(data[16..48] == sum[..], "invalid roster");
        let id = data[HEADER - 32..HEADER]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        ensure!(job == id, "job mismatch");
        Ok(mask)
    }
    fn export(src: &Path, job: &str) -> Result<Vec<u8>> {
        let lock = private(src, true)?;
        lock.try_lock().context("checkpoint busy")?;
        let mut mask = 0u64;
        for e in fs::read_dir(src)? {
            let name = e?.file_name();
            if name == NAME {
                continue;
            }
            let i = (0..48)
                .find(|&i| name == tile(i).as_str())
                .context("unexpected checkpoint entry")?;
            mask |= 1 << i;
        }
        let mut data = Vec::with_capacity(MAX);
        data.extend(MAGIC);
        data.extend(mask.to_le_bytes());
        let mut append = |name: &str, size: usize| -> Result<()> {
            let f = private(&src.join(name), false)?;
            ensure!(
                f.take(size as u64 + 1).read_to_end(&mut data)? == size,
                "invalid file size"
            );
            Ok(())
        };
        append(NAME, ROSTER)?;
        for i in 0..48 {
            if mask & (1 << i) != 0 {
                append(&tile(i), TILE)?;
            }
        }
        validate(&data, job)?;
        Ok(data)
    }
    fn import(dst: &Path, job: &str, pin: &str, input: impl Read) -> Result<()> {
        let mut data = Vec::new();
        input.take(MAX as u64 + 1).read_to_end(&mut data)?;
        let mask = validate(&data, job)?;
        ensure!(hash(&data) == pin, "digest mismatch");
        let parent = dst
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let directory = private(parent, true)?;
        let tmp = tempfile::Builder::new()
            .prefix(".cm5-")
            .permissions(<fs::Permissions as std::os::unix::fs::PermissionsExt>::from_mode(0o700))
            .tempdir_in(parent)?;
        let save = |name: &str, bytes: &[u8]| -> Result<()> {
            let mut file = OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(tmp.path().join(name))?;
            file.write_all(bytes)?;
            file.sync_all()?;
            Ok(())
        };
        save(NAME, &data[16..HEADER])?;
        let mut tiles = data[HEADER..].chunks_exact(TILE);
        for i in 0..48 {
            if mask & (1 << i) != 0 {
                save(&tile(i), tiles.next().context("missing tile")?)?;
            }
        }
        private(tmp.path(), true)?.sync_all()?;
        let from = CString::new(tmp.path().as_os_str().as_encoded_bytes())?;
        let to = CString::new(dst.as_os_str().as_encoded_bytes())?;
        // Both C strings live through the syscall. Never replace even an empty directory.
        if unsafe {
            libc::renameat2(
                libc::AT_FDCWD,
                from.as_ptr(),
                libc::AT_FDCWD,
                to.as_ptr(),
                libc::RENAME_NOREPLACE,
            )
        } != 0
        {
            return Err(io::Error::last_os_error().into());
        }
        let _ = tmp.keep();
        directory
            .sync_all()
            .context("published but durability uncertain")
    }
    pub fn run() -> Result<()> {
        let args = std::env::args().skip(1).collect::<Vec<_>>();
        match args.as_slice() {
            [op, job, path] if op == "export" => {
                let data = export(Path::new(path), job)?;
                let mut out = io::stdout().lock();
                out.write_all(&data)?;
                out.flush()?;
                eprintln!("{}", hash(&data));
                Ok(())
            }
            [op, job, pin, path] if op == "import" => {
                import(Path::new(path), job, pin, io::stdin().lock())
            }
            _ => anyhow::bail!("usage: agentos-checkpoint export JOB SOURCE >stream\n       agentos-checkpoint import JOB SHA256 NEW_DIR <stream"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::{symlink, PermissionsExt};
        fn fixture() -> Result<(tempfile::TempDir, String, Vec<u8>)> {
            let base = tempfile::Builder::new()
                .permissions(fs::Permissions::from_mode(0o700))
                .tempdir()?;
            let job = "07".repeat(32);
            let mut data = MAGIC.to_vec();
            data.extend((1u64 << 47).to_le_bytes());
            let roster = [7; 256];
            data.extend(
                Sha256::new()
                    .chain_update(b"members.quorum.v3\0")
                    .chain_update(roster)
                    .finalize(),
            );
            data.extend(roster);
            data.extend([8; TILE]);
            Ok((base, job, data))
        }
        #[test]
        fn untrusted_stream() -> Result<()> {
            let (base, job, data) = fixture()?;
            let dst = base.path().join("target");
            let pin = hash(&data);
            assert!(import(&dst, &"08".repeat(32), &pin, &data[..]).is_err());
            assert!(import(&dst, &job, &job, &data[..]).is_err());
            for pos in [0, 14, 16, HEADER - 1, HEADER] {
                let mut bad = data.clone();
                bad[pos] ^= 1;
                let digest = if pos == HEADER {
                    pin.clone()
                } else {
                    hash(&bad)
                };
                assert!(import(&dst, &job, &digest, &bad[..]).is_err());
            }
            for len in [0, HEADER - 1, data.len() - 1, data.len() + 1, MAX + 1] {
                let mut bad = data.clone();
                bad.resize(len, 0);
                assert!(import(&dst, &job, &hash(&bad), &bad[..]).is_err());
            }
            assert_eq!(fs::read_dir(base.path())?.count(), 0);
            fs::create_dir(&dst)?;
            assert!(import(&dst, &job, &pin, &data[..]).is_err());
            assert_eq!(fs::read_dir(&dst)?.count(), 0);
            Ok(())
        }

        #[test]
        fn locked_or_ambiguous_source() -> Result<()> {
            let (base, job, data) = fixture()?;
            let src = base.path().join("src");
            import(&src, &job, &hash(&data), &data[..])?;
            assert_eq!(export(&src, &job)?, data);
            let lock = File::open(&src)?;
            lock.try_lock()?;
            assert!(export(&src, &job).is_err());
            drop(lock);
            assert!(export(&src, &"00".repeat(32)).is_err());
            fs::write(src.join("crl.v2"), b"policy")?;
            assert!(export(&src, &job).is_err());
            fs::remove_file(src.join("crl.v2"))?;
            let path = src.join("map-2-offset-188416.tile");
            let link = base.path().join("copy");
            fs::hard_link(&path, &link)?;
            assert!(export(&src, &job).is_err());
            fs::remove_file(&path)?;
            symlink(&link, &path)?;
            assert!(export(&src, &job).is_err());
            fs::rename(link, &path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
            assert!(export(&src, &job).is_err());
            Ok(())
        }
    }
}

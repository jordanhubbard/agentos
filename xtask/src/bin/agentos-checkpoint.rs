// SPDX-License-Identifier: BSD-2-Clause
//! Offline Linux CM5 quorum v3/v4 job data. The operator fences both endpoints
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

    #[derive(Clone, Copy)]
    struct Profile {
        roster: &'static str,
        magic: &'static [u8; 8],
        native: bool,
    }
    const V3: Profile = Profile {
        roster: "members.quorum.v3",
        native: false,
        magic: b"CM5Q3V01",
    };
    const V4: Profile = Profile {
        roster: "members.quorum.v4",
        native: false,
        magic: b"CM5Q4V01",
    };
    const NATIVE: Profile = Profile {
        roster: V4.roster,
        magic: b"CM5N4V01",
        native: true,
    };
    const ROSTER: usize = 288;
    const TILE: usize = 32 + 8192 * 4;
    #[cfg(test)]
    const HEADER: usize = 16 + ROSTER;
    impl Profile {
        fn count(self) -> usize {
            if self.native {
                144
            } else {
                48
            }
        }
        fn prefix(self) -> usize {
            if self.native {
                32
            } else {
                16
            }
        }
        fn tile(self, i: usize) -> String {
            let stride = if self.native { 96 } else { 8192 };
            format!("map-{}-offset-{}.tile", 1 + i / 24, (i % 24) * stride)
        }
        fn size(self, i: usize) -> usize {
            if self.native {
                32 + 4 * (96 - usize::from(i % 24 == 23))
            } else {
                TILE
            }
        }
        fn max(self) -> usize {
            self.prefix() + ROSTER + (0..self.count()).map(|i| self.size(i)).sum::<usize>()
        }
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
    fn validate(profile: Profile, data: &[u8], job: &str) -> Result<Vec<usize>> {
        let start = profile.prefix();
        let header = start + ROSTER;
        ensure!(
            data.len() >= header && &data[..8] == profile.magic,
            "invalid header"
        );
        let bit = |i: usize| data[8 + i / 8] & (1 << (i % 8)) != 0;
        let tiles: Vec<_> = (0..profile.count()).filter(|&i| bit(i)).collect();
        ensure!(
            !(profile.count()..(start - 8) * 8).any(bit)
                && data.len() == header + tiles.iter().map(|&i| profile.size(i)).sum::<usize>(),
            "invalid stream length or bitmap"
        );
        // checkpoint.c roster_checksum includes the terminating NUL.
        let sum = Sha256::new()
            .chain_update(profile.roster)
            .chain_update([0])
            .chain_update(&data[start + 32..header])
            .finalize();
        ensure!(data[start..start + 32] == sum[..], "invalid roster");
        let id = data[header - 32..header]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        ensure!(job == id, "job mismatch");
        Ok(tiles)
    }
    fn export(profile: Profile, src: &Path, job: &str) -> Result<Vec<u8>> {
        snapshot(profile, src, job, None)
    }
    // A separately authorized recovery request may sync the exact descriptors
    // read under the directory lock. Normal export keeps one file open at a time.
    fn snapshot(
        profile: Profile,
        src: &Path,
        job: &str,
        sync_pin: Option<&str>,
    ) -> Result<Vec<u8>> {
        let lock = private(src, true)?;
        lock.try_lock().context("checkpoint busy")?;
        let mut data = Vec::with_capacity(profile.max());
        data.extend(profile.magic);
        data.resize(profile.prefix(), 0);
        for e in fs::read_dir(src)? {
            let name = e?.file_name();
            if name == profile.roster {
                continue;
            }
            let i = (0..profile.count())
                .find(|&i| name == profile.tile(i).as_str())
                .context("unexpected checkpoint entry")?;
            data[8 + i / 8] |= 1 << (i % 8);
        }
        let selected: Vec<_> = (0..profile.count())
            .filter(|&i| data[8 + i / 8] & (1 << (i % 8)) != 0)
            .collect();
        let mut files = Vec::new();
        let mut append = |name: &str, size: usize| -> Result<()> {
            let f = private(&src.join(name), false)?;
            ensure!(
                (&f).take(size as u64 + 1).read_to_end(&mut data)? == size,
                "invalid file size"
            );
            if sync_pin.is_some() {
                files.push(f);
            }
            Ok(())
        };
        append(profile.roster, ROSTER)?;
        for i in selected {
            append(&profile.tile(i), profile.size(i))?;
        }
        validate(profile, &data, job)?;
        if let Some(pin) = sync_pin {
            ensure!(hash(&data) == pin, "digest mismatch");
            let parent = private(src.parent().context("missing parent")?, true)?;
            for file in files {
                file.sync_all()?;
            }
            lock.sync_all()?;
            parent.sync_all()?;
        }
        Ok(data)
    }
    fn import(profile: Profile, dst: &Path, job: &str, pin: &str, input: impl Read) -> Result<()> {
        let mut data = Vec::new();
        input
            .take(profile.max() as u64 + 1)
            .read_to_end(&mut data)?;
        let selected = validate(profile, &data, job)?;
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
        let mut offset = profile.prefix() + ROSTER;
        save(profile.roster, &data[profile.prefix()..offset])?;
        for i in selected {
            let end = offset + profile.size(i);
            save(&profile.tile(i), &data[offset..end])?;
            offset = end;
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
    fn verify(
        profile: Profile,
        dst: &Path,
        job: &str,
        pin: &str,
        mut input: impl Read,
    ) -> Result<()> {
        ensure!(input.read(&mut [0])? == 0, "unexpected verification input");
        // Reuse export's exclusive lock and complete inventory. Do not expose
        // the observed digest, individual files or local errors over SSH.
        ensure!(
            export(profile, dst, job).is_ok_and(|data| hash(&data) == pin),
            "checkpoint unconfirmed"
        );
        Ok(())
    }
    pub fn run() -> Result<()> {
        let args = std::env::args().skip(1).collect::<Vec<_>>();
        let (profile, action) = match args.as_slice() {
            [flag, rest @ ..] if flag == "--v4" => (V4, rest),
            [flag, rest @ ..] if flag == "--native-v4" => (NATIVE, rest),
            rest => (V3, rest),
        };
        match action {
            [op, job, path] if op == "export" => {
                let data = export(profile, Path::new(path), job)?;
                let mut out = io::stdout().lock();
                out.write_all(&data)?;
                out.flush()?;
                eprintln!("{}", hash(&data));
                Ok(())
            }
            [op, job, pin, path] if op == "import" => {
                import(profile, Path::new(path), job, pin, io::stdin().lock())
            }
            [op, job, pin, path] if op == "receive" || op == "sync" => {
                // Only the forced command supplies arguments. Never parse a remote
                // path, shell fragment or digest from SSH_ORIGINAL_COMMAND.
                ensure!(
                    std::env::var_os("SSH_TTY").is_none()
                        && Path::new(path).is_absolute(),
                    "restricted checkpoint receiver"
                );
                let receipt = match std::env::var("SSH_ORIGINAL_COMMAND").as_deref() {
                    Ok("cm5-sync-v1") if op == "sync" => {
                        ensure!(io::stdin().lock().read(&mut [0])? == 0, "unexpected sync input");
                        ensure!(snapshot(profile, Path::new(path), job, Some(pin)).is_ok(), "checkpoint sync unconfirmed");
                        "cm5-synced-v1"
                    }
                    Ok("cm5-import-v1") if op == "receive" => {
                        import(profile, Path::new(path), job, pin, io::stdin().lock())?;
                        "cm5-stored-v1"
                    }
                    Ok("cm5-verify-v1") if op == "receive" => {
                        verify(profile, Path::new(path), job, pin, io::stdin().lock())?;
                        "cm5-verified-v1"
                    }
                    _ => anyhow::bail!("restricted checkpoint receiver"),
                };
                let mut out = io::stdout().lock();
                writeln!(out, "{receipt} {job} {pin}")?;
                out.flush()?;
                Ok(())
            }
            _ => anyhow::bail!("usage: agentos-checkpoint [--v4|--native-v4] export JOB SOURCE >stream\n       agentos-checkpoint [--v4|--native-v4] import JOB SHA256 NEW_DIR <stream\n       agentos-checkpoint [--v4|--native-v4] receive|sync JOB SHA256 ABSOLUTE_DIR (SSH forced command)"),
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
            let mut data = V3.magic.to_vec();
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
        fn native_sparse_boundaries() -> Result<()> {
            let (base, job, _) = fixture()?;
            let path = base.path().join("job");
            let mut data = NATIVE.magic.to_vec();
            data.resize(32, 0);
            let roster = [7; 256];
            data.extend(
                Sha256::new()
                    .chain_update(b"members.quorum.v4\0")
                    .chain_update(roster)
                    .finalize(),
            );
            data.extend(roster);
            for i in [0usize, 23, 24, 63, 64, 127, 128, 143] {
                data[8 + i / 8] |= 1 << (i % 8);
                data.extend(vec![i as u8; if i % 24 == 23 { 412 } else { 416 }]);
            }
            for pos in [26, 31] {
                let mut bad = data.clone();
                bad[pos] = 1;
                assert!(import(NATIVE, &path, &job, &hash(&bad), &bad[..]).is_err());
            }
            for len in [data.len() - 1, data.len() + 4, NATIVE.max() + 1] {
                let mut bad = data.clone();
                bad.resize(len, 0);
                assert!(import(NATIVE, &path, &job, &hash(&bad), &bad[..]).is_err());
            }
            assert!(import(V4, &path, &job, &hash(&data), &data[..]).is_err());
            assert!(!path.try_exists()?);
            import(NATIVE, &path, &job, &hash(&data), &data[..])?;
            assert_eq!(
                fs::read(path.join("map-6-offset-2208.tile"))?,
                vec![143; 412]
            );
            assert_eq!(fs::read(path.join("map-2-offset-0.tile"))?, vec![24; 416]);
            assert_eq!(export(NATIVE, &path, &job)?, data);
            verify(NATIVE, &path, &job, &hash(&data), io::empty())?;
            assert!(export(V4, &path, &job).is_err());
            fs::write(path.join("map-6-offset-2208.tile"), [0; 416])?;
            assert!(export(NATIVE, &path, &job).is_err());
            Ok(())
        }

        #[test]
        fn profiles_are_not_interchangeable() -> Result<()> {
            let (base, job, v3) = fixture()?;
            let mut v4 = v3.clone();
            v4[..8].copy_from_slice(b"CM5Q4V01");
            let digest = Sha256::new()
                .chain_update(b"members.quorum.v4\0")
                .chain_update(&v4[48..HEADER])
                .finalize();
            v4[16..48].copy_from_slice(&digest);
            for (profile, other, data) in [(V3, V4, v3), (V4, V3, v4)] {
                let path = base.path().join(profile.roster);
                assert!(import(other, &path, &job, &hash(&data), &data[..]).is_err());
                let mut relabelled = data.clone();
                relabelled[..8].copy_from_slice(other.magic);
                assert!(import(other, &path, &job, &hash(&relabelled), &relabelled[..]).is_err());
                assert!(!path.try_exists()?);
                import(profile, &path, &job, &hash(&data), &data[..])?;
                assert_eq!(export(profile, &path, &job)?, data);
                let check = || verify(profile, &path, &job, &hash(&data), io::empty());
                let sync = || snapshot(profile, &path, &job, Some(&hash(&data)));
                assert_eq!(sync()?, data);
                assert!(snapshot(profile, &path, &job, Some(&hash(b"wrong"))).is_err());
                assert!(snapshot(other, &path, &job, Some(&hash(&data))).is_err());
                check()?;
                assert!(verify(profile, &path, &job, &hash(&data), &[1][..]).is_err());
                assert!(verify(profile, &path, &job, &hash(b"wrong"), io::empty()).is_err());
                assert!(verify(other, &path, &job, &hash(&data), io::empty()).is_err());
                let lock = private(&path, true)?;
                lock.try_lock()?;
                assert!(sync().is_err());
                assert!(check().is_err());
                drop(lock);
                check()?;
                assert!(export(other, &path, &job).is_err());
                fs::copy(path.join(profile.roster), path.join(other.roster))?;
                assert!(check().is_err());
                assert!(export(profile, &path, &job).is_err());
            }
            Ok(())
        }

        #[test]
        fn untrusted_stream() -> Result<()> {
            let (base, job, data) = fixture()?;
            let dst = base.path().join("target");
            let pin = hash(&data);
            assert!(import(V3, &dst, &"08".repeat(32), &pin, &data[..]).is_err());
            assert!(import(V3, &dst, &job, &job, &data[..]).is_err());
            for pos in [0, 14, 16, HEADER - 1, HEADER] {
                let mut bad = data.clone();
                bad[pos] ^= 1;
                let digest = if pos == HEADER {
                    pin.clone()
                } else {
                    hash(&bad)
                };
                assert!(import(V3, &dst, &job, &digest, &bad[..]).is_err());
            }
            for len in [0, HEADER - 1, data.len() - 1, data.len() + 1, V3.max() + 1] {
                let mut bad = data.clone();
                bad.resize(len, 0);
                assert!(import(V3, &dst, &job, &hash(&bad), &bad[..]).is_err());
            }
            assert_eq!(fs::read_dir(base.path())?.count(), 0);
            fs::create_dir(&dst)?;
            assert!(import(V3, &dst, &job, &pin, &data[..]).is_err());
            assert_eq!(fs::read_dir(&dst)?.count(), 0);
            Ok(())
        }

        #[test]
        fn locked_or_ambiguous_source() -> Result<()> {
            let (base, job, data) = fixture()?;
            let src = base.path().join("src");
            import(V3, &src, &job, &hash(&data), &data[..])?;
            assert_eq!(export(V3, &src, &job)?, data);
            let lock = File::open(&src)?;
            lock.try_lock()?;
            assert!(export(V3, &src, &job).is_err());
            drop(lock);
            assert!(export(V3, &src, &"00".repeat(32)).is_err());
            fs::write(src.join("crl.v2"), b"policy")?;
            assert!(export(V3, &src, &job).is_err());
            fs::remove_file(src.join("crl.v2"))?;
            let path = src.join("map-2-offset-188416.tile");
            let link = base.path().join("copy");
            fs::hard_link(&path, &link)?;
            assert!(export(V3, &src, &job).is_err());
            fs::remove_file(&path)?;
            symlink(&link, &path)?;
            assert!(export(V3, &src, &job).is_err());
            fs::rename(link, &path)?;
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
            assert!(export(V3, &src, &job).is_err());
            Ok(())
        }
    }
}

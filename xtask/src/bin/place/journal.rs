// SPDX-License-Identifier: BSD-2-Clause
//! Private operator storage. Only the operator owns the directory and its
//! ancestors. A durable intent cannot demonstrate that SSH reached a manager.
use super::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    os::fd::AsRawFd,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(super) struct Journal {
    dir: File,
    path: PathBuf,
    intent: Value,
}

fn checked(file: &File, dir: bool) -> Result<()> {
    let meta = file.metadata()?;
    ensure!(
        (if dir { meta.is_dir() } else { meta.is_file() })
            && meta.uid() == unsafe { libc::geteuid() }
            && meta.mode() & 0o077 == 0,
        "journal requires private operator-owned storage"
    );
    Ok(())
}

fn encode(value: &Value) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value)?;
    Ok(serde_json::to_vec(&json!({
        "record": value, "sha256":format!("{:x}",Sha256::digest(bytes))
    }))?)
}

fn read(path: &Path) -> Result<Value> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    checked(&file, false)?;
    let mut bytes = Vec::new();
    file.take(2049).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 2048, "oversize journal entry");
    let envelope: Value = serde_json::from_slice(&bytes)?;
    let value = &envelope["record"];
    ensure!(encode(value)? == bytes, "damaged journal entry");
    Ok(value.clone())
}

impl Journal {
    pub(super) fn open(root: &Path, manager: &str, request: &str, pc: bool) -> Result<Self> {
        validate_request(request)?;
        ensure!(root.is_absolute(), "expected absolute MGMT_JOURNAL");
        let dir = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(root)?;
        checked(&dir, true)?;
        let job = if pc { "pc99-survivor" } else { "arm-progress" };
        let intent = json!({"version":1, "manager":manager,"job":job,"request":request});
        // Keep publication, validation and directory sync on the same Linux
        // directory even if its original path is renamed mid-command.
        let path = PathBuf::from(format!("/proc/self/fd/{}/{}", dir.as_raw_fd(), request));
        Ok(Self { dir, path, intent })
    }

    // Publish only fully written files. Never replace another process's
    // reservation or completion. Sync the directory before returning.
    fn publish(&self, ext: &str, value: &Value, repeat: bool) -> Result<()> {
        let path = self.path.with_extension(ext);
        let mut staged = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
        staged.write_all(&encode(value)?)?;
        staged.as_file().sync_all()?;
        if let Err(e) = staged.persist_noclobber(&path) {
            if !repeat || e.error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(e.error.into());
            }
            ensure!(read(&path)? == *value, "conflicting completion");
        }
        self.dir.sync_all()?;
        Ok(())
    }

    pub(super) fn reserve(&self) -> Result<()> {
        match self.path.with_extension("done").symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => anyhow::bail!("request already completed"),
        }
        self.publish("intent", &self.intent, false)
            .context("request reservation unavailable")
    }

    fn check_intent(&self) -> Result<()> {
        ensure!(
            read(&self.path.with_extension("intent"))? == self.intent,
            "manager, request or job mismatch"
        );
        Ok(())
    }

    pub(super) fn complete(&self, receipt: &Value) -> Result<()> {
        self.check_intent()?;
        self.publish(
            "done",
            &json!({"intent":self.intent,"receipt":receipt}),
            true,
        )
    }

    pub(super) fn history(&self) -> Result<Value> {
        self.check_intent()?;
        let done = read(&self.path.with_extension("done")).context("completion unconfirmed")?;
        let receipt = parse_receipt(
            &done["receipt"].to_string(),
            self.intent["request"].as_str().unwrap(),
            self.intent["job"] == "pc99-survivor",
        )?;
        ensure!(
            done == json!({"intent":self.intent,"receipt":receipt}),
            "completion mismatch"
        );
        Ok(json!({"historical":true,"intent":self.intent,"receipt":receipt}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
    };

    const ID: &str = "00112233445566778899aabbccddeeff";
    fn record() -> Value {
        json!({"request":ID,"challenge":7,"calls":32,"retired":true})
    }

    fn private() -> Result<tempfile::TempDir> {
        let tmp = tempfile::tempdir()?;
        fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700))?;
        Ok(tmp)
    }

    #[test]
    fn incomplete_intent_survives_reopen_and_cannot_be_redirected() -> Result<()> {
        let temp = private()?;
        let open = |manager, pc| Journal::open(temp.path(), manager, ID, pc);
        open("pc", true)?.reserve()?;
        for j in [open("pc", true)?, open("other", true)?, open("pc", false)?] {
            ensure!(j.reserve().is_err() && j.history().is_err());
        }
        ensure!(open("other", true)?.complete(&record()).is_err());
        let j = open("pc", true)?;
        j.complete(&record())?;
        j.complete(&record())?;
        let mut changed = record();
        changed["challenge"] = json!(8);
        ensure!(j.complete(&changed).is_err());
        ensure!(open("pc", true)?.history()?["receipt"] == record());
        ensure!(open("pc", false)?.history().is_err());
        fs::remove_file(j.path.with_extension("intent"))?;
        ensure!(j.reserve().is_err() && j.history().is_err());
        Ok(())
    }

    #[test]
    fn only_one_concurrent_reservation() -> Result<()> {
        let temp = private()?;
        let barrier = std::sync::Barrier::new(8);
        let count = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        Journal::open(temp.path(), "pc", ID, true)
                            .unwrap()
                            .reserve()
                            .is_ok()
                    })
                })
                .collect();
            threads
                .into_iter()
                .map(|t| usize::from(t.join().unwrap()))
                .sum::<usize>()
        });
        ensure!(count == 1);
        Ok(())
    }

    #[test]
    fn verify_directory_and_record_on_every_read() -> Result<()> {
        let temp = private()?;
        let storage = temp.path().join("store");
        let moved = temp.path().join("moved");
        fs::create_dir(&storage)?;
        fs::set_permissions(&storage, fs::Permissions::from_mode(0o755))?;
        ensure!(Journal::open(&storage, "pc", ID, true).is_err());
        fs::set_permissions(&storage, fs::Permissions::from_mode(0o700))?;
        let j = Journal::open(&storage, "pc", ID, true)?;
        j.reserve()?;
        fs::rename(&storage, &moved)?;
        fs::create_dir(&storage)?;
        j.complete(&record())?;
        ensure!(storage.read_dir()?.next().is_none());
        let done = moved.join(ID).with_extension("done");
        let good = fs::read(&done)?;
        let mut valid_json: Value = serde_json::from_slice(&good)?;
        valid_json["record"]["receipt"]["challenge"] = json!(8);
        fs::write(&done, serde_json::to_vec(&valid_json)?)?;
        ensure!(j
            .history()
            .unwrap_err()
            .chain()
            .any(|e| e.to_string() == "damaged journal entry"));
        let mut damaged = good.clone();
        damaged[0] ^= 1;
        for bytes in [damaged, vec![0; 2049], good[..good.len() - 1].to_vec()] {
            fs::write(&done, bytes)?;
            ensure!(j.history().is_err());
        }
        let mut invalid = record();
        invalid["calls"] = json!(31);
        fs::write(
            &done,
            encode(&json!({"intent":j.intent,"receipt":invalid}))?,
        )?;
        ensure!(j.history().is_err());
        fs::remove_file(&done)?;
        symlink(moved.join(ID).with_extension("intent"), &done)?;
        ensure!(j.history().is_err());
        fs::remove_file(&done)?;
        let path = std::ffi::CString::new(done.as_os_str().as_encoded_bytes())?;
        ensure!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) } == 0);
        ensure!(j.history().is_err());
        Ok(())
    }
}

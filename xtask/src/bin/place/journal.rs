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

fn open_dir(root: &Path) -> Result<File> {
    ensure!(root.is_absolute(), "expected absolute MGMT_JOURNAL");
    let dir = OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(root)?;
    checked(&dir, true)?;
    Ok(dir)
}

const MAX_REQUESTS: usize = 4096;

fn index(base: &Path) -> Result<std::collections::BTreeMap<String, u8>> {
    let mut ids = std::collections::BTreeMap::new();
    for entry in std::fs::read_dir(base)? {
        let name = entry?.file_name();
        let (id, ext) = name
            .to_str()
            .and_then(|s| s.split_once('.'))
            .context("unexpected journal entry")?;
        validate_request(id)?;
        let bit = match ext {
            "intent" => 1,
            "done" => 2,
            _ => anyhow::bail!("unexpected journal suffix"),
        };
        let mask = ids.entry(id.to_owned()).or_insert(0);
        ensure!(*mask & bit == 0, "duplicate journal entry");
        *mask |= bit;
        ensure!(
            ids.len() <= MAX_REQUESTS,
            "journal listing exceeds {MAX_REQUESTS} requests"
        );
    }
    ensure!(ids.values().all(|mask| mask & 1 != 0), "orphan completion");
    Ok(ids)
}

// A quiescent directory, not a snapshot of concurrent dispatch. Resolve
// every entry relative to one held descriptor. Validate before printing.
pub(super) fn list(root: &Path) -> Result<Value> {
    let dir = open_dir(root)?;
    let base = PathBuf::from(format!("/proc/self/fd/{}", dir.as_raw_fd()));
    let ids = index(&base)?;
    let mut rows = Vec::new();
    for (id, mask) in ids {
        let path = base.join(&id);
        let intent = read(&path.with_extension("intent"))?;
        let manager = intent["manager"].as_str().context("missing manager")?;
        ensure!(valid_boot(manager), "invalid manager identity");
        let job = intent["job"].as_str().context("missing job")?;
        let expected = match job {
            "arm-progress" | "pc99-survivor" => {
                json!({"version":1,"request":id,"manager":manager,"job":job})
            }
            "usb-progress" => usb_intent(
                manager,
                &id,
                intent["serial"].as_str().context("missing USB serial")?,
            )?,
            _ => anyhow::bail!("invalid journal intent"),
        };
        ensure!(intent == expected, "invalid journal intent");
        let journal = Journal {
            dir: dir.try_clone()?,
            path,
            intent,
        };
        if mask == 3 {
            rows.push(journal.history()?);
        } else {
            rows.push(json!({"intent":journal.intent,"unconfirmed":true}));
        }
    }
    Ok(Value::Array(rows))
}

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

fn usb_intent(manager: &str, request: &str, serial: &str) -> Result<Value> {
    ensure!(valid_boot(manager), "invalid manager identity");
    // Same single-token alphabet as the Linux FTDI helper. No shell syntax.
    ensure!(
        (1..=64).contains(&serial.len())
            && serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
        "invalid USB serial"
    );
    // The existing manager stores only a 32-digit ID with the six replies.
    // Bind that lookup to the full USB intent across independent journals.
    // No field may contain a newline. This is correlation, not authentication.
    validate_request(request)?;
    let digest = Sha256::digest(format!("usb-progress-v2\n{manager}\n{serial}\n{request}\n"));
    let manager_request = &format!("{digest:x}")[..32];
    Ok(
        json!({"version":2,"manager":manager,"job":"usb-progress","request":request,
        "serial":serial,"manager_request":manager_request}),
    )
}

impl Journal {
    pub(super) fn manager_request(&self) -> &str {
        self.intent["manager_request"]
            .as_str()
            .unwrap_or_else(|| self.intent["request"].as_str().unwrap())
    }
    pub(super) fn open(root: &Path, manager: &str, request: &str, pc: bool) -> Result<Self> {
        let job = if pc { "pc99-survivor" } else { "arm-progress" };
        let intent = json!({"version":1, "manager":manager,"job":job,"request":request});
        Self::bound(root, request, intent)
    }

    pub(super) fn usb(root: &Path, manager: &str, request: &str, serial: &str) -> Result<Self> {
        Self::bound(root, request, usb_intent(manager, request, serial)?)
    }

    fn bound(root: &Path, request: &str, intent: Value) -> Result<Self> {
        validate_request(request)?;
        let dir = open_dir(root)?;
        // Keep publication, validation and directory sync on the same Linux
        // directory even if its original path is renamed mid-command.
        let path = PathBuf::from(format!("/proc/self/fd/{}/{}", dir.as_raw_fd(), request));
        Ok(Self { dir, path, intent })
    }

    // Publish only fully written files. Never replace another process's
    // reservation or completion. Sync the directory before returning.
    fn publish(&self, ext: &str, value: &Value, repeat: bool) -> Result<()> {
        let path = self.path.with_extension(ext);
        // A named temporary file left by a killed writer would invalidate
        // every subsequent offline inventory. Give the inode its first
        // directory entry only after all bytes have reached the filesystem.
        let mut staged = OpenOptions::new()
            .write(true)
            .custom_flags(libc::O_TMPFILE)
            .mode(0o600)
            .open(path.parent().unwrap())
            .context("journal requires Linux O_TMPFILE support")?;
        staged.write_all(&encode(value)?)?;
        staged.sync_all()?;
        let source = std::ffi::CString::new(format!("/proc/self/fd/{}", staged.as_raw_fd()))?;
        let name = std::ffi::CString::new(path.file_name().unwrap().as_encoded_bytes())?;
        // Follow only our own procfs descriptor. linkat never replaces the
        // destination, including when another publisher wins the race.
        let linked = unsafe {
            libc::linkat(
                libc::AT_FDCWD,
                source.as_ptr(),
                self.dir.as_raw_fd(),
                name.as_ptr(),
                libc::AT_SYMLINK_FOLLOW,
            )
        };
        if linked != 0 {
            let error = std::io::Error::last_os_error();
            if !repeat || error.kind() != std::io::ErrorKind::AlreadyExists {
                return Err(error.into());
            }
            ensure!(read(&path)? == *value, "conflicting completion");
        }
        self.dir.sync_all()?;
        Ok(())
    }

    // Reopen the *held* directory for an independent open-file description.
    // Drop releases the advisory lock on every return, before any SSH.
    // Serialize completion links too so they cannot race directory iteration.
    fn writer(&self) -> Result<File> {
        let lock = File::open(self.path.parent().unwrap())?;
        let start = std::time::Instant::now();
        loop {
            match lock.try_lock() {
                Ok(()) => return Ok(lock),
                Err(std::fs::TryLockError::WouldBlock)
                    if start.elapsed() < std::time::Duration::from_secs(1) =>
                {
                    std::thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(error) => return Err(error).context("journal writer unavailable"),
            }
        }
    }

    pub(super) fn reserve(&self) -> Result<()> {
        let _writer = self.writer()?;
        match self.path.with_extension("done").symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
            Ok(_) => anyhow::bail!("request already completed"),
        }
        let ids = index(self.path.parent().unwrap())?;
        ensure!(
            ids.len() < MAX_REQUESTS,
            "request reservation unavailable: journal at {MAX_REQUESTS} requests"
        );
        self.publish("intent", &self.intent, false)
            .context("request reservation unavailable")
    }

    pub(super) fn check_intent(&self) -> Result<()> {
        ensure!(
            read(&self.path.with_extension("intent"))? == self.intent,
            "manager, request or job mismatch"
        );
        Ok(())
    }

    pub(super) fn complete(&self, receipt: &Value) -> Result<()> {
        let _writer = self.writer()?;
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
            self.manager_request(),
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

    #[test]
    fn usb_identity_is_separate_from_runtime_records() -> Result<()> {
        let tmp = private()?;
        let root = tmp.path();
        let boot = "12345678-1234-1234-1234-123456789abc";
        for serial in ["", "X Y", "a;exit", "$(id)", "x\n", "a/b", &"x".repeat(65)] {
            ensure!(Journal::usb(root, boot, ID, serial).is_err());
        }
        let job = Journal::usb(root, boot, ID, "AOS-LAB")?;
        job.reserve()?;
        let arm = Journal::open(root, boot, ID, false)?;
        ensure!(arm.check_intent().is_err() && arm.reserve().is_err());
        ensure!(Journal::usb(root, boot, ID, "other")?
            .check_intent()
            .is_err());
        let legacy = Journal::open(root, boot, "dddddddddddddddddddddddddddddddd", false)?;
        legacy.reserve()?;
        ensure!(
            job.manager_request() != ID
                && job.manager_request()
                    != Journal::usb(root, boot, ID, "other")?.manager_request()
        );
        let receipt = json!({"request":job.manager_request(),"before":15,"after":4096,"stopped":[4100,0,4103,0],"seq":6,"epoch":2,"retired":1});
        job.complete(&receipt)?;
        ensure!(job.history()?["receipt"] == receipt && list(root)?.as_array().unwrap().len() == 2);
        ensure!(job.reserve().is_err() && arm.history().is_err());
        let path = root.join(format!("{ID}.intent"));
        for (key, bad) in [
            ("serial", json!("x y")),
            ("version", json!(1)),
            ("job", json!("arm-progress")),
            ("extra", json!(true)),
        ] {
            let mut altered = job.intent.clone();
            altered[key] = bad;
            fs::write(&path, encode(&altered)?)?;
            ensure!(list(root).is_err());
        }
        Ok(())
    }

    #[test]
    fn inventory_requires_bound_intents_and_private_storage() -> Result<()> {
        let tmp = private()?;
        let root = tmp.path();
        ensure!(list(root)? == json!([]));
        let boot = "12345678-1234-1234-1234-123456789abc";
        let job = Journal::open(root, boot, ID, true)?;
        job.reserve()?;
        ensure!(list(root)? == json!([{"intent":job.intent,"unconfirmed":true}]));
        let path = root.join(format!("{ID}.intent"));
        let other = root.join(format!("{:032x}.intent", 1));
        fs::rename(&path, &other)?;
        ensure!(list(root)
            .unwrap_err()
            .to_string()
            .contains("invalid journal intent"));
        fs::rename(&other, &path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644))?;
        ensure!(list(root).is_err());
        fs::remove_file(path)?;
        Journal::open(root, "bad", ID, true)?.reserve()?;
        ensure!(list(root)
            .unwrap_err()
            .to_string()
            .contains("invalid manager identity"));
        Ok(())
    }

    #[test]
    fn inventory_refuses_stray_entries_and_overflow_before_reading() -> Result<()> {
        let tmp = private()?;
        let root = tmp.path();
        let stray = root.join(format!("{ID}.tmp"));
        File::create(&stray)?;
        ensure!(list(root)
            .unwrap_err()
            .to_string()
            .contains("unexpected journal suffix"));
        fs::remove_file(stray)?;
        for i in 0..4097 {
            File::create(root.join(format!("{i:032x}.intent")))?;
        }
        ensure!(list(root).unwrap_err().to_string().contains("exceeds 4096"));
        Ok(())
    }

    const ID: &str = "00112233445566778899aabbccddeeff";

    #[test]
    fn interrupted_publication_preserves_inventory() -> Result<()> {
        use std::os::unix::process::ExitStatusExt;
        const BOOT: &str = "12345678-1234-1234-1234-123456789abc";
        const CHILD: &str = "AOS_TEST_JOURNAL_LIMIT";
        if let Some(root) = std::env::var_os(CHILD) {
            let job = Journal::open(Path::new(&root), BOOT, ID, true)?;
            let limit = libc::rlimit {
                rlim_cur: 17,
                rlim_max: 17,
            };
            unsafe {
                ensure!(libc::signal(libc::SIGXFSZ, libc::SIG_DFL) != libc::SIG_ERR);
                ensure!(libc::setrlimit(libc::RLIMIT_FSIZE, &limit) == 0);
            }
            return if std::env::var_os("AOS_TEST_DONE").is_some() {
                job.complete(&record())
            } else {
                job.reserve()
            };
        }
        let temp = private()?;
        let root = temp.path();
        let old = "112233445566778899aabbccddeeff00";
        let prior = Journal::open(root, BOOT, old, true)?;
        prior.reserve()?;
        let mut receipt = record();
        receipt["request"] = json!(old);
        prior.complete(&receipt)?;
        let job = Journal::open(root, BOOT, ID, true)?;
        for done in [false, true] {
            let mut child = std::process::Command::new(std::env::current_exe()?);
            child
                .args([
                    "--exact",
                    "journal::tests::interrupted_publication_preserves_inventory",
                ])
                .env(CHILD, root)
                .env_remove("AOS_TEST_DONE");
            if done {
                job.reserve()?;
                child.env("AOS_TEST_DONE", "1");
            }
            let before = list(root)?;
            let result = child.output()?;
            ensure!(result.status.signal() == Some(libc::SIGXFSZ), "{result:?}");
            ensure!(list(root)? == before && prior.history()?["receipt"] == receipt);
        }
        ensure!(job.reserve().is_err() && job.history().is_err());
        job.complete(&record())?;
        ensure!(job.history()?["receipt"] == record());
        Ok(())
    }
    fn record() -> Value {
        json!({"request":ID,"challenge":7,"calls":32,"retired":true})
    }

    #[test]
    fn stalled_writer_never_publishes_a_partial_reservation() -> Result<()> {
        let tmp = private()?;
        let boot = "12345678-1234-1234-1234-123456789abc";
        let job = Journal::open(tmp.path(), boot, ID, true)?;
        let held = job.writer()?;
        ensure!(job
            .reserve()
            .unwrap_err()
            .to_string()
            .contains("journal writer unavailable"));
        ensure!(list(tmp.path())? == json!([]));
        drop(held);
        job.reserve()?;
        job.complete(&record())?;
        ensure!(list(tmp.path())? == json!([job.history()?]));
        Ok(())
    }

    #[test]
    fn concurrent_last_slot_remains_recoverable() -> Result<()> {
        use std::sync::Barrier;
        let temp = private()?;
        let root = temp.path();
        let boot = "12345678-1234-1234-1234-123456789abc";
        for i in 0..4095 {
            let id = format!("{i:032x}");
            let job = Journal::open(root, boot, &id, true)?;
            let path = root.join(format!("{id}.intent"));
            fs::write(&path, encode(&job.intent)?)?;
            fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        }
        let gate = Barrier::new(2);
        let run = |i: usize| -> Result<_> {
            let id = format!("{i:032x}");
            gate.wait();
            let job = Journal::open(root, boot, &id, true)?;
            Ok((id, job.reserve()))
        };
        let mut rows = std::thread::scope(|scope| -> Result<_> {
            let a = scope.spawn(|| run(4095));
            let b = run(4096)?;
            Ok([a.join().unwrap()?, b])
        })?;
        rows.sort_by_key(|(_, r)| r.is_err());
        let [(id, win), (_, lose)] = rows;
        win?;
        ensure!(lose.is_err(), "both publishers acquired last slot");
        let full = Journal::open(root, boot, ID, true)?;
        ensure!(
            full.reserve().is_err(),
            "admission exceeded inventory limit"
        );
        let current = Journal::open(root, boot, &id, true)?;
        let mut receipt = record();
        receipt["request"] = json!(id);
        current.complete(&receipt)?;
        ensure!(current
            .reserve()
            .unwrap_err()
            .to_string()
            .contains("already completed"));
        let inventory = list(root)?;
        let rows = inventory.as_array().unwrap();
        ensure!(rows.len() == 4096 && rows.contains(&current.history()?));
        Ok(())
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

//! Local generation store for the disposable ARM recovery lab. The caller
//! supplies a trusted root and an independently retained latest receipt.
use super::*;
pub(in super::super::super) mod move_lab;
use serde::{Deserialize, Serialize};
use std::os::{
    fd::AsRawFd,
    unix::fs::{MetadataExt, OpenOptionsExt},
};

pub(in super::super::super) mod epoch;
pub(in super::super::super) mod journal;
const BYTES: u64 = 64 << 20;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: String,
    instance: String,
    generation: u64,
    parent: Option<String>,
    disk_sha256: String,
    boot: [String; 2],
    records: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    journal: Option<u32>,
}

fn directory(path: &Path) -> Result<File> {
    let root = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY)
        .open(path)?;
    let m = root.metadata()?;
    ensure!(
        m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "volume directory must be owner-private"
    );
    Ok(root)
}

pub(super) struct Store(File);
impl Store {
    fn lock(path: &Path) -> Result<Self> {
        Self::admit(Self::exclusive(path)?)
    }
    fn admit(store: Self) -> Result<Self> {
        if fs::symlink_metadata(store.path().join(".incoming"))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            return Ok(store);
        }
        // No authority was issued. A concurrent fork can retain a duplicate
        // until exec, so closing this descriptor alone may leave the lock held.
        // Never explicitly unlock a successfully admitted store on Drop.
        if unsafe { libc::flock(store.0.as_raw_fd(), libc::LOCK_UN) } != 0 {
            return Err(std::io::Error::last_os_error()).context("unlock rejected volume");
        }
        bail!("volume pending admission")
    }
    fn exclusive(path: &Path) -> Result<Self> {
        ensure!(path.is_absolute(), "absolute volume path required");
        let root = directory(path)?;
        if unsafe { libc::flock(root.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return Err(std::io::Error::last_os_error()).context("volume lock unavailable");
        }

        Ok(Self(root))
    }
    fn open() -> Result<Self> {
        Self::lock(&PathBuf::from(
            std::env::var_os("AOS_VOLUME_ROOT").context("set AOS_VOLUME_ROOT")?,
        ))
    }
    fn path(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }
    fn latest(&self) -> Result<u64> {
        let mut highest = 0;
        let mut count = 0u64;
        for entry in fs::read_dir(self.path())? {
            let file = entry?;
            let name = file
                .file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid volume entry"))?;
            ensure!(name != "retired.json", "volume source is retired");
            if name == ".incoming" {
                continue;
            }
            if name.starts_with(".stage-") && file.file_type()?.is_dir() {
                continue;
            }
            let n: u64 = name
                .strip_prefix("gen-")
                .context("unknown volume entry")?
                .parse()?;
            ensure!(
                file.file_type()?.is_dir() && n > 0 && name == format!("gen-{n}"),
                "invalid generation"
            );
            highest = highest.max(n);
            count += 1;
        }
        ensure!(count == highest, "missing volume generation");
        Ok(highest)
    }
    fn publish(
        &self,
        run: &Run,
        m: &Manifest,
        source: &Path,
        board: &Path,
        interrupt: bool,
    ) -> Result<Value> {
        ensure!(
            self.latest()?.checked_add(1) == Some(m.generation),
            "unexpected generation"
        );
        let stage = private_dir().prefix(".stage-").tempdir_in(self.path())?;
        let copy = |from: &Path, name: &str, digest: &str| -> Result<()> {
            let path = stage.path().join(name);
            fs::copy(from, &path)?;
            File::open(&path)?.sync_all()?;
            ensure!(
                sha256_file(&path)? == digest,
                "publication digest mismatch for {name}"
            );
            Ok(())
        };
        copy(source, "disk.raw", &m.disk_sha256)?;
        for (name, hash) in RecoveryBoot::FILES.iter().zip(&m.boot) {
            copy(&board.join(name), name, hash)?;
        }
        let bytes = serde_json::to_vec(m)?;
        let pin = format!("{:x}", Sha256::digest(&bytes));
        let mut file = File::create_new(stage.path().join("manifest.json"))?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        File::open(stage.path())?.sync_all()?;
        if interrupt {
            run.event(json!({"volume_interrupted":m.generation}))?;
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("publication interrupt failed");
        }
        // No replacement of an existing generation even on an empty
        // directory. Both names are anchored to the locked directory.
        let src = std::ffi::CString::new(stage.path().file_name().unwrap().as_encoded_bytes())?;
        let dst = std::ffi::CString::new(format!("gen-{}", m.generation))?;
        let fd = self.0.as_raw_fd();
        if unsafe { libc::renameat2(fd, src.as_ptr(), fd, dst.as_ptr(), libc::RENAME_NOREPLACE) }
            != 0
        {
            return Err(std::io::Error::last_os_error()).context("volume publication");
        }
        self.0.sync_all()?;
        let receipt = json!({"generation":m.generation,"manifest_sha256":pin,"parent":m.parent,
            "disk_sha256":m.disk_sha256,"instance":m.instance,"records":m.records});
        run.event(json!({"volume_published":receipt}))?;
        Ok(receipt)
    }
}

pub(super) fn initial(
    run: &Run,
    id: &str,
    boot: &RecoveryBoot,
    count: usize,
    disk: &Path,
    hash: &str,
    reserved: Option<&File>,
) -> Result<(Store, Value)> {
    let store = match reserved {
        Some(file) => Store(file.try_clone()?),
        None => Store::open()?,
    };
    ensure!(store.latest()? == 0, "volume already initialized");
    boot.check()?;
    let manifest = Manifest {
        format: "agentos-arm-volume-v1".into(),
        instance: id.into(),
        generation: 1,
        parent: None,
        disk_sha256: hash.into(),
        boot: boot.hashes.clone(),
        records: count,
        journal: None,
    };
    let receipt = store.publish(
        run,
        &manifest,
        disk,
        &boot.root.join(RecoveryBoot::BOARD),
        false,
    )?;
    Ok((store, receipt))
}

impl Store {
    fn stage(&self, pin: &str, tmp: &Path) -> Result<Manifest> {
        self.stage_generation(pin, tmp, self.latest()?)
    }
    fn stage_generation(&self, pin: &str, tmp: &Path, n: u64) -> Result<Manifest> {
        ensure!(n > 0, "uninitialized volume");
        let dir = directory(&self.path().join(format!("gen-{n}")))?;
        let mut data = Vec::new();
        import::input_file(&dir, "manifest.json", 4096)?
            .take(4097)
            .read_to_end(&mut data)?;
        ensure!(
            data.len() <= 4096 && format!("{:x}", Sha256::digest(&data)) == pin,
            "stale or untrusted volume pin"
        );
        let m: Manifest = serde_json::from_slice(&data)?;
        ensure!(
            m.format == "agentos-arm-volume-v1"
                && m.generation == n
                && m.instance.len() == 16
                && m.instance.bytes().all(|v| v.is_ascii_hexdigit())
                && (3..64).contains(&m.records)
                && (n == 1) == m.parent.is_none(),
            "invalid volume identity"
        );
        if let Some(parent) = &m.parent {
            let prior = directory(&self.path().join(format!("gen-{}", n - 1)))?;
            let mut bytes = Vec::new();
            import::input_file(&prior, "manifest.json", 4096)?
                .take(4097)
                .read_to_end(&mut bytes)?;
            ensure!(
                bytes.len() <= 4096 && &format!("{:x}", Sha256::digest(bytes)) == parent,
                "volume predecessor mismatch"
            );
        }
        let copy = |name: &str, to: &Path, max: u64, digest: &str| -> Result<()> {
            let mut input = import::input_file(&dir, name, max)?.take(max + 1);
            let len = std::io::copy(&mut input, &mut File::create_new(to)?)?;
            ensure!(
                (1..=max).contains(&len) && sha256_file(to)? == digest,
                "invalid volume component {name}"
            );
            Ok(())
        };
        let disk = tmp.join("work.raw");
        copy("disk.raw", &disk, BYTES, &m.disk_sha256)?;
        let f = File::open(&disk)?;
        ensure!(
            f.metadata()?.len() == BYTES && writes::records(&f, &m.instance)? == m.records,
            "inconsistent volume records"
        );
        if let Some(count) = m.journal {
            ensure!(
                journal::scan(&f, &m.instance)?.0 == count,
                "journal count mismatch"
            );
        }
        let board = tmp.join(RecoveryBoot::BOARD);
        fs::create_dir_all(&board)?;
        for (name, hash) in RecoveryBoot::FILES.iter().zip(&m.boot) {
            copy(name, &board.join(name), 256 << 20, hash)?;
        }
        Ok(m)
    }
}

pub(in super::super::super) fn restart(run: &Run) -> Result<Value> {
    let interrupt = match std::env::var_os("AOS_VOLUME_FAULT").as_deref() {
        None => false,
        Some(v) if v == "before-rename" => true,
        _ => bail!("unknown AOS_VOLUME_FAULT"),
    };
    let pin = std::env::var("AOS_VOLUME_PIN")
        .context("set AOS_VOLUME_PIN from successful producer receipt")?;
    let store = Store::open()?;
    boot_volume(
        run,
        &store,
        pin,
        if interrupt {
            WriteMode::Interrupt
        } else {
            WriteMode::Publish
        },
    )
}

#[derive(PartialEq)]
enum WriteMode {
    Publish,
    Epoch,
    Interrupt,
    Writing,
    Durable,
    Retry,
}

fn boot_volume(run: &Run, store: &Store, pin: String, mode: WriteMode) -> Result<Value> {
    boot_backend(run, store, pin, mode, None)
}

fn boot_backend(
    run: &Run,
    store: &Store,
    pin: String,
    mode: WriteMode,
    external: Option<(epoch::Provider, PathBuf)>,
) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let mut m = store.stage(&pin, dir)?;
    let id = &m.instance;
    let n = m.generation;
    let next = n.checked_add(1).context("volume generation overflow")?;
    let mut disk = dir.join("work.raw");
    let expected = dir.join("expected.raw");
    let handed = external.is_some();
    let mut provider = if let Some((server, path)) = external {
        ensure!(
            mode == WriteMode::Publish && sha256_file(&path)? == m.disk_sha256,
            "provider differs from published volume"
        );
        disk = path;
        Some(server)
    } else if mode == WriteMode::Epoch {
        ensure!(m.journal.is_none(), "epoch trial requires unused journal");
        let provider = epoch::exercise(run, dir, &m)?;
        m.journal = Some(5);
        Some(provider)
    } else {
        None
    };
    fs::copy(&disk, &expected)?;
    let mut sector = [0; 512];
    let line = format!("{id}-{next}\n");
    sector[..line.len()].copy_from_slice(line.as_bytes());
    File::options()
        .write(true)
        .open(&expected)?
        .write_all_at(&sector, 5 << 20)?;
    let mut prefix = vec![0; m.records * 512];
    File::open(&disk)?.read_exact_at(&mut prefix, 8 << 20)?;
    let prefix_hash = format!("{:x}", Sha256::digest(prefix));
    run.event(
        json!({"local_volume_lock":true,"generation":n,"instance":id,"manifest_sha256":pin}),
    )?;
    let guest = Run {
        root: dir.to_owned(),
        dir: run.dir.clone(),
        start: run.start,
    };
    let profile = buildroot_profile(run)?;
    let (_switch, mut peer) = network(&guest, dir)?;
    let disk = if mode == WriteMode::Durable {
        journal::prepare(store, &disk, &m)?
    } else {
        disk
    };
    let mut node = Node::start_inner(
        &guest,
        dir,
        Boot::Source,
        Some(&disk),
        provider.as_ref().map(|p| p.uri.as_str()),
    )?;
    ensure!(node.capacity()? == 2048, "unexpected restart capacity");
    let mut cc = node.connect()?;
    wait_for_guest_console_login_on_cc(
        &node.cc,
        &mut cc,
        0,
        "buildroot",
        Some(&profile),
        Duration::from_secs(120),
        &mut node.vm.0,
        None,
    )?;
    let mut previous = [0; 512];
    if n > 1 {
        let prior = format!("{id}-{n}\n");
        previous[..prior.len()].copy_from_slice(prior.as_bytes());
    }
    let previous_hash = format!("{:x}", Sha256::digest(previous));
    let check=node.challenge(&mut cc,&profile,&format!(
        "test ! -e /tmp/seq && test ! -e /tmp/new-data && \
         test \"$(dd if=/dev/vda bs=512 skip=6144 count=1 2>/dev/null | head -1)\" = {id} && \
         dd if=/dev/vda bs=512 skip=10240 count=1 2>/dev/null | sha256sum && \
         dd if=/dev/vda bs=512 skip=16384 count={} 2>/dev/null | sha256sum && printf 'volume-%s\\n' read",m.records),"volume-read")?;
    fs::write(run.dir.join("readback.console"), &check)?;
    ensure!(
        check.contains(&prefix_hash) && check.contains(&previous_hash),
        "guest record or generation digest mismatch"
    );
    let path = format!("restart-{id}-{next}");
    let body = path.repeat(1024);
    let response = fresh_request(
        &guest, &mut node, &mut cc, &profile, &mut peer, &path, &body,
    )?;
    let http = format!("{:x}", Sha256::digest(body.as_bytes()));
    ensure!(response.contains(&http), "volume restart HTTP mismatch");
    fs::write(run.dir.join("payload.console"), response)?;
    if let Some(count) = m.journal {
        let (_, digest) = journal::scan(&File::open(&disk)?, id)?;
        let reply=node.challenge(&mut cc,&profile,&format!("dd if=/dev/vda bs=512 skip=12288 count={count} 2>/dev/null | sha256sum && printf 'journal-%s\\n' read"),"journal-read")?;
        ensure!(
            reply
                .lines()
                .any(|l| l.split_whitespace().next() == Some(&digest)),
            "guest journal mismatch"
        );
        fs::write(run.dir.join("journal.console"), reply)?;
        run.event(json!({"guest_journal":count,"digest":digest,"generation":n}))?;
    }
    if mode == WriteMode::Durable {
        let first = m.journal.unwrap_or(0) + 1;
        let before = journal::stats(&mut node)?;
        let command=format!(
            "echo {id}-{next} | dd of=/dev/vda bs=512 seek=10240 conv=sync && sync || exit 1; \
             : >/tmp/seq; (n={first}; while test $n -le 256; do \
             echo {id}-log-$n | dd of=/dev/vda bs=512 seek=$((12287+n)) conv=sync,fsync 2>/dev/null && sync || exit 1; \
             echo $n >>/tmp/seq; n=$((n+1)); sleep 0.2; done) & \
             w=$!; while test $(wc -l </tmp/seq) -lt 2 && kill -0 $w; do sleep 1; done; \
             if kill -0 $w; then echo accepted; else echo rejected; fi; printf 'journal-%s\\n' active");
        let reply = node.challenge(&mut cc, &profile, &command, "journal-active")?;
        fs::write(run.dir.join("writing.console"), &reply)?;
        ensure!(
            reply.lines().any(|l| l.trim() == "accepted"),
            "guest journal writer failed"
        );
        let after = journal::stats(&mut node)?;
        let writes = after
            .0
            .checked_sub(before.0)
            .context("write counter reset")?;
        let flushes = after
            .1
            .checked_sub(before.1)
            .context("flush counter reset")?;
        run.event(
            json!({"guest_synced_min":2,"write_operations":writes,"flush_operations":flushes}),
        )?;
        ensure!(
            writes >= 3 && flushes >= 2,
            "missing guest writes or flushes"
        );
        serde_json::to_writer(File::create_new(run.dir.join("writer.json"))?, dir)?;
        unsafe {
            libc::raise(libc::SIGSTOP);
        }
        bail!("durable writer resumed unexpectedly");
    }
    if matches!(mode, WriteMode::Writing | WriteMode::Retry) {
        let mut pristine = [0; 512];
        File::open(&disk)?.read_exact_at(&mut pristine, 6 << 20)?;
        ensure!(pristine == [0; 512], "scratch sector already in use");
        let scratch=node.challenge(&mut cc,&profile,
            "dd if=/dev/vda bs=512 skip=12288 count=1 2>/dev/null | sha256sum && printf 'scratch-%s\\n' checked","scratch-checked")?;
        let digest = format!("{:x}", Sha256::digest(pristine));
        ensure!(
            scratch
                .lines()
                .any(|l| l.split_whitespace().next() == Some(&digest)),
            "guest saw unconfirmed data"
        );
        fs::write(run.dir.join("scratch.console"), scratch)?;
        run.event(
            json!({"guest_scratch_sha256":digest,"generation":n,"retry":mode==WriteMode::Retry}),
        )?;
    }
    if mode == WriteMode::Writing {
        if std::env::var_os("AOS_MOVE_SCRATCH_FAULT").is_some() {
            let extra=node.challenge(&mut cc,&profile,&format!(
                "echo {id}-extra | dd of=/dev/vda bs=512 seek=12289 conv=sync && sync && printf 'fault-%s\\n' injected"),"fault-injected")?;
            fs::write(run.dir.join("fault.console"), extra)?;
            run.event(json!({"extra_sector":12289}))?;
        }
        let reply=node.challenge(&mut cc,&profile,&format!(
            ": >/tmp/seq; (n=1; while test $n -le 256; do \
             echo {id}-$n | dd of=/dev/vda bs=512 seek=12288 conv=sync 2>/dev/null && sync || exit 1; \
             echo $n >>/tmp/seq; n=$((n+1)); sleep 0.2; done) & \
             w=$!; while test $(wc -l </tmp/seq) -lt 2; do sleep 1; done; \
             kill -0 $w && printf 'scratch-%s\\n' active"),"scratch-active")?;
        fs::write(run.dir.join("writing.console"), reply)?;
        serde_json::to_writer(File::create_new(run.dir.join("writer.json"))?, dir)?;
        run.event(json!({"worker_loss":"writing","generation":n,"guest_synced_min":2}))?;
        unsafe {
            libc::raise(libc::SIGSTOP);
        }
        bail!("writing supervisor resumed unexpectedly");
    }
    let write=node.challenge(&mut cc,&profile,&format!(
        "echo {id}-{next} | dd of=/dev/vda bs=512 seek=10240 conv=sync && sync && printf 'volume-%s\\n' written"),"volume-written")?;
    fs::write(run.dir.join("write.console"), write)?;
    node.quit()?;
    ensure!(node.vm.0.try_wait()?.is_some(), "live volume writer");
    if let Some(p) = provider.take() {
        p.stop(run)?;
        let pid = node.vm.0.id();
        // platform/include/platform/blk_layout.h defines the sDDF unit.
        // The full-image comparison below still permits only one sector delta.
        let sync = format!("synced peer={pid} offset={} count=4096", 5 << 20);
        ensure!(
            fs::read_to_string(run.dir.join(if handed {
                "provider-guest.log"
            } else {
                "provider-restart.log"
            }))?
            .lines()
            .any(|line| line == sync),
            "missing NBD write from guest board"
        );
        run.event(json!({"nbd_writer":pid,"synced_offset":5<<20,"transfer_bytes":4096,"guest_sector_bytes":512}))?;
    }
    let hash = sha256_file(&disk)?;
    ensure!(
        hash == sha256_file(&expected)? && hash != m.disk_sha256,
        "unexpected restart write"
    );
    // Recheck the input after guest exit before publishing any successor.
    let verify = private_dir().tempdir()?;
    store.stage(&pin, verify.path())?;
    m.parent = Some(pin);
    m.generation = next;
    m.disk_sha256 = hash;
    let receipt = store.publish(
        run,
        &m,
        &disk,
        &dir.join(RecoveryBoot::BOARD),
        mode == WriteMode::Interrupt,
    )?;
    Ok(
        json!({"volume":receipt,"read_generation":n,"records_sha256":prefix_hash,"http_sha256":http,
        "running_writers":0,"admission":if handed {"quorum and NBD"}else if mode==WriteMode::Epoch {"local NBD grant and directory lock"}else{"local directory lock"},"cold_boot":true}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn rejected_store_releases_only_its_unissued_lock() -> Result<()> {
        let root = private_dir().tempdir()?;
        let path = root.path();
        let marker = path.join(".incoming");
        File::create_new(&marker)?;
        let unissued = Store::exclusive(path)?;
        let duplicate = unissued.0.try_clone()?;
        let Err(err) = Store::admit(unissued) else {
            bail!("admitted pending volume");
        };
        assert_eq!(err.to_string(), "volume pending admission");
        fs::remove_file(marker)?;
        let admitted = Store::lock(path)?;
        drop(duplicate);
        assert!(Store::lock(path).is_err());
        let active = admitted.0.try_clone()?;
        drop(admitted);
        assert!(Store::lock(path).is_err());
        drop(active);
        Ok(())
    }

    #[test]
    fn root_must_be_private_and_lock_exclusive() -> Result<()> {
        let root = private_dir().tempdir()?;
        let path = root.path();
        let lock = Store::lock(path)?;
        ensure!(Store::lock(path).is_err(), "second lock acquired");
        let inherited = lock.0.try_clone()?;
        drop(lock);
        ensure!(Store::lock(path).is_err(), "duplicate lost exclusion");
        drop(inherited);
        // Parallel tests can fork with the open file description before
        // exec closes it. Only the post-drop test waits for those copies.
        let start = Instant::now();
        loop {
            match Store::lock(path) {
                Ok(_) => break,
                Err(err)
                    if err
                        .downcast_ref::<std::io::Error>()
                        .is_some_and(|e| e.kind() == std::io::ErrorKind::WouldBlock)
                        && start.elapsed() < Duration::from_secs(1) =>
                {
                    sleep(Duration::from_millis(1));
                }
                Err(err) => return Err(err),
            }
        }
        symlink(path, path.join("alias"))?;
        ensure!(
            Store::lock(&path.join("alias")).is_err(),
            "followed symlink"
        );
        fs::set_permissions(path, fs::Permissions::from_mode(0o755))?;
        ensure!(Store::lock(path).is_err(), "public volume admitted");
        Ok(())
    }

    #[test]
    fn incomplete_generations_never_select_an_older_disk() -> Result<()> {
        let root = private_dir().tempdir()?;
        let lock = Store::lock(root.path())?;
        let stage = private_dir().prefix(".stage-").tempdir_in(root.path())?;
        assert_eq!(lock.latest()?, 0);
        fs::rename(stage.path(), root.path().join("gen-2"))?;
        ensure!(lock.latest().is_err(), "accepted missing generation");
        let first = private_dir().tempdir_in(root.path())?;
        fs::rename(first.path(), root.path().join("gen-1"))?;
        assert_eq!(lock.latest()?, 2);
        let tmp = private_dir().tempdir()?;
        ensure!(
            lock.stage("missing", tmp.path()).is_err(),
            "incomplete head accepted"
        );
        symlink("gen-1", root.path().join("gen-3"))?;
        ensure!(lock.latest().is_err(), "linked generation accepted");
        Ok(())
    }
}

// A directory marker cannot be consumed as the regular file used for
// interrupted inter-store moves. Keep the exclusive descriptor through
// the stop CAS and role revocation. Any earlier exit leaves a closed gate.
pub(in super::super::super) struct ColdVolume {
    store: Store,
}

impl ColdVolume {
    pub(in super::super::super) fn reserve() -> Result<Self> {
        let store = Store::open()?;
        ensure!(store.latest()? == 0, "volume already initialized");
        fs::create_dir(store.path().join(".incoming"))?;
        store.0.sync_all()?;
        Ok(Self { store })
    }

    pub(in super::super::super) fn file(&self) -> &File {
        &self.store.0
    }

    pub(in super::super::super) fn admit(self, pin: &str) -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let m = self.store.stage(pin, tmp.path())?;
        ensure!(m.generation == 1, "unexpected cold generation");
        fs::remove_dir(self.store.path().join(".incoming"))?;
        self.file().sync_all()?;
        Ok(())
    }
}

//! Local, disposable EFI storage boundary. Only the controller has the
//! backing paths. Export names are correlation IDs, not remote credentials.
use super::*;
use std::os::unix::fs::{FileTypeExt, MetadataExt};

pub(super) struct Export {
    provider: Process,
    probe: Option<Process>,
    socket: tempfile::TempDir,
    directory: PathBuf,
    original: PathBuf,
    size: u64,
    stage: String,
    pub(super) uri: PathBuf,
}

fn wait_until(child: &mut Process, condition: impl Fn() -> Result<bool>) -> Result<()> {
    let start = Instant::now();
    loop {
        ensure!(child.0.try_wait()?.is_none(), "storage child exited");
        if condition()? {
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "storage barrier timeout"
        );
        sleep(Duration::from_millis(20));
    }
}

fn tools() -> Result<PathBuf> {
    Ok(PathBuf::from(
        std::env::var_os("AOS_EPOCH_TOOLS").context("use EFI fence make target")?,
    ))
}

pub(super) fn preflight(run: &Run, name: &str) -> Result<()> {
    ensure!(
        matches!(name, "nixos-efi-session" | "rocky-efi-session")
            && std::env::var("AOS_EFI_FENCE").as_deref() == Ok("1")
            && std::env::var("AOS_TEST_EFI_MOVE").as_deref() == Ok("1"),
        "use the installed EFI fence target"
    );
    let image = PathBuf::from(
        std::env::var_os("X86_FIRMWARE_IMAGE")
            .context("set X86_FIRMWARE_IMAGE before EFI installation")?,
    );
    let expected = std::env::var("X86_FIRMWARE_SHA256")
        .context("set X86_FIRMWARE_SHA256 before EFI installation")?;
    let metadata = image.metadata()?;
    ensure!(
        metadata.is_file() && metadata.len() == 4194304 && sha256_file(&image)? == expected,
        "wrong EFI firmware size or pin"
    );
    for tool in ["epoch-probe", "epoch-provider.so"] {
        ensure!(tools()?.join(tool).is_file(), "missing storage tool {tool}");
    }
    run.event(json!({"efi_fence_firmware":expected,"suite":name}))
}

impl Export {
    pub(super) fn start(run: &Run, disk: &Path, stage: &str) -> Result<Self> {
        let meta = disk.symlink_metadata()?;
        let size = meta.len();
        ensure!(
            matches!(stage, "session" | "restart")
                && disk.starts_with(&run.dir)
                && meta.is_file()
                && meta.nlink() == 1
                && matches!(size, 8724152320 | 8725200896),
            "invalid private EFI export"
        );
        // Keep the disk inside the evidence tree even on failure. A short
        // separate path avoids the Unix socket path limit.
        let directory = private_dir().prefix("efi-").tempdir_in(&run.dir)?.keep();
        let socket = private_dir().prefix("nbd-").tempdir_in("/var/tmp")?;
        let path = socket.path().join("disk.sock");
        let mut nonce = [0; 32];
        openssl::rand::rand_bytes(&mut nonce)?;
        let label: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
        fs::write(socket.path().join("first"), &label)?;
        fs::write(directory.join("owner"), &label)?;
        File::create_new(directory.join("gate"))?;
        fs::rename(disk, directory.join("work.raw"))?;
        let mut provider = run.launch(
            Command::new("nbdkit")
                .args(["--foreground", "--exit-with-parent", "-U"])
                .arg(&path)
                .arg(tools()?.join("epoch-provider.so"))
                .arg(format!("root={}", directory.display()))
                .arg(format!("efi-bytes={size}")),
            &format!("efi-{stage}"),
        )?;
        wait_until(&mut provider, || {
            Ok(path.try_exists()? && path.symlink_metadata()?.file_type().is_socket())
        })?;
        Ok(Self {
            provider,
            probe: None,
            socket,
            directory,
            original: disk.to_owned(),
            size,
            stage: stage.into(),
            uri: format!("nbd+unix:///{label}?socket={}", path.display()).into(),
        })
    }

    pub(super) fn withdraw(&mut self, run: &Run, pid: u32) -> Result<()> {
        let log = fs::read_to_string(run.dir.join(format!("efi-{}.log", self.stage)))?;
        let writes = log
            .lines()
            .filter(|l| l.starts_with(&format!("synced peer={pid} ")))
            .count();
        ensure!(
            writes > 0 && self.provider.0.try_wait()?.is_none(),
            "no durable writes for QEMU {pid}"
        );
        if self.stage == "session" {
            let mut client = run.launch_input(
                Command::new(tools()?.join("epoch-probe"))
                    .arg(self.socket.path())
                    .arg(format!("{:016}", self.size))
                    .arg("efi"),
                "held-efi",
                Stdio::piped(),
                false,
            )?;
            wait_until(&mut client, || {
                Ok(self.socket.path().join("retained-ready").try_exists()?)
            })?;
            self.probe = Some(client);
        }
        // Serialize withdrawal with the provider's entire I/O and fdatasync.
        let gate = File::open(self.directory.join("gate"))?;
        let start = Instant::now();
        loop {
            match gate.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock)
                    if start.elapsed() < Duration::from_secs(5) =>
                {
                    sleep(Duration::from_millis(20))
                }
                Err(err) => bail!("withdrawal lock: {err}"),
            }
        }
        fs::remove_file(self.directory.join("owner"))?;
        File::open(&self.directory)?.sync_all()?;
        drop(gate);
        run.event(
            json!({"withdrawn":self.stage,"qemu":pid,"synced_writes":writes,"bytes":self.size}),
        )?;
        if self.probe.is_some() {
            self.deny(run, 1)?;
        }
        ensure!(!self.original.try_exists()?, "EFI launch path reused");
        fs::rename(self.directory.join("work.raw"), &self.original)?;
        File::open(self.original.parent().context("missing EFI parent")?)?.sync_all()?;
        Ok(())
    }

    pub(super) fn deny(&mut self, run: &Run, round: usize) -> Result<()> {
        let probe = self.probe.as_mut().context("missing retained writer")?;
        probe
            .0
            .stdin
            .as_mut()
            .context("missing probe input")?
            .write_all(b"!")?;
        if round == 1 {
            wait_until(probe, || {
                Ok(fs::read_to_string(run.dir.join("held-efi.log"))?
                    .contains("stale access refused"))
            })?;
        } else {
            probe.finish(10)?;
        }
        let log = fs::read_to_string(run.dir.join("held-efi.log"))?;
        ensure!(
            self.provider.0.try_wait()?.is_none()
                && log.lines().filter(|l| *l == "stale access refused").count() == round,
            "missing retained client denial"
        );
        run.event(json!({"old_efi_client_refused":round,"read_write_flush_reconnect":true}))
    }
}

#[test]
#[ignore = "make test-efi-fence requires nbdkit, libnbd and qemu-io"]
fn retained_efi_capability() -> Result<()> {
    use std::os::unix::fs::FileExt;
    for size in [8724152320, 8725200896] {
        let tmp = private_dir().tempdir()?;
        let run = Run {
            root: tmp.path().into(),
            dir: tmp.path().into(),
            start: Instant::now(),
        };
        let disk = run.dir.join("efi.raw");
        let file = File::create_new(&disk)?;
        file.set_len(size - 512)?;
        assert!(Export::start(&run, &disk, "session").is_err());
        file.set_len(size)?;
        drop(file);
        let exercise = |path: &Path, stage: &str, pattern: u8| -> Result<Export> {
            let mut export = Export::start(&run, path, stage)?;
            assert!(!path.try_exists()?);
            let mut client = run.launch(
                Command::new("qemu-io")
                    .args(["-f", "raw", "-c"])
                    .arg(format!("write -P {pattern} {} 512", size - 512))
                    .args(["-c", "flush"])
                    .arg(&export.uri),
                &format!("io-{stage}"),
            )?;
            client.finish(10)?;
            export.withdraw(&run, client.0.id())?;
            Ok(export)
        };
        let mut source = exercise(&disk, "session", 25)?;
        let destination = run.dir.join("new.raw");
        File::create_new(&destination)?.set_len(size)?;
        let _receiver = exercise(&destination, "restart", 42)?;
        source.deny(&run, 2)?;
        for (path, byte) in [(disk, 25), (destination, 42)] {
            let mut buf = [0; 512];
            let f = File::open(path)?;
            f.read_exact_at(&mut buf, size - 512)?;
            assert_eq!(buf, [byte; 512]);
            f.read_exact_at(&mut buf, 1 << 20)?;
            assert_eq!(buf, [0; 512]);
        }
    }
    Ok(())
}

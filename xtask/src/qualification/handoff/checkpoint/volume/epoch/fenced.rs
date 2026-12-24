//! Private, single-host source authority for the ARM v7 handoff.
use super::*;
use std::os::fd::OwnedFd;

pub(in super::super::super::super) struct Source {
    provider: Provider,
    probe: Process,
    signal: UnixStream,
    key: String,
    live_hold: bool,
    mode: String,
}
pub(in super::super::super) struct Frozen {
    provider: Provider,
    hash: String,
    mode: String,
}
impl Source {
    pub(in super::super::super::super) fn start(
        run: &Run,
        dir: &Path,
        id: &str,
        suite: Suite,
        retain_online: bool,
    ) -> Result<Option<Self>> {
        let Some(mode) = std::env::var_os("AOS_FP_STORAGE") else {
            return Ok(None);
        };
        let mode = mode
            .into_string()
            .map_err(|_| anyhow::anyhow!("invalid storage mode"))?;
        ensure!(
            matches!(suite, Suite::CheckpointFpMove)
                && (std::env::var_os("AOS_KEEP_CHECKPOINT").is_none()
                    || (retain_online && mode == "transfer"))
                && matches!(
                    mode.as_str(),
                    "transfer"
                        | "busy"
                        | "busy-loss"
                        | "busy-cancel"
                        | "before"
                        | "after"
                        | "missing"
                        | "mismatch"
                        | "committed"
                        | "granted"
                        | "damaged"
                ),
            "fenced FP retention requires admitted direct pre-copy"
        );
        let tools = PathBuf::from(
            std::env::var_os("AOS_EPOCH_TOOLS")
                .context("use make qualification-checkpoint-fp-fenced")?,
        );
        ensure!(tools.is_absolute(), "absolute helper directory required");
        let key = grant()?;
        for (name, data) in [
            ("gate", ""),
            ("owner", key.as_str()),
            ("first", key.as_str()),
        ] {
            write_new(&dir.join(name), data.as_bytes())?;
        }
        File::open(dir)?.sync_all()?;
        let provider = Provider::start(run, &tools, dir, "fp", &key)?;
        let (signal, input) = UnixStream::pair()?;
        let mut probe = run.launch_input(
            Command::new(tools.join("epoch-probe"))
                .arg(dir)
                .arg(id)
                .arg("retained"),
            "retained",
            OwnedFd::from(input).into(),
            false,
        )?;
        wait_for(&mut probe, &dir.join("retained-ready"))?;
        let live_hold = std::env::var_os("AOS_LIVE_HOLD").is_some();
        let mut event = json!({"phase":"source-storage","mode":mode});
        if live_hold {
            ensure!(mode == "transfer", "live hold requires transfer storage");
            event["live_hold"] = json!(true);
        }
        run.event(event)?;
        Ok(Some(Self {
            provider,
            probe,
            signal,
            key,
            live_hold,
            mode,
        }))
    }
    pub(in super::super::super::super) fn uri(&self) -> &str {
        &self.provider.uri
    }
    pub(in super::super::super) fn hold(&mut self, run: &Run, dir: &Path) -> Result<bool> {
        if !self.live_hold && !matches!(self.mode.as_str(), "busy" | "busy-loss" | "busy-cancel") {
            return Ok(false);
        }
        write_new(&dir.join("arm-hold"), b"")?;
        wait_for(&mut self.provider.server, &dir.join("queued"))?;
        run.event(json!({"phase":"source-write-held"}))?;
        Ok(true)
    }

    pub(in super::super::super) fn cancel_busy(&self) -> bool {
        self.mode == "busy-cancel"
    }

    pub(in super::super::super) fn release(&self, run: &Run, dir: &Path) -> Result<()> {
        self.inject(run, "busy-loss")?;
        write_new(&dir.join("release"), b"")?;
        run.event(json!({"phase":"source-write-released"}))
    }

    fn inject(&self, run: &Run, point: &str) -> Result<()> {
        if self.mode == point {
            run.event(json!({"phase":"storage-controller-loss","rotation":point}))?;
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            anyhow::bail!("controller survived kill");
        }
        Ok(())
    }
    pub(in super::super::super) fn freeze(
        mut self,
        run: &Run,
        dir: &Path,
        pid: u32,
    ) -> Result<Frozen> {
        let log = fs::read_to_string(run.dir.join("provider-fp.log"))?;
        if self.live_hold || matches!(self.mode.as_str(), "busy" | "busy-cancel") {
            let marker = format!("held-sync peer={pid} offset=");
            ensure!(
                log.lines().filter(|l| l.starts_with(&marker)).count() == 1,
                "missing held QEMU write completion"
            );
            run.event(json!({"phase":"held-write-verified","pid":pid}))?;
        }
        let peer = format!("synced peer={pid} offset=");
        let writes = log.lines().filter(|l| l.starts_with(&peer)).count();
        for offset in [1 << 20, 8 << 20] {
            let expected = format!("{peer}{offset} count=4096");
            ensure!(
                log.lines().any(|l| l == expected),
                "missing durable source write at {offset}"
            );
        }
        let disk = dir.join("source.raw");
        let hash = sha256_file(&disk)?;
        let next = grant()?;
        self.inject(run, "before")?;
        ensure!(
            next != self.key && advance(dir, &self.key, &next)?,
            "grant rotation failed"
        );
        self.inject(run, "after")?;
        ensure!(!advance(dir, &self.key, &next)?, "stale rotation");
        self.signal.write_all(b"!")?;
        self.probe.finish(6)?;
        ensure!(
            fs::read_to_string(run.dir.join("retained.log"))?.trim()
                == "retained write flush read reconnect denied"
                && sha256_file(&disk)? == hash,
            "retained access or disk changed"
        );
        run.event(json!({"phase":"storage-revoked","disk":hash,"source_pid":pid,"writes":writes,"retained_denied":["write","flush","read","reconnect"]}))?;
        if let Some(base) = std::env::var_os("AOS_REMOTE_LANES") {
            let base = PathBuf::from(base);
            File::create_new(base.join("cut"))?;
        }
        Ok(Frozen {
            provider: self.provider,
            hash,
            mode: self.mode,
        })
    }
}
impl Frozen {
    pub(in super::super::super) fn finish(
        self,
        run: &Run,
        path: &Path,
        copy: &str,
    ) -> Result<String> {
        self.provider.stop(run)?;
        ensure!(
            self.hash == copy && sha256_file(path)? == copy,
            "source changed after rotation"
        );
        Ok(self.mode)
    }
}

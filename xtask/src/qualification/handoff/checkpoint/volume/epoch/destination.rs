//! A private target export. Reads serve standby boot. Writes additionally
//! require a published QEMU peer identity until the owner rotates.
use super::*;
use std::os::fd::OwnedFd;

pub(in super::super::super::super) struct Target {
    provider: Provider,
    dir: PathBuf,
    tools: PathBuf,
    key: String,
    mode: String,
    retained: Option<(Process, UnixStream)>,
    expected_log: Option<String>,
}

impl Target {
    pub(in super::super::super) fn start(run: &Run, disk: &Path) -> Result<Self> {
        let dir = disk
            .parent()
            .context("missing destination directory")?
            .to_owned();
        ensure!(
            disk == dir.join("work.raw"),
            "unexpected destination backend"
        );
        let tools =
            PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing storage tools")?);
        ensure!(tools.is_absolute(), "absolute tool directory required");
        let mode = std::env::var("AOS_FP_STORAGE")?;
        let key = grant()?;
        for (name, data) in [
            ("gate", ""),
            ("owner", key.as_str()),
            ("first", key.as_str()),
        ] {
            write_new(&dir.join(name), data.as_bytes())?;
        }
        File::open(&dir)?.sync_all()?;
        let provider = Provider::start(run, &tools, &dir, "destination", &key)?;
        Ok(Self {
            provider,
            dir,
            tools,
            key,
            mode,
            retained: None,
            expected_log: None,
        })
    }
    pub(in super::super::super) fn provider_pid(&self) -> u32 {
        self.provider.server.0.id()
    }
    pub(in super::super::super) fn uri(&self) -> &str {
        &self.provider.uri
    }
    pub(in super::super::super) fn damage(&self) -> bool {
        self.mode == "damaged"
    }
    pub(in super::super::super) fn boundary(&self, run: &Run, point: &str) -> Result<()> {
        run.event(json!({"phase":"destination-boundary","point":point}))?;
        if self.mode == point {
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("controller survived loss");
        }
        Ok(())
    }
    fn probe(&self, id: &str, mode: &str) -> Command {
        let mut cmd = Command::new(self.tools.join("epoch-probe"));
        cmd.arg(&self.dir).arg(id).arg(mode);
        cmd
    }
    pub(in super::super::super) fn readback(
        &self,
        run: &Run,
        id: &str,
        point: &str,
        hash: &str,
    ) -> Result<()> {
        let name = format!("destination-{point}");
        let started = Instant::now();
        let mut child = run.launch(&mut self.probe(id, "readback"), &name)?;
        let wait = crate::cmd_test::qualification::quorum::txn_wait::finish(&mut child, 12)
            .with_context(|| format!("see {name}.log"))?;
        run.event(
            json!({"passed":name,"elapsed_ms":started.elapsed().as_millis(),"readback_wait":wait}),
        )?;
        ensure!(
            fs::read_to_string(run.dir.join(format!("{name}.log")))?.trim()
                == format!("nbd-sha256={hash}"),
            "destination NBD digest mismatch"
        );
        run.event(json!({"phase":"destination-readback","disk":hash,"point":point,"probe_write_denied":true,"provider":self.provider_pid()}))
    }
    pub(in super::super::super) fn admit(
        &mut self,
        run: &Run,
        id: &str,
        digest: &str,
        hash: &str,
        pid: u32,
        store: &mut quorum::Cluster,
        recovered: bool,
    ) -> Result<()> {
        self.readback(run, id, "committed", hash)?;
        if let Some(base) = std::env::var_os("AOS_REMOTE_LANES") {
            let base = PathBuf::from(base);
            let start = Instant::now();
            while !base.join("granted").try_exists()? {
                ensure!(
                    !base.join("abort").try_exists()?,
                    "remote release interrupted"
                );
                ensure!(
                    start.elapsed() < Duration::from_secs(60),
                    "remote grant deadline"
                );
                sleep(Duration::from_millis(2));
            }
            run.event(json!({"phase":"remote-grant","wait_us":start.elapsed().as_micros()}))?;
        }
        ensure!(
            store.instance == id && pid > 0 && self.retained.is_none(),
            "wrong destination"
        );
        let mediated = if recovered {
            store.delegated_replacement_writer(digest, pid)?
        } else {
            store.delegated_writer(digest, pid)?
        };
        if !mediated {
            let (owner, epoch) = if recovered {
                ("recovered-3", 3)
            } else {
                ("target-2", 2)
            };
            let record = format!("fence/{id}/destination-{epoch}");
            let guard=format!(
            "value(\"owner\") = \"{id}-{owner}\"\nvalue(\"fence/{id}/source-1\") = \"nbd-v1-{digest}\"\nvalue(\"fence/{id}/storage-1\") = \"{digest}\"\nversion(\"{record}\") = \"0\"\nversion(\"fence/{id}/retired-{epoch}\") = \"0\""
        );
            for expected in [true, false] {
                store.transition(
                    run,
                    Some(owner),
                    Some("destination-writer"),
                    expected,
                    &guard,
                    &format!("put {record} {pid}-{digest}"),
                )?;
            }
        }
        let (signal, input) = UnixStream::pair()?;
        let mut probe = run.launch_input(
            &mut self.probe(id, "retained"),
            "destination-retained",
            OwnedFd::from(input).into(),
            false,
        )?;
        wait_for(&mut probe, &self.dir.join("retained-ready"))?;
        self.retained = Some((probe, signal));
        let pending = self.dir.join("pending-writer");
        write_new(&pending, &i64::from(pid).to_ne_bytes())?;
        // A hard link publishes a fully synced file without replacing any prior grant.
        fs::hard_link(&pending, self.dir.join("writer"))?;
        fs::remove_file(pending)?;
        File::open(&self.dir)?.sync_all()?;
        run.event(json!({"phase":"destination-writer","pid":pid,"cut":digest}))?;
        self.boundary(run, "granted")?;
        self.readback(run, id, "granted", hash)
    }
    pub(in super::super::super) fn revoke(
        &mut self,
        run: &Run,
        id: &str,
        path: &Path,
        source: &Path,
        pid: u32,
    ) -> Result<Value> {
        let hash = sha256_file(path)?;
        self.readback(run, id, "final", &hash)?;
        let log = fs::read_to_string(run.dir.join("provider-destination.log"))?;
        let before = writes::records(&File::open(source)?, id)?;
        let after = writes::records(&File::open(path)?, id)?;
        let synced = verify_writes(&log, pid, before, after)?;
        if let Some(lanes) = std::env::var_os("AOS_REMOTE_LANES") {
            fs::write(PathBuf::from(lanes).join("final-volume"), &hash)?;
        }
        let proof = self.expect_denials(log, pid, true)?;
        self.invalidate(run, path, pid, hash, synced, before, after)?;
        Ok(proof)
    }
    pub(in super::super::super) fn revoke_paused(
        &mut self,
        run: &Run,
        id: &str,
        path: &Path,
        pid: u32,
        pin: &str,
    ) -> Result<()> {
        self.readback(run, id, "final", pin)?;
        let log = fs::read_to_string(run.dir.join("provider-destination.log"))?;
        ensure!(
            !log.lines().any(|l| l.starts_with("synced ")),
            "paused receiver wrote to disk"
        );
        let count = writes::records(&File::open(path)?, id)?;
        self.expect_denials(log, pid, false)?;
        self.invalidate(run, path, pid, pin.to_owned(), 0, count, count)
    }
    // Pin the entire pre-rotation transcript while both peers are known.
    // A paused receiver lost before dispatch has already been reaped.
    fn expect_denials(&mut self, mut log: String, pid: u32, running: bool) -> Result<Value> {
        let (client, _) = self.retained.as_ref().context("no retained destination")?;
        let probe = client.0.id();
        ensure!(
            probe != pid && self.expected_log.is_none(),
            "invalid destination peers"
        );
        log.push_str(&format!("fenced peer={probe} offset=1048576 count=512\n"));
        if running {
            log.push_str(&format!("fenced peer={pid} offset=1048576 count=4096\n"));
        }
        let hash = format!("{:x}", Sha256::digest(log.as_bytes()));
        self.expected_log = Some(log);
        Ok(json!({"probe":probe,"sha256":hash}))
    }
    fn invalidate(
        &mut self,
        run: &Run,
        path: &Path,
        pid: u32,
        hash: String,
        synced: usize,
        before: usize,
        after: usize,
    ) -> Result<()> {
        let next = grant()?;
        ensure!(
            next != self.key && advance(&self.dir, &self.key, &next)?,
            "destination revoke failed"
        );
        let (mut probe, mut signal) = self.retained.take().context("no retained destination")?;
        signal.write_all(b"!")?;
        probe.finish(6)?;
        ensure!(
            fs::read_to_string(run.dir.join("destination-retained.log"))?.trim()
                == "retained write flush read reconnect denied"
                && sha256_file(path)? == hash,
            "destination changed after revocation"
        );
        run.event(json!({"phase":"destination-revoked","pid":pid,"disk":hash,"writes":synced,"first":before,"total":after,"denied":["write","flush","read","reconnect"]}))
    }
    pub(in super::super::super) fn stop(self, run: &Run) -> Result<()> {
        ensure!(self.retained.is_none(), "unrevoked destination");
        self.provider.stop(run)?;
        if let Some(expected) = self.expected_log {
            ensure!(
                fs::read_to_string(run.dir.join("provider-destination.log"))? == expected,
                "destination provider history changed during revocation"
            );
        }
        Ok(())
    }
}

// Records are 512 bytes. A guest writeback can cover several sectors,
// and the first resumed sector can fall anywhere in the journal.
pub(crate) fn verify_writes(log: &str, pid: u32, before: usize, after: usize) -> Result<usize> {
    ensure!(
        before < after && after <= 64,
        "no destination progress or invalid journal"
    );
    let prefix = format!("synced peer={pid} offset=");
    let mut ranges = Vec::new();
    for line in log.lines().filter(|l| l.starts_with("synced ")) {
        let (start, len) = line
            .strip_prefix(&prefix)
            .context("foreign writer")?
            .split_once(" count=")
            .context("bad write record")?;
        let start = start.parse::<u64>()?;
        let end = start.checked_add(len.parse()?).context("bad length")?;
        ensure!(end > start && end <= BYTES, "out of bounds write");
        ranges.push(start..end);
    }
    for offset in
        std::iter::once(2 << 20).chain((before..after).map(|n| (8 << 20) + 512 * n as u64))
    {
        ensure!(
            ranges
                .iter()
                .any(|r| r.start <= offset && r.end >= offset + 512),
            "missing durable receiver sector at {offset}"
        );
    }
    Ok(ranges.len())
}

#[test]
fn receiver_writeback_crosses_journal_pages() -> Result<()> {
    let log =
        "synced peer=22 offset=2097152 count=4096\nsynced peer=22 offset=8392704 count=8192\n";
    assert_eq!(verify_writes(log, 22, 8, 24)?, 2);
    for (pid, start, end) in [(21, 8, 24), (22, 7, 24), (22, 8, 25), (22, 8, 8)] {
        assert!(verify_writes(log, pid, start, end).is_err());
    }
    assert!(verify_writes(
        &format!("{log}synced peer=23 offset=0 count=512"),
        22,
        8,
        24
    )
    .is_err());
    Ok(())
}

//! Local crash lab. Keep process custody and the mTLS store outside the
//! board supervisor. Only the custodian or its admitted replacement boots.
use super::*;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in super::super) enum Phase {
    Running,
    Staged,
    Sealed,
    Restore,
    Storage,
    Committed,
    Claimed,
    Retired,
    Writing,
    Recovering,
    Exited,
}

impl Phase {
    fn consumed(self) -> bool {
        matches!(self, Self::Claimed | Self::Retired)
    }
    fn sealed(self) -> bool {
        matches!(self, Self::Sealed | Self::Restore)
    }
    fn owner(self) -> &'static str {
        match self {
            Self::Running => "reserved-1",
            Self::Staged | Self::Sealed | Self::Restore => "staged-1",
            Self::Storage
            | Self::Committed
            | Self::Claimed
            | Self::Retired
            | Self::Writing
            | Self::Recovering
            | Self::Exited => "target-2",
        }
    }
    fn disks(self, spare: bool) -> Vec<&'static str> {
        let mut disks = Vec::new();
        if self == Self::Running {
            disks.push("source.raw");
        }
        if matches!(
            self,
            Self::Running | Self::Staged | Self::Sealed | Self::Restore
        ) {
            disks.push("first/standby.raw");
            if spare {
                disks.push("standby.raw");
            }
        } else if self.consumed()
            || matches!(self, Self::Committed | Self::Writing | Self::Recovering)
        {
            disks.push("standby.raw");
        }
        disks
    }
}

impl Cluster {
    pub(in super::super) fn confirm_recovery(
        &mut self,
        run: &Run,
        cut: &str,
        (epoch, slot): (u64, u64),
    ) -> Result<()> {
        ensure!(
            self.spare
                && epoch > 0
                && slot > 0
                && cut.len() == 64
                && cut.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad storage admission"
        );
        #[cfg(target_os = "linux")]
        if let Some(socket) = &self.admission_socket {
            return linux::storage::admission::request(socket, cut, epoch, slot);
        }
        let id = &self.instance;
        let guard = format!(
            r#"value("owner") = "{id}-target-2"
value("slots/3") = "{id}"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
value("fence/{id}/retired-2") = "{cut}"
version("activation/{id}/target-2") = "0"
version("audit/{id}/recovered-3") = "0""#
        );
        let op = format!("put owner {id}-recovered-3\nput audit/{id}/recovered-3 target-2");
        for (e, s, ok) in [
            (epoch - 1, slot, false),
            (epoch, slot - 1, false),
            (epoch, slot, true),
            (epoch, slot, false),
        ] {
            self.transition(
                run,
                Some("target-2"),
                Some("recovered-3"),
                ok,
                &format!("{guard}\nmod(\"owner\") = \"{e}\"\nmod(\"slots/3\") = \"{s}\""),
                &op,
            )?;
        }
        Ok(())
    }
    pub(in super::super) fn observer_build(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.storage_trial() && self.admission_socket.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
    pub(in super::super) fn storage_trial(&self) -> bool {
        self.barrier == Some(Phase::Storage)
    }
    pub(in super::super) fn storage_stop(&self, run: &Run, dir: &Path, point: &str) -> Result<()> {
        if self.storage_trial() {
            let mode = std::env::var("AOS_FP_RECOVER")?;
            if mode == point
                || (point == "granted" && matches!(mode.as_str(), "damage" | "missing"))
            {
                run.event(json!({"storage_loss":point}))?;
                self.barrier(run, Phase::Storage, dir)?;
            }
        }
        Ok(())
    }
    pub(in super::super) fn sealed_barrier(&self) -> bool {
        self.barrier.is_some_and(Phase::sealed)
    }
    pub(in super::super) fn save_cold_boot(&self) -> bool {
        self.recovering()
            || (self.barrier.is_some_and(Phase::consumed)
                && std::env::var_os("AOS_CUSTODY_COLD").is_some())
            || (self.barrier == Some(Phase::Restore)
                && std::env::var_os("AOS_RESTORE_TAKEOVER").is_some())
    }
    pub(in super::super) fn writing_barrier(&self) -> bool {
        matches!(self.barrier, Some(Phase::Writing | Phase::Recovering))
    }
    pub(in super::super) fn recovering(&self) -> bool {
        self.barrier == Some(Phase::Recovering)
    }
    pub(in super::super) fn barrier(&self, run: &Run, phase: Phase, dir: &Path) -> Result<()> {
        let phase = if phase == Phase::Committed && self.barrier.is_some_and(Phase::consumed) {
            let point = self.barrier.context("missing activation phase")?;
            let fence: Value = serde_json::from_reader(File::open(run.dir.join("fence.json"))?)?;
            ensure!(
                fence["instance"] == self.instance && fence["source_reaped"] == true,
                "invalid source fence"
            );
            self.consume_activation(
                run,
                fence["cut"].as_str().context("missing cut")?,
                point == Phase::Retired,
            )?;
            point
        } else if phase == Phase::Sealed && self.barrier == Some(Phase::Restore) {
            Phase::Restore
        } else if phase == Phase::Writing && self.recovering() {
            Phase::Recovering
        } else {
            phase
        };
        if self.barrier == Some(phase) {
            run.event(json!({"supervisor_stop":phase,"owner":phase.owner()}))?;
            let file = File::create_new(run.dir.join("paused.json"))?;
            serde_json::to_writer(&file, &(phase, dir))?;
            file.sync_all()?;
            unsafe {
                libc::raise(libc::SIGSTOP);
            }
            bail!("faulted supervisor resumed");
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[cfg(target_os = "linux")]
    volume: Option<handoff::volume::move_lab::recovery::Job>,
    #[cfg(target_os = "linux")]
    job: Option<linux::takeover::Job>,
    #[cfg(target_os = "linux")]
    replacement: Option<linux::replacement::Job>,
    #[cfg(target_os = "linux")]
    custody: Option<linux::storage::dual::Job>,
    #[cfg(target_os = "linux")]
    hidden: Option<PathBuf>,
    instance: String,
    endpoint: String,
    credentials: PathBuf,
    evidence: PathBuf,
    phase: Phase,
    spare: bool,
    fence: Option<Fence>,
}

#[derive(Serialize, Deserialize, Clone)]
struct Fence {
    activation: Option<(u64, String)>,
    supervisor: u32,
    children: Vec<i32>,
    directory: PathBuf,
    disks: Vec<(String, u64, u64)>,
    revision: u64,
    slot_revision: u64,
    sealed_cut: Option<String>,
}

#[cfg(target_os = "linux")]
pub(in super::super) enum VolumeLaunch {
    Ready(Process),
    Unused(u32),
}
#[cfg(target_os = "linux")]
impl VolumeLaunch {
    pub(in super::super) fn ready(self) -> Result<Process> {
        match self {
            Self::Ready(process) => Ok(process),
            Self::Unused(_) => bail!("relay loss denied worker admission"),
        }
    }
}

#[cfg(target_os = "linux")]
pub(in super::super) fn volume_process(
    run: &Run,
    store: &Cluster,
    tmp: &Path,
    job: handoff::volume::move_lab::recovery::Job,
    access: roles::volume::Access,
    name: &str,
) -> Result<VolumeLaunch> {
    let mut job = job;
    let (volume, slot) = job.isolate()?;
    let files = access.grant(run, store)?;
    let credentials = files.path();
    let start = (|| -> Result<_> {
        let mut cmd = linux::jail::command(run, store, tmp, credentials, &volume, slot)?;
        let gate = linux::grant::Gate::bind(credentials, &mut cmd, access)?;
        let relay = linux::link::host(&mut cmd, credentials, &store.endpoints[store.index])?;
        cmd.args(["--chdir", "/repo", "/xtask", "qualification-supervisor"]);
        let request = Request {
            volume: Some(job),
            job: None,
            replacement: None,
            custody: None,
            hidden: None,
            instance: store.instance.clone(),
            endpoint: store.endpoints[store.index].clone(),
            credentials: "/client".into(),
            evidence: "/repo/_build/evidence/run".into(),
            phase: Phase::Staged,
            spare: false,
            fence: None,
        };
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&input, &request)?;
        input.rewind()?;
        let mut process = run.launch_input(&mut cmd, name, input.into(), true)?;
        let permission = gate.verify(run, store, &mut process, relay);
        Ok((process, permission))
    })();
    access.revoke(run, store)?;
    let (mut process, permission) = start?;
    files.close()?;
    match permission {
        Ok(Some(mut gate)) => {
            run.event(json!({"worker_grant_closed":name}))?;
            std::io::Write::write_all(&mut gate, b"B")?;
            Ok(VolumeLaunch::Ready(process))
        }
        other => {
            let status = linux::jail::collect(&mut process, 12)?;
            if let Err(e) = other {
                run.event(json!({"ambiguous_admission":name,"exit":status.code()}))?;
                return Err(e.context("unconfirmed worker admission"));
            }
            ensure!(
                status.code() == Some(1),
                "unexpected admission failure: {status}"
            );
            ensure!(
                !run.dir.join(slot).join("destination").try_exists()?,
                "board started before admission"
            );
            run.event(json!({"worker_refused":name,"board_absent":true}))?;
            Ok(VolumeLaunch::Unused(process.0.id()))
        }
    }
}

impl Request {
    fn spawn(&self, run: &Run, name: &str, tmp: &Path) -> Result<Process> {
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&input, self)?;
        input.rewind()?;
        let mut command = Command::new(std::env::current_exe()?);
        command.arg("qualification-supervisor").env("TMPDIR", tmp);
        if self.phase == Phase::Storage
            && std::env::var("AOS_FP_RECOVER").as_deref() == Ok("dual-cancel")
        {
            command.env("AOS_FP_STORAGE", "busy-cancel");
        }
        run.launch_input(&mut command, name, input.into(), true)
    }

    fn root(&self) -> Result<PathBuf> {
        #[cfg(target_os = "linux")]
        if self.volume.is_some() {
            return Ok("/repo".into());
        }
        repo_root()
    }

    fn validate(&self) -> Result<()> {
        let endpoint: std::net::SocketAddr = self
            .endpoint
            .strip_prefix("https://")
            .context("HTTPS required")?
            .parse()?;
        ensure!(
            transport::is_api(endpoint.ip())
                && endpoint.port() != 0
                && self.instance.len() == 16
                && self.instance.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid lab endpoint or identity"
        );
        ensure!(
            self.credentials.is_absolute()
                && self.evidence.canonicalize()?.parent()
                    == Some(
                        self.root()?
                            .join("_build/evidence")
                            .canonicalize()?
                            .as_path()
                    ),
            "invalid evidence root"
        );
        Ok(())
    }
}

pub fn worker() -> Result<()> {
    let request: Request = serde_json::from_reader(std::io::stdin().lock().take(16384))?;
    request.validate()?;
    if let Some(fence) = &request.fence {
        ensure!(
            request.phase != Phase::Storage,
            "storage requires independent provider fencing"
        );
        #[cfg(target_os = "linux")]
        return linux::reconcile(&request, fence);
        #[cfg(not(target_os = "linux"))]
        bail!("Linux custody required");
    }
    let run = Run {
        root: request.root()?,
        dir: request.evidence.join("worker"),
        start: Instant::now(),
    };
    #[cfg(target_os = "linux")]
    if let Some(secret) = &request.hidden {
        linux::storage::isolate::restrict(&request, secret)?;
    }
    let private = private_dir().tempdir()?;
    for name in ["member.crt", "controller.crt", "controller.key"] {
        fs::copy(request.credentials.join(name), private.path().join(name))?;
    }
    let store = Cluster {
        members: vec![],
        commands: vec![],
        initial_status: Value::Null,
        endpoints: vec![request.endpoint.clone()],
        #[cfg(target_os = "linux")]
        peer_endpoints: vec![],
        index: 0,
        seq: 0,
        storage_required: false,
        discard_volume_commit: false,
        #[cfg(target_os = "linux")]
        capacity: None,
        instance: request.instance.clone(),
        spare: request.spare,
        barrier: Some(request.phase),
        #[cfg(target_os = "linux")]
        admission_socket: (request.hidden.is_some() && request.custody.is_none())
            .then(|| std::env::temp_dir().join("placement")),
        private,
    };
    #[cfg(target_os = "linux")]
    if let Some(job) = request.custody {
        ensure!(
            request.phase == Phase::Storage && request.spare,
            "invalid custodian"
        );
        return linux::storage::dual::worker(run, job, store);
    }
    #[cfg(target_os = "linux")]
    if let Some(job) = request.volume {
        return handoff::volume::move_lab::recovery::worker(run, job, store);
    }
    #[cfg(target_os = "linux")]
    if let Some(job) = request.replacement {
        return linux::replacement::worker(&request.evidence, job, store);
    }
    #[cfg(target_os = "linux")]
    if request.job.is_some() {
        return linux::takeover::worker(request, store);
    }
    if !store.observer_build() {
        fs::create_dir(&run.dir)?;
    }
    let suite = if request.phase == Phase::Storage {
        Suite::CheckpointFpMove
    } else if request.phase.sealed() {
        Suite::CheckpointFpExhaust
    } else if request.spare {
        Suite::CheckpointWarmWritesSpare
    } else {
        Suite::CheckpointWarmWritesRetry
    };
    let result = handoff::supervise(&run, suite, Some(store))?;
    if request.phase == Phase::Storage
        && result["fp_cancelled"] == true
        && std::env::var("AOS_FP_RECOVER").as_deref() == Ok("dual-cancel")
    {
        fs::write(run.dir.join("cancelled.json"), serde_json::to_vec(&result)?)?;
        return Ok(());
    }
    bail!("supervisor missed crash point")
}

pub(in super::super) fn test(run: &Run) -> Result<Value> {
    #[cfg(not(target_os = "linux"))]
    bail!("Linux child subreaper required");
    #[cfg(target_os = "linux")]
    {
        let phase: Phase = serde_json::from_value(json!(
            std::env::var("AOS_SUPERVISOR_PHASE").unwrap_or_else(|_| "committed".into())
        ))?;
        let slots = std::env::var("AOS_SUPERVISOR_SLOTS").unwrap_or_else(|_| "3".into());
        ensure!(
            matches!(slots.as_str(), "2" | "3"),
            "expected two or three slots"
        );
        ensure!(
            !phase.sealed() || slots == "3",
            "sealed recovery requires three slots"
        );
        if std::env::var_os("AOS_FP_PRECOPY").is_some() {
            ensure!(
                phase == Phase::Storage && slots == "3",
                "pre-copy recovery requires storage and three slots"
            );
            linux::storage::check_precopy()?;
        }
        handoff::gateway::check(phase == Phase::Storage)?;
        linux::trial(run, phase, slots == "3")
    }
}

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub(in super::super) use linux::grant::verify_grant;
#[cfg(target_os = "linux")]
pub(in super::super) use linux::jail::{finish as finish_volume, probe, stopped};
#[cfg(target_os = "linux")]
pub(super) use linux::storage::isolate::gateway_jail;
#[cfg(target_os = "linux")]
pub(super) use linux::storage::isolate::launcher_jail;
#[cfg(target_os = "linux")]
pub(in super::super) use linux::volume::fence_writer;

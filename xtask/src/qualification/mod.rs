//! Private run directories. A failed probe must leave its inputs and output behind.
use super::{agentos_revision, repo_root, sha256_file};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    os::unix::{net::UnixStream, process::CommandExt},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

mod arm;
#[cfg(target_os = "linux")]
mod cleanup;
#[cfg(target_os = "linux")]
mod drain;
#[cfg(target_os = "linux")]
pub mod lab;
#[cfg(target_os = "linux")]
mod reserved_events;
#[cfg(target_os = "linux")]
pub use cleanup::{guard, inner};
mod guest_clock;
mod soak;
pub use soak::check_soak;
mod handoff;
mod replica;
pub use replica::receive;
mod disk_efi;
#[cfg(target_os = "linux")]
mod disk_move;
#[cfg(target_os = "linux")]
mod efi_fence;
#[cfg(target_os = "linux")]
mod fp_cancel;
pub(super) mod grub;
#[cfg(target_os = "linux")]
pub mod install_menu;
mod installed_session;
mod media;
pub(super) mod media_disk;
pub(super) mod media_load;
pub(super) mod nix_kernel;
#[cfg(target_os = "linux")]
mod nixos_root;
mod placement;
mod provision;
pub use provision::{keyboard_targets, WrittenPair, WrittenProfile};
mod quorum;
#[cfg(target_os = "linux")]
mod receiver_series;
#[cfg(target_os = "linux")]
mod recovery_integrity;
pub(super) mod rocky_kernel;
mod rocky_root;
mod vcpu_placement;
pub use arm::port::arm_operator;
#[cfg(target_os = "linux")]
pub use fp_cancel::check_fp_cancel;
pub use quorum::controller;
#[cfg(target_os = "linux")]
pub use quorum::membership::cold::fence_operator;
#[cfg(target_os = "linux")]
pub use quorum::membership::cold::monitor;
#[cfg(target_os = "linux")]
pub use quorum::membership::cold::node::issuer::serve as rotation_issuer;
#[cfg(target_os = "linux")]
pub use quorum::membership::cold::node::serve as installed_node;
#[cfg(target_os = "linux")]
pub use quorum::membership::cold::serve as cold_boot;
#[cfg(target_os = "linux")]
pub use quorum::membership::gateway::recovery::serve as recovery_client;
#[cfg(target_os = "linux")]
pub use quorum::membership::gateway::serve as gateway;
#[cfg(target_os = "linux")]
pub use quorum::notifications::broker;
#[cfg(target_os = "linux")]
pub use quorum::reconcile::reconcile;
pub use quorum::supervisor::worker;
#[cfg(target_os = "linux")]
pub use receiver_series::{check_fp_loss, check_fp_series, compare_live, Comparison};
#[cfg(target_os = "linux")]
pub use recovery_integrity::check_recovery_deadline;
#[cfg(target_os = "linux")]
mod ram_pressure;
#[cfg(target_os = "linux")]
pub use ram_pressure::check_ram_pressure;
mod trace_series;
pub(super) use trace_series::drain_diagnostic;

fn private_dir() -> tempfile::Builder<'static, 'static> {
    use std::os::unix::fs::PermissionsExt;
    let mut builder = tempfile::Builder::new();
    builder.permissions(fs::Permissions::from_mode(0o700));
    builder
}

#[derive(clap::Args)]
pub struct Args {
    #[arg(value_enum)]
    suite: Suite,
}
#[derive(Clone, Copy, clap::ValueEnum)]
enum Suite {
    #[cfg(target_os = "linux")]
    Cleanup,
    #[cfg(target_os = "linux")]
    ArmCleanup,
    #[cfg(target_os = "linux")]
    ReceiverSeries,
    #[cfg(target_os = "linux")]
    RecoveryIntegrity,
    #[cfg(target_os = "linux")]
    WitnessSeries,
    Pair,
    Provision,
    BootKit,
    Readback,
    InstallerInputs,
    InstallerLocalKit,
    Rehearse,
    ClusterNodes,
    #[cfg(target_os = "linux")]
    ClusterCold,
    #[cfg(target_os = "linux")]
    ClusterService,
    #[cfg(target_os = "linux")]
    ClusterAgents,
    #[cfg(target_os = "linux")]
    ClusterRemoteFence,
    #[cfg(target_os = "linux")]
    ClusterLiveSeries,
    #[cfg(target_os = "linux")]
    ClusterGateways,
    #[cfg(target_os = "linux")]
    ClusterGuest,
    #[cfg(target_os = "linux")]
    ClusterGuestIo,
    #[cfg(target_os = "linux")]
    ClusterGuestRecover,
    Arm,
    ArmAdmission,
    ArmAuthority,
    ArmReconcile,
    ArmFence,
    Pi5Capture,
    LargeInitrd,
    Checkpoint,
    CheckpointIdle,
    CheckpointFpBoard,
    CheckpointFpDamage,
    CheckpointFpGuest,
    CheckpointFpReject,
    CheckpointFpAbort,
    CheckpointFpStock,
    CheckpointFpMismatch,
    CheckpointFpMove,
    CheckpointFpPair,
    CheckpointFpFault,
    CheckpointFpSpare,
    CheckpointFpExhaust,
    CheckpointImport,
    CheckpointExecute,
    CheckpointExecuteQuorum,
    CheckpointExecuteLoss,
    CheckpointWarm,
    CheckpointWarmWrites,
    CheckpointWarmWritesAbort,
    CheckpointWarmWritesRetry,
    CheckpointWarmWritesSpare,
    CheckpointSpareCorrupt,
    CheckpointSpareDisk,
    CheckpointDiskRecovery,
    CheckpointDiskUncertain,
    CheckpointDiskPrecopy,
    CheckpointReplica,
    CheckpointReplicaLost,
    CheckpointRamPrecopy,
    CheckpointRamReject,
    CheckpointRamLate,
    CheckpointReplicaCut,
    CheckpointReplicaSlow,
    CheckpointDiskBudget,
    CheckpointDiskAfterCommit,
    CheckpointRamLoss,
    CheckpointWarmWritesLoss,
    CheckpointWarmWritesRecovery,
    CheckpointClaimTimeout,
    CheckpointReadbackOutage,
    CheckpointControllerRestart,
    CheckpointControllerLoss,
    CheckpointSupervisor,
    #[cfg(target_os = "linux")]
    CheckpointVolume,
    #[cfg(target_os = "linux")]
    CheckpointVolumeMove,
    #[cfg(target_os = "linux")]
    CheckpointStorageEpoch,
    CheckpointWarmLoss,
    CheckpointWarmAbort,
    CheckpointWarmRetry,
    CheckpointLoad,
    CheckpointQuorum,
    CheckpointLoss,
    CheckpointRecovery,
    CheckpointAbort,
    Media,
    Pc99Ipc,
    Pc99Revoke,
    Pc99Survive,
    Pc99Admit,
    Pc99AdmitSkip,
    Pc99Recycle,
    Handoff,
    Interrupted,
    Recovery,
    Partition,
    Cluster,
    ClusterCooldown,
    ClusterRoles,
    ClusterClaimRevision,
    ClusterReadback,
    #[cfg(target_os = "linux")]
    ClusterNotifications,
    #[cfg(target_os = "linux")]
    NotificationFailover,
    ClusterRestart,
    Storage,
    Fast,
    Integration,
    Soak,
    TraceSeries,
    Hardware,
    Nixos,
    NixosPci,
    NixosDisk,
    #[cfg(target_os = "linux")]
    NixosRoot,
    #[cfg(target_os = "linux")]
    NixosEfi,
    #[cfg(target_os = "linux")]
    NixosEfiSession,
    #[cfg(target_os = "linux")]
    NixosSession,
    RockyDisk,
    RockyRoot,
    RockyEfi,
    RockyEfiSession,
    RockySession,
    NixosLoad,
    NixosHour,
    Rocky,
    RockyLoad,
    RockyHour,
    RockyDeny,
}

fn output(cmd: &mut Command) -> Result<String> {
    let r = cmd.output()?;
    ensure!(
        r.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&r.stderr)
    );
    Ok(String::from_utf8(r.stdout)?.trim().to_owned())
}

struct Run {
    root: PathBuf,
    dir: PathBuf,
    start: Instant,
}
impl Run {
    fn event(&self, data: Value) -> Result<()> {
        #[cfg(target_os = "linux")]
        if let Some(result) = reserved_events::append(&self.dir.join("events.jsonl"), || {
            serde_json::to_vec(&json!({"us":self.start.elapsed().as_micros(),"event":data}))
        }) {
            return result;
        }
        let mut out = File::options()
            .create(true)
            .append(true)
            .open(self.dir.join("events.jsonl"))?;
        // Concurrent workers open the same private local log with O_APPEND.
        // A formatter can emit thousands of independent writes. Append the
        // entire line at once and never splice a short write around a peer.
        let mut line =
            serde_json::to_vec(&json!({"us":self.start.elapsed().as_micros(),"event":data}))?;
        line.push(b'\n');
        append_record(&mut out, &line)?;
        out.sync_data().context("sync qualification event")
    }

    fn launch(&self, cmd: &mut Command, name: &str) -> Result<Process> {
        self.launch_input(cmd, name, Stdio::null(), false)
    }
    fn launch_query(&self, cmd: &mut Command, name: &str) -> Result<Process> {
        self.launch_input(cmd, name, Stdio::null(), true)
    }
    fn launch_input(
        &self,
        cmd: &mut Command,
        name: &str,
        input: Stdio,
        split: bool,
    ) -> Result<Process> {
        self.spawn_logged(cmd, name, input, split, true)
    }
    fn spawn_logged(
        &self,
        cmd: &mut Command,
        name: &str,
        input: Stdio,
        split: bool,
        _bind: bool,
    ) -> Result<Process> {
        let file = File::create(self.dir.join(format!("{name}.log")))?;
        // Do not parse diagnostics (e.g. election warnings) as protocol bytes.
        let errors = if split {
            File::create(self.dir.join(format!("{name}.stderr")))?
        } else {
            file.try_clone()?
        };
        self.event(json!({"launch":name,"command":format!("{cmd:?}")}))?;
        cmd.current_dir(&self.root)
            .process_group(0)
            .stdin(input)
            .stdout(file)
            .stderr(errors);
        #[cfg(target_os = "linux")]
        if _bind {
            super::bind_to_launcher(cmd);
        }
        Ok(Process(
            cmd.spawn().with_context(|| format!("launch {name}"))?,
        ))
    }

    fn step(&self, name: &str, cmd: &mut Command, secs: u64) -> Result<()> {
        let start = Instant::now();
        let mut process = self.launch(cmd, name)?;
        process
            .finish(secs)
            .with_context(|| format!("see {name}.log"))?;
        self.event(json!({"passed":name,"elapsed_ms":start.elapsed().as_millis()}))
    }

    fn make(&self, name: &str, args: &[&str]) -> Result<()> {
        self.step(name, Command::new("make").args(args), 1800)
    }
}

struct Process(Child);
impl Process {
    fn finish(&mut self, secs: u64) -> Result<()> {
        let s = self.finish_status(secs)?;
        ensure!(s.success(), "process failed: {s}");
        Ok(())
    }
    fn finish_status(&mut self, secs: u64) -> Result<std::process::ExitStatus> {
        let start = Instant::now();
        loop {
            if let Some(s) = self.0.try_wait()? {
                return Ok(s);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(secs),
                "deadline ({secs}s)"
            );
            // Short quorum operations run in series while the guest is paused.
            let delay = if start.elapsed() < Duration::from_millis(100) {
                5
            } else {
                80
            };
            sleep(Duration::from_millis(delay));
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            // launch() gives each child its own process group.
            unsafe {
                libc::kill(-(self.0.id() as i32), libc::SIGKILL);
            }
            let _ = self.0.wait();
        }
    }
}

type RunningBoard = (Process, Monitor, tempfile::TempDir);
struct Monitor(BufReader<UnixStream>);
impl Monitor {
    fn open(path: &Path, child: &mut Process) -> Result<Self> {
        let start = Instant::now();
        loop {
            ensure!(
                child.0.try_wait()?.is_none(),
                "QEMU exited before QMP greeting"
            );
            if let Ok(stream) = UnixStream::connect(path) {
                stream.set_read_timeout(Some(Duration::from_secs(10)))?;
                stream.set_write_timeout(Some(Duration::from_secs(10)))?;
                let mut q = Self(BufReader::new(stream));
                ensure!(q.read()?.get("QMP").is_some(), "invalid QMP greeting");
                q.call("qmp_capabilities", json!({}))?;
                return Ok(q);
            }
            ensure!(
                start.elapsed() < Duration::from_secs(15),
                "missing QMP socket"
            );
            sleep(Duration::from_millis(50));
        }
    }
    fn read(&mut self) -> Result<Value> {
        let mut s = String::new();
        ensure!(self.0.read_line(&mut s)? > 0, "closed QMP stream");
        Ok(serde_json::from_str(&s)?)
    }
    fn call(&mut self, op: &str, args: Value) -> Result<Value> {
        // QEMU may process the closing brace of quit and close the
        // socket before a separate newline write. Send one framed buffer.
        let mut request = serde_json::to_vec(&json!({"execute":op,"arguments":args}))?;
        request.push(b'\n');
        self.0.get_mut().write_all(&request)?;
        for _ in 0..256 {
            let mut r = self.read()?;
            if r.get("event").is_some() {
                continue;
            }
            ensure!(r.get("return").is_some(), "{op}: {r}");
            return Ok(r["return"].take());
        }
        bail!("QMP event flood")
    }
    fn quit(&mut self, child: &mut Process) -> Result<()> {
        self.call("quit", json!({}))?;
        child.finish(10)
    }
}

impl Run {
    fn child(&self, name: &str) -> Result<Self> {
        let dir = self.dir.join(name);
        fs::create_dir(&dir)?;
        Ok(Run {
            root: self.root.clone(),
            dir,
            start: self.start,
        })
    }
}

fn pair(run: &Run, admission: bool) -> Result<Value> {
    let x86 = run.child("pc99")?;
    let pi = run.child("arm")?;
    let pc_result = media::exercise(&x86, service_media()?)?;
    let arm_result = if admission {
        arm::admission(&pi)?
    } else {
        arm::test(&pi)?
    };
    // Publish only the three checked media. Failed stages remain separate.
    let stage = run.dir.join("incomplete");
    fs::create_dir(&stage)?;
    let mut sums = File::create_new(stage.join("SHA256SUMS"))?;
    for (source, name) in [
        (&x86, "agentos-pc99.iso"),
        (&x86, "agentos-pc99.raw"),
        (&pi, "agentos-pi5b.raw"),
    ] {
        let path = stage.join(name);
        fs::copy(source.dir.join(name), &path)?;
        let line = format!("{}  {name}", sha256_file(&path)?);
        let receipt = fs::read_to_string(source.dir.join("SHA256SUMS"))?;
        ensure!(receipt.lines().any(|s| s == line), "media mismatch: {name}");
        writeln!(sums, "{line}")?;
    }
    sums.sync_all()?;
    let bundle = run.dir.join("diagnostics");
    fs::rename(stage, &bundle)?;
    Ok(json!({"bundle":bundle, "pc99":pc_result, "arm":arm_result,
              "physical_boot_tested":false, "cluster_installer":false}))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PcMedia {
    Foundation,
    Service,
    Revoke,
    Survive,
    Recycle,
}

fn service_media() -> Result<PcMedia> {
    match std::env::var("AOS_PC99_IPC") {
        Err(std::env::VarError::NotPresent) => Ok(PcMedia::Foundation),
        Ok(s) if s == "1" => Ok(PcMedia::Service),
        Ok(s) if s == "revoke" => Ok(PcMedia::Revoke),
        Ok(s) if s == "survive" => Ok(PcMedia::Survive),
        _ => bail!("set AOS_PC99_IPC to 1, revoke or survive, or leave it unset"),
    }
}

fn suite_name(suite: Suite) -> &'static str {
    match suite {
        #[cfg(target_os = "linux")]
        Suite::Cleanup => "cleanup",
        #[cfg(target_os = "linux")]
        Suite::ArmCleanup => "arm-cleanup",
        #[cfg(target_os = "linux")]
        Suite::ReceiverSeries => "receiver-series",
        #[cfg(target_os = "linux")]
        Suite::RecoveryIntegrity => "recovery-integrity",
        #[cfg(target_os = "linux")]
        Suite::WitnessSeries => "witness-series",
        Suite::Pair => "pair",
        Suite::Provision => "provision",
        Suite::BootKit => "boot-kit",
        Suite::Readback => "readback",
        Suite::InstallerInputs => "installer-inputs",
        Suite::InstallerLocalKit => "installer-local-kit",
        Suite::Rehearse => "rehearse",
        Suite::ClusterNodes => "cluster-nodes",
        #[cfg(target_os = "linux")]
        Suite::ClusterCold => "cluster-cold",
        #[cfg(target_os = "linux")]
        Suite::ClusterService => "cluster-service",
        #[cfg(target_os = "linux")]
        Suite::ClusterAgents => "cluster-agents",
        #[cfg(target_os = "linux")]
        Suite::ClusterRemoteFence => "cluster-remote-fence",
        #[cfg(target_os = "linux")]
        Suite::ClusterLiveSeries => "cluster-live-series",
        #[cfg(target_os = "linux")]
        Suite::ClusterGateways => "cluster-gateways",
        #[cfg(target_os = "linux")]
        Suite::ClusterGuest => "cluster-guest",
        #[cfg(target_os = "linux")]
        Suite::ClusterGuestIo => "cluster-guest-io",
        #[cfg(target_os = "linux")]
        Suite::ClusterGuestRecover => "cluster-guest-recover",
        Suite::Arm => "arm",
        Suite::ArmAdmission => "arm-admission",
        Suite::ArmAuthority => "arm-authority",
        Suite::ArmReconcile => "arm-reconcile",
        Suite::ArmFence => "arm-fence",
        Suite::Pi5Capture => "pi5-capture",
        Suite::LargeInitrd => "large-initrd",
        Suite::Checkpoint => "checkpoint",
        Suite::CheckpointIdle => "checkpoint-idle",
        Suite::CheckpointFpBoard => "checkpoint-fp-board",
        Suite::CheckpointFpDamage => "checkpoint-fp-damage",
        Suite::CheckpointFpGuest => "checkpoint-fp-guest",
        Suite::CheckpointFpReject => "checkpoint-fp-reject",
        Suite::CheckpointFpAbort => "checkpoint-fp-abort",
        Suite::CheckpointFpStock => "checkpoint-fp-stock",
        Suite::CheckpointFpMismatch => "checkpoint-fp-mismatch",
        Suite::CheckpointFpMove => "checkpoint-fp-move",
        Suite::CheckpointFpPair => "checkpoint-fp-pair",
        Suite::CheckpointFpFault => "checkpoint-fp-fault",
        Suite::CheckpointFpSpare => "checkpoint-fp-spare",
        Suite::CheckpointFpExhaust => "checkpoint-fp-exhaust",
        Suite::CheckpointImport => "checkpoint-import",
        Suite::CheckpointExecute => "checkpoint-execute",
        Suite::CheckpointExecuteQuorum => "checkpoint-execute-quorum",
        Suite::CheckpointExecuteLoss => "checkpoint-execute-loss",
        Suite::CheckpointWarm => "checkpoint-warm",
        Suite::CheckpointWarmWrites => "checkpoint-warm-writes",
        Suite::CheckpointWarmWritesAbort => "checkpoint-warm-writes-abort",
        Suite::CheckpointWarmWritesRetry => "checkpoint-warm-writes-retry",
        Suite::CheckpointWarmWritesSpare => "checkpoint-warm-writes-spare",
        Suite::CheckpointSpareCorrupt => "checkpoint-spare-corrupt",
        Suite::CheckpointSpareDisk => "checkpoint-spare-disk",
        Suite::CheckpointDiskRecovery => "checkpoint-disk-recovery",
        Suite::CheckpointDiskUncertain => "checkpoint-disk-uncertain",
        Suite::CheckpointDiskPrecopy => "checkpoint-disk-precopy",
        Suite::CheckpointReplica => "checkpoint-replica",
        Suite::CheckpointReplicaLost => "checkpoint-replica-lost",
        Suite::CheckpointRamPrecopy => "checkpoint-ram-precopy",
        Suite::CheckpointRamReject => "checkpoint-ram-reject",
        Suite::CheckpointRamLate => "checkpoint-ram-late",
        Suite::CheckpointReplicaCut => "checkpoint-replica-cut",
        Suite::CheckpointReplicaSlow => "checkpoint-replica-slow",
        Suite::CheckpointDiskBudget => "checkpoint-disk-budget",
        Suite::CheckpointDiskAfterCommit => "checkpoint-disk-after-commit",
        Suite::CheckpointRamLoss => "checkpoint-ram-loss",
        Suite::CheckpointWarmWritesLoss => "checkpoint-warm-writes-loss",
        Suite::CheckpointWarmWritesRecovery => "checkpoint-warm-writes-recovery",
        Suite::CheckpointClaimTimeout => "checkpoint-claim-timeout",
        Suite::CheckpointReadbackOutage => "checkpoint-readback-outage",
        Suite::CheckpointControllerRestart => "checkpoint-controller-restart",
        Suite::CheckpointControllerLoss => "checkpoint-controller-loss",
        Suite::CheckpointSupervisor => "checkpoint-supervisor",
        #[cfg(target_os = "linux")]
        Suite::CheckpointVolume => "checkpoint-volume",
        #[cfg(target_os = "linux")]
        Suite::CheckpointVolumeMove => "checkpoint-volume-move",
        #[cfg(target_os = "linux")]
        Suite::CheckpointStorageEpoch => "checkpoint-storage-epoch",
        Suite::CheckpointWarmLoss => "checkpoint-warm-loss",
        Suite::CheckpointWarmRetry => "checkpoint-warm-retry",
        Suite::CheckpointWarmAbort => "checkpoint-warm-abort",
        Suite::CheckpointLoad => "checkpoint-load",
        Suite::CheckpointQuorum => "checkpoint-quorum",
        Suite::CheckpointLoss => "checkpoint-loss",
        Suite::CheckpointRecovery => "checkpoint-recovery",
        Suite::CheckpointAbort => "checkpoint-abort",
        Suite::Media => "media",
        Suite::Pc99Ipc => "pc99-ipc",
        Suite::Pc99Revoke => "pc99-revoke",
        Suite::Pc99Survive => "pc99-survive",
        Suite::Pc99Admit => "pc99-admit",
        Suite::Pc99AdmitSkip => "pc99-admit-skip",
        Suite::Pc99Recycle => "pc99-recycle",
        Suite::Handoff => "handoff",
        Suite::Interrupted => "interrupted",
        Suite::Recovery => "recovery",
        Suite::Partition => "partition",
        Suite::Cluster => "cluster",
        Suite::ClusterCooldown => "cluster-cooldown",
        Suite::ClusterRoles => "cluster-roles",
        Suite::ClusterClaimRevision => "cluster-claim-revision",
        Suite::ClusterReadback => "cluster-readback",
        #[cfg(target_os = "linux")]
        Suite::ClusterNotifications => "cluster-notifications",
        #[cfg(target_os = "linux")]
        Suite::NotificationFailover => "notification-failover",
        Suite::ClusterRestart => "cluster-restart",
        Suite::Storage => "storage",
        Suite::Fast => "fast",
        Suite::Integration => "integration",
        Suite::Soak => "soak",
        Suite::TraceSeries => "trace-series",
        Suite::Hardware => "hardware",
        Suite::Nixos => "nixos",
        Suite::NixosPci => "nixos-pci",
        Suite::NixosDisk => "nixos-disk",
        #[cfg(target_os = "linux")]
        Suite::NixosRoot => "nixos-root",
        #[cfg(target_os = "linux")]
        Suite::NixosEfi => "nixos-efi",
        #[cfg(target_os = "linux")]
        Suite::NixosEfiSession => "nixos-efi-session",
        #[cfg(target_os = "linux")]
        Suite::NixosSession => "nixos-session",
        Suite::RockyDisk => "rocky-disk",
        Suite::RockyRoot => "rocky-root",
        Suite::RockyEfi => "rocky-efi",
        Suite::RockyEfiSession => "rocky-efi-session",
        Suite::RockySession => "rocky-session",
        Suite::NixosLoad => "nixos-load",
        Suite::NixosHour => "nixos-hour",
        Suite::Rocky => "rocky",
        Suite::RockyLoad => "rocky-load",
        Suite::RockyHour => "rocky-hour",
        Suite::RockyDeny => "rocky-deny",
    }
}

fn portable_worker(suite: Suite) -> bool {
    matches!(
        suite_name(suite),
        "arm-authority" | "arm-reconcile" | "arm-fence" | "arm-cleanup"
    )
}

// A packaged lab runner has no Git checkout. Restrict that exception
// to reviewed Linux media suites and retain the usual guardian path.
fn portable(suite: Suite) -> Result<bool> {
    if let Some(flag) = std::env::var_os("AOS_INSTALLED_COMPACT") {
        ensure!(
            flag == "1"
                && matches!(suite_name(suite), "cluster-nodes" | "cluster-guest-io")
                && std::env::var_os("AOS_PORTABLE_LAB").is_none()
                && std::env::var_os("PC99_INSTALLED_SHA256").is_none()
                && std::env::var_os("PAIR_INPUT").is_none()
                && provision::installed::archive()?.is_some(),
            "compact membership requires source checkout and dedicated media"
        );
    }
    let Some(flag) = std::env::var_os("AOS_PORTABLE_LAB") else {
        return Ok(false);
    };
    #[cfg(all(feature = "admission-lab", target_os = "linux"))]
    if matches!(suite, Suite::Rehearse) {
        ensure!(
            flag == "1"
                && std::env::var("BOOT_KIT_EXPORT").as_deref() == Ok("admission")
                && std::env::var_os("ADMISSION_ARCHIVE").is_some()
                && std::env::var_os("PC99_INSTALLED").is_none()
                && std::env::var_os("ARMVIRT_BOOT_DIR").is_none(),
            "portable rehearsal requires the admission archive alone"
        );
        return Ok(true);
    }
    if portable_worker(suite) {
        ensure!(
            flag == "1" && cfg!(target_os = "linux"),
            "unsupported portable lab mode"
        );
        ensure!(
            std::env::var_os("ARM_PORT_IMAGE").is_none(),
            "portable worker requires fixed FAT media"
        );
        return Ok(true);
    }
    ensure!(
        flag == "1"
            && cfg!(target_os = "linux")
            && (matches!(
                suite_name(suite),
                "cluster-nodes" | "cluster-gateways" | "cluster-guest-io" | "cluster-guest-recover"
            ) || (cfg!(feature = "admission-lab") && suite_name(suite) == "cluster-cold")),
        "unsupported portable lab mode"
    );
    ensure!(
        provision::installed::archive()?.is_some()
            && std::env::var_os("PC99_INSTALLED_SHA256").is_some(),
        "portable lab requires pinned disks"
    );
    Ok(true)
}

fn qualification_root(suite: Suite) -> Result<PathBuf> {
    if portable(suite)? {
        Ok(std::env::current_dir()?)
    } else {
        repo_root()
    }
}

pub fn run(args: Args) -> Result<()> {
    let root = qualification_root(args.suite)?;
    let evidence = root.join("_build/evidence");
    fs::create_dir_all(&evidence)?;
    let name = suite_name(args.suite);
    let dir = private_dir()
        .prefix(&format!("{name}-"))
        .tempdir_in(evidence)?
        .keep();
    println!("Qualification evidence: {}", dir.display());
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    #[cfg(target_os = "linux")]
    if cleanup::protected(args.suite) {
        return cleanup::launch(&run, args.suite);
    }
    scenario(run, args.suite, "result.json")
}

fn scenario(run: Run, suite: Suite, receipt: &str) -> Result<()> {
    let name = suite_name(suite);
    let result = (|| -> Result<Value> {
        #[cfg(target_os = "linux")]
        if matches!(suite, Suite::CheckpointFpMove)
            && std::env::var_os("AOS_RESERVED_EVENTS").is_some()
        {
            let local_live = [
                ("AOS_LIVE_MIGRATION", "pages"),
                ("AOS_FP_TARGET_SCAN", "planned-parallel"),
                ("AOS_FP_STORAGE", "transfer"),
                ("AOS_RECEIVER_IPC", "1"),
            ]
            .iter()
            .all(|(key, value)| std::env::var(key).as_deref() == Ok(*value))
                && matches!(
                    std::env::var("AOS_RECEIVER_PERIOD").as_deref(),
                    Ok("seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36")
                )
                && ["AOS_SUPERVISOR_PHASE", "AOS_FP_RECOVER", "AOS_LIVE_FAULT"]
                    .iter()
                    .all(|key| std::env::var_os(key).is_none());
            ensure!(
                std::env::var("AOS_RESERVED_EVENTS").as_deref() == Ok("1")
                    && (std::env::var_os("AOS_REMOTE_LANES").is_some() || local_live)
                    && receipt == "scenario.json",
                "reserved event file requires live resource or local guest36 worker"
            );
            reserved_events::enable(&run)?;
        }
        #[cfg(target_os = "linux")]
        if matches!(suite, Suite::CheckpointFpMove)
            && std::env::var_os("AOS_REMOTE_LANES").is_some()
        {
            let expected = std::env::var("AOS_LIVE_RUNNER_SHA256")
                .context("missing live controller digest")?;
            let actual = sha256_file(Path::new("/proc/self/exe"))?;
            ensure!(actual == expected, "different live migration worker");
            run.event(json!({"phase":"live-runner","sha256":actual}))?;
        }
        if std::env::var_os("AOS_EFI_FENCE").is_some() {
            #[cfg(not(target_os = "linux"))]
            bail!("EFI fencing requires Linux");
            #[cfg(target_os = "linux")]
            efi_fence::preflight(&run, name)?;
        }
        if nix_kernel::enabled() {
            ensure!(
                name == "nixos-efi-session"
                    && !grub::enabled()
                    && !rocky_kernel::enabled()
                    && std::env::var_os("AOS_TEST_EFI_MOVE").is_none(),
                "NixOS kernel needs an isolated EFI session"
            );
        }
        if grub::enabled() {
            ensure!(
                matches!(name, "rocky-efi-session" | "nixos-efi-session")
                    && !rocky_kernel::enabled()
                    && std::env::var_os("AOS_TEST_EFI_MOVE").is_none(),
                "GRUB trial requires a local EFI session"
            );
        }
        if portable(suite)? {
            run.event(
                json!({"portable_runner_sha256":sha256_file(Path::new("/proc/self/exe"))?,
                "host":output(Command::new("uname").arg("-smr"))?}),
            )?;
            for (name, bytes) in [
                (
                    "buildroot.toml",
                    include_bytes!("../../../guest-profiles/buildroot.toml").as_slice(),
                ),
                (
                    "linux-base.toml",
                    include_bytes!("../../../guest-profiles/linux-base.toml").as_slice(),
                ),
            ] {
                let path = run.root.join("guest-profiles").join(name);
                let meta = path.symlink_metadata()?;
                ensure!(
                    meta.is_file() && meta.len() == bytes.len() as u64 && fs::read(path)? == bytes,
                    "wrong portable guest profile {name}"
                );
            }
        } else {
            run.event(json!({"revision":agentos_revision(&run.root)?,"changes":output(Command::new("git").args(["status","--porcelain"]))?,"host":output(Command::new("uname").arg("-smr"))?,"rust":output(Command::new("rustc").arg("-V"))?}))?;
        }
        match suite {
            #[cfg(target_os = "linux")]
            Suite::Cleanup => cleanup::test(&run, false),
            #[cfg(target_os = "linux")]
            Suite::ArmCleanup => cleanup::test(&run, true),
            #[cfg(target_os = "linux")]
            Suite::ReceiverSeries => receiver_series::test(&run),
            #[cfg(target_os = "linux")]
            Suite::RecoveryIntegrity => recovery_integrity::test(&run),
            #[cfg(target_os = "linux")]
            Suite::WitnessSeries => handoff::volume::move_lab::series::test(&run),
            Suite::Pair => pair(&run, false),
            Suite::Provision => provision::test(&run),
            Suite::BootKit => provision::kit::build(&run),
            Suite::Readback => provision::readback(&run),
            Suite::InstallerInputs => provision::installer_inputs(&run),
            Suite::InstallerLocalKit => provision::local_kit(&run),
            Suite::Rehearse => provision::rehearse(&run),
            Suite::ClusterNodes => quorum::membership::test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterCold => quorum::membership::cold::test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterService => quorum::membership::cold::service_test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterAgents => quorum::membership::cold::node::test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterLiveSeries => receiver_series::live_campaign(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterRemoteFence => {
                if std::env::var("AOS_RESOURCE_FENCE").as_deref() == Ok("live") {
                    receiver_series::record_resource_inputs(&run, || quorum::remote::test(&run))
                } else {
                    quorum::remote::test(&run)
                }
            }
            #[cfg(target_os = "linux")]
            Suite::ClusterGateways => quorum::membership::gateway::test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterGuest => quorum::membership::gateway::guest::test(&run, false, false),
            #[cfg(target_os = "linux")]
            Suite::ClusterGuestIo => quorum::membership::gateway::guest::test(&run, true, false),
            #[cfg(target_os = "linux")]
            Suite::ClusterGuestRecover => {
                quorum::membership::gateway::guest::test(&run, true, true)
            }
            Suite::CheckpointSupervisor => quorum::supervisor::test(&run),
            #[cfg(target_os = "linux")]
            Suite::CheckpointVolume => handoff::volume::restart(&run),
            #[cfg(target_os = "linux")]
            Suite::CheckpointVolumeMove => handoff::volume::move_lab::test(&run),
            #[cfg(target_os = "linux")]
            Suite::CheckpointStorageEpoch => handoff::volume::epoch::test(&run),
            Suite::ClusterRoles => quorum::roles::test(&run),
            Suite::ClusterClaimRevision => quorum::decision::claim_revision_test(&run),
            Suite::ClusterReadback => quorum::commit::test(&run),
            #[cfg(target_os = "linux")]
            Suite::ClusterNotifications => quorum::notifications::test(&run),
            #[cfg(target_os = "linux")]
            Suite::NotificationFailover => quorum::notifications::failover_test(&run),
            Suite::Arm => arm::test(&run),
            Suite::ArmAdmission => arm::admission(&run),
            Suite::ArmAuthority => arm::port::authority(&run, false),
            Suite::ArmReconcile => arm::port::authority(&run, true),
            Suite::ArmFence => arm::port::fence(&run),
            Suite::Pi5Capture => arm::capture(&run),
            Suite::LargeInitrd => large_initrd(&run),
            Suite::RockyRoot | Suite::RockyEfi | Suite::RockyEfiSession | Suite::RockySession => {
                rocky_root::test(
                    &run,
                    matches!(suite, Suite::RockySession | Suite::RockyEfiSession),
                    matches!(suite, Suite::RockyEfi | Suite::RockyEfiSession),
                )
            }
            #[cfg(target_os = "linux")]
            Suite::NixosRoot | Suite::NixosEfi | Suite::NixosEfiSession | Suite::NixosSession => {
                nixos_root::test(
                    &run,
                    matches!(suite, Suite::NixosSession | Suite::NixosEfiSession),
                    matches!(suite, Suite::NixosEfi | Suite::NixosEfiSession),
                )
            }
            Suite::NixosDisk | Suite::RockyDisk => {
                media_disk::test(&run, matches!(suite, Suite::RockyDisk))
            }
            Suite::Nixos
            | Suite::NixosPci
            | Suite::NixosLoad
            | Suite::NixosHour
            | Suite::Rocky
            | Suite::RockyLoad
            | Suite::RockyHour
            | Suite::RockyDeny => {
                let deny = matches!(suite, Suite::RockyDeny);
                let (name, profile) = match suite {
                    Suite::NixosPci | Suite::NixosLoad | Suite::NixosHour => {
                        ("nixos", "nixos-amd64-pci.toml".to_owned())
                    }
                    Suite::RockyLoad | Suite::RockyHour | Suite::RockyDeny => {
                        ("rocky", "rocky-amd64-media.toml".to_owned())
                    }
                    _ => (name, format!("{name}-amd64-media.toml")),
                };
                let firmware = std::env::var("X86_FIRMWARE_IMAGE")
                    .context("set X86_FIRMWARE_IMAGE and X86_FIRMWARE_SHA256")?;
                run.event(json!({"profile":profile,
                    "profile_sha256":sha256_file(&run.root.join("guest-profiles").join(&profile))?,
                    "firmware_sha256":sha256_file(Path::new(&firmware))?,
                    "qemu":output(Command::new("qemu-system-x86_64").arg("--version"))?}))?;
                // No --x86-block-write. The verified ISO is the sole guest medium.
                let medium = format!("_build/guest-images/{name}/medium.iso");
                let load = match suite {
                    Suite::NixosLoad | Suite::RockyLoad => 60,
                    Suite::NixosHour | Suite::RockyHour => 3600,
                    _ => 0,
                };
                let timeout = std::env::var("QEMU_TEST_TIMEOUT").unwrap_or_else(|_| "300".into());
                let mut cmd = Command::new(std::env::current_exe()?);
                cmd.env_remove("AOS_TEST_MEDIA_LOAD");
                let timeout = if load > 0 {
                    cmd.env("AOS_TEST_MEDIA_LOAD", load.to_string());
                    (load + 360).to_string()
                } else {
                    timeout
                };
                let probe = run.step(
                    "guest",
                    cmd.env("AOS_TEST_HIDE_POPCNT", if deny { "1" } else { "0" })
                        .args([
                            "qemu-test",
                            "--board",
                            "x86_64_generic_vtx",
                            "--guest-os",
                            "none",
                            "--assert-vmx-exit",
                            "--assert-firmware-reset",
                            "--assert-x86-linux-login",
                            "--x86-boot-profile",
                            &profile,
                            "--x86-block-image",
                            &medium,
                            "--timeout-secs",
                            &timeout,
                        ]),
                    1800 + load,
                );
                let log = fs::read(run.dir.join("guest.log"))?;
                let text = String::from_utf8_lossy(&log);
                let console = text.lines().find_map(|line| {
                    line.strip_prefix("[xtask:test] Intel Linux console transcript: ")
                });
                if let Some(path) = console {
                    let path = fs::canonicalize(path)?;
                    ensure!(
                        path.starts_with(fs::canonicalize(run.root.join("_build/tmp"))?),
                        "unexpected console path"
                    );
                    fs::copy(&path, run.dir.join("guest.console"))?;
                    if load > 0 {
                        let samples = path.with_extension("").with_extension("load.jsonl");
                        if samples.exists() {
                            fs::copy(samples, run.dir.join("load.jsonl"))?;
                        }
                    }
                }
                if deny {
                    let transcript = run.dir.join("guest.console");
                    ensure!(probe.is_err() && transcript.metadata()?.len() == 0
                        && text.lines().any(|line| line == "[rt] firmware boot bytes kernel=0x0000000000000000 initrd=0x0000000000000000 cmdline=0x0000000000000000 last_qualification=0x0000000000000000")
                        && text.lines().any(|line| line == "[rt] x86 VMX EPT proof FAILED status=0x0000000000000002 reason=0x0000000000435055 rip=0x0000000000000000 len=0x0000000000000002"),
                        "missing pre-entry CPU model denial");
                    return Ok(
                        json!({"scope":"Intel admission only","masked":"popcnt","guest_boot_bytes":0,"profile":profile}),
                    );
                }
                probe?;
                ensure!(console.is_some(), "missing guest transcript");
                if load > 0 {
                    let timings = fs::read_to_string(run.dir.join("load.jsonl"))?;
                    let last: Value = serde_json::from_str(
                        timings.lines().last().context("missing load cycles")?,
                    )?;
                    ensure!(
                        last["elapsed_ms"].as_u64().unwrap_or(0) >= load * 1000
                            && last["seq"].as_u64() == Some(timings.lines().count() as u64),
                        "incomplete load"
                    );
                    return Ok(json!({"scope":"Intel VMX PCI media load","profile":profile,
                        "seconds_requested":load,"last":last,"console_sha256":sha256_file(&run.dir.join("guest.console"))?,
                        "samples_sha256":sha256_file(&run.dir.join("load.jsonl"))?}));
                }
                Ok(
                    json!({"scope":"Intel VMX read-only media probe","profile":profile,
                    "console_sha256":sha256_file(&run.dir.join("guest.console"))?}),
                )
            }
            Suite::Media => media::exercise(&run, PcMedia::Foundation),
            Suite::Pc99Ipc => media::exercise(&run, PcMedia::Service),
            Suite::Pc99Revoke => media::exercise(&run, PcMedia::Revoke),
            Suite::Pc99Survive => media::exercise(&run, PcMedia::Survive),
            Suite::Pc99Admit => media::admit(&run, false),
            Suite::Pc99AdmitSkip => media::admit(&run, true),
            Suite::Pc99Recycle => media::exercise(&run, PcMedia::Recycle),
            Suite::TraceSeries => trace_series::test(&run),
            Suite::Fast => {
                run.make("host", &["test-host"])?;
                run.make("log-cost", &["qualification-log-cost"])?;
                run.step(
                    "qualification",
                    Command::new("cargo").args(["test", "-p", "xtask", "qualification::"]),
                    300,
                )?;
                Ok(json!({"scope":"host only"}))
            }
            Suite::Integration => {
                for target in [
                    "gate",
                    "test-log-rings",
                    "test-log-isolation",
                    "test-log-collector-fault",
                    "test-native-network-isolation",
                    "test-guest-login",
                    "qualification-media",
                    "qualification-handoff",
                    "qualification-cluster",
                    "qualification-failures",
                    "qualification-checkpoint",
                    "qualification-checkpoint-idle",
                    "qualification-checkpoint-abort",
                    "qualification-checkpoint-import",
                    "qualification-checkpoint-quorum",
                    "qualification-checkpoint-loss",
                    "qualification-checkpoint-recovery",
                ] {
                    run.make(target, &[target, "QEMU_TEST_TIMEOUT=300"])?;
                }
                Ok(json!({"scope":"local QEMU, see per-target logs for SDK skips"}))
            }
            Suite::Soak => {
                let mut cycles = 0;
                while run.start.elapsed() < Duration::from_secs(86400) {
                    // Cycle 86 of soak-kdItZg reached a prompt but lost
                    // the proof near the 900 s deadline. Allow extra TCG
                    // startup time inside the unchanged 1800 s process cap.
                    run.make(
                        &format!("mixed-{cycles}"),
                        &["test-native-with-guest", "QEMU_TEST_TIMEOUT=1200"],
                    )?;
                    run.make(&format!("move-{cycles}"), &["qualification-handoff"])?;
                    cycles += 1;
                }
                Ok(json!({"scope":"24h repeated boots and transfers","cycles":cycles}))
            }
            Suite::Hardware => media::capture(&run),
            suite => handoff::test(&run, suite),
        }
    })();
    let report = json!({"schema":1,"suite":name,"elapsed_ms":run.start.elapsed().as_millis(),"passed":result.is_ok(),"evidence":result.as_ref().ok(),"error":result.as_ref().err().map(|e|format!("{e:#}"))});
    fs::write(run.dir.join(receipt), serde_json::to_vec_pretty(&report)?)?;
    if receipt == "result.json" {
        println!("{report}");
    }
    result.map(|_| ())
}

// Linux accepts aligned NUL padding between initramfs archives. Put all
// userspace at the end so a truncated transport cannot pass the ring-3 gate.
fn large_initrd(run: &Run) -> Result<Value> {
    use std::io::{Seek, SeekFrom};
    const SIZE: u64 = 228806140;
    const SHA: &str = "873a14c7b97bf9a5cb16cfdc9b5a5b7f1bb54250deffd651a7425eb549553e93";
    let firmware = std::env::var("X86_FIRMWARE_IMAGE")
        .context("set X86_FIRMWARE_IMAGE and X86_FIRMWARE_SHA256")?;
    let kernel = std::env::var("X86_BOOT_KERNEL")
        .context("set X86_BOOT_KERNEL and X86_BOOT_KERNEL_SHA256")?;
    run.event(json!({"qemu":output(Command::new("qemu-system-x86_64").arg("--version"))?,
        "firmware_sha256":sha256_file(Path::new(&firmware))?,"kernel_sha256":sha256_file(Path::new(&kernel))?}))?;
    run.make("archive", &["x86-userspace-initramfs"])?;
    let source = run.root.join("_build/x86-userspace/initrd.bin");
    ensure!(
        sha256_file(&source)? == "43f3b0bb3e26a1e45438c421d8fecfa3a1cf613138fef7b3a5132420357f0bd4",
        "unexpected userspace fixture"
    );
    let temp = private_dir().tempdir()?;
    let path = temp.path().join("initrd");
    let mut padded = File::create_new(&path)?;
    padded.seek(SeekFrom::Start(SIZE - 2856))?;
    ensure!(
        std::io::copy(&mut File::open(source)?, &mut padded)? == 2856 && sha256_file(&path)? == SHA,
        "incorrect padded archive"
    );
    run.make(
        "guest",
        &[
            "gate-x86_64-userspace",
            "X86_BOOT_RAM_BYTES=0x40000000u",
            &format!("X86_BOOT_INITRD={}", path.display()),
            &format!("X86_BOOT_INITRD_SHA256={SHA}"),
        ],
    )?;
    let log = fs::read_to_string(run.dir.join("guest.log"))?;
    for marker in [
        format!("initrd=0x{SIZE:016x}"),
        "x86 Linux ring3 initramfs syscall proof verified".into(),
        "x86 Linux guest block read verified".into(),
        "x86 Linux guest network packet roundtrip verified".into(),
        "x86 terminal teardown and zeroed pool reuse verified".into(),
    ] {
        ensure!(log.contains(&marker), "missing {marker}");
    }
    Ok(json!({"scope":"Intel VMX padded initramfs","bytes":SIZE,"sha256":SHA,"guest_ram_mib":1024}))
}

fn append_record(out: &mut impl Write, line: &[u8]) -> Result<()> {
    let count = out.write(line).context("append qualification event")?;
    ensure!(
        count == line.len(),
        "short qualification event append: {count}/{}",
        line.len()
    );
    Ok(())
}

#[test]
fn short_event_append_is_terminal() {
    let mut bytes = [0u8; 2];
    assert!(append_record(&mut &mut bytes[..], b"{}\n").is_err());
    assert_eq!(&bytes, b"{}");
}

#[cfg(target_os = "linux")]
#[test]
fn event_storage_error_propagates() -> Result<()> {
    let mut full = File::options().write(true).open("/dev/full")?;
    let error = append_record(&mut full, b"{}\n").unwrap_err();
    assert_eq!(
        error
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .raw_os_error(),
        Some(libc::ENOSPC)
    );
    Ok(())
}

#[test]
fn concurrent_event_records_stay_whole() -> Result<()> {
    let temp = private_dir().tempdir()?;
    let run = Run {
        root: temp.path().to_owned(),
        dir: temp.path().to_owned(),
        start: Instant::now(),
    };
    let gate = std::sync::Barrier::new(8);
    let message = "quote \" and newline\n".repeat(512);
    std::thread::scope(|scope| {
        for writer in 0..8 {
            let (run, gate, message) = (&run, &gate, &message);
            scope.spawn(move || {
                gate.wait();
                for index in 0..8 {
                    run.event(json!({"writer":writer,"seq":index,"message":message}))
                        .unwrap();
                }
            });
        }
    });
    let mut next = [0; 8];
    let log = fs::read_to_string(run.dir.join("events.jsonl"))?;
    assert!(log.ends_with('\n'));
    for line in log.lines() {
        let row: Value = serde_json::from_str(line)?;
        let writer = row["event"]["writer"].as_u64().context("missing writer")? as usize;
        assert!(row["us"].is_u64());
        assert_eq!(row["event"]["message"], message);
        assert_eq!(row["event"]["seq"], next[writer]);
        next[writer] += 1;
    }
    assert_eq!(next, [8; 8]);
    Ok(())
}

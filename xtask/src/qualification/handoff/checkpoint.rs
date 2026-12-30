// The independent execution trials reap the source before activation.
// The older CheckpointRecovery scenario still transfers the entire board.
use super::super::super::{resume_guest_via_cc, suspend_guest_via_cc};
use super::*;
use replica::{Replica, Update};
use std::os::unix::fs::FileExt;
pub(super) mod backing;
pub(super) mod fp;
mod import;
pub(super) mod job;
mod precopy;
mod relay;
mod rx;
#[cfg(target_os = "linux")]
mod scheduling;
#[cfg(target_os = "linux")]
pub(super) use scheduling::place_vcpu;
#[cfg(target_os = "linux")]
pub(in super::super) use scheduling::replay_cpu;
#[cfg(target_os = "linux")]
pub(in super::super) mod volume;
mod warm;
mod writes;
pub(in super::super) use import::check_period;
use import::import_stopped;
pub(super) use import::load;
#[cfg(target_os = "linux")]
pub(in super::super) use import::{
    load_sealed, restore_sealed, stage_checkpoint, RecoveryLink, RecoverySpare,
};
pub(crate) use import::{receiver_records, source_records};
pub(in super::super) use writes::fenced_records;
#[cfg(target_os = "linux")]
pub(in super::super) use writes::verify_journal;
#[cfg(target_os = "linux")]
pub(in super::super) fn prepare_storage_receiver(run: &Run) -> Result<String> {
    import::build_receiver(run, true, 7)
}
#[cfg(target_os = "linux")]
pub(in super::super) fn frozen_records(path: &Path, id: &str) -> Result<usize> {
    writes::records(&File::open(path)?, id)
}

fn online_writes(run: &Run, receiver: &mut Replica, input: &File, id: &str) -> Result<()> {
    ensure!(
        receiver.update(run, input, Update::Online)? >= 3,
        "missing online writes"
    );
    let before = writes::records(input, id)?;
    let start = Instant::now();
    while writes::records(input, id)? <= before {
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "no later source write"
        );
        sleep(Duration::from_millis(25));
    }
    Ok(())
}

// Caller holds the board stopped. The worker can only stage a private
// copy. Join it even on export failure, then publish after both checks.
fn frozen_copy<T>(
    dir: &Path,
    id: &str,
    service: Option<(&Run, Replica)>,
    export: impl FnOnce() -> Result<T>,
) -> Result<(T, String, u128)> {
    let source = dir.join("source.raw");
    let stage = dir.join(if service.is_some() {
        "replica/disk"
    } else {
        "copy.partial"
    });
    let dest = dir.join("target.raw");
    ensure!(!dest.try_exists()?, "target already exists");
    let (guest, hash, disk_ms) = std::thread::scope(|scope| -> Result<_> {
        let worker = std::thread::Builder::new().spawn_scoped(scope, || -> Result<_> {
            if let Some((run, service)) = service {
                return service.finish(run, dir);
            }
            let start = Instant::now();
            let mut disk = File::open(&source)?;
            disk.sync_all()?;
            ensure!(disk.metadata()?.len() == 64 << 20, "wrong disk size");
            let hash = sha256_file(&source)?;
            let mut copy = File::create_new(&stage)?;
            ensure!(
                std::io::copy(&mut disk, &mut copy)? == 64 << 20,
                "short disk"
            );
            let valid = || -> Result<bool> {
                copy.sync_all()?;
                Ok(sha256_file(&stage)? == hash)
            };
            copy.write_all_at(&[0xff], 1 << 20)?;
            ensure!(!valid()? && !dest.try_exists()?, "corrupt disk admitted");
            copy.write_all_at(&id.as_bytes()[..1], 1 << 20)?;
            ensure!(valid()?, "copy mismatch");
            Ok((hash, start.elapsed().as_millis()))
        })?;
        let guest = export();
        let (hash, disk_ms) = worker
            .join()
            .map_err(|_| anyhow::anyhow!("disk worker panicked"))??;
        Ok((guest?, hash, disk_ms))
    })?;
    fs::rename(stage, dest)?;
    if dir.join("replica").is_dir() {
        File::open(dir.join("replica"))?.sync_all()?;
    }
    File::open(dir)?.sync_all()?;
    Ok((guest, hash, disk_ms))
}

#[test]
fn frozen_copy_never_publishes_half_a_cut() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let file = File::create_new(dir.join("source.raw"))?;
    file.write_all_at(b"x", 1 << 20)?;
    let short = frozen_copy(dir, "x", None, || Ok(())).unwrap_err();
    assert!(short.to_string().contains("wrong disk size"));
    assert!(!dir.join("target.raw").exists());
    file.set_len(64 << 20)?;
    let lost = frozen_copy::<()>(dir, "x", None, || anyhow::bail!("export lost")).unwrap_err();
    assert!(lost.to_string().contains("export lost"));
    assert!(!dir.join("target.raw").exists());
    assert_eq!(
        sha256_file(&dir.join("copy.partial"))?,
        sha256_file(&dir.join("source.raw"))?
    );
    Ok(())
}

#[derive(Clone, Copy)]
enum ColdLoss {
    Recover,
    Damage,
    Retire,
    RetireDamage,
    Cancel,
    CancelDamage,
}

#[derive(Clone, Copy)]
pub(super) enum SourceBlock {
    Default,
    Busy,
    Live100,
    LiveRefill,
    LiveSplit35,
    LiveShare45,
    LiveVcpu50,
    Live250,
    Live50,
}

impl SourceBlock {
    pub(super) fn build(self) -> &'static str {
        match self {
            Self::Default => "GUEST_SOURCE_BLOCK_TEST=0",
            Self::Busy | Self::Live100 => "GUEST_SOURCE_BLOCK_TEST=1",
            Self::LiveRefill => "GUEST_SOURCE_BLOCK_TEST=refill",
            Self::LiveSplit35 => "GUEST_SOURCE_BLOCK_TEST=split35",
            Self::LiveShare45 => "GUEST_SOURCE_BLOCK_TEST=share45",
            Self::LiveVcpu50 => "GUEST_SOURCE_BLOCK_TEST=vcpu50",
            Self::Live250 => "GUEST_SOURCE_BLOCK_TEST=250",
            Self::Live50 => "GUEST_SOURCE_BLOCK_TEST=50",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Busy => "block",
            Self::Live100 => "live-100",
            Self::LiveRefill => "live-100-refill",
            Self::LiveSplit35 => "live-100-split35",
            Self::LiveShare45 => "live-100-share45",
            Self::LiveVcpu50 => "live-100-vcpu50",
            Self::Live250 => "live-250",
            Self::Live50 => "live-50",
        }
    }
}

pub(in super::super) fn source_services<'a>(
    serial: &'a str,
    profile: &str,
) -> Result<Vec<&'a str>> {
    let share = match profile {
        "default" => None,
        "block" | "live-100" | "live-100-refill" | "live-100-share45" | "live-100-split35"
        | "live-100-vcpu50" => Some("1000/100000"),
        "live-250" => Some("2500/250000"),
        "live-50" => Some("500/50000"),
        _ => bail!("unknown source period"),
    };
    let split = profile == "live-100-split35";
    let mut monitor = serial
        .lines()
        .filter(|s| s.starts_with("[rt] export monitor"));
    ensure!(
        monitor.next() == split.then_some("[rt] export monitor 15000/100000")
            && monitor.next().is_none(),
        "unexpected source monitor reservation"
    );
    let expected = match profile {
        "live-100-share45" => {
            Some("[rt] export guest extra refills 56 45000/100000 secondary 5000/100000")
        }
        "live-100-split35" => Some("[rt] export guest extra refills 56 35000/100000"),
        "live-100-vcpu50" => Some("[rt] export guest extra refills 56 12500/50000"),
        "live-100-refill" => Some("[rt] export guest extra refills 56 25000/100000"),
        _ => None,
    };
    let mut markers = serial
        .lines()
        .filter(|s| s.starts_with("[rt] export guest extra refills"));
    ensure!(
        markers.next() == expected && markers.next().is_none(),
        "unexpected source guest refill profile"
    );
    let mut bound = Vec::new();
    for line in serial
        .lines()
        .filter_map(|s| s.strip_prefix("[rt] source "))
    {
        let (actual, name) = line.split_once(' ').context("malformed source binding")?;
        ensure!(Some(actual) == share, "wrong source block reservation");
        bound.push(name);
    }
    bound.sort_unstable();
    let group = if share.is_some() { "block" } else { "default" };
    ensure!(
        bound == import::receiver_services(group)?,
        "unexpected source bindings {bound:?}"
    );
    Ok(bound)
}

pub(super) struct CopyPlan {
    cold_loss: Option<ColdLoss>,
    limit_fault: bool,
    grant_loss: bool,
    grant_rewrite: bool,
    loss_fault: bool,
    pub reserved_receiver: bool,
    pub stream: bool,
    stop_read: bool,
    allow_rebuild: bool,
    allow_witness: bool,
    seed_stage: Option<import::SeedStage>,
    pub source_block: SourceBlock,
    cut: fp::CutPlan,
    online_v7: bool,
    pub(super) retain_online: bool,
    reject_seed: bool,
    refresh_limit: usize,
    convergence: Option<usize>,
}

// Admit the request once. Invalid options must not start a board,
// open a volume, or reserve a quorum slot.
pub(super) fn copy_plan(suite: Suite, run_writer: bool, custody: bool) -> Result<CopyPlan> {
    let precopy_mode = std::env::var_os("AOS_FP_PRECOPY");
    let online_v7 = precopy_mode.is_some();
    let keep = std::env::var_os("AOS_KEEP_CHECKPOINT");
    let fault = std::env::var_os("AOS_LIVE_FAULT");
    let cold_loss = match fault.as_deref().and_then(|v| v.to_str()) {
        Some("cold") => Some(ColdLoss::Recover),
        Some("cold-damage") => Some(ColdLoss::Damage),
        Some("grant-cold") => Some(ColdLoss::Retire),
        Some("grant-damage") => Some(ColdLoss::RetireDamage),
        Some("intent-cold") => Some(ColdLoss::Cancel),
        Some("intent-damage") => Some(ColdLoss::CancelDamage),
        _ => None,
    };
    let grant_rewrite = fault.as_deref() == Some(std::ffi::OsStr::new("grant-rewrite"));
    let grant_loss = fault.as_deref() == Some(std::ffi::OsStr::new("grant-loss"))
        || grant_rewrite
        || matches!(cold_loss, Some(ColdLoss::Retire | ColdLoss::RetireDamage));
    if let Some(v) = &fault {
        ensure!(
            guest_clock::live()
                && (v == "limit"
                    || v == "loss"
                    || ((cold_loss.is_some() || grant_loss)
                        && cfg!(target_os = "linux")
                        && matches!(suite, Suite::CheckpointFpMove)
                        && std::env::var("AOS_RECEIVER_PERIOD").as_deref() == Ok("seven-net20")))
                && std::env::var("AOS_FP_TARGET_SCAN").as_deref() == Ok("planned-parallel"),
            "invalid live fault"
        );
    }
    let limit_fault = fault.as_deref() == Some(std::ffi::OsStr::new("limit"));
    let loss_fault = fault.as_deref() == Some(std::ffi::OsStr::new("loss"))
        || matches!(cold_loss, Some(ColdLoss::Cancel | ColdLoss::CancelDamage));
    if std::env::var_os("AOS_LIVE_MIGRATION").is_some() {
        ensure!(
            guest_clock::live()
                && !custody
                && keep.is_none()
                && online_v7
                && job::direct_clock()
                && std::env::var("AOS_FP_JOB").as_deref() == Ok("background-plain")
                && matches!(
                    std::env::var("AOS_RECEIVER_PERIOD").as_deref(),
                    Ok("seven-refill"
                        | "seven-refill-10ms"
                        | "seven-guest40"
                        | "seven-io10"
                        | "seven-ring"
                        | "seven-path"
                        | "seven-net20"
                        | "seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36")
                )
                && std::env::var("AOS_RECEIVER_IPC").as_deref() == Ok("1")
                && std::env::var("AOS_FP_VERIFY").as_deref() == Ok("parallel")
                && matches!(
                    std::env::var("AOS_FP_TARGET_SCAN").as_deref(),
                    Ok("planned-parallel"
                        | "planned-parallel-damage"
                        | "repair"
                        | "repair-bad"
                        | "repair-repeat"
                        | "protected")
                )
                && [
                    "AOS_RECOVERY_TIMER",
                    "AOS_FP_CONVERGE_PAGES",
                    "AOS_FP_DIRTY"
                ]
                .iter()
                .all(|k| std::env::var_os(k).is_none()),
            "live migration requires the planned pages profile"
        );
    }
    if let Some(mode) = std::env::var_os("AOS_RECOVERY_IRQ") {
        ensure!(
            custody
                && online_v7
                && (mode == "spread"
                    || mode == "withhold"
                    || (mode == "eoi"
                        && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")))
                && std::env::var_os("AOS_FP_BACKOFF").is_none(),
            "IRQ retry requires supervised v7 precopy and spread, withhold or file-backed eoi"
        );
    }
    if let Some(mode) = std::env::var_os("AOS_RECOVERY_TIMER") {
        ensure!(
            custody
                && online_v7
                && (mode == "250us"
                    || (guest_clock::supervised() && std::env::var_os("AOS_FP_DIRTY").is_none()))
                && std::env::var("AOS_FP_GATEWAY").as_deref() == Ok("hold")
                && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file"),
            "timer load requires 250us, 250us-clock 250us-paced, 250us-pages, 250us-background or 250us-workers with supervised retained-flow precopy"
        );
    }
    let retain_online = online_v7 && keep.is_some();
    let storage = std::env::var("AOS_FP_STORAGE").ok();
    let stage = std::env::var("AOS_FP_STAGE");
    let allow_witness = matches!(stage.as_deref(), Ok("stop-witness" | "stop-sealed"));
    ensure!(
        cfg!(target_os = "linux") || stage.as_deref() != Ok("stop-sealed"),
        "stop-sealed requires Linux"
    );
    let allow_rebuild = allow_witness || stage.as_deref() == Ok("stop-reseed");
    let stop_read = allow_rebuild || stage.as_deref() == Ok("stop-read");
    ensure!(!stop_read || online_v7, "stop-read requires v7 pre-copy");
    let fence_stage = matches!(
        std::env::var("AOS_FP_STAGE").as_deref(),
        Ok("fence" | "fence-damage" | "stop-read" | "stop-reseed" | "stop-witness" | "stop-sealed")
    );
    let held_clock = storage.as_deref() == Some("busy") && job::direct_clock();
    let stream = match std::env::var_os("AOS_FP_WORKLOAD").as_deref() {
        None => false,
        Some(mode)
            if (mode == "stream" || (mode == "clock" && (storage.as_deref() == Some("transfer") || held_clock)))
                && (std::env::var_os("AOS_FP_STAGE").is_none() || (mode == "clock" && fence_stage))
                && !custody
                && !retain_online
                && precopy_mode.as_deref() == Some(std::ffi::OsStr::new("copy"))
                && matches!(
                    storage.as_deref(),
                    Some("transfer" | "busy" | "busy-cancel")
                )
                && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
                && [
                    "AOS_FP_DIRTY",
                    "AOS_FP_OBSERVE",
                    "AOS_FP_MAX_REFRESH_PAGES",
                    "AOS_FP_GATEWAY",
                ]
                .iter()
                .all(|key| std::env::var_os(key).is_none()) =>
        {
            mode == "stream"
        }
        _ => bail!("AOS_FP_WORKLOAD requires stream or clock (transfer or controlled busy trial) on an independent direct file pre-copy"),
    };
    if let Some(scan) = std::env::var_os("AOS_FP_TARGET_SCAN") {
        ensure!(
            job::direct_clock()
                && storage.as_deref() == Some("transfer")
                && scan.to_str().is_some_and(|v| matches!(v, "file" | "compare" | "damage" | "planned-parallel" | "planned-parallel-damage") || backing::protected(v) || backing::replace(v)),
            "AOS_FP_TARGET_SCAN expects file, compare, damage, planned-parallel, planned-parallel-damage, protected, repair, repair-bad, repair-repeat or Linux replace variants on a direct clock transfer"
        );
    }
    if let Some(dirty) = std::env::var_os("AOS_FP_DIRTY") {
        ensure!(
            dirty == "16m"
                && !custody
                && keep.is_none()
                && precopy_mode.as_deref() == Some(std::ffi::OsStr::new("copy"))
                && storage.as_deref() == Some("transfer")
                && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
                && matches!(
                    std::env::var("AOS_FP_MAX_REFRESH_PAGES").as_deref(),
                    Ok("2048" | "8192")
                ),
            "AOS_FP_DIRTY requires 16m on a direct file transfer with a 2048 or 8192 page cap"
        );
    }
    let mut seed_stage = None;
    let refresh_limit = precopy::refresh_limit(
        std::env::var_os("AOS_FP_MAX_REFRESH_PAGES").as_deref(),
        precopy_mode.as_deref() == Some(std::ffi::OsStr::new("copy"))
            && storage.as_deref() == Some("transfer"),
    )?;
    let refresh_limit = if guest_clock::pages() {
        ensure!(
            std::env::var_os("AOS_FP_MAX_REFRESH_PAGES").is_none(),
            "page timer fixes refresh budget"
        );
        if limit_fault {
            2048
        } else {
            8192
        }
    } else {
        refresh_limit
    };
    let convergence = precopy::convergence(
        std::env::var_os("AOS_FP_CONVERGE_PAGES").as_deref(),
        refresh_limit == 8192
            && !custody
            && !retain_online
            && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file"),
    )?;
    if let Some(mode) = precopy_mode.as_deref() {
        let allowed = match storage.as_deref() {
            Some("transfer") => mode == "copy" || mode == "reject",
            Some("busy" | "busy-cancel" | "mismatch" | "damaged") => mode == "copy",
            _ => false,
        };
        if let Some(source) = std::env::var_os("AOS_FP_SOURCE_RAM") {
            ensure!(
                cfg!(target_os = "linux")
                    && (source == "file"
                        || ((source == "compare" || source == "damage")
                            && mode == "copy"
                            && storage.as_deref() == Some("transfer")
                            && std::env::var_os("AOS_FP_MAX_REFRESH_PAGES").is_none())),
                "invalid v7 pre-copy source or incompatible corruption check"
            );
        }
        if retain_online || custody {
            ensure!(
                (if custody {
                    keep.is_none()
                } else {
                    keep.as_deref() == Some(std::ffi::OsStr::new("1"))
                }) && mode == "copy"
                    && (storage.as_deref() == Some("transfer")
                        || (custody
                            && storage.as_deref() == Some("busy-cancel")
                            && std::env::var("AOS_FP_RECOVER").as_deref() == Ok("dual-cancel")))
                    && std::env::var_os("AOS_FP_SOURCE_RAM").as_deref()
                        == Some(std::ffi::OsStr::new("file"))
                    && std::env::var_os("AOS_FP_MAX_REFRESH_PAGES").is_none(),
                "online sealing requires the ordinary direct file transfer"
            );
        }
        let conflicts = ["AOS_SUPERVISOR_PHASE", "AOS_FP_RECOVER"];
        if let Some(stage) = std::env::var_os("AOS_FP_STAGE") {
            ensure!(
                !custody
                    && !retain_online
                    && mode == "copy"
                    && matches!(storage.as_deref(), Some("busy" | "transfer"))
                    && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
                    && std::env::var_os("AOS_FP_MAX_REFRESH_PAGES").is_none(),
                "seed staging requires an independent direct file move"
            );
            seed_stage = Some(match stage.to_str() {
                Some("serial") => import::SeedStage::Serial,
                Some("parallel") => import::SeedStage::Parallel,
                Some("parallel-damage") => import::SeedStage::Damage,
                Some("fence") => import::SeedStage::Fence,
                Some("stop-read" | "stop-reseed" | "stop-witness" | "stop-sealed")
                    if storage.as_deref() == Some("transfer") || held_clock =>
                {
                    import::SeedStage::Fence
                }
                Some("fence-damage") => import::SeedStage::FenceDamage,
                _ => bail!("unknown seed staging mode"),
            });
        }
        ensure!(
            matches!(suite, Suite::CheckpointFpMove)
                && run_writer
                && allowed
                && (custody || conflicts.iter().all(|key| std::env::var_os(key).is_none())),
            "pre-copy requires an independent fenced v7 move or attached storage supervisor"
        );
    }
    let source_block = match std::env::var_os("AOS_FP_SOURCE_PERIOD").as_deref() {
        None => SourceBlock::Default,
        Some(x) if (x == "live-50" || x == "live-100" || x == "live-250" || x == "live-100-refill" || x=="live-100-share45" || x=="live-100-split35" || x=="live-100-vcpu50") && guest_clock::live()
            && online_v7 && !custody && storage.as_deref() == Some("transfer")
            && (std::env::var_os("AOS_REMOTE_LANES").is_some()
                || (x == "live-100"
                    && matches!(std::env::var("AOS_RECEIVER_PERIOD").as_deref(), Ok("seven-net20-guest36" | "seven-net20-guest56" | "seven-net20-guest56-blk2" | "seven-net20-guest36-blk50" | "seven-net10-guest36"))
                    && std::env::var("AOS_FP_TARGET_SCAN").as_deref() == Ok("planned-parallel")
                    && std::env::var_os("AOS_LIVE_FAULT").is_none()))
            && std::env::var("AOS_RESERVED_EVENTS").as_deref() == Ok("1")
            && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
            && std::env::var("AOS_FP_BACKOFF").as_deref() == Ok("drain")
            && matches!(std::env::var("AOS_RECEIVER_PERIOD").as_deref(), Ok("seven-net20" | "seven-net20-guest36" | "seven-net20-guest56" | "seven-net20-guest56-blk2" | "seven-net20-guest36-blk50" | "seven-net10-guest36"))
            && std::env::var("AOS_RECEIVER_IPC").as_deref() == Ok("1") => {
                if x == "live-100-refill" { SourceBlock::LiveRefill }
                else if x=="live-100-share45" {SourceBlock::LiveShare45}
                else if x=="live-100-split35" {SourceBlock::LiveSplit35}
                else if x=="live-100-vcpu50" {SourceBlock::LiveVcpu50}
                else if x=="live-50" {SourceBlock::Live50}
                else if x == "live-100" { SourceBlock::Live100 } else { SourceBlock::Live250 }
        },
        Some(x) if x == "block" && online_v7 && !custody
            && matches!(storage.as_deref(), Some("busy" | "busy-cancel"))
            && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
            && std::env::var_os("AOS_FP_BACKOFF").is_none()
            && std::env::var("AOS_RECEIVER_PERIOD").as_deref() == Ok("seven")
            && std::env::var("AOS_RECEIVER_IPC").as_deref() == Ok("1") => SourceBlock::Busy,
        _ => bail!("AOS_FP_SOURCE_PERIOD requires block on the busy trial or a live-50/live-100/live-250/live-100-refill/live-100-share45/live-100-split35/live-100-vcpu50 reserved drain transfer"),
    };
    if let Some(flag) = std::env::var_os("AOS_LIVE_HOLD") {
        ensure!(
            flag == "1"
                && matches!(
                    source_block,
                    SourceBlock::Live100
                        | SourceBlock::Live250
                        | SourceBlock::Live50
                        | SourceBlock::LiveRefill
                        | SourceBlock::LiveShare45
                        | SourceBlock::LiveSplit35
                        | SourceBlock::LiveVcpu50
                ),
            "AOS_LIVE_HOLD=1 requires a live source block period"
        );
    }
    Ok(CopyPlan {
        cold_loss,
        limit_fault,
        grant_loss,
        grant_rewrite,
        loss_fault,
        reserved_receiver: std::env::var("AOS_FP_TARGET_SCAN").is_ok_and(|v| backing::reserved(&v)),
        stream,
        stop_read,
        allow_rebuild,
        allow_witness,
        convergence,
        seed_stage,
        source_block,
        cut: fp::CutPlan::read(
            matches!(suite, Suite::CheckpointFpSpare | Suite::CheckpointFpExhaust),
            online_v7 && !custody && matches!(storage.as_deref(), Some("busy" | "busy-cancel")),
            matches!(seed_stage, Some(import::SeedStage::Fence))
                && (storage.as_deref() == Some("transfer") || held_clock),
        )?,
        online_v7,
        retain_online,
        reject_seed: precopy_mode.as_deref() == Some(std::ffi::OsStr::new("reject")),
        refresh_limit,
    })
}

pub(super) fn test(
    run: &Run,
    (suite, run_writer, plan): (Suite, bool, CopyPlan),
    (mut src, mut cc): (Node, CcClient),
    profile: &HostProfilePlan,
    id: &str,
    mut peer: UnixStream,
    mut cluster: Option<quorum::Cluster>,
) -> Result<Value> {
    if let Some(store) = &mut cluster {
        ensure!(src.capacity()? == 2048, "source reservation mismatch");
        store.reserve(run)?;
    }
    let scratch = src
        .cc
        .parent()
        .context("missing private socket directory")?
        .to_owned();
    let dir = scratch.as_path();
    let source = dir.join("source.raw");
    let dest = dir.join("target.raw");
    let preboot = matches!(
        suite,
        Suite::CheckpointWarm
            | Suite::CheckpointWarmLoss
            | Suite::CheckpointDiskAfterCommit
            | Suite::CheckpointDiskPrecopy
            | Suite::CheckpointReplica
            | Suite::CheckpointReplicaLost
            | Suite::CheckpointRamPrecopy
            | Suite::CheckpointFpGuest
            | Suite::CheckpointFpReject
            | Suite::CheckpointFpAbort
            | Suite::CheckpointFpStock
            | Suite::CheckpointFpMismatch
            | Suite::CheckpointFpMove
            | Suite::CheckpointFpPair
            | Suite::CheckpointFpFault
            | Suite::CheckpointFpSpare
            | Suite::CheckpointFpExhaust
            | Suite::CheckpointRamReject
            | Suite::CheckpointRamLate
            | Suite::CheckpointReplicaSlow
            | Suite::CheckpointReplicaCut
            | Suite::CheckpointDiskBudget
            | Suite::CheckpointDiskRecovery
            | Suite::CheckpointDiskUncertain
            | Suite::CheckpointWarmAbort
            | Suite::CheckpointWarmRetry
            | Suite::CheckpointWarmWritesSpare
            | Suite::CheckpointSpareCorrupt
            | Suite::CheckpointSpareDisk
            | Suite::CheckpointRamLoss
            | Suite::CheckpointWarmWritesRecovery
            | Suite::CheckpointClaimTimeout
            | Suite::CheckpointReadbackOutage
            | Suite::CheckpointControllerRestart
            | Suite::CheckpointControllerLoss
    );
    let extra_slot = matches!(
        suite,
        Suite::CheckpointWarmWritesSpare
            | Suite::CheckpointSpareCorrupt
            | Suite::CheckpointSpareDisk
    );
    let fp_retry = matches!(suite, Suite::CheckpointFpSpare | Suite::CheckpointFpExhaust);
    let sealed = cluster
        .as_ref()
        .is_some_and(quorum::Cluster::sealed_barrier);
    let reload = sealed
        || match std::env::var_os("AOS_FP_RELOAD").as_deref() {
            None => false,
            Some(value) if value == "1" && matches!(suite, Suite::CheckpointFpExhaust) => true,
            _ => bail!("AOS_FP_RELOAD=1 requires checkpoint-fp-exhaust"),
        };
    let CopyPlan {
        cold_loss,
        limit_fault,
        grant_loss,
        grant_rewrite,
        loss_fault,
        reserved_receiver,
        stream,
        stop_read,
        allow_rebuild,
        allow_witness,
        convergence,
        mut seed_stage,
        source_block,
        cut: plan,
        online_v7,
        retain_online,
        reject_seed,
        refresh_limit,
    } = plan;
    let measure_move =
        matches!(suite, Suite::CheckpointFpMove) && std::env::var_os("AOS_FP_STORAGE").is_some();
    let stage_option = measure_move && std::env::var_os("AOS_FP_STAGE").is_some();
    let parallel_verify = match std::env::var_os("AOS_FP_VERIFY").as_deref() {
        None => fp_retry,
        Some(mode) if (fp_retry || measure_move) && mode == "serial" => false,
        Some(mode) if (fp_retry || measure_move) && mode == "parallel" => true,
        _ => {
            bail!("AOS_FP_VERIFY expects serial or parallel for FP spare or fenced move scenarios")
        }
    };
    let concurrent = match std::env::var_os("AOS_FP_STAGE").as_deref() {
        _ if seed_stage.is_some() => false,
        None => fp_retry,
        Some(mode) if (fp_retry || measure_move) && mode == "serial" => false,
        Some(mode) if (fp_retry || measure_move) && mode == "parallel" => true,
        _ => bail!("AOS_FP_STAGE expects serial or parallel for FP spare or fenced move scenarios"),
    };
    let retry = extra_slot || matches!(suite, Suite::CheckpointWarmRetry);
    let corrupt = matches!(suite, Suite::CheckpointSpareCorrupt);
    let disk_fault = matches!(suite, Suite::CheckpointSpareDisk);
    let mut spare = None;
    let mut standby = None;
    let coordinated = preboot
        || matches!(
            suite,
            Suite::CheckpointExecuteQuorum | Suite::CheckpointExecuteLoss
        );
    let prepared = if coordinated || matches!(suite, Suite::CheckpointExecute) {
        if online_v7 {
            let serial = fs::read_to_string(run.dir.join("source.serial"))?;
            let period = source_block.label();
            let bound = source_services(&serial, period)?;
            let mut event = json!({"source_period":period,"source_services":bound});
            if matches!(
                source_block,
                SourceBlock::LiveRefill
                    | SourceBlock::LiveShare45
                    | SourceBlock::LiveSplit35
                    | SourceBlock::LiveVcpu50
            ) {
                event["source_schedule"] = import::inspect_source(run, period)?;
            }
            run.event(event)?;
        }
        ensure!(
            fs::read_to_string(run.dir.join("source.serial"))?.contains("guest->serial_virt"),
            "execution requires active hvc0"
        );
        if cluster.as_ref().is_some_and(|s| s.save_cold_boot()) {
            let boot = RecoveryBoot::save(&run.root, dir)?;
            run.event(json!({"recovery_boot":boot.hashes}))?;
            serde_json::to_writer(File::create_new(run.dir.join("boot.json"))?, &boot.hashes)?;
        }
        let recovery = (cold_loss.is_some()
            || matches!(
                suite,
                Suite::CheckpointWarmWritesRecovery
                    | Suite::CheckpointDiskRecovery
                    | Suite::CheckpointDiskUncertain
            ))
        .then(|| RecoveryBoot::save(&run.root, dir))
        .transpose()?;
        if let Some(boot) = &recovery {
            run.event(json!({"recovery_boot":boot.hashes}))?;
        }
        let abi = if matches!(suite, Suite::CheckpointFpMismatch) {
            6
        } else {
            fp::version(suite)
        };
        if guest_clock::live() {
            run.event(json!({"phase":"live-prepare","instance":id}))?;
        }
        let image = if cluster
            .as_ref()
            .is_some_and(quorum::Cluster::observer_build)
        {
            ensure!(abi == 7, "unexpected prebuilt ABI");
            sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))?
        } else {
            import::build_receiver(run, true, abi)?
        };
        if preboot {
            // The fenced source provider owns a file called first.
            let first = dir.join(if reserved_receiver {
                "primary-vm"
            } else {
                "first"
            });
            if retry || fp_retry || reserved_receiver {
                fs::create_dir(&first)?;
            }
            if extra_slot || fp_retry || reserved_receiver {
                cluster
                    .as_ref()
                    .context("missing quorum")?
                    .require_spare()?;
                // Each QEMU keeps its own serial stream, QMP, RAM, NIC and raw
                // volume. Only the final receiver uses the main target logs.
                let primary = Run {
                    dir: run.dir.join("primary"),
                    root: run.root.clone(),
                    start: run.start,
                };
                fs::create_dir(&primary.dir)?;
                let mut a = warm::Standby::prepare(&primary, &first)?;
                let mut b = warm::Standby::prepare(run, dir)?;
                a.check_ready()?;
                b.check_ready()?;
                ensure!(src.status()? == "running", "source stopped during preboot");
                #[cfg(target_os = "linux")]
                if reserved_receiver {
                    let providers = [&a, &b]
                        .map(|board| board.node.destination.as_ref().map(|d| d.provider_pid()));
                    ensure!(
                        providers[0].is_some()
                            && providers[1].is_some()
                            && providers[0] != providers[1]
                            && import::file_id(&a.mem)? != import::file_id(&b.mem)?
                            && import::file_id(&a.volume)? != import::file_id(&b.volume)?
                            && a.node.vm.0.id() != b.node.vm.0.id(),
                        "shared spare resources"
                    );
                    run.event(json!({"phase":"reserved-pair","instance":id,"slot":3,
                        "primary":a.node.vm.0.id(),"spare":b.node.vm.0.id(),"providers":providers}))?;
                }
                run.event(json!({"phase":"both-paused","primary_pid":a.node.vm.0.id(),
                    "spare_pid":b.node.vm.0.id(),"primary_ms":a.elapsed_ms,
                    "spare_ms":b.elapsed_ms,"source_running":true,"switch_connected":false}))?;
                standby = Some(a);
                spare = Some(b);
            } else {
                standby = Some(warm::Standby::prepare(
                    run,
                    if retry { &first } else { dir },
                )?);
            }
        }
        let working = src.challenge(
            &mut cc,
            profile,
            &format!(
                "p={id}; for i in 1 2 3 4 5 6 7 8; do p=$p$p; done; \
                      i=0; while test $i -lt 64; do printf %s $p; i=$((i+1)); done >/tmp/pages; \
                      sha256sum /tmp/pages && printf 'ram-%s\\n' prepared"
            ),
            "ram-prepared",
        )?;
        fs::write(run.dir.join("pages.console"), &working)?;
        ensure!(
            working.contains(&format!(
                "{:x}",
                Sha256::digest(id.repeat(16384).as_bytes())
            )),
            "source memory workload mismatch"
        );
        Some((image, recovery))
    } else {
        None
    };
    let before = src.challenge(
        &mut cc,
        profile,
        &format!(
            "while ! test -s /tmp/data; do sleep 1; done; \
        token={id}; echo $token >/tmp/w; cat /proc/partitions; \
        echo $token | dd of=/dev/vda bs=512 seek=2048 && sync && \
        printf 'before-%s %s %s END-%s\\n' $token $$ $(cut -d' ' -f1 /proc/uptime) ready"
        ),
        "END-ready",
    )?;
    fs::write(run.dir.join("before.console"), &before)?;
    let (pid, t) = witness(&before, &format!("before-{id}"))?;
    let limited = matches!(suite, Suite::CheckpointDiskBudget);
    let slow = matches!(suite, Suite::CheckpointReplicaSlow);
    let disconnected = matches!(suite, Suite::CheckpointReplicaCut);
    let reject = matches!(suite, Suite::CheckpointRamReject) || reject_seed;
    let online_ram = online_v7
        || reject
        || matches!(
            suite,
            Suite::CheckpointRamPrecopy | Suite::CheckpointRamLate
        );
    let replicated = online_ram
        || slow
        || disconnected
        || matches!(
            suite,
            Suite::CheckpointReplica | Suite::CheckpointReplicaLost
        );
    if guest_clock::live() {
        ensure!(
            src.status()? == "running",
            "source stopped before live copy"
        );
        run.event(json!({"phase":"live-start","instance":id}))?;
    }
    let mut service = if replicated {
        let mut receiver =
            Replica::start(run, id, dir, matches!(suite, Suite::CheckpointReplicaLost))?;
        ensure!(
            receiver.update(run, &File::open(&source)?, Update::Online)? == 1,
            "missing disk marker"
        );
        Some(receiver)
    } else {
        None
    };
    let online = if limited || matches!(suite, Suite::CheckpointDiskPrecopy) {
        let input = File::open(&source)?;
        let receiver = standby.as_mut().context("missing standby")?;
        ensure!(
            src.status()? == "running"
                && receiver.online(run, &input, 64 << 20)?
                && writes::records(&receiver.volume, id)? == 0,
            "invalid online seed"
        );
        Some(input)
    } else {
        None
    };
    let watch = run_writer
        .then(|| writes::Observer::start(&source, id, 0))
        .transpose()?;
    let writer = if run_writer {
        Some(writes::start(run, &mut src, &mut cc, profile)?)
    } else {
        None
    };
    if let Some(input) = online {
        let receiver = standby.as_mut().context("missing standby")?;
        let complete = receiver.online(run, &input, if limited { 512 } else { 1 << 20 })?;
        let copied = writes::records(&receiver.volume, id)?;
        ensure!(
            complete != limited && (if limited { copied == 1 } else { copied >= 3 }),
            "unexpected online record count"
        );
        let before = writes::records(&input, id)?;
        let start = Instant::now();
        while writes::records(&input, id)? <= before {
            ensure!(
                start.elapsed() < Duration::from_secs(12),
                "source stopped writing"
            );
            sleep(Duration::from_millis(25));
        }
        ensure!(
            src.status()? == "running",
            "source stopped during online pass"
        );
        run.event(json!({"phase":"disk-online-progress","copied_records":copied,"source_before":before,"source_after":writes::records(&input,id)?}))?;
    }
    // Split setup across the two existing 20 s replica idle windows.
    // Keep the first pass before writer startup and the seal after revocation.
    let split_setup = matches!(
        source_block,
        SourceBlock::LiveRefill | SourceBlock::LiveVcpu50
    );
    if let Some(receiver) = &mut service {
        let input = File::open(&source)?;
        if slow {
            for round in 1..=3 {
                let before = writes::records(&input, id)?;
                let at = Instant::now();
                let sent = receiver.update(run, &input, Update::Slow)?;
                let after = writes::records(&input, id)?;
                ensure!(
                    after > before + sent && src.status()? == "running",
                    "dirty rate did not exceed delivery"
                );
                run.event(json!({"phase":"replica-lag","round":round,"elapsed_us":at.elapsed().as_micros(),
                    "new_bytes":(after-before)*512,"delivered_bytes":sent*512}))?;
            }
        } else if disconnected {
            receiver.update(run, &input, Update::Cut)?;
        } else if !split_setup {
            online_writes(run, receiver, &input, id)?;
        }
    }
    if fp_retry || reserved_receiver {
        ensure!(
            fp::compatible(
                run,
                dir,
                &mut src,
                spare.as_mut().context("missing FP spare")?,
                7
            )?,
            "incompatible FP spare"
        );
    }
    let mismatch = if fp::el0(suite) {
        !fp::compatible(
            run,
            dir,
            &mut src,
            standby.as_mut().context("missing EL0 standby")?,
            fp::version(suite),
        )?
    } else {
        false
    };
    ensure!(
        !(fp_retry || online_v7) || !mismatch,
        "incompatible FP primary"
    );
    ensure!(
        !matches!(suite, Suite::CheckpointFpMismatch) || mismatch,
        "accepted incompatible ABI"
    );
    let relocated = matches!(suite, Suite::CheckpointFpAbort);
    let mut witnessed = false;
    let el0 = fp::el0(suite);
    let vectors = fp::enabled(suite) || el0;
    let mut cut_bank = None;
    let pairing = matches!(suite, Suite::CheckpointFpPair);
    let stock = if stream || (el0 && !fp::enabled(suite)) {
        Some(fp::stock(run, &mut src, &mut cc, profile, None)?)
    } else {
        None
    };
    let reader = if stream {
        Some(fp::open_stream(
            run,
            &mut src,
            &mut cc,
            profile,
            id,
            stock.context("no stock CPU task")?.0,
        )?)
    } else {
        None
    };
    if vectors {
        if stock.is_none() {
            fp::start(
                run,
                dir,
                &mut src,
                &mut cc,
                profile,
                id,
                relocated || el0,
                pairing,
                || {
                    if split_setup {
                        let receiver = service.as_mut().context("missing live replica")?;
                        online_writes(run, receiver, &File::open(&source)?, id)?;
                    }
                    Ok(())
                },
            )?;
        }
    }
    let pair = if pairing {
        Some(fp::pair_start(run, &mut src, &mut cc, profile)?)
    } else {
        None
    };
    // Exercise the same FP workload during the online passes and at
    // the final cut. No new guest setup after the refresh decision.
    let mut ram_outcome = precopy::Online::Ready;
    if online_ram {
        ram_outcome = precopy::online(
            run,
            dir,
            &mut src,
            &mut cc,
            standby.as_mut().context("no memory standby")?,
            id,
            reject,
            online_v7,
            refresh_limit,
            convergence,
        )?;
    }
    if let Some(policy) = plan.context {
        let mut event = json!({"phase":"context-backoff","limit":12,"paced":policy==fp::ContextWait::Paced,
                "split":policy==fp::ContextWait::Split,"drain":policy.polls()});
        if policy == fp::ContextWait::Drain11 {
            event["context_step_ms"] = json!(11);
        }
        if policy == fp::ContextWait::DeferredDrain {
            event["first_busy_wait_ms"] = json!(69);
        }
        run.event(event)?;
    }
    if limit_fault {
        ensure!(
            ram_outcome == precopy::Online::Limited,
            "expected refresh refusal"
        );
    }
    let ram_limited = ram_outcome != precopy::Online::Ready;
    if slow || disconnected || reject || ram_limited {
        service
            .take()
            .context("no replica")?
            .cancel(run, disconnected)?;
        ensure!(
            !dest.try_exists()? && src.status()? == "running",
            "partial transfer visible"
        );
    }
    let cancel = mismatch
        || ram_limited
        || limited
        || slow
        || disconnected
        || reject
        || matches!(suite, Suite::CheckpointWarmAbort);
    if !cancel {
        if let Some(store) = &cluster {
            store.barrier(run, quorum::supervisor::Phase::Running, dir)?;
        }
    }
    let start = Instant::now();
    let retain = !sealed
        && std::env::var_os("AOS_KEEP_CHECKPOINT").as_deref() == Some(std::ffi::OsStr::new("1"));
    let independent = matches!(suite, Suite::CheckpointImport) || prepared.is_some();
    let mut attempt = 0;
    let irq_policy = std::env::var("AOS_RECOVERY_IRQ").ok();
    let mut timer_generation = 0u64;
    let mut first_request = None;
    let mut refusals = fp::Refusals::default();
    let mut blocked = 0u64;
    let mut drain_error = None;
    #[cfg(target_os = "linux")]
    let hold = src
        .storage
        .as_mut()
        .map(|s| s.hold(run, dir))
        .transpose()?
        .unwrap_or(false);
    #[cfg(target_os = "linux")]
    let busy_cancel = src.storage.as_ref().is_some_and(|s| s.cancel_busy());
    #[cfg(not(target_os = "linux"))]
    let busy_cancel = false;
    let mut final_stop = None;
    let state = loop {
        if cancel {
            break None;
        }
        attempt += 1;
        let request = start.elapsed().as_micros();
        let state = suspend_guest_via_cc(&mut cc, 0)?;
        let suspended = start.elapsed().as_micros();
        ensure!(state == 5, "guest did not acknowledge SUSPENDED");
        if !independent && !retain && !vectors {
            break Some(state);
        }
        // The guest SC is detached. The source still owns the only disk.
        // Probe the published page before CC disconnect or any transfer.
        let page = control_address(run, "source")?;
        let probe = dir.join("preflight");
        src.monitor
            .call("pmemsave", json!({"val":page,"size":4096,"filename":probe}))?;
        let raw = fs::read(&probe)?;
        fs::remove_file(&probe)?;
        ensure!(raw.len() == 4096, "short source preflight");
        let w = |i: usize| u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
        ensure!(
            w(0) == 0x414f534558503031 && w(1) == fp::version(suite),
            "invalid source ABI"
        );
        if w(6) != 1 || w(511) != 0 {
            run.event(
                json!({"phase":"export-refusal","attempt":attempt,"reason":fp::refusal(w(511))}),
            )?;
        }
        let busy = fp::preflight(
            w(6),
            w(511),
            independent && vectors,
            matches!(suite, Suite::CheckpointFpMove) && independent && el0 && run_writer,
        )?;
        ensure!(w(400) == 2, "invalid source interrupt profile");
        #[cfg(target_os = "linux")]
        if hold && (attempt == 1 || busy_cancel) {
            ensure!(busy, "held write did not prevent capture");
        }
        #[cfg(target_os = "linux")]
        if hold && !busy_cancel && attempt == 1 {
            src.storage
                .as_ref()
                .context("lost source storage")?
                .release(run, dir)?;
        }
        let occupied = (401..405).filter(|i| w(*i) != 0).count();
        let rehearsal = (independent && !online_ram && attempt < plan.earliest)
            || irq_policy.as_deref() == Some("withhold");
        run.event(
            json!({"cut_attempt":attempt,"occupied_lrs":occupied,"rehearsal":rehearsal,
                         "elapsed_ms":start.elapsed().as_millis()}),
        )?;
        let in_loop = if busy {
            false
        } else if vectors {
            let timer_asserted = el0 && fp::timer_asserted(w(319), w(6))?;
            let live = if el0 {
                fp::eligible(&raw[263 * 8..])?
            } else {
                fp::live(&raw[263 * 8..], id)?
            };
            if relocated {
                ensure!(
                    w(6) == 11 && !live,
                    "unexpected acceptance of relocated program"
                );
                witnessed |= fp::live_at(&raw[263 * 8..], id, 0x420100)?;
            }
            let relocated_pc = el0 && fp::live_at(&raw[263 * 8..], id, 0x420100)?;
            run.event(json!({"phase":"fp-cut","pc":w(263),"mode":w(265)&31,"state":w(6),"eligible":live,"timer_asserted":timer_asserted,"relocated_probe":relocated_pc,"attempt":attempt,"occupied":occupied}))?;
            live
        } else {
            true
        };
        let eligible = occupied == 0 && in_loop && w(6) == 1;
        if online_v7 && el0 {
            // EXPORT_RETRY is published after export_interrupts. Never
            // interpret an invalid page as a current interrupt sample.
            let irqs = (!busy).then(|| {
                (401..405)
                    .filter_map(|i| w(i).checked_sub(1))
                    .collect::<Vec<_>>()
            });
            let begin = *first_request.get_or_insert(request);
            run.event(json!({"phase":"source-irq","attempt":attempt,
                "policy":irq_policy.as_deref().unwrap_or("fixed"),
                "console_coalesced":(!busy).then(||w(508)),"timer_hint":w(509),"publication":w(6),"irqs":irqs,"queued":(!busy).then(||w(405)),
                "request_us":request,"suspended_us":suspended,"span_us":suspended-begin,
                "accepted":eligible && !rehearsal,"withheld":eligible && rehearsal}))?;
        }
        if eligible && !rehearsal {
            if fp_retry || measure_move {
                final_stop = Some((request, suspended));
            }
            if independent && vectors {
                cut_bank = Some(fp::validate(run, &raw, id, "source-cut")?);
            }
            break Some(state);
        }

        let resume = start.elapsed().as_micros();
        ensure!(
            resume_guest_via_cc(&mut cc, 0)? == 4,
            "source resume failed"
        );
        let running = start.elapsed().as_micros();
        if busy {
            run.event(json!({"phase":"busy-source-resumed","attempt":attempt}))?;
            // The VMM advances the drain generation even on an unpolled refusal.
            blocked += 1;
        }
        let last = attempt >= if vectors { 12 } else { 4 };
        let mut drain = None;
        let delay = if last {
            0
        } else if irq_policy.as_deref() == Some("eoi") && w(6) == 11 {
            timer_generation += 1;
            let hint = src
                .source_ram
                .as_ref()
                .context("no timer source backing")
                .and_then(|(file, _)| {
                    ensure!(
                        w(509) == timer_generation * 2 - 1,
                        "invalid suspended timer generation"
                    );
                    fp::wait_for_timer(file, page, timer_generation, start)
                });
            match hint {
                Ok(sample) => run.event(json!({"phase":"timer-wait","attempt":attempt,
                    "running_us":running,"sample":sample}))?,
                Err(error) => {
                    drain_error = Some(error);
                    break None;
                }
            }
            0
        } else if busy && plan.context.is_some_and(|policy| policy.poll_busy(blocked)) {
            let sample = src
                .source_ram
                .as_ref()
                .context("no direct RAM for drain hint")
                .and_then(|(file, _)| fp::wait_for_drain(file, page, blocked, w(510), start));
            match sample {
                Ok(hint) => drain = Some(hint),
                Err(error) => {
                    drain_error = Some(error);
                    break None;
                }
            }
            0
        } else {
            if irq_policy.is_some() && !busy && occupied > 0 && w(511) == 11 {
                fp::irq_wait(attempt)
            } else {
                refusals.delay(&plan, attempt, busy, w(511))
            }
        };
        if fp_retry || measure_move {
            run.event(
                json!({"phase":"fp-retry","attempt":attempt,"eligible":eligible,
                "withheld":eligible && rehearsal,"earliest":plan.earliest,"short":plan.short,"busy":busy,"busy_only":plan.busy_only,
                "request_us":request,"suspended_us":suspended,"resume_us":resume,
                "running_us":running,"delay_ms":delay,"drain":drain}),
            )?;
        }
        if last {
            ensure!(vectors && independent, "no clean guest cut, source resumed");
            break None;
        }
        sleep(Duration::from_millis(delay));
    };
    let Some(state) = state else {
        // Exhaustion after a successful online refresh leaves a replica
        // waiting for the final frame. Refuse publication and reap it
        // before releasing the standby reservation.
        if let Some(replica) = service.take() {
            replica.cancel(run, false)?;
        }
        if vectors {
            ensure!(
                !dest.try_exists()?
                    && !dir.join("manifest.json").try_exists()?
                    && !run.dir.join("fence.json").try_exists()?
                    && src.status()? == "running",
                "ineligible cut escaped"
            );
            run.event(json!({"phase":"fp-source-resumed","attempts":attempt,"relocated_witness":witnessed}))?;
        }
        #[cfg(target_os = "linux")]
        if busy_cancel {
            ensure!(
                attempt == 12 || drain_error.is_some(),
                "incomplete busy refusal sequence"
            );
            src.storage
                .as_ref()
                .context("lost source storage")?
                .release(run, dir)?;
        }
        let mut receiver = standby.context("no standby")?;
        if vectors {
            receiver.check_ready()?;
        }
        receiver.node.crash()?;
        #[cfg(target_os = "linux")]
        if let Some(target) = receiver.node.destination.take() {
            target.stop(run)?;
        }
        if fp_retry || reserved_receiver {
            let mut second = spare.take().context("missing spare at cancellation")?;
            second.check_ready()?;
            second.node.crash()?;
            #[cfg(target_os = "linux")]
            if let Some(target) = second.node.destination.take() {
                target.stop(run)?;
            }
            ensure!(
                receiver.node.vm.0.try_wait()?.is_some() && second.node.vm.0.try_wait()?.is_some(),
                "receiver survived cancellation"
            );
            run.event(
                json!({"phase":"fp-cancel-reaped","primary":receiver.node.vm.0.id(),
                "spare":second.node.vm.0.id()}),
            )?;
        }
        let store = cluster.as_mut().context("no quorum")?;
        store.cancel_standby(run)?;
        if vectors {
            if stock.is_some() {
                fp::stock(run, &mut src, &mut cc, profile, stock)?;
                if let Some(reader) = reader {
                    fp::close_stream(run, &mut src, &mut cc, profile, id, reader, "source")?;
                }
            } else {
                if let Some(times) = pair {
                    fp::pair_finish(run, &mut src, &mut cc, profile, id, times)?;
                }
                fp::finish(run, &mut src, &mut cc, profile, id, false)?;
            }
        }
        let response = src.challenge(&mut cc,profile,
            "test \"$(cat /tmp/w)\" = \"$token\" && echo 3 >/proc/sys/vm/drop_caches && test \"$(dd if=/dev/vda bs=512 skip=2048 count=1 2>/dev/null | head -1)\" = \"$token\" && printf 'still-%s %s %s END-%s\\n' $token $$ $(cut -d' ' -f1 /proc/uptime) online",
            "END-online")?;
        fs::write(run.dir.join("still.console"), &response)?;
        let (same, later) = witness(&response, &format!("still-{id}"))?;
        ensure!(
            pid == same && later >= t && src.status()? == "running",
            "source lost after standby failure"
        );
        if let Some(pid) = writer {
            writes::stop(run, &mut src, &mut cc, profile, pid, &mut peer)?;
        }
        src.quit()?;
        let rows = if writer.is_some() {
            let count = writes::verify_source(dir, id)?;
            writes::times(run, count)?;
            Some(count)
        } else {
            None
        };
        #[cfg(target_os = "linux")]
        if let Some(storage) = src.storage.take() {
            let hash = sha256_file(&source)?;
            storage
                .freeze(run, dir, src.vm.0.id())?
                .finish(run, &source, &hash)?;
            run.event(json!({"phase":"cancelled-storage-revoked","after_source_exit":true}))?;
        }
        store.release_cancelled(run)?;
        if let Some(error) = drain_error {
            ensure!(later > t, "no source progress after invalid drain hint");
            run.event(json!({"phase":"drain-aborted","attempt":attempt,"source_records":rows,"uptime":[t,later]}))?;
            return Err(error
                .context("invalid drain observation, source checked and reservation cancelled"));
        }
        ensure!(
            !vectors
                || (later > t
                    && ((relocated && witnessed && attempt == 12)
                        || (busy_cancel && attempt == 12)
                        || (online_v7 && (reject || ram_limited) && attempt == 0)
                        || (fp_retry && plan.earliest == 13 && attempt == 12)
                        || (mismatch
                            && matches!(suite, Suite::CheckpointFpMismatch)
                            && attempt == 0))),
            "no eligible FP cut, source checked and reservation cancelled"
        );
        return Ok(
            json!({"scope":"standby cancelled before final suspension","source_survived":true,"fp_cancelled":vectors,"abi_mismatch":mismatch,"attempts":attempt,"disk_budget_exhausted":limited,
             "nonconvergent":slow || ram_outcome == precopy::Online::Nonconvergent,
             "ram_nonconvergent":ram_outcome == precopy::Online::Nonconvergent,
             "interrupted_frame":disconnected,"ram_rejected":reject,"refresh_limit_exceeded":ram_outcome == precopy::Online::Limited,
             "switch_connected":false,"pid":pid,"uptime":[t,later],"standby_ms":receiver.elapsed_ms,
             "writer":writer,"source_records":rows}),
        );
    };
    let check = |path: &Path, offset: u64| -> Result<()> {
        let mut buf = vec![0; id.len()];
        File::open(path)?.read_exact_at(&mut buf, offset)?;
        ensure!(buf == id.as_bytes(), "guest write missing at {offset}");
        Ok(())
    };
    let stop = || -> Result<_> {
        let serial = run.dir.join("source.serial");
        let resets = || -> Result<usize> {
            Ok(fs::read_to_string(&serial)?
                .matches("[cc_pd] VirtIO serial ready")
                .count())
        };
        let prior = resets()?;
        drop(cc);
        while resets()? == prior {
            ensure!(
                start.elapsed() < Duration::from_secs(10),
                "CC disconnect not processed"
            );
            sleep(Duration::from_millis(25));
        }
        src.monitor.call("stop", json!({}))?;
        ensure!(src.status()? == "paused", "not frozen");
        let last_write = watch.map(writes::Observer::finish).transpose()?;
        run.event(json!({"suspended_state":state,"handle":0}))?;
        check(&source, 1 << 20)?;
        #[cfg(target_os = "linux")]
        let frozen = src
            .storage
            .take()
            .map(|s| s.freeze(run, dir, src.vm.0.id()))
            .transpose()?;
        #[cfg(target_os = "linux")]
        if frozen.is_some() {
            volume::epoch::denied_write(run, &mut src, &source, "source-revoked")?;
        }
        #[cfg(not(target_os = "linux"))]
        let frozen = ();
        Ok((last_write, frozen))
    };
    let ((last_write, frozen), rebuilt) = if stop_read {
        precopy::during_stop(
            run,
            standby.as_mut().context("missing stop receiver")?,
            allow_rebuild,
            stop,
        )?
    } else {
        (stop()?, false)
    };
    let cut = Instant::now();
    let interrupt = matches!(suite, Suite::CheckpointRamLoss);
    let cut_result = frozen_copy(dir, id, service.map(|s| (run, s)), || {
        let mode = if online_ram {
            Snapshot::Delta(
                standby.as_mut().context("lost memory standby")?,
                allow_witness,
            )
        } else if interrupt {
            Snapshot::Interrupt
        } else {
            Snapshot::Source
        };
        let export = export_guest(run, dir, &mut src, id, mode)?;
        if let Some(bank) = &cut_bank {
            ensure!(
                export["fp_sha256"] == *bank,
                "bank changed after suspension"
            );
        }
        if vectors && !el0 {
            ensure!(
                fp::live(&fs::read(dir.join("cpu.bin"))?, id)?,
                "FP witness changed at export"
            );
        }
        if independent || retain {
            ensure!(export["occupied_lrs"] == 0, "occupied list at final cut");
        }
        run.event(json!({"guest_export_ms":cut.elapsed().as_millis()}))?;
        Ok(export)
    });
    if interrupt {
        use std::os::unix::process::ExitStatusExt;
        let error = cut_result.err().context("interrupted export succeeded")?;
        ensure!(
            error.to_string() == "source reaped during RAM dump"
                && src
                    .vm
                    .0
                    .try_wait()?
                    .is_some_and(|s| s.signal() == Some(libc::SIGKILL)),
            "unexpected loss: {error:#}"
        );
        let partial = fs::metadata(dir.join("ram.bin"))?.len();
        ensure!(
            (1..=SPAN).contains(&partial)
                && !dest.try_exists()?
                && !dir.join("manifest.json").try_exists()?
                && !run.dir.join("fence.json").try_exists()?,
            "partial cut published"
        );
        let hash = sha256_file(&source)?;
        ensure!(
            sha256_file(&dir.join("copy.partial"))? == hash,
            "private copy mismatch"
        );
        let rows = writes::verify_source(dir, id)?;
        let mut receiver = standby.context("no standby")?;
        receiver.check_ready()?;
        cluster
            .as_mut()
            .context("no quorum")?
            .reject_partial_cut(run)?;
        receiver.check_ready()?;
        receiver.node.quit()?;
        return Ok(
            json!({"instance":id,"source_reaped":true,"partial_ram_bytes":partial,
            "source_records":rows,"private_disk_sha256":hash,"owner":"reserved-1",
            "false_commit_denied":true,"activated":false,"switch_connected":false,"running_writers":0}),
        );
    }
    let (export, hash, disk_ms) = cut_result?;
    run.event(
        json!({"disk_sha256":hash,"corrupt_copy_rejected":!replicated,"replica":replicated,
                     "disk_stage_ms":disk_ms,"combined_ms":cut.elapsed().as_millis(),
                     "copy_and_export_ms":start.elapsed().as_millis()}),
    )?;
    if independent {
        let primary = dir.join("ram.bin");
        let replica = dir.join("ram.replica");
        if corrupt {
            let mut out = File::create_new(&replica)?;
            let mut src_ram = File::open(&primary)?.take((512 << 20) + 1);
            ensure!(
                std::io::copy(&mut src_ram, &mut out)? == 512 << 20,
                "wrong replica size"
            );
            out.sync_all()?;
            File::open(dir)?.sync_all()?;
            ensure!(
                sha256_file(&replica)? == export["ram_sha256"],
                "RAM replica verification failed"
            );
            run.event(json!({"phase":"replica-verified","before_source_exit":true}))?;
        }
        if export["source_witness"] == true {
            ensure!(allow_witness && rebuilt, "unexpected witness");
        } else {
            src.quit()?;
        }
        ensure!(src.vm.0.try_wait()?.is_some(), "live source");
        #[cfg(target_os = "linux")]
        let storage_mode = frozen.map(|s| s.finish(run, &source, &hash)).transpose()?;
        run.event(json!({"phase":"source-reaped","board_stream":false}))?;
        if coordinated {
            let digest = import::cut_id(
                id,
                &prepared.as_ref().context("no receiver")?.0,
                &export,
                &hash,
            );
            let mut fence = File::create_new(run.dir.join("fence.json"))?;
            serde_json::to_writer(
                &mut fence,
                &json!({"instance":id,"cut":digest,"source_reaped":true}),
            )?;
            fence.sync_all()?;
            File::open(&run.dir)?.sync_all()?;
            let store = cluster.as_mut().context("no quorum")?;
            let stage = |store: &mut quorum::Cluster| -> Result<()> {
                #[cfg(target_os = "linux")]
                if let Some(mode) = storage_mode {
                    store.stage_storage(run, &digest, &mode)?;
                } else {
                    store.stage_cut(run, &digest)?;
                }
                #[cfg(not(target_os = "linux"))]
                store.stage_cut(run, &digest)?;
                run.event(json!({"phase":"staged","cut":digest}))?;
                Ok(())
            };
            if matches!(
                seed_stage,
                Some(import::SeedStage::Fence | import::SeedStage::FenceDamage)
            ) {
                let damage = matches!(seed_stage, Some(import::SeedStage::FenceDamage));
                let receiver = standby.as_mut().context("missing fence receiver")?;
                let checked = import::read_during_fence(
                    run,
                    receiver,
                    &export["ram_sha256"],
                    &digest,
                    damage,
                    || stage(store),
                );
                if damage {
                    ensure!(
                        checked.is_err_and(|err| err.is::<import::RamMismatch>()),
                        "expected damaged RAM rejection"
                    );
                    store.require_staged(run)?;
                    run.event(json!({"phase":"fence-read-rejected","owner":"staged-1","paused":true,"running_writers":0,"switch_connected":false}))?;
                    bail!("damaged fence seed refused before disk and CPU import");
                }
                seed_stage = Some(checked?);
            } else {
                stage(store)?;
            }
            cluster.as_ref().context("no quorum")?.barrier(
                run,
                quorum::supervisor::Phase::Staged,
                dir,
            )?;
        }
        if retry {
            let mut failed = standby.take().context("missing first standby")?;
            failed.stage(run, &dest, &hash)?;
            if disk_fault {
                warm::damage(&failed.volume, &failed.path)?;
                let rejected =
                    warm::verify_disk(&mut failed.node, &failed.volume, &failed.path, &hash);
                ensure!(
                    rejected.is_err_and(|e| e.is::<warm::DiskMismatch>())
                        && failed.node.status()? == "paused",
                    "expected primary disk digest rejection while paused"
                );
                run.event(
                    json!({"phase":"primary-disk-rejected","pid":failed.node.vm.0.id(),
                    "offset":(64<<20)-1,"activated":false}),
                )?;
            }
            if corrupt {
                import::reject_primary(run, dir, &mut failed, &export["ram_sha256"])?;
            }
            warm::require_idle(&failed.port)?;
            failed.node.crash()?;
            ensure!(
                failed.node.vm.0.try_wait()?.is_some(),
                "primary still alive"
            );
            for path in [&source, &dest] {
                ensure!(
                    sha256_file(path)? == hash,
                    "disk changed during staged loss"
                );
            }
            ensure!(
                (sha256_file(&failed.path)? != hash) == disk_fault,
                "unexpected primary volume after fencing"
            );
            drop(failed);
            cluster.as_mut().context("no quorum")?.require_staged(run)?;
            if corrupt {
                ensure!(
                    sha256_file(&replica)? == export["ram_sha256"],
                    "staged RAM replica changed"
                );
                fs::rename(&replica, &primary)?;
                File::open(dir)?.sync_all()?;
                run.event(json!({"phase":"replica-selected","running_writers":0}))?;
            }
            run.event(json!({"phase":"staged-loss","running_writers":0,
                             "switch_connected":false,"elapsed_ms":start.elapsed().as_millis()}))?;
            standby = Some(if extra_slot {
                let ready = spare.take().context("missing admitted spare")?;
                run.event(json!({"phase":"reuse-spare","spare_pid":ready.node.vm.0.id()}))?;
                ready
            } else {
                for suffix in ["serial", "log"] {
                    fs::rename(
                        run.dir.join(format!("target.{suffix}")),
                        run.dir.join(format!("failed-target.{suffix}")),
                    )?;
                }
                warm::Standby::prepare(run, dir)?
            });
        }
        let mut live = prepared.map(|(image, recovery)| import::Live {
            replacement: None,
            reload: import::Reload::Disabled,
            final_stop,
            vectors,
            stock,
            reader,
            pair,
            version: fp::version(suite),
            damage_vectors: fp_retry
                || matches!(suite, Suite::CheckpointFpReject | Suite::CheckpointFpFault),
            fp_spare: spare.map(|node| (node, matches!(suite, Suite::CheckpointFpExhaust))),
            fp_stage: (fp_retry || (stage_option && seed_stage.is_none())).then_some(concurrent),
            seed_stage,
            parallel_verify,
            damage_seed: matches!(suite, Suite::CheckpointRamLate),
            held_since: None,
            application_receipt: measure_application(suite, run_writer),
            controller: match suite {
                Suite::CheckpointClaimTimeout => Some(quorum::Trial::ClaimTimeout),
                Suite::CheckpointReadbackOutage => Some(quorum::Trial::ReadbackOutage),
                Suite::CheckpointControllerRestart => Some(quorum::Trial::Restart),
                Suite::CheckpointControllerLoss | Suite::CheckpointDiskUncertain => {
                    Some(quorum::Trial::LostPermit)
                }
                _ => None,
            },
            recovery,
            disk_after_commit: matches!(
                suite,
                Suite::CheckpointDiskAfterCommit
                    | Suite::CheckpointDiskRecovery
                    | Suite::CheckpointDiskUncertain
            ),
            last_write,
            writer,
            image,
            cluster: cluster.as_mut(),
            admission: None,
            cold_loss,
            grant_loss,
            grant_rewrite,
            loss: loss_fault
                || matches!(
                    suite,
                    Suite::CheckpointExecuteLoss | Suite::CheckpointWarmLoss
                ),
            standby,
            peer,
            profile,
            pid,
            uptime: t,
            start,
        });
        // Reload can consume the last usable working copy. When explicitly
        // retaining it, publish an independent copy before any injection.
        // Neither a retained manifest nor a successful import grants ownership.
        let mut published = None;
        let retain_fp =
            retain && matches!(suite, Suite::CheckpointFpMove | Suite::CheckpointFpExhaust);
        let custody = live
            .as_ref()
            .and_then(|l| l.cluster.as_deref())
            .is_some_and(quorum::Cluster::storage_trial);
        let retained = if retain_fp || reload || custody {
            let image = &live.as_ref().context("missing FP receiver")?.image;
            let cut = import::cut_id(id, image, &export, &hash);
            let fence: Value = serde_json::from_reader(File::open(run.dir.join("fence.json"))?)?;
            ensure!(
                fence["instance"] == id && fence["cut"] == cut && fence["source_reaped"] == true,
                "retention fence mismatch"
            );
            let manifest = json!({"instance":id,"disk_sha256":hash,"guest":export,
                        "execution_image":image,"cut":cut});
            if retain_online {
                ensure!(
                    retain_fp && !custody && !reload,
                    "conflicting archive owner"
                );
                let start = Instant::now();
                let trial = live.as_mut().context("missing transfer")?;
                let standby = trial.standby.as_mut().context("missing direct receiver")?;
                let (private, pin) =
                    seal_checkpoint(&run.dir, dir, &source, &manifest, Some(standby))?;
                trial
                    .cluster
                    .as_mut()
                    .context("missing quorum")?
                    .check_fp_fence(run, &cut)?;
                published = Some(publish_sealed(run, private, pin.clone())?);
                run.event(
                    json!({"phase":"fp-retained","cut":cut,"manifest_sha256":pin,
                    "owner":"staged-1","running_writers":0,"receiver_frames":256,
                    "archive_us":start.elapsed().as_micros()}),
                )?;
            } else if custody {
                let begin = Instant::now();
                let trial = live.as_mut().context("missing supervised receiver")?;
                let receiver = if online_v7 {
                    Some(trial.standby.as_mut().context("missing pre-copy standby")?)
                } else {
                    None
                };
                let (private, pin) = seal_checkpoint(dir, dir, &source, &manifest, receiver)?;
                if online_v7 {
                    trial
                        .cluster
                        .as_mut()
                        .context("missing supervised quorum")?
                        .check_fp_fence(run, &cut)?;
                }
                fs::rename(private.path(), dir.join("sealed"))?;
                File::open(dir)?.sync_all()?;
                run.event(json!({"phase":"fp-sealed","cut":cut,"manifest_sha256":pin,
                    "direct_precopy":online_v7,"seal_us":begin.elapsed().as_micros()}))?;
            } else if reload {
                let (private, pin) = seal_checkpoint(dir, dir, &source, &manifest, None)?;
                run.event(json!({"phase":"fp-sealed","cut":cut,"manifest_sha256":pin,
                    "elapsed_ms":start.elapsed().as_millis()}))?;
                if sealed {
                    fs::rename(private.path(), dir.join("sealed"))?;
                    File::open(dir)?.sync_all()?;
                    live.as_ref()
                        .and_then(|l| l.cluster.as_ref())
                        .context("no quorum")?
                        .barrier(run, quorum::supervisor::Phase::Sealed, dir)?;
                    bail!("missed sealed barrier");
                }
                if retain_fp {
                    let sealed = private.path();
                    let saved =
                        publish_checkpoint(run, sealed, &sealed.join("disk.raw"), &manifest)?;
                    ensure!(saved == pin, "retention pin changed");
                    run.event(json!({"phase":"fp-retained","cut":cut,"manifest_sha256":saved,
                        "owner":"staged-1","running_writers":0,"elapsed_ms":start.elapsed().as_millis()}))?;
                    published = Some(saved);
                }
                live.as_mut().context("missing reload controller")?.reload =
                    import::Reload::Sealed(private, pin);
            }
            retain_fp.then_some(manifest)
        } else {
            None
        };
        let mut result = import_stopped(run, dir, id, export, &hash, live)?;
        if guest_clock::live() {
            if cold_loss.is_some() {
                ensure!(
                    matches!(
                        cold_loss,
                        Some(ColdLoss::Recover | ColdLoss::Retire | ColdLoss::Cancel)
                    ) && result["recovery"]["epoch"] == 3
                        && result["released"] == true
                        && result["activated"] != true,
                    "missing committed recovery"
                );
                if matches!(cold_loss, Some(ColdLoss::Cancel)) {
                    ensure!(
                        result["grant_revoked"] == true && result["dispatch_cancelled"] == true,
                        "missing cancelled dispatch"
                    );
                    result["live_fault"] = json!("intent-cold");
                } else if grant_loss {
                    ensure!(result["grant_revoked"] == true, "missing retired grant");
                    result["live_fault"] = json!("grant-cold");
                } else {
                    result["live_fault"] = json!("cold");
                }
            } else if grant_loss {
                ensure!(
                    result["grant_revoked"] == true
                        && result["committed_owner"] == "target-2"
                        && result["running_writers"] == 0
                        && result["activated"] != true,
                    "missing granted receiver loss"
                );
                if grant_rewrite {
                    ensure!(
                        result["rewrite_refused"] == true,
                        "missing rewritten grant refusal"
                    );
                    result["live_fault"] = json!("grant-rewrite");
                } else {
                    result["live_fault"] = json!("grant-loss");
                }
            } else if loss_fault {
                ensure!(
                    result["committed_owner"] == "target-2" && result["activated"] != true,
                    "missing receiver loss"
                );
                result["live_fault"] = json!("loss");
            } else {
                result["live_migration"] = json!("pages");
                result["initramfs_async"] = json!(false);
            }
        }
        if stop_read {
            result["stop_read"] = json!(true);
            if allow_rebuild {
                result["ram_rebuilt"] = json!(rebuilt);
                if allow_witness {
                    result["witness_used"] = json!(result["export"]["source_witness"] == true);
                    if std::env::var("AOS_FP_STAGE").as_deref() == Ok("stop-sealed") {
                        result["seal_required"] = json!(true);
                    }
                }
            }
        }
        if let Some(policy) = plan.context {
            result["context_attempts"] = json!(attempt);
            result["context_paced"] = json!(policy == fp::ContextWait::Paced);
            result["context_split"] = json!(policy == fp::ContextWait::Split);
            result["context_drain"] = json!(policy.polls());
            if policy == fp::ContextWait::DeferredDrain {
                result["first_busy_wait_ms"] = json!(69);
            }
            if policy == fp::ContextWait::Drain11 {
                result["context_step_ms"] = json!(11);
            }
        }
        if let Some(manifest) = retained {
            ensure!(result["cut"] == manifest["cut"], "transfer cut changed");
            result["manifest_sha256"] = json!(match published {
                Some(pin) => pin,
                None => publish_checkpoint(run, dir, &source, &manifest)?,
            });
        }
        if disk_fault {
            result["primary_disk_rejected"] = json!(true);
        }
        if corrupt {
            result["primary_ram_rejected"] = json!(true);
            result["replica_used"] = json!(true);
        }
        if retry {
            result["staged_receiver_replaced"] = json!(true);
            result["prebooted_spare"] = json!(extra_slot);
        }
        return Ok(result);
    }
    let mut dst = Node::start(run, dir, Boot::BoardStream, Some(&dest))?;
    ensure!(
        src.capacity()? == dst.capacity()?
            && src.monitor.call("query-version", json!({}))?
                == dst.monitor.call("query-version", json!({}))?,
        "incompatible receiver"
    );
    let timing = transfer(run, &mut src, &mut dst, dir, suite, cluster.as_mut())?;
    if matches!(suite, Suite::CheckpointLoss) {
        ensure!(
            src.vm.0.try_wait()?.is_some() && dst.vm.0.try_wait()?.is_some(),
            "a writer survived the post-commit crash"
        );
        ensure!(
            sha256_file(&source)? == hash && sha256_file(&dest)? == hash,
            "disk changed after the cut"
        );
        cluster
            .context("missing ownership store")?
            .require_fenced(run)?;
        return Ok(json!({"scope":"post-commit QEMU loss before activation",
            "instance":id,"disk_sha256":hash,"transfer":timing,
            "recorded_owner":"target-2","running_writers":0,"recovered":false}));
    }
    let (active, writable, frozen, owner) = if matches!(suite, Suite::CheckpointAbort) {
        (&mut src, &source, &dest, "source")
    } else {
        (&mut dst, &dest, &source, "target")
    };
    let body = id.repeat(1024);
    let second = &body.as_bytes()[body.len() / 2..];
    let idle = matches!(suite, Suite::CheckpointIdle);
    if !idle {
        peer.write_all(second)?;
    }
    run.event(json!({"waiting_for_cc":owner, "http_tail_withheld":idle}))?;
    // A new CC session may be retried before the first operation. Never
    // replay RESUME if its reply is lost.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut attempts = 0;
    let mut remote = loop {
        attempts += 1;
        let budget = deadline.saturating_duration_since(Instant::now());
        ensure!(!budget.is_zero(), "receiver handshake deadline");
        let interval = if idle && attempts == 1 { 1 } else { 4 };
        match connect_cc_client(
            &active.cc,
            budget.min(Duration::from_secs(interval)),
            &mut active.vm.0,
        ) {
            Ok(client) => break client,
            Err(e) => {
                run.event(json!({"cc_attempt":attempts,"error":format!("{e:#}"),"state":active.status()?}))?;
                if attempts == 1 {
                    for cmd in ["info registers", "info irq", "info chardev"] {
                        let info = active
                            .monitor
                            .call("human-monitor-command", json!({"command-line":cmd}))?;
                        fs::write(
                            run.dir.join(cmd.replace(' ', "-")),
                            info.as_str().unwrap_or_default(),
                        )?;
                    }
                    if idle {
                        // Connect only for the pulse. Holding an unread socket
                        // can block QEMU's per-byte serial output after resume.
                        let mut port = UnixStream::connect(dir.join("target.uart"))?;
                        port.set_write_timeout(Some(Duration::from_secs(1)))?;
                        port.write_all(&[0; 8])?;
                        port.shutdown(std::net::Shutdown::Write)?;
                        drop(port);
                        run.event(json!({"host_pl011_rx_bytes":8,"http_tail_withheld":true}))?;
                    }
                }
                if Instant::now() >= deadline {
                    return Err(e);
                }
            }
        }
    };
    run.event(json!({"cc_authenticated_attempt":attempts}))?;
    ensure!(
        resume_guest_via_cc(&mut remote, 0)? == 4,
        "guest did not acknowledge RUNNING"
    );
    let resume_ms = start.elapsed().as_millis();
    if vectors {
        fp::finish(
            run,
            active,
            &mut remote,
            profile,
            id,
            matches!(suite, Suite::CheckpointFpDamage),
        )?;
    }
    if idle {
        run.event(json!({"running_before_http_tail_ms":resume_ms}))?;
        peer.write_all(second)?;
    }
    let payload = active.challenge(&mut remote, profile,
        "while ! test -e /tmp/fetched; do sleep 1; done; sha256sum /tmp/data && printf 'transfer-%s\\n' done","transfer-done")?;
    fs::write(run.dir.join("payload.console"), &payload)?;
    ensure!(
        payload.contains(&format!("{:x}", Sha256::digest(body.as_bytes()))),
        "payload mismatch"
    );
    let after = active.challenge(
        &mut remote,
        profile,
        "echo 3 >/proc/sys/vm/drop_caches && test \"$(cat /tmp/w)\" = \"$token\" && \
        test \"$(dd if=/dev/vda bs=512 skip=2048 count=1 2>/dev/null | head -1)\" = \"$token\" && \
        echo $token | dd of=/dev/vda bs=512 seek=4096 && sync && \
        printf 'after-%s %s %s END-%s\\n' $token $$ $(cut -d' ' -f1 /proc/uptime) resumed",
        "END-resumed",
    )?;
    let observed = start.elapsed().as_millis();
    fs::write(run.dir.join("after.console"), &after)?;
    let (pid2, t2) = witness(&after, &format!("after-{id}"))?;
    ensure!(
        pid == pid2 && t2 >= t,
        "guest identity or clock discontinuity"
    );
    let lost_at = if matches!(suite, Suite::CheckpointRecovery) {
        drop(remote);
        let now = Instant::now();
        active.crash()?;
        Some(now)
    } else {
        active.quit()?;
        None
    };
    check(writable, 1 << 20)?;
    check(writable, 2 << 20)?;
    let expected = dir.join("expected.raw");
    fs::copy(frozen, &expected)?;
    File::options()
        .write(true)
        .open(&expected)?
        .write_all_at(format!("{id}\n").as_bytes(), 2 << 20)?;
    let written = sha256_file(&expected)?;
    ensure!(
        sha256_file(writable)? == written,
        "unexpected disk modifications"
    );
    ensure!(sha256_file(frozen)? == hash, "inactive disk mutated");
    if let Some(store) = &mut cluster {
        ensure!(
            src.vm.0.try_wait()?.is_some() && dst.vm.0.try_wait()?.is_some(),
            "refusing to release ownership with a live writer"
        );
        if let Some(lost_at) = lost_at {
            run.event(
                json!({"phase":"post-write-loss","running_writers":0,"previous_owner":"target-2"}),
            )?;
            let disks = RecoveryDisks {
                admission: Admission::Active(None),
                current: writable,
                stale: frozen,
                digest: &written,
                old: &hash,
            };
            let cold = recover(run, store, profile, id, disks, lost_at, None)?;
            return Ok(
                json!({"scope":"local cold boot after target loss","instance":id,
                "transfer":timing,"suspend_to_resume_ack_ms":resume_ms,"challenge_ms":observed,
                "recovery":cold,"volatile_state_preserved":false}),
            );
        }
        run.event(json!({"phase":"before-release","running_writers":0}))?;
        store.release(run)?;
    }
    if retain {
        publish_checkpoint(
            run,
            dir,
            frozen,
            &json!({"instance":id,"disk_sha256":hash,"guest":export}),
        )?;
    }
    Ok(
        json!({"scope":"QEMU board with private raw disk","instance":id,"export":export,"transfer":timing,"suspend_to_resume_ack_ms":resume_ms,"challenge_ms":observed,"uptime":[t,t2],"owner":owner,"source":sha256_file(&source)?,"target":sha256_file(&dest)?}),
    )
}

// Explicit opt-in only. Exclude the root's physical map, QMP control
// page and sockets. Never retain partial dumps after an ordinary error.
fn publish_checkpoint(run: &Run, dir: &Path, frozen: &Path, manifest: &Value) -> Result<String> {
    let (private, pin) = seal_checkpoint(&run.dir, dir, frozen, manifest, None)?;
    publish_sealed(run, private, pin)
}

fn publish_sealed(
    run: &Run,
    private: tempfile::TempDir,
    manifest_sha256: String,
) -> Result<String> {
    let published = run.dir.join("sensitive-checkpoint");
    ensure!(!published.try_exists()?, "checkpoint already published");
    fs::rename(private.path(), &published)?;
    File::open(&run.dir)?.sync_all()?;
    run.event(json!({"sensitive":published,"manifest_sha256":manifest_sha256}))?;
    Ok(manifest_sha256)
}

fn seal_checkpoint(
    parent: &Path,
    dir: &Path,
    frozen: &Path,
    manifest: &Value,
    standby: Option<&mut warm::Standby>,
) -> Result<(tempfile::TempDir, String)> {
    use std::os::unix::fs::PermissionsExt;
    let export = &manifest["guest"];
    let private = private_dir().prefix(".partial-").tempdir_in(parent)?;
    let mut components = vec![
        ("cpu.bin", "cpu_sha256"),
        ("devices.bin", "devices_sha256"),
        ("interrupts.bin", "interrupts_sha256"),
    ];
    if let Some(receiver) = standby {
        ensure!(
            import::offline_version(manifest)? == 7 && !dir.join("ram.bin").try_exists()?,
            "unexpected pre-copy archive source"
        );
        precopy::archive(
            receiver,
            &private.path().join("ram.bin"),
            manifest["instance"]
                .as_str()
                .context("missing archive instance")?,
            &export["ram_sha256"],
        )?;
    } else {
        components.push(("ram.bin", "ram_sha256"));
    }
    if import::offline_version(manifest)? == 7 {
        components.push(("fp.bin", "fp_sha256"));
    }
    for (file, field) in components {
        let dst = private.path().join(file);
        fs::copy(dir.join(file), &dst)?;
        ensure!(
            sha256_file(&dst)? == export[field],
            "retained dump mismatch"
        );
    }
    let disk = private.path().join("disk.raw");
    fs::copy(frozen, &disk)?;
    ensure!(
        sha256_file(&disk)? == manifest["disk_sha256"],
        "retained disk mismatch"
    );
    let bytes = serde_json::to_vec_pretty(manifest)?;
    let manifest_sha256 = format!("{:x}", Sha256::digest(&bytes));
    let path = private.path().join("manifest.json");
    fs::write(&path, bytes)?;
    ensure!(
        sha256_file(&path)? == manifest_sha256,
        "retained manifest mismatch"
    );
    for entry in fs::read_dir(private.path())? {
        let file = File::open(entry?.path())?;
        file.set_permissions(fs::Permissions::from_mode(0o600))?;
        file.sync_all()?;
    }
    File::open(private.path())?.sync_all()?;
    File::open(parent)?.sync_all()?;
    Ok((private, manifest_sha256))
}

#[test]
fn retained_copy_has_independent_bytes_and_a_single_publication() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let base = private_dir().tempdir()?;
    let dir = base.path();
    let run = Run {
        root: dir.to_owned(),
        dir: dir.join("evidence"),
        start: Instant::now(),
    };
    fs::create_dir(&run.dir)?;
    let mut guest = json!({"format":"arm64-le-v5"});
    for part in ["cpu", "devices", "interrupts", "ram"] {
        let path = dir.join(format!("{part}.bin"));
        fs::write(&path, part)?;
        guest[format!("{part}_sha256")] = json!(sha256_file(&path)?);
    }
    let disk = dir.join("disk.raw");
    fs::write(&disk, "original")?;
    let mut manifest = json!({"guest":guest,"disk_sha256":"incorrect"});
    assert!(publish_checkpoint(&run, dir, &disk, &manifest).is_err());
    assert_eq!(fs::read_dir(&run.dir)?.count(), 0);
    manifest["disk_sha256"] = json!(sha256_file(&disk)?);
    let pin = publish_checkpoint(&run, dir, &disk, &manifest)?;
    let saved = run.dir.join("sensitive-checkpoint");
    assert_eq!(pin, sha256_file(&saved.join("manifest.json"))?);
    assert_eq!(saved.metadata()?.permissions().mode() & 0o777, 0o700);
    for file in fs::read_dir(&saved)? {
        assert_eq!(file?.metadata()?.permissions().mode() & 0o777, 0o600);
    }
    fs::write(&disk, "later")?;
    manifest["disk_sha256"] = json!(sha256_file(&disk)?);
    assert!(publish_checkpoint(&run, dir, &disk, &manifest).is_err());
    assert_eq!(fs::read(saved.join("disk.raw"))?, b"original");
    assert_eq!(
        fs::read_to_string(run.dir.join("events.jsonl"))?
            .lines()
            .count(),
        1
    );
    Ok(())
}

// Building the importer replaces both boot files in the build directory.
// A fresh boot needs the original signed source configuration.
struct RecoveryBoot {
    root: PathBuf,
    hashes: [String; 2],
}

impl RecoveryBoot {
    const BOARD: &'static str = "_build/qemu_virt_aarch64";
    const FILES: [&'static str; 2] = ["loader.elf", "agentos.img"];

    fn save(root: &Path, private: &Path) -> Result<Self> {
        let saved = private.join("boot");
        fs::create_dir(&saved)?;
        fs::create_dir_all(saved.join(Self::BOARD))?;
        let mut hashes = [String::new(), String::new()];
        for (hash, file) in hashes.iter_mut().zip(Self::FILES) {
            let source = root.join(Self::BOARD).join(file);
            *hash = sha256_file(&source)?;
            ensure!(
                fs::copy(source, saved.join(Self::BOARD).join(file))? > 0,
                "empty boot file"
            );
        }
        let boot = Self {
            root: saved,
            hashes,
        };
        boot.check()?;
        Ok(boot)
    }

    fn check(&self) -> Result<()> {
        for (hash, file) in self.hashes.iter().zip(Self::FILES) {
            ensure!(
                sha256_file(&self.root.join(Self::BOARD).join(file))? == *hash,
                "changed recovery boot file {file}"
            );
        }
        Ok(())
    }
}

#[test]
fn reject_replaced_recovery_images() -> Result<()> {
    let root = tempfile::tempdir()?;
    let board = root.path().join(RecoveryBoot::BOARD);
    fs::create_dir_all(&board)?;
    for file in RecoveryBoot::FILES {
        fs::write(board.join(file), file)?;
    }
    for file in RecoveryBoot::FILES {
        let private = tempfile::tempdir()?;
        let saved = RecoveryBoot::save(root.path(), private.path())?;
        fs::write(board.join(file), "importer")?;
        saved.check()?;
        fs::write(saved.root.join(RecoveryBoot::BOARD).join(file), "modified")?;
        assert!(saved.check().is_err());
    }
    Ok(())
}

// Bind admission to the digests already checked against independent
// expected data. Do not accept a new baseline from a reopened file.
#[derive(Clone, Copy)]
pub(in super::super) enum Restart<'a> {
    Normal,
    AlreadyAdmitted,
    FrozenAdmitted,
    Witnessed([u8; 32], Option<&'a File>),
    ActiveAdmitted,
    DeferRelease,
}

enum Admission<'a> {
    Active(Option<Restart<'a>>),
    Frozen(&'a str),
    #[cfg(target_os = "linux")]
    Retired(&'a str, quorum::PausedGrant),
}

struct RecoveryDisks<'a> {
    admission: Admission<'a>,
    current: &'a Path,
    stale: &'a Path,
    digest: &'a str,
    old: &'a str,
}

fn fresh_request(
    run: &Run,
    dst: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    peer: &mut UnixStream,
    path: &str,
    body: &str,
) -> Result<String> {
    super::super::super::cc_send_console_line(
        cc,
        0,
        format!("(wget -q -O /tmp/new-data http://10.0.2.100/{path} && touch /tmp/new-done) &")
            .as_bytes(),
    )?;
    let (request, _) =
        download::receive(peer, path, "10.0.2.100", Duration::from_secs(15), || {
            Ok(true)
        })?;
    fs::write(run.dir.join("replacement.http"), &request)?;
    write!(
        peer,
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    peer.write_all(body.as_bytes())?;
    dst.challenge(cc,profile,
                "while ! test -e /tmp/new-done; do sleep 1; done; sha256sum /tmp/new-data && printf 'transfer-%s\\n' done",
                "transfer-done")
}

fn recover(
    run: &Run,
    store: &mut quorum::Cluster,
    profile: &HostProfilePlan,
    id: &str,
    disks: RecoveryDisks<'_>,
    lost_at: Instant,
    writer: Option<(&RecoveryBoot, usize)>,
) -> Result<Value> {
    let fresh = private_dir().tempdir()?;
    let disk = fresh.path().join("recover.raw");
    let RecoveryDisks {
        admission,
        current,
        stale,
        digest,
        old,
    } = disks;
    ensure!(
        fs::copy(current, &disk)? == 64 << 20,
        "short recovery volume"
    );
    File::open(&disk)?.sync_all()?;
    File::open(fresh.path())?.sync_all()?;
    ensure!(
        sha256_file(&disk)? == digest
            && sha256_file(stale)? == old
            && sha256_file(current)? == digest,
        "corrupt recovery stage or changed origin"
    );
    run.event(json!({"phase":"recovery-stage","frozen_disk":old,"target_disk":digest}))?;
    let root = if let Some((boot, _)) = writer {
        boot.check()?;
        boot.root.clone()
    } else {
        run.root.clone()
    };
    let frozen = matches!(
        admission,
        Admission::Frozen(_)
            | Admission::Active(Some(Restart::FrozenAdmitted | Restart::Witnessed(..)))
    );
    #[cfg(target_os = "linux")]
    let frozen = frozen || matches!(admission, Admission::Retired(..));
    match admission {
        #[cfg(target_os = "linux")]
        Admission::Retired(cut, grant) => {
            ensure!(
                old == digest && writer.is_some(),
                "invalid retired recovery"
            );
            store.admit_retired_grant(run, cut, digest, grant)?;
        }
        Admission::Frozen(cut) => {
            ensure!(old == digest && writer.is_some(), "invalid frozen recovery");
            store.admit_frozen(run, cut, digest)?;
        }
        Admission::Active(Some(
            Restart::Witnessed(..)
            | Restart::AlreadyAdmitted
            | Restart::FrozenAdmitted
            | Restart::ActiveAdmitted,
        )) => {} // one-use takeover transaction checked owner and digest
        Admission::Active(Some(_)) => store.admit_fenced(run, old, digest)?,
        Admission::Active(None) => store.recover_volume(run, old, digest)?,
    }
    let dir = run.dir.join("cold");
    fs::create_dir(&dir)?;
    let reboot = Run {
        root,
        dir,
        start: run.start,
    };
    let (_gateway, mut _peer) = network(&reboot, fresh.path())?;
    let mut cold = Node::start(&reboot, fresh.path(), Boot::ColdRecovery, Some(&disk))?;
    ensure!(cold.capacity()? == 2048, "unexpected recovery capacity");
    let mut cc = cold.connect()?;
    wait_for_guest_console_login_on_cc(
        &cold.cc,
        &mut cc,
        0,
        "buildroot",
        Some(profile),
        Duration::from_secs(120),
        &mut cold.vm.0,
        None,
    )?;
    if let Some((_, count)) = writer {
        ensure!((1..64).contains(&count), "invalid writer count");
        let last = count - 1;
        let (range, pages) = if frozen {
            let mut prefix = vec![0; count * 512];
            File::open(current)?.read_exact_at(&mut prefix, 8 << 20)?;
            (
                format!("bs=512 skip=16384 count={count}"),
                format!("{:x}", Sha256::digest(prefix)),
            )
        } else {
            (
                "bs=4096 skip=1024 count=64".to_owned(),
                format!("{:x}", Sha256::digest(id.repeat(16384).as_bytes())),
            )
        };
        let proof = cold.challenge(&mut cc, profile, &format!(
            "test ! -e /tmp/pages && test ! -e /tmp/seq && \
             test \"$(dd if=/dev/vda bs=512 skip={} count=1 2>/dev/null | head -1)\" = {id}-{last} && \
             dd if=/dev/vda {range} 2>/dev/null | sha256sum && printf 'cold-%s\\n' readback",
            16384+last), "cold-readback")?;
        ensure!(
            proof.contains(&pages),
            "cold disk payload readback mismatch"
        );
        fs::write(run.dir.join("cold-readback.console"), proof)?;
        run.event(
            json!({"phase":"cold-readback","last_index":last,"payload_sha256":pages,"range":range}),
        )?;
    }
    let marker = if frozen {
        format!("test \"$(dd if=/dev/vda bs=512 skip=4096 count=1 2>/dev/null | sha256sum | cut -c1-64)\" = {:x}", Sha256::digest([0;512]))
    } else {
        format!("test \"$(dd if=/dev/vda bs=512 skip=4096 count=1 2>/dev/null | head -1)\" = {id}")
    };
    let report = cold.challenge(
        &mut cc,
        profile,
        &format!(
            "test ! -e /tmp/w && test ! -e /tmp/data && test ! -e /tmp/fetched && \
         test \"$(dd if=/dev/vda bs=512 skip=2048 count=1 2>/dev/null | head -1)\" = {id} && \
         {marker} && \
         echo {id} | dd of=/dev/vda bs=512 seek=6144 && sync && \
         ping -c 3 -W 5 10.0.2.2 && printf 'durable-%s\\n' {id}"
        ),
        &format!("durable-{id}"),
    )?;
    if matches!(
        admission,
        Admission::Active(Some(
            Restart::Witnessed(..) | Restart::ActiveAdmitted | Restart::FrozenAdmitted
        ))
    ) {
        let path = format!("cold-{id}");
        let body = path.repeat(1024);
        let payload = fresh_request(
            &reboot, &mut cold, &mut cc, profile, &mut _peer, &path, &body,
        )?;
        let digest = format!("{:x}", Sha256::digest(body.as_bytes()));
        ensure!(payload.contains(&digest), "cold HTTP payload mismatch");
        fs::write(reboot.dir.join("payload.console"), payload)?;
        run.event(
            json!({"phase":"cold-http","digest":digest,"elapsed_ms":lost_at.elapsed().as_millis()}),
        )?;
    }
    let elapsed = lost_at.elapsed();
    fs::write(run.dir.join("recovered.console"), report)?;
    cold.quit()?;
    let expected = fresh.path().join("expected.raw");
    fs::copy(current, &expected)?;
    File::options()
        .write(true)
        .open(&expected)?
        .write_all_at(format!("{id}\n").as_bytes(), 3 << 20)?;
    let final_hash = sha256_file(&disk)?;
    ensure!(
        final_hash == sha256_file(&expected)?
            && sha256_file(current)? == digest
            && sha256_file(stale)? == old,
        "recovery isolation or write mismatch"
    );
    ensure!(cold.vm.0.try_wait()?.is_some(), "live recovery writer");
    if matches!(admission, Admission::Active(Some(Restart::DeferRelease))) {
        let pids = [cold.vm.0.id(), _gateway.0.id()];
        drop(cold);
        drop(_peer);
        drop(_gateway);
        File::open(&disk)?.sync_all()?;
        let retained = fresh.keep();
        ensure!(
            elapsed < Duration::from_secs(120),
            "recovery missed deadline"
        );
        return Ok(
            json!({"epoch":3,"loss_to_service_ms":elapsed.as_millis(),"cut_disk":old,
            "durable_disk":digest,"recovered_disk":final_hash,"network":"fresh","running_writers":0,
            "retained":retained,"pids":pids}),
        );
    }
    #[cfg(target_os = "linux")]
    let publication = if matches!(
        admission,
        Admission::Active(Some(
            Restart::ActiveAdmitted | Restart::FrozenAdmitted | Restart::Witnessed(_, Some(_))
        ))
    ) && std::env::var_os("AOS_VOLUME_ROOT").is_some()
    {
        let (boot, count) = writer.context("missing recovery boot")?;
        let reserved = match admission {
            Admission::Active(Some(Restart::Witnessed(_, file))) => file,
            _ => None,
        };
        Some(volume::initial(
            run,
            id,
            boot,
            count,
            &disk,
            &final_hash,
            reserved,
        )?)
    } else {
        None
    };
    if !matches!(admission, Admission::Active(Some(Restart::Witnessed(..)))) {
        store.release_recovery(run)?;
        run.event(json!({"phase":"cold-released","epoch":3,"elapsed_ms":elapsed.as_millis()}))?;
    }
    ensure!(
        elapsed < Duration::from_secs(120),
        "recovery missed deadline"
    );
    let result = json!({"epoch":3,"loss_to_service_ms":elapsed.as_millis(),"cut_disk":old,
        "durable_disk":digest,"recovered_disk":final_hash,"network":"fresh","running_writers":0});
    #[cfg(target_os = "linux")]
    if let Some((_lock, receipt)) = publication {
        let mut result = result;
        result["volume"] = receipt;
        return Ok(result);
    }
    Ok(result)
}

// Recheck the wire image independently of the producer. No range may
// alias another queue, even on a different exported device.
fn check_queue(words: [u64; 6], regions: &mut Vec<std::ops::Range<u64>>) -> Result<()> {
    let [ready, last, num, desc, avail, used] = words;
    ensure!(
        ready == 1 && last <= u16::MAX as u64 && num.is_power_of_two() && num <= 128,
        "invalid split queue state"
    );
    for (addr, len, alignment) in [
        (desc, 16 * num, 16),
        (avail, 6 + 2 * num, 2),
        (used, 6 + 8 * num, 4),
    ] {
        ensure!(
            addr >= 0x40000000 && addr <= 0x60000000 - len && addr % alignment == 0,
            "invalid ring range"
        );
        let end = addr + len;
        ensure!(
            regions.iter().all(|r| end <= r.start || addr >= r.end),
            "overlapping split queues"
        );
        regions.push(addr..end);
    }
    Ok(())
}

#[test]
fn exported_ring_geometry() {
    let valid = [1, 65535, 128, 0x40000000, 0x40001000, 0x40002000];
    let mut regions = Vec::new();
    check_queue(valid, &mut regions).unwrap();
    assert!(check_queue(valid, &mut regions).is_err());
    for (index, value) in [
        (0, 0),
        (1, 65536),
        (2, 65536),
        (2, 256),
        (2, 3),
        (3, 0x40000001),
        (4, 0x400007fe),
        (5, 0x5ffffffc),
        (5, u64::MAX),
    ] {
        let mut bad = valid;
        bad[index] = value;
        assert!(check_queue(bad, &mut Vec::new()).is_err());
    }
}

fn control_address(run: &Run, name: &str) -> Result<u64> {
    let serial = fs::read_to_string(run.dir.join(format!("{name}.serial")))?;
    let addr = serial
        .lines()
        .find_map(|line| line.strip_prefix("[rt] export page=0x"))
        .context("no export page")?;
    let page = u64::from_str_radix(addr.trim(), 16)?;
    ensure!(
        (0x40000000..0xc0000000).contains(&page) && page % 4096 == 0,
        "bad export address"
    );
    Ok(page)
}

enum Snapshot<'a> {
    Delta(&'a mut warm::Standby, bool),
    Source,
    Interrupt,
    Receiver(Option<backing::Target<'a>>),
}

#[derive(Default)]
struct RamDigest {
    hash: Sha256,
    bytes: u64,
    found: bool,
    tail: Vec<u8>,
}

impl RamDigest {
    fn consume(&mut self, mut input: impl Read, id: &[u8]) -> Result<()> {
        ensure!(!id.is_empty() && id.len() <= 64, "bad instance token");
        let mut buf = vec![0; 1 << 20];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            self.update(&buf[..n], id);
        }
    }

    fn update(&mut self, bytes: &[u8], id: &[u8]) {
        self.bytes += bytes.len() as u64;
        self.hash.update(bytes);
        if !self.found {
            // A token may straddle frames, QMP extents or short reads.
            // Search large chunks in place. Only a boundary match can
            // need bytes from both sides, at most 63 from each.
            let keep = id.len() - 1;
            self.tail.extend_from_slice(&bytes[..bytes.len().min(keep)]);
            self.found = memchr::memmem::find(&self.tail, id).is_some()
                || memchr::memmem::find(bytes, id).is_some();
            if bytes.len() >= keep {
                self.tail.clear();
                self.tail.extend_from_slice(&bytes[bytes.len() - keep..]);
            } else {
                let discard = self.tail.len().saturating_sub(keep);
                self.tail.drain(..discard);
            }
        }
    }

    fn finish(self, expected: u64) -> Result<String> {
        ensure!(self.bytes == expected, "wrong RAM length");
        ensure!(self.found, "guest token missing from RAM");
        Ok(format!("{:x}", self.hash.finalize()))
    }
}

// QMP serializes commands on one socket. While it dumps the next span,
// hash the last one in GPA order. The rendezvous has no queued slots:
// one unlinked file per side, and no worker access to QMP or the VMM.
const SPAN: u64 = 32 << 20;

fn read_ram(
    extents: &[(u64, u64)],
    output: Option<&Path>,
    id: &[u8],
    expected: u64,
    dump: impl FnMut(u64, u64) -> Result<File>,
) -> Result<(String, usize)> {
    let mut out = output.map(File::create_new).transpose()?;
    let mut reader = output.map(File::open).transpose()?;
    read_spans(extents, expected, dump, move |rx| {
        let mut digest = RamDigest::default();
        for (offset, size, mut span) in rx {
            ensure!(
                offset == digest.bytes && span.metadata()?.len() == size,
                "RAM span mismatch"
            );
            if let (Some(file), Some(input)) = (&mut out, &mut reader) {
                ensure!(std::io::copy(&mut span, file)? == size, "short RAM copy");
                // Re-read the assembled output, not the input buffer.
                digest.consume(input.take(size), id)?;
            } else {
                digest.consume(span, id)?;
            }
            ensure!(digest.bytes == offset + size, "short RAM readback");
        }
        if let Some(file) = out {
            file.sync_all()?;
            ensure!(
                file.metadata()?.len() == expected,
                "unexpected RAM file length"
            );
        }
        digest.finish(expected)
    })
}

// The paused receiver has exactly 256 whole frames. While QMP writes
// the next span, read the current one and hash its frames in order.
// Only the reader owns the input descriptor. The digest thread receives
// at most two reusable frames and has no monitor access.
fn receiver_reference(
    extents: &[(u64, u64)],
    id: &[u8],
    dump: impl FnMut(u64, u64) -> Result<File>,
) -> Result<String> {
    const FRAME: usize = 2 << 20;
    let frames: Vec<_> = (0..256u64).map(|n| n * FRAME as u64).collect();
    let (hash, _) = read_spans(extents, 512 << 20, dump, |rx| {
        hash_spans(rx, &frames, FRAME, id)
    })?;
    Ok(hash)
}

type Spans = std::sync::mpsc::Receiver<(u64, u64, File)>;

fn hash_spans(rx: Spans, frames: &[u64], frame: usize, id: &[u8]) -> Result<String> {
    ensure!((1..=64).contains(&id.len()), "bad instance token");
    let mut digest = RamDigest::default();
    let mut current = None;
    let mut left = 0;
    import::pipeline_frames(
        frames,
        frame,
        |offset, buf| {
            if left == 0 {
                current = None;
                let (start, size, file) = rx.recv().context("missing RAM span")?;
                ensure!(
                    start == offset
                        && size > 0
                        && size % frame as u64 == 0
                        && file.metadata()?.len() == size,
                    "RAM span mismatch"
                );
                current = Some(file);
                left = size;
            }
            current
                .as_mut()
                .context("missing RAM descriptor")?
                .read_exact(buf)?;
            left -= frame as u64;
            Ok(())
        },
        |buf| digest.update(buf, id),
    )?;
    ensure!(left == 0 && rx.recv().is_err(), "extra RAM data");
    digest.finish((frame * frames.len()) as u64)
}

fn read_spans(
    extents: &[(u64, u64)],
    expected: u64,
    mut dump: impl FnMut(u64, u64) -> Result<File>,
    consume: impl FnOnce(Spans) -> Result<String> + Send,
) -> Result<(String, usize)> {
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::sync_channel(0);
        let worker = std::thread::Builder::new().spawn_scoped(scope, move || consume(rx))?;
        let result = (|| -> Result<Option<usize>> {
            let mut count = 0;
            let mut offset = 0;
            for &(base, len) in extents {
                ensure!(
                    len > 0 && base.checked_add(len).is_some() && len <= expected - offset,
                    "invalid RAM span"
                );
                let mut done = 0;
                while done < len {
                    let size = (len - done).min(SPAN);
                    let file = dump(base + done, size)?;
                    if tx.send((offset, size, file)).is_err() {
                        return Ok(None); // Report the reader's own error below.
                    }
                    done += size;
                    offset += size;
                    count += 1;
                }
            }
            Ok(Some(count))
        })();
        drop(tx);
        let hash = worker
            .join()
            .map_err(|_| anyhow::anyhow!("RAM reader failed"))?;
        let count = result?;
        Ok((hash?, count.context("RAM reader exited early")?))
    })
}

#[test]
fn receiver_reference_joins_failed_reads_and_checks_boundaries() -> Result<()> {
    use std::io::Seek;
    let file = |data: &[u8]| -> Result<File> {
        let mut f = tempfile::tempfile()?;
        f.write_all(data)?;
        f.rewind()?;
        Ok(f)
    };
    // Three frames across two noncontiguous extents. The token spans
    // the final buffer of the first file and the first of the next.
    let scan = |first: &[u8], second: &[u8], token: &[u8]| {
        read_spans(
            &[(4096, 8), (0, 4)],
            12,
            |addr, _| file(if addr == 0 { second } else { first }),
            |rx| hash_spans(rx, &[0, 4, 8], 4, token),
        )
    };
    assert_eq!(
        scan(b"abcdefgh", b"ijkl", b"defghij")?,
        (format!("{:x}", Sha256::digest(b"abcdefghijkl")), 2)
    );
    assert!(scan(b"abcdefgh", b"ijkl", b"ijab").is_err());
    assert!(scan(b"abcdefg", b"ijkl", b"abc").is_err());
    assert!(scan(b"abcdefgh", b"ijklm", b"abc").is_err());
    assert!(scan(b"abcdefgh", b"ijkl", b"").is_err());
    for sizes in [
        &[(0, 4)][..],
        &[(0, 6), (8, 2)],
        &[(0, 12)],
        &[(0, 8), (8, 4)],
    ] {
        assert!(read_spans(
            sizes,
            12,
            |_, size| file(&vec![1; size as usize]),
            |rx| hash_spans(rx, &[0, 4], 4, &[1])
        )
        .is_err());
    }
    let interrupted = read_spans(
        &[(0, 4), (4, 4)],
        8,
        |offset, _| {
            ensure!(offset == 0, "lost QMP");
            file(b"abcd")
        },
        |rx| hash_spans(rx, &[0, 4], 4, b"abc"),
    );
    assert_eq!(interrupted.unwrap_err().to_string(), "lost QMP");
    let short = read_spans(
        &[(0, 8)],
        8,
        |_, _| {
            let mut f = file(b"abcdefgh")?;
            f.seek(std::io::SeekFrom::Start(1))?;
            Ok(f)
        },
        |rx| hash_spans(rx, &[0, 4], 4, b"abc"),
    );
    assert_eq!(
        short
            .unwrap_err()
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .kind(),
        std::io::ErrorKind::UnexpectedEof
    );
    Ok(())
}

#[test]
fn ordered_ram_spans_fail_closed() -> Result<()> {
    let dir = private_dir().tempdir()?;
    let path = dir.path().join("ram.bin");
    let span = |bytes: &[u8]| -> Result<File> {
        use std::io::Seek;
        let mut file = tempfile::tempfile()?;
        file.write_all(bytes)?;
        file.rewind()?;
        Ok(file)
    };
    // Physical addresses descend but GPA and token order must not.
    let extents = [(4096, 3), (0, 3)];
    let digest = |base, _| span(if base == 4096 { b"abc" } else { b"def" });
    let (expected, n) = read_ram(&extents, Some(&path), b"cde", 6, digest)?;
    assert_eq!(n, 2);
    assert_eq!(fs::read(&path)?, b"abcdef");
    assert_eq!(sha256_file(&path)?, expected);
    assert_eq!(read_ram(&extents, None, b"cde", 6, digest)?.0, expected);
    for altered in [*b"abxdef", *b"defabc"] {
        let result = read_ram(&extents, None, b"de", 6, |base, _| {
            span(if base == 4096 {
                &altered[..3]
            } else {
                &altered[3..]
            })
        })?;
        assert_ne!(expected, result.0);
    }
    assert!(read_ram(&extents, None, b"x", 6, |_, _| span(b"x")).is_err());
    assert!(read_ram(&extents, None, b"abc", 6, |base, _| {
        if base == 0 {
            bail!("interrupted dump")
        }
        span(b"abc")
    })
    .unwrap_err()
    .to_string()
    .contains("interrupted dump"));
    assert!(read_ram(&[(0, 3)], None, b"def", 6, digest).is_err());
    assert!(read_ram(&[(u64::MAX, 3)], None, b"def", 3, digest).is_err());
    Ok(())
}

#[test]
fn bounded_token_window_handles_every_split() {
    let token: Vec<u8> = (1..=64).collect();
    for len in 1..=64 {
        let id = &token[..len];
        let mut ram = RamDigest::default();
        ram.update(&[0; 8192], id);
        assert!(ram.tail.capacity() <= 128);
        for byte in id {
            assert!(!ram.found);
            ram.update(std::slice::from_ref(byte), id);
        }
        assert!(ram.found);
        for split in 0..=len {
            let mut ram = RamDigest::default();
            ram.update(&id[..split], id);
            ram.update(&[], id);
            let mut rest = id[split..].to_vec();
            rest.resize(128, 0);
            ram.update(&rest, id);
            assert!(ram.found);
            assert!(ram.tail.len() < len);
        }
    }
}

#[test]
fn fragmented_readback_checks_length_token_and_order() -> Result<()> {
    let digest = |n| -> Result<String> {
        let mut ram = RamDigest::default();
        for part in ["ab", "c", "def"] {
            ram.consume(part.as_bytes(), b"bcde")?;
        }
        ram.finish(n)
    };
    assert_eq!(digest(6)?, format!("{:x}", Sha256::digest(b"abcdef")));
    assert!(digest(5).is_err());
    assert!(digest(7).is_err());
    let mut missing = RamDigest::default();
    missing.consume(&b"abcdef"[..], b"abcdeX")?;
    assert!(missing.finish(6).is_err());
    Ok(())
}

fn export_guest(
    run: &Run,
    dir: &Path,
    src: &mut Node,
    id: &str,
    snapshot: Snapshot<'_>,
) -> Result<Value> {
    let name = match snapshot {
        Snapshot::Source | Snapshot::Interrupt | Snapshot::Delta(_, _) => "source",
        Snapshot::Receiver(_) => "target",
    };
    let page = control_address(run, name)?;
    let dump = |src: &mut Node, val: u64, size: u64, path: &Path| -> Result<()> {
        src.monitor
            .call("pmemsave", json!({"val":val,"size":size,"filename":path}))?;
        ensure!(fs::metadata(path)?.len() == size, "short QMP read");
        Ok(())
    };
    let control = dir.join("control");
    dump(src, page, 4096, &control)?;
    let mut raw = fs::read(&control)?;
    let el0 = raw.get(8..16) == Some(7u64.to_le_bytes().as_slice());
    let bank = fp::normalize(run, &mut raw, id, name, dir)?;
    let w = |i: usize| u64::from_le_bytes(raw[8 * i..8 * i + 8].try_into().unwrap());
    let (user, sys) = (w(4), w(5));
    ensure!(
        w(0) == 0x414f534558503031
            && w(1) == 5
            && w(392) == 62_500_000
            && w(2) == 256
            && w(3) == 0x40000000
            && user == 36
            && sys == 24
            && w(6) == 1,
        "invalid CPU export or unexpected guest layout ({}, {}, {}, {})",
        w(2),
        user,
        sys,
        w(6)
    );
    let offset = 8 * (7 + 256);
    let dist = w(399);
    ensure!(
        (0x40000000..0xc0000000).contains(&dist)
            && dist % 4096 == 0
            && dist != page
            && w(400) == 2
            && w(405) < 64
            && (401..405).all(|i| w(i) <= 160)
            && (406..470).all(|i| if i < 406 + w(405) as usize {
                (1..=160).contains(&w(i))
            } else {
                w(i) == 0
            }),
        "bad interrupt snapshot"
    );
    let interrupts = dir.join("interrupts.bin");
    dump(src, dist, 4096, &interrupts)?;
    File::options()
        .append(true)
        .open(&interrupts)?
        .write_all(&raw[400 * 8..470 * 8])?;
    let cpu = &raw[offset..offset + 8 * (user + sys) as usize];
    ensure!(
        cpu[..8 * user as usize].iter().any(|&b| b != 0)
            && cpu[8 * user as usize..].iter().any(|&b| b != 0),
        "empty registers"
    );
    fs::write(dir.join("cpu.bin"), cpu)?;
    let dev_start = 263 + 60;
    let mut regions = Vec::new();
    for (i, (kind, queues)) in [(2, 1), (1, 2), (3, 2)].into_iter().enumerate() {
        let base = dev_start + 23 * i;
        ensure!(
            w(base) == kind && w(base + 1) & 4 != 0 && w(base + 10) == queues,
            "device {i} not ready"
        );
        for n in 0..queues as usize {
            let q = base + 11 + 6 * n;
            check_queue(std::array::from_fn(|j| w(q + j)), &mut regions)
                .with_context(|| format!("device {i} queue {n} invalid"))?;
        }
    }
    let link = &raw[470 * 8..471 * 8];
    ensure!(link[6] <= 1 && link[7] <= 1, "invalid link snapshot");
    let mut devices = raw[8 * dev_start..8 * (dev_start + 69)].to_vec();
    devices.extend_from_slice(link);
    fs::write(dir.join("devices.bin"), devices)?;
    let extents = precopy::layout(&raw, page)?;
    let ram = dir.join("ram.bin");
    let started = Instant::now();
    let tmp = dir.join("extent");
    let output = (!matches!(snapshot, Snapshot::Receiver(_))).then_some(ram.as_path());
    let mut scan = None;
    let mut first = true;
    let mut max_span = SPAN;
    let mut witnessed = false;
    let (ram_sha256, spans) = if let Snapshot::Delta(receiver, allow_witness) = snapshot {
        if src.source_ram.is_some() {
            ensure!(el0, "direct pre-copy requires v7");
            max_span = 2 << 20;
        }
        let rebuild = receiver.seed.as_ref().is_some_and(precopy::Seed::rebuild);
        let scan = std::env::var("AOS_FP_TARGET_SCAN").ok();
        let concurrent = scan.as_deref().is_some_and(|mode| {
            backing::concurrent_rescue(mode) || (guest_clock::live() && backing::protected(mode))
        });
        let capture = |file: &File| -> Result<_> {
            let start = Instant::now();
            let (pin, _) = backing::capture(
                file,
                &extents,
                &dir.join("rescue.bin"),
                id.as_bytes(),
                512 << 20,
                scan.as_deref() == Some("replace-storage-corrupt"),
            )?;
            File::open(dir)?.sync_all()?;
            Ok((pin, start.elapsed().as_micros()))
        };
        let mut sweep = |src: &mut Node| {
            precopy::sweep(run, dir, src, receiver, id, &extents, precopy::Pass::Final)
        };
        let (result, early) = if concurrent {
            ensure!(el0 && src.status()? == "paused", "running rescue source");
            let (file, mode) = src.source_ram.as_ref().context("no source backing")?;
            ensure!(mode == "file", "invalid concurrent rescue backing");
            // Both readers use positioned I/O on the same frozen inode.
            // Only the controller may operate on the VMM and receiver.
            let retained = file.try_clone()?;
            std::thread::scope(|scope| -> Result<_> {
                let begin = Instant::now();
                let worker =
                    std::thread::Builder::new().spawn_scoped(scope, || capture(&retained))?;
                let start = Instant::now();
                let result = sweep(src);
                let sweep_us = start.elapsed().as_micros();
                let copy = worker
                    .join()
                    .map_err(|_| anyhow::anyhow!("rescue capture panicked"))??;
                Ok((result?, Some((copy, sweep_us, begin.elapsed().as_micros()))))
            })?
        } else {
            (sweep(src)?, None)
        };
        if let Some((_retained, mode)) = src.source_ram.take() {
            if let Some(profile) = scan.as_deref() {
                if backing::protected(profile) || backing::replace(profile) {
                    ensure!(
                        el0 && mode == "file" && src.status()? == "paused",
                        "invalid rescue source"
                    );
                    let mut event = json!({"phase":"rescue-ready","mode":profile,"bytes":512<<20});
                    let (pin, capture_us) = if let Some((copy, sweep, total)) = early {
                        event["sweep_us"] = json!(sweep);
                        event["total_us"] = json!(total);
                        copy
                    } else {
                        capture(&_retained)?
                    };
                    ensure!(
                        pin == result.0 && src.status()? == "paused",
                        "rescue copy changed"
                    );
                    event["sha256"] = json!(pin);
                    event["capture_us"] = json!(capture_us);
                    run.event(event)?;
                }
            }
            if mode == "compare" || rebuild {
                let mut prefix = Vec::new();
                let mut failed_read = false;
                let mut dump = |node: &mut Node, val: u64, size: u64, path: &Path| -> Result<()> {
                    if let Err(error) = dump(node, val, size, path) {
                        failed_read = true;
                        return Err(error);
                    }
                    if allow_witness {
                        prefix.push(sha256_file(path)?);
                    }
                    Ok(())
                };
                let attempt = read_ram(&extents, None, id.as_bytes(), 512 << 20, |val, size| {
                    dump(src, val, size, &tmp)?;
                    let file = File::open(&tmp)?;
                    fs::remove_file(&tmp)?;
                    Ok(file)
                });
                let reference = match attempt {
                    Ok((hash, _)) => hash,
                    #[cfg(target_os = "linux")]
                    Err(error) if allow_witness && rebuild && failed_read && !prefix.is_empty() => {
                        use std::os::unix::process::ExitStatusExt;
                        if !src
                            .vm
                            .0
                            .try_wait()?
                            .is_some_and(|s| s.signal() == Some(libc::SIGKILL))
                        {
                            return Err(error);
                        }
                        run.event(json!({"phase":"source-exit-confirmed","signal":libc::SIGKILL,"pid":src.vm.0.id(),"original":prefix}))?;
                        let hash = backing::witness(
                            run, dir, &_retained, &extents, id, &prefix, &result.0,
                        )?;
                        witnessed = true;
                        hash
                    }
                    Err(error) => return Err(error),
                };
                ensure!(
                    reference == result.0 && (witnessed || src.status()? == "paused"),
                    "frozen RAM delta differs from QMP"
                );
                run.event(json!({"phase":if rebuild {"reseed-reference"}else{"ram-delta-reference"},"qmp_sha256":reference,
                                 "bytes":512<<20}))?;
            }
        }
        result
    } else if let Snapshot::Receiver(Some(target)) = snapshot {
        ensure!(
            el0 && src.status()? == "paused",
            "receiver scan requires paused v7"
        );
        max_span = 2 << 20;
        let mut reference_scan = || -> Result<(String, u128)> {
            let begin = Instant::now();
            let hash = receiver_reference(&extents, id.as_bytes(), |val, size| {
                dump(src, val, size, &tmp)?;
                let extent = File::open(&tmp)?;
                fs::remove_file(&tmp)?;
                Ok(extent)
            })?;
            Ok((hash, begin.elapsed().as_micros()))
        };
        let parallel = matches!(target.mode, "compare-parallel" | "planned-parallel")
            || (guest_clock::live() && target.mode == "protected");
        let (digest, elapsed, reference) = if parallel {
            std::thread::scope(|scope| -> Result<_> {
                // QMP stays on the controller. Both readers see the same paused board.
                let worker = std::thread::Builder::new().spawn_scoped(scope, || -> Result<_> {
                    let start = Instant::now();
                    Ok((
                        target.scan(page, &raw, id.as_bytes())?,
                        start.elapsed().as_micros(),
                    ))
                })?;
                let qmp = reference_scan();
                let (digest, time) = worker
                    .join()
                    .map_err(|_| anyhow::anyhow!("receiver scan panicked"))??;
                let (hash, qmp_us) = qmp?;
                ensure!(hash == digest, "receiver backing differs from QMP");
                Ok((digest, time, Some(qmp_us)))
            })?
        } else {
            let digest = target.scan(page, &raw, id.as_bytes())?;
            let elapsed = started.elapsed().as_micros();
            let reference = if target.mode == "compare" {
                let (hash, time) = reference_scan()?;
                ensure!(hash == digest, "receiver backing differs from QMP");
                Some(time)
            } else {
                None
            };
            (digest, elapsed, reference)
        };
        let total = started.elapsed().as_micros();
        ensure!(
            src.status()? == "paused",
            "receiver resumed during final scan"
        );
        let mut record = json!({"phase":if backing::protected(target.mode) && digest != target.expected {"receiver-mismatch"}else{"receiver-scan"},"mode":target.mode,"frames":256,
            "sha256":digest,"expected":target.expected,"scan_us":elapsed,"qmp_us":reference});
        if parallel {
            record["total_us"] = json!(total);
        }
        run.event(record.clone())?;
        if digest != target.expected {
            return Err(anyhow::Error::msg(import::RamMismatch));
        }
        ensure!(
            !backing::inject(target.mode),
            "damaged receiver unexpectedly matched"
        );
        scan = Some(record);
        (digest, 256)
    } else if let Some((file, mode)) = src.source_ram.take() {
        ensure!(
            el0 && matches!(snapshot, Snapshot::Source) && src.status()? == "paused",
            "source backing requires stopped v7 guest"
        );
        max_span = 4 << 20;
        let result = backing::capture(
            &file,
            &extents,
            &ram,
            id.as_bytes(),
            512 << 20,
            mode == "damage",
        )?;
        let capture_us = started.elapsed().as_micros();
        let reference = if mode == "compare" {
            let (reference, _) =
                read_ram(&extents, None, id.as_bytes(), 512 << 20, |val, size| {
                    dump(src, val, size, &tmp)?;
                    let extent = File::open(&tmp)?;
                    fs::remove_file(&tmp)?;
                    Ok(extent)
                })?;
            ensure!(reference == result.0, "source backing differs from QMP");
            Some(reference)
        } else {
            None
        };
        ensure!(
            src.status()? == "paused",
            "source resumed during RAM export"
        );
        run.event(
            json!({"phase":"source-backing","mode":mode,"capture_us":capture_us,
            "sha256":result.0,"qmp_sha256":reference,"bytes":512<<20}),
        )?;
        result
    } else {
        read_ram(&extents, output, id.as_bytes(), 512 << 20, |val, size| {
            if !first && matches!(snapshot, Snapshot::Interrupt) {
                src.crash()?;
                ensure!(
                    dump(src, val, size, &tmp).is_err(),
                    "dead source returned RAM"
                );
                run.event(json!({"phase":"source-reaped-mid-export","next_read_failed":true}))?;
                bail!("source reaped during RAM dump");
            }
            dump(src, val, size, &tmp)?;
            first = false;
            let extent = File::open(&tmp)?;
            fs::remove_file(&tmp)?;
            Ok(extent)
        })?
    };
    run.event(
        json!({"ram_readback":name,"extents":extents.len(),"ram_sha256":ram_sha256,"spans":spans,"max_span":max_span,
                     "elapsed_ms":started.elapsed().as_millis()}),
    )?;
    let mut manifest = json!({"format":"arm64-le-v5","gpa":w(3),"ram_bytes":512<<20,"extents":extents.len(),
        "mac":&link[..6],"carrier":link[6],"net_status_negotiated":link[7],
        "interrupts_sha256":sha256_file(&interrupts)?,"queued":w(405),
        "occupied_lrs":(401..405).filter(|i|w(*i)!=0).count(),
        "counter_hz":w(392),"virtual_ticks":w(393),
        "user_words":user,"vcpu_words":sys,"cpu_sha256":sha256_file(&dir.join("cpu.bin"))?,
        "devices_sha256":sha256_file(&dir.join("devices.bin"))?,"ram_sha256":ram_sha256,"restorable":false});
    if let Some(record) = scan {
        manifest["receiver_scan"] = record;
    }
    if witnessed {
        manifest["source_witness"] = json!(true);
    }
    if let Some(pin) = bank {
        manifest["format"] = json!(if el0 {
            "arm64-le-v7-el0"
        } else {
            "arm64-le-v6-fp"
        });
        manifest["fp_sha256"] = json!(pin);
    }
    fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest)?)?;
    run.event(manifest.clone())?;
    Ok(manifest)
}

// The subreaper holds the original media locked throughout. Derive all
// bytes independently before admitting an epoch on a private disk copy.
pub(in super::super) fn restart_fenced(
    run: &Run,
    store: &mut quorum::Cluster,
    dir: &Path,
    id: &str,
    count: usize,
    lost: Instant,
    restart: Restart<'_>,
) -> Result<Value> {
    ensure!((1..64).contains(&count), "invalid record count");
    let manifest = fs::read(run.dir.join("worker/boot.json"))?;
    if let Restart::Witnessed(pin, _) = restart {
        let actual: [u8; 32] = Sha256::digest(&manifest).into();
        ensure!(actual == pin, "admitted boot manifest changed");
    }
    let boot = RecoveryBoot {
        root: dir.join("boot"),
        hashes: serde_json::from_slice(&manifest)?,
    };
    boot.check()?;
    let source = dir.join("source.raw");
    let target = dir.join("standby.raw");
    let digest = verify_replacement(dir, id, count, restart)?;
    let old = sha256_file(&source)?;
    let profile = buildroot_profile(run)?;
    recover(
        run,
        store,
        &profile,
        id,
        RecoveryDisks {
            admission: Admission::Active(Some(restart)),
            current: &target,
            stale: &source,
            digest: &digest,
            old: &old,
        },
        lost,
        Some((&boot, count)),
    )
}

pub(in super::super) fn verify_replacement(
    dir: &Path,
    id: &str,
    count: usize,
    restart: Restart<'_>,
) -> Result<String> {
    ensure!((1..64).contains(&count), "invalid record count");
    let target = dir.join("standby.raw");
    let expected = tempfile::NamedTempFile::new_in(dir)?;
    let file = expected.as_file();
    file.set_len(64 << 20)?;
    file.write_all_at(format!("{id}\n").as_bytes(), 1 << 20)?;
    if !matches!(restart, Restart::FrozenAdmitted | Restart::Witnessed(..)) {
        file.write_all_at(format!("{id}\n").as_bytes(), 2 << 20)?;
        file.write_all_at(id.repeat(16384).as_bytes(), 4 << 20)?;
    }
    for n in 0..count {
        file.write_all_at(format!("{id}-{n}\n").as_bytes(), (8 << 20) + 512 * n as u64)?;
    }
    let digest = sha256_file(expected.path())?;
    ensure!(
        sha256_file(&target)? == digest,
        "unexpected recovered sector"
    );
    Ok(digest)
}

#[test]
fn live_source_period_requires_exact_bindings() -> Result<()> {
    for (mode, share) in [
        ("live-250", "2500/250000"),
        ("live-100", "1000/100000"),
        ("live-50", "500/50000"),
    ] {
        let log = ["block_pd", "virtio_blk", "blk_virt"]
            .map(|name| format!("[rt] source {share} {name}\r\n"))
            .join("");
        assert_eq!(
            source_services(&log, mode)?,
            ["blk_virt", "block_pd", "virtio_blk"]
        );
        for bad in [
            log.replace("blk_virt", "net_pd"),
            log.replace("block_pd", "virtio_blk"),
            log.replacen(share, "2500/100000", 1),
            log.repeat(2),
            String::new(),
        ] {
            assert!(source_services(&bad, mode).is_err());
        }
        assert!(source_services(&log, "default").is_err());
        if mode == "live-50" {
            assert!(source_services(&log, "live-100").is_err());
            assert!(source_services(&log.replacen(share, "1000/100000", 1), mode).is_err());
        }
        if mode == "live-100" {
            let monitor = "[rt] export monitor 15000/100000\n";
            let guest = "[rt] export guest extra refills 56 35000/100000\n";
            let split = format!("{log}{monitor}{guest}");
            let short = format!("{log}[rt] export guest extra refills 56 12500/50000\n");
            source_services(&short, "live-100-vcpu50")?;
            assert!(source_services(&short, "live-100-refill").is_err());
            assert!(source_services(&split, "live-100-vcpu50").is_err());
            source_services(&split, "live-100-split35")?;
            let share = format!(
                "{log}[rt] export guest extra refills 56 45000/100000 secondary 5000/100000\n"
            );
            source_services(&share, "live-100-share45")?;
            assert!(source_services(
                &share.replace("secondary 5000", "secondary 25000"),
                "live-100-share45"
            )
            .is_err());
            assert!(source_services(&share, "live-100-refill").is_err());
            assert!(source_services(&split, "live-100-refill").is_err());
            for bad in [
                split.replace("15000", "25000"),
                split.replace("35000", "25000"),
                split.replace(monitor, ""),
                split.replace(guest, ""),
                format!("{split}{monitor}"),
            ] {
                assert!(source_services(&bad, "live-100-split35").is_err());
            }
        }
    }
    Ok(())
}

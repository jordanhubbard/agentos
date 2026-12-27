// Stop and copy a complete emulated board. Only checkpoint may attach a
// newly created private raw file. Never expose a host device or LAN.
use super::super::{
    cmd_guest_profile, connect_cc_client, run_guest_console_command_capture,
    wait_for_guest_console_login_on_cc, CcClient, HostProfilePlan,
};
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
mod checkpoint;
pub(super) use checkpoint::{check_period, source_services};
pub(super) use checkpoint::{guest36_records, source_records};
#[cfg(target_os = "linux")]
pub(super) mod gateway;
mod lanes;
mod resident;
#[cfg(target_os = "linux")]
pub(super) use checkpoint::volume;
pub(super) use checkpoint::{fenced_records, restart_fenced, Restart};
#[cfg(target_os = "linux")]
pub(super) use checkpoint::{
    frozen_records, load_sealed, prepare_storage_receiver, replay_cpu, restore_sealed,
    stage_checkpoint, verify_journal, verify_replacement, RecoveryLink, RecoverySpare,
};

// Keep TCP termination outside both boards. Only private Unix sockets are
// opened. The one-request HTTP peer supplies the second half after fencing.
fn network(run: &Run, dir: &Path) -> Result<(Process, UnixStream)> {
    private_network(run, dir, false, false)
}

fn private_network(
    run: &Run,
    dir: &Path,
    receipt: bool,
    fp: bool,
) -> Result<(Process, UnixStream)> {
    let mut cmd = Command::new("qemu-system-x86_64");
    let peer = dir.join("http");
    cmd.args([
        "-machine",
        "none",
        "-nodefaults",
        "-nographic",
        "-monitor",
        "none",
        "-serial",
        "none",
        "-chardev",
    ])
    .arg(format!(
        "socket,id=peer,path={},server=on,wait=off",
        peer.display()
    ));
    let mut wan = String::from("user,id=wan,restrict=on,guestfwd=tcp:10.0.2.100:80-chardev:peer");
    if fp {
        cmd.arg("-chardev").arg(format!(
            "socket,id=fp,path={},server=on,wait=off",
            dir.join("fp").display()
        ));
        wan.push_str(",guestfwd=tcp:10.0.2.100:82-chardev:fp");
    }
    if receipt {
        cmd.arg("-chardev").arg(format!(
            "socket,id=receipt,path={},server=on,wait=off",
            dir.join("receipt").display()
        ));
        wan.push_str(",guestfwd=tcp:10.0.2.100:81-chardev:receipt");
    }
    cmd.args([
        "-netdev",
        &wan,
        "-netdev",
        "hubport,hubid=0,id=uplink,netdev=wan",
    ]);
    let remote = std::env::var_os("AOS_REMOTE_LANES").map(PathBuf::from);
    let endpoint = |name: &str| {
        if remote.is_some() {
            dir.join(format!("{name}-uplink"))
        } else {
            dir.join(name)
        }
    };
    for node in ["source", "target"] {
        cmd.arg("-netdev")
            .arg(format!(
                "stream,id={node},server=on,addr.type=unix,addr.path={}",
                endpoint(node).display()
            ))
            .arg("-netdev")
            .arg(format!("hubport,hubid=0,id={node}port,netdev={node}"));
    }
    let mut switch = run.launch(&mut cmd, "network")?;
    for _ in 0..100 {
        ensure!(switch.0.try_wait()?.is_none(), "network failed");
        if endpoint("target").exists() {
            if let Some(base) = &remote {
                lanes::attach(dir, base)?;
            }
            let stream = UnixStream::connect(&peer)?;
            stream.set_read_timeout(Some(Duration::from_secs(12)))?;
            stream.set_write_timeout(Some(Duration::from_secs(12)))?;
            return Ok((switch, stream));
        }
        sleep(Duration::from_millis(50));
    }
    bail!("network startup deadline")
}

#[derive(Clone, Copy, PartialEq)]
enum Boot {
    Source,
    // Fresh network and RAM, private recovery disk, no migration export.
    ColdRecovery,
    BoardStream,
    StoppedImport,
    Standby,
}

struct Node {
    source_ram: Option<(File, String)>,
    #[cfg(target_os = "linux")]
    storage: Option<volume::epoch::fenced::Source>,
    #[cfg(target_os = "linux")]
    destination: Option<volume::epoch::destination::Target>,
    vm: Process,
    monitor: Monitor,
    cc: PathBuf,
    disk: Option<PathBuf>,
}

impl Node {
    fn start(run: &Run, sockets: &Path, boot: Boot, disk: Option<&Path>) -> Result<Self> {
        Self::start_inner(run, sockets, boot, disk, None)
    }
    fn start_inner(
        run: &Run,
        sockets: &Path,
        boot: Boot,
        disk: Option<&Path>,
        export: Option<&str>,
    ) -> Result<Self> {
        if boot == Boot::ColdRecovery {
            ensure!(
                disk.is_some() && export.is_none(),
                "invalid cold recovery disk"
            );
        }
        let name = if matches!(boot, Boot::Source | Boot::ColdRecovery) {
            "source"
        } else {
            "target"
        };
        let incoming = boot == Boot::BoardStream;
        let cc = sockets.join(format!("{name}.cc"));
        let qmp = sockets.join(format!("{name}.qmp"));
        let mut cmd = Command::new("qemu-system-aarch64");
        let machine = "virt-10.2,virtualization=on,highmem=off,secure=off";
        let log = run.dir.join(format!("{name}.serial"));
        let mut accelerator = "tcg";
        if let Some(mode) = std::env::var_os("AOS_LIVE_SOURCE_TCG") {
            ensure!(
                mode == "single"
                    && guest_clock::live()
                    && matches!(boot, Boot::Source | Boot::Standby)
                    && std::env::var_os("AOS_LIVE_RECEIVER_TCG").is_none()
                    && std::env::var_os("AOS_LIVE_RUNNER_SHA256").is_some()
                    && std::env::var("AOS_LIVE_VCPU_PAIR").as_deref() == Ok("8,10")
                    && std::env::var("AOS_RECEIVER_CPU").as_deref() == Ok("1")
                    && std::env::var("AOS_LIVE_HOLD").as_deref() == Ok("1"),
                "single source TCG requires pinned live fencing with a held write"
            );
            if boot == Boot::Source {
                accelerator = "tcg,thread=single";
            }
        }
        if let Some(mode) = std::env::var_os("AOS_LIVE_RECEIVER_TCG") {
            ensure!(
                guest_clock::live() && mode == "single",
                "AOS_LIVE_RECEIVER_TCG requires single and the live pages workload"
            );
            if !matches!(boot, Boot::Source | Boot::ColdRecovery) {
                ensure!(boot == Boot::Standby, "expected a prebooted live receiver");
                accelerator = "tcg,thread=single";
            }
        }
        cmd.args([
            "-nodefaults",
            "-machine",
            machine,
            "-accel",
            accelerator,
            "-cpu",
            "cortex-a57",
            "-smp",
            "1",
            "-m",
            "2G",
            "-display",
            "none",
            "-monitor",
            "none",
            "-no-reboot",
        ]);
        let mut backing = None;
        if boot == Boot::Source {
            if let Some(mode) = std::env::var_os("AOS_FP_SOURCE_RAM") {
                let mode = mode
                    .into_string()
                    .map_err(|_| anyhow::anyhow!("invalid RAM mode"))?;
                ensure!(
                    export.is_some()
                        && std::env::var_os("AOS_FP_STORAGE").is_some()
                        && matches!(mode.as_str(), "file" | "compare" | "damage"),
                    "source RAM requires a fenced v7 move and file, compare or damage"
                );
                let path = sockets.join("source.memory");
                ensure!(
                    !path.as_os_str().as_encoded_bytes().contains(&b','),
                    "unsafe RAM path"
                );
                let (file, path, cleanup) =
                    if std::env::var("AOS_FP_STAGE").as_deref() == Ok("stop-sealed") {
                        #[cfg(target_os = "linux")]
                        {
                            let (file, path) = checkpoint::backing::anonymous()?;
                            (file, path, None)
                        }
                        #[cfg(not(target_os = "linux"))]
                        bail!("stop-sealed requires Linux")
                    } else {
                        File::create_new(&path)?.set_len(2 << 30)?;
                        (File::open(&path)?, path.clone(), Some(path))
                    };
                cmd.arg("-object")
                    .arg(format!(
                        "memory-backend-file,id=source,size=2G,share=on,mem-path={}",
                        path.to_str().context("non-UTF8 memory path")?
                    ))
                    .args(["-machine", "memory-backend=source"]);
                backing = Some((file, mode, cleanup));
            }
        }
        if matches!(boot, Boot::StoppedImport | Boot::Standby) {
            ensure!(disk.is_some(), "import requires a private disk");
            let path = sockets.join("receiver.memory");
            ensure!(
                !path.try_exists()? && !path.as_os_str().as_encoded_bytes().contains(&b','),
                "unsafe memory path"
            );
            cmd.arg("-object")
                .arg(format!(
                    "memory-backend-file,id=receiver,size=2G,share=on,mem-path={}",
                    path.display()
                ))
                .args(["-machine", "memory-backend=receiver"]);
        }
        if incoming && disk.is_some() {
            let uart = sockets.join("target.uart");
            cmd.arg("-chardev")
                .arg(format!(
                    "socket,id=uart,path={},server=on,wait=off,logfile={}",
                    uart.display(),
                    log.display()
                ))
                .args(["-serial", "chardev:uart"]);
        } else {
            cmd.arg("-serial").arg(format!("file:{}", log.display()));
        }
        cmd.arg("-qmp").arg(format!("unix:{},server=on,wait=off",qmp.display()))
        .args(["-global","virtio-mmio.force-legacy=off","-chardev"])
        .arg(format!("socket,id=cc_pd_char,path={},server=on,wait=off",cc.display()))
        .args(["-device","virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0",
         "-device","virtserialport,bus=vser0.0,chardev=cc_pd_char,name=cc.0,nr=1",
         "-device","loader,file=_build/qemu_virt_aarch64/loader.elf,cpu-num=0",
         "-device","loader,file=_build/qemu_virt_aarch64/agentos.img,addr=0x48000000",
         "-device","virtio-net-device,netdev=net0,bus=virtio-mmio-bus.16,mac=02:00:00:00:00:01,ctrl_vq=off,mq=off",
         "-netdev"]).arg(format!("stream,id=net0,server=off,addr.type=unix,addr.path={}",sockets.join(if boot == Boot::Standby { "standby" } else { name }).display()));
        if let Some(path) = disk {
            ensure!(
                path.is_file() && !path.as_os_str().as_encoded_bytes().contains(&b','),
                "invalid private disk"
            );
            if let Some(uri) = export {
                ensure!(
                    matches!(boot, Boot::Source | Boot::Standby)
                        && uri.starts_with("nbd+unix:///")
                        && uri
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b":+/.?=_-".contains(&c)),
                    "invalid private export"
                );
                // Keep the short-lived export credential out of argv and the command log.
                let cfg = sockets.join(if boot == Boot::Source {
                    "drive.cfg"
                } else {
                    "standby.cfg"
                });
                writeln!(File::create_new(&cfg)?, "[drive \"hd0\"]\n if = \"none\"\n format = \"raw\"\n cache = \"writethrough\"\n file = \"{uri}\"")?;
                cmd.arg("-readconfig").arg(cfg);
            } else {
                cmd.arg("-drive").arg(format!(
                    "if=none,id=hd0,format=raw,cache=writethrough,file={}",
                    path.display()
                ));
            }
            cmd.args([
                "-device",
                "virtio-blk-device,drive=hd0,write-cache=off,bus=virtio-mmio-bus.8",
            ]);
        }
        if incoming {
            cmd.args(["-S", "-incoming", "defer"]);
        }
        let mut vm = run.launch(&mut cmd, name)?;
        let monitor = Monitor::open(&qmp, &mut vm)?;
        #[cfg(target_os = "linux")]
        let monitor = if std::env::var_os("AOS_LIVE_VCPU_PAIR").is_some() {
            ensure!(
                matches!(boot, Boot::Source | Boot::Standby)
                    && (accelerator == "tcg" || boot == Boot::Source)
                    && guest_clock::live()
                    && std::env::var_os("AOS_LIVE_RUNNER_SHA256").is_some(),
                "vCPU placement requires a fenced live TCG trial"
            );
            let mut monitor = monitor;
            checkpoint::place_vcpu(run, &mut monitor, &mut vm, name)?;
            monitor
        } else {
            monitor
        };
        let source_ram = if let Some((file, mode, path)) = backing {
            if let Some(path) = path {
                fs::remove_file(path)?;
            }
            Some((file, mode))
        } else {
            None
        };
        Ok(Self {
            source_ram,
            #[cfg(target_os = "linux")]
            storage: None,
            #[cfg(target_os = "linux")]
            destination: None,
            vm,
            monitor,
            cc,
            disk: export
                .map(PathBuf::from)
                .or_else(|| disk.map(Path::to_path_buf)),
        })
    }
    fn status(&mut self) -> Result<String> {
        let reply = self.monitor.call("query-status", json!({}))?;
        Ok(reply["status"]
            .as_str()
            .context("missing run state")?
            .to_owned())
    }
    fn capacity(&mut self) -> Result<u64> {
        let blocks = self.monitor.call("query-block", json!({}))?;
        if let Some(disk) = &self.disk {
            let b = &blocks[0]["inserted"];
            ensure!(
                blocks.as_array().is_some_and(|v| v.len() == 1)
                    && blocks[0]["device"] == "hd0"
                    && b["drv"] == "raw"
                    && b["file"] == json!(disk)
                    && b["ro"] == false
                    && b["image"]["virtual-size"] == 64 << 20
                    && b["cache"]["no-flush"] == false,
                "unexpected disk identity, mode, size or flush policy"
            );
        } else {
            ensure!(blocks == json!([]), "unexpected block backend");
        }
        let bytes = self.monitor.call("query-memory-size-summary", json!({}))?["base-memory"]
            .as_u64()
            .context("missing RAM")?;
        ensure!(
            bytes == 2 << 30
                && self
                    .monitor
                    .call("query-cpus-fast", json!({}))?
                    .as_array()
                    .is_some_and(|v| v.len() == 1 && v[0]["qom-type"] == "cortex-a57-arm-cpu"),
            "unsupported allocation or block backend"
        );
        Ok(bytes >> 20)
    }
    fn connect(&mut self) -> Result<CcClient> {
        connect_cc_client(&self.cc, Duration::from_secs(30), &mut self.vm.0)
    }
    fn challenge(
        &mut self,
        cc: &mut CcClient,
        profile: &HostProfilePlan,
        op: &str,
        marker: &str,
    ) -> Result<String> {
        ensure!(!op.contains(marker), "echoable marker");
        run_guest_console_command_capture(
            &self.cc,
            cc,
            0,
            "buildroot",
            Some(profile),
            op,
            marker,
            Duration::from_secs(40),
            &mut self.vm.0,
        )
    }
    fn quit(&mut self) -> Result<()> {
        self.monitor.quit(&mut self.vm)
    }
    fn crash(&mut self) -> Result<()> {
        self.vm.0.kill()?;
        ensure!(!self.vm.0.wait()?.success(), "expected node loss");
        Ok(())
    }
}

fn transfer(
    run: &Run,
    src: &mut Node,
    dst: &mut Node,
    sockets: &Path,
    suite: Suite,
    cluster: Option<&mut quorum::Cluster>,
) -> Result<Value> {
    let uri = format!("unix:{}", sockets.join("stream").display());
    let interrupt = matches!(suite, Suite::Interrupted | Suite::CheckpointAbort);
    if interrupt {
        src.monitor
            .call("migrate-set-parameters", json!({"max-bandwidth":8388608}))?;
    }
    let mut killed = false;
    dst.monitor.call("migrate-incoming", json!({"uri":uri}))?;
    ensure!(dst.status()? == "inmigrate", "destination not waiting");
    let start = Instant::now();
    src.monitor.call("stop", json!({}))?;
    ensure!(src.status()? == "paused", "source did not stop");
    run.event(json!({"phase":"frozen","owner":"source","epoch":1}))?;
    src.monitor.call("migrate", json!({"uri":uri}))?;
    let migration = loop {
        let m = src.monitor.call("query-migrate", json!({}))?;
        match m["status"].as_str() {
            Some("completed") if !interrupt => break m,
            Some("active")
                if interrupt && !killed && m["ram"]["transferred"].as_u64().unwrap_or(0) > 0 =>
            {
                dst.crash()?;
                killed = true;
                run.event(json!({"phase":"receiver-reaped","partial":m}))?;
            }
            Some("failed") if killed => {
                ensure!(src.status()? == "paused", "unexpected rollback state");
                run.event(json!({"phase":"abort","owner":"source","epoch":1,"migration":m}))?;
                src.monitor.call("cont", json!({}))?;
                ensure!(src.status()? == "running", "rollback failed");
                return Ok(json!({"rollback_ms":start.elapsed().as_millis()}));
            }
            Some("active" | "setup" | "device" | "pre-switchover" | "wait-unplug") => {}
            _ => bail!("migration failed: {m}"),
        }
        ensure!(
            start.elapsed() < Duration::from_secs(120),
            "transfer deadline"
        );
        sleep(Duration::from_millis(20));
    };
    while dst.status()? == "inmigrate" {
        ensure!(start.elapsed() < Duration::from_secs(125), "load deadline");
        sleep(Duration::from_millis(20));
    }
    let state = dst.status()?;
    ensure!(
        matches!(state.as_str(), "paused" | "prelaunch" | "finish-migrate"),
        "unexpected destination state {state}"
    );
    ensure!(src.status()? == "postmigrate", "unexpected source state");
    src.quit()?;
    run.event(json!({"phase":"source-reaped","owner":null,"migration":migration}))?;
    // Require a local receipt before releasing the target. Inject a real
    // ENOSPC after the point of no return. No writable disk is attached.
    let full = matches!(suite, Suite::Storage);
    let mut receipt = if full {
        File::options().write(true).open("/dev/full")?
    } else {
        File::create_new(run.dir.join("fence.json"))?
    };
    let recorded = receipt
        .write_all(b"{\"source_reaped\":true}\n")
        .and_then(|_| receipt.sync_all());
    if full {
        ensure!(
            recorded.is_err_and(|e| e.raw_os_error() == Some(libc::ENOSPC))
                && dst.status()? == state,
            "unexpected storage failure or running target"
        );
        dst.quit()?;
        return Ok(json!({"phase":"fence-storage-full","owner":null,"target_reaped":true}));
    }
    recorded?;
    File::open(&run.dir)?.sync_all()?;
    if let Some(cluster) = cluster {
        if let Err(error) = cluster.commit(run) {
            run.event(json!({"phase":"commit-refused","receiver":dst.status()?}))?;
            return Err(error);
        }
    }
    run.event(json!({"phase":"commit","epoch":2,"owner":"target"}))?;
    if matches!(suite, Suite::CheckpointLoss) {
        ensure!(
            dst.status()? == state,
            "target ran before failure injection"
        );
        dst.crash()?;
        run.event(json!({"phase":"target-reaped-after-commit","epoch":2}))?;
        return Ok(json!({"bytes":migration["ram"]["transferred"],"activated":false}));
    }
    dst.monitor.call("cont", json!({}))?;
    ensure!(dst.status()? == "running", "destination did not resume");
    Ok(
        json!({"stop_to_running_ms":start.elapsed().as_millis(),"bytes":migration["ram"]["transferred"]}),
    )
}

pub(super) fn test(run: &Run, suite: Suite) -> Result<Value> {
    supervise(run, suite, None)
}

// Use the same end-to-end guest transaction for the ordinary, replacement
// and spare trials. Both ends must agree before opening the private switch.
fn measure_application(suite: Suite, writes: bool) -> bool {
    writes
        && matches!(
            suite,
            Suite::CheckpointWarm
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
                | Suite::CheckpointWarmRetry
                | Suite::CheckpointWarmWritesSpare
                | Suite::CheckpointSpareCorrupt
                | Suite::CheckpointSpareDisk
        )
}

pub(super) fn supervise(
    run: &Run,
    suite: Suite,
    attached: Option<quorum::Cluster>,
) -> Result<Value> {
    let observe = checkpoint::fp::observation()?;
    let resident_mode = resident::mode(suite)?;
    if let Some(mode) = &observe {
        ensure!(
            matches!(suite, Suite::CheckpointFpBoard | Suite::CheckpointFpMove),
            "AOS_FP_OBSERVE requires checkpoint-fp-board or checkpoint-fp-move"
        );
        run.event(json!({"phase":"fp-observation","mode":mode}))?;
    }
    if matches!(suite, Suite::CheckpointLoad) {
        return checkpoint::load(run);
    }
    // Reuse the same ownership and failure paths with optional guest writes.
    let (suite, writes) = match suite {
        Suite::CheckpointWarmWrites => (Suite::CheckpointWarm, true),
        Suite::CheckpointWarmWritesAbort => (Suite::CheckpointWarmAbort, true),
        Suite::CheckpointWarmWritesRetry => (Suite::CheckpointWarmRetry, true),
        Suite::CheckpointWarmWritesLoss => (Suite::CheckpointWarmLoss, true),
        Suite::CheckpointWarmWritesRecovery
        | Suite::CheckpointDiskRecovery
        | Suite::CheckpointDiskUncertain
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
        | Suite::CheckpointDiskBudget
        | Suite::CheckpointReplicaCut
        | Suite::CheckpointRamReject
        | Suite::CheckpointRamLate
        | Suite::CheckpointReplicaSlow
        | Suite::CheckpointDiskAfterCommit
        | Suite::CheckpointWarmWritesSpare
        | Suite::CheckpointSpareCorrupt
        | Suite::CheckpointSpareDisk
        | Suite::CheckpointRamLoss
        | Suite::CheckpointClaimTimeout
        | Suite::CheckpointReadbackOutage
        | Suite::CheckpointControllerRestart
        | Suite::CheckpointControllerLoss => (suite, true),
        other => (other, false),
    };
    if checkpoint::job::profile()?.is_some() {
        ensure!(
            if checkpoint::job::direct_clock() {
                attached.is_none() && matches!(suite, Suite::CheckpointFpMove)
            } else {
                attached
                    .as_ref()
                    .is_some_and(quorum::Cluster::storage_trial)
            },
            "job profile requires attached supervisor or independent clock move"
        );
    }
    let plan = checkpoint::copy_plan(
        suite,
        writes,
        attached
            .as_ref()
            .is_some_and(quorum::Cluster::storage_trial),
    )?;
    if let Some(value) = std::env::var_os("AOS_RECEIVER_CPU") {
        ensure!(
            cfg!(target_os = "linux") && value == "1" && measure_application(suite, writes),
            "AOS_RECEIVER_CPU requires 1 and a Linux application receipt trial"
        );
    }
    let checkpoint = matches!(
        suite,
        Suite::Checkpoint
            | Suite::CheckpointIdle
            | Suite::CheckpointFpBoard
            | Suite::CheckpointFpDamage
            | Suite::CheckpointImport
            | Suite::CheckpointExecute
            | Suite::CheckpointExecuteQuorum
            | Suite::CheckpointExecuteLoss
            | Suite::CheckpointWarm
            | Suite::CheckpointWarmLoss
            | Suite::CheckpointDiskRecovery
            | Suite::CheckpointDiskUncertain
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
            | Suite::CheckpointDiskBudget
            | Suite::CheckpointReplicaCut
            | Suite::CheckpointRamReject
            | Suite::CheckpointRamLate
            | Suite::CheckpointReplicaSlow
            | Suite::CheckpointDiskAfterCommit
            | Suite::CheckpointWarmWritesRecovery
            | Suite::CheckpointClaimTimeout
            | Suite::CheckpointReadbackOutage
            | Suite::CheckpointControllerRestart
            | Suite::CheckpointControllerLoss
            | Suite::CheckpointWarmAbort
            | Suite::CheckpointWarmRetry
            | Suite::CheckpointWarmWritesSpare
            | Suite::CheckpointSpareCorrupt
            | Suite::CheckpointSpareDisk
            | Suite::CheckpointRamLoss
            | Suite::CheckpointAbort
            | Suite::CheckpointQuorum
            | Suite::CheckpointLoss
            | Suite::CheckpointRecovery
    );
    let mut build = vec!["build", "TARGET_ARCH=aarch64", "GUEST_OS=buildroot"];
    if checkpoint {
        build.push("GUEST_EXPORT_TEST=1");
        build.push(plan.source_block.build());
        match checkpoint::fp::version(suite) {
            6 => build.push("GUEST_FP_TEST=1"),
            7 => build.push("GUEST_FP_TEST=7"),
            _ => {}
        }
    }
    if !attached
        .as_ref()
        .is_some_and(quorum::Cluster::observer_build)
    {
        run.make("build", &build)?;
    }
    let profile = buildroot_profile(run)?;
    let sockets = private_dir().tempdir()?;
    let id = if let Some(c) = &attached {
        c.instance.clone()
    } else {
        format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        )
    };
    run.event(json!({"instance":id,"qemu":output(Command::new("qemu-system-aarch64").arg("--version"))?,"image":sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))?}))?;
    let mut cluster = if attached.is_some() {
        attached
    } else if matches!(
        suite,
        Suite::Cluster
            | Suite::ClusterCooldown
            | Suite::ClusterRestart
            | Suite::CheckpointExecuteQuorum
            | Suite::CheckpointExecuteLoss
            | Suite::CheckpointWarm
            | Suite::CheckpointWarmLoss
            | Suite::CheckpointDiskRecovery
            | Suite::CheckpointDiskUncertain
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
            | Suite::CheckpointDiskBudget
            | Suite::CheckpointReplicaCut
            | Suite::CheckpointRamReject
            | Suite::CheckpointRamLate
            | Suite::CheckpointReplicaSlow
            | Suite::CheckpointDiskAfterCommit
            | Suite::CheckpointWarmWritesRecovery
            | Suite::CheckpointClaimTimeout
            | Suite::CheckpointReadbackOutage
            | Suite::CheckpointControllerRestart
            | Suite::CheckpointControllerLoss
            | Suite::CheckpointWarmAbort
            | Suite::CheckpointWarmRetry
            | Suite::CheckpointWarmWritesSpare
            | Suite::CheckpointSpareCorrupt
            | Suite::CheckpointSpareDisk
            | Suite::CheckpointRamLoss
            | Suite::CheckpointQuorum
            | Suite::CheckpointLoss
            | Suite::CheckpointRecovery
    ) {
        Some(quorum::Cluster::start(
            run,
            &id,
            plan.reserved_receiver
                || matches!(
                    suite,
                    Suite::CheckpointWarmWritesSpare
                        | Suite::CheckpointSpareCorrupt
                        | Suite::CheckpointSpareDisk
                        | Suite::CheckpointFpSpare
                        | Suite::CheckpointFpExhaust
                ),
        )?)
    } else {
        None
    };
    let mut resident = resident_mode
        .map(|mode| resident::Resident::start(run, &profile, &id, mode))
        .transpose()?;
    let receipt = measure_application(suite, writes);
    #[cfg(target_os = "linux")]
    let retained = std::env::var_os("AOS_FP_GATEWAY").is_some();
    #[cfg(not(target_os = "linux"))]
    let retained = false;
    let (mut switch, mut peer) = if retained {
        ensure!(
            receipt && cluster.as_ref().is_some_and(quorum::Cluster::storage_trial),
            "gateway requires attached storage controller"
        );
        #[cfg(target_os = "linux")]
        {
            (None, gateway::attach(sockets.path())?)
        }
        #[cfg(not(target_os = "linux"))]
        bail!("gateway requires Linux")
    } else {
        let (switch, peer) = private_network(
            run,
            sockets.path(),
            receipt,
            checkpoint::fp::enabled(suite) && !plan.stream,
        )?;
        if plan.stream {
            ensure!(
                !sockets.path().join("fp").try_exists()?,
                "unexpected probe socket"
            );
            run.event(json!({"phase":"stock-network","probe_forward":false}))?;
        }
        (Some(switch), peer)
    };
    let disk = sockets.path().join("source.raw");
    if checkpoint {
        File::create_new(&disk)?.set_len(64 << 20)?;
    }
    #[cfg(target_os = "linux")]
    let storage =
        volume::epoch::fenced::Source::start(run, sockets.path(), &id, suite, plan.retain_online)?;
    #[cfg(target_os = "linux")]
    let uri = storage.as_ref().map(|s| s.uri());
    #[cfg(not(target_os = "linux"))]
    let uri = {
        ensure!(
            std::env::var_os("AOS_FP_STORAGE").is_none(),
            "storage test requires Linux"
        );
        None
    };
    let mut src = Node::start_inner(
        run,
        sockets.path(),
        Boot::Source,
        checkpoint.then_some(&disk),
        uri,
    )?;
    #[cfg(target_os = "linux")]
    {
        src.storage = storage;
    }
    let mut cc = src.connect()?;
    let login = wait_for_guest_console_login_on_cc(
        &src.cc,
        &mut cc,
        0,
        "buildroot",
        Some(&profile),
        Duration::from_secs(150),
        &mut src.vm.0,
        None,
    )?;
    run.event(json!({"login":login,"epoch":1,"owner":"source"}))?;
    if guest_clock::live() {
        // Measure the actual boot parameter before starting any timed work.
        let output = src.challenge(&mut cc,&profile,
            r#"read -r bootargs </proc/cmdline && printf 'source-%s %s\n' bootargs "$bootargs" && printf 'boot-%s\n' checked"#,
            "boot-checked")?;
        let mut lines = output
            .lines()
            .filter_map(|line| line.trim().strip_prefix("source-bootargs "));
        let args = lines.next().context("missing Buildroot kernel arguments")?;
        ensure!(
            lines.next().is_none() && args == "console=hvc0 panic=-1 initramfs_async=0",
            "unexpected live Buildroot command line: {args:?}"
        );
        run.event(json!({"phase":"source-bootargs","value":args}))?;
    }

    let body = id.repeat(1024);
    let digest = format!("{:x}", Sha256::digest(body.as_bytes()));
    // Interactive ash can reap a completed job before the next CC command.
    // Require successful completion in this fresh guest and verify the bytes
    // independently, even when the console reconnects after the download.
    let report = if checkpoint::job::traced()? {
        checkpoint::job::setup(&mut src, &mut cc, &profile)?;
        checkpoint::job::REPORT
    } else if receipt {
        " && read a x </proc/uptime && sum=$(sha256sum /tmp/data) && read b x </proc/uptime \
          && wget -q -O /tmp/response http://10.0.2.100:81/${sum%% *} \
          && read c x </proc/uptime && echo $a $b $c >/tmp/http-times"
    } else {
        ""
    };
    let hold = if observe.as_deref() == Some("held") {
        " && touch /tmp/served && (while ! test -e /tmp/release; do sleep 1; done)"
    } else {
        ""
    };
    super::super::cc_send_console_line(
        &mut cc,
        0,
        format!(
            "(wget -q -O /tmp/data http://10.0.2.100/{id}{report}{hold} && touch /tmp/fetched) &"
        )
        .as_bytes(),
    )?;
    let mut request = Vec::new();
    let start = Instant::now();
    while !request.ends_with(b"\r\n\r\n") {
        ensure!(
            request.len() < 4096 && start.elapsed() < Duration::from_secs(15),
            "HTTP request deadline"
        );
        let mut b = [0];
        peer.read_exact(&mut b)?;
        request.push(b[0]);
    }
    ensure!(
        request.starts_with(format!("GET /{id} HTTP/").as_bytes()),
        "wrong HTTP request"
    );
    fs::write(run.dir.join("request.http"), request)?;
    write!(
        peer,
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    peer.write_all(&body.as_bytes()[..body.len() / 2])?;
    if checkpoint {
        return checkpoint::test(
            run,
            (suite, writes, plan),
            (src, cc),
            &profile,
            &id,
            peer,
            cluster,
        );
    }
    let prepare = format!(
        "token={id}; echo $token >/tmp/w; while ! test -s /tmp/data; do sleep 1; done; \
        read t z </proc/uptime; printf 'before-%s %s %s END-%s\\n' $token $$ $t ready"
    );
    let before = src.challenge(&mut cc, &profile, &prepare, "END-ready")?;
    fs::write(run.dir.join("before.console"), &before)?;
    if matches!(suite, Suite::Partition) {
        let switch = switch.as_mut().context("missing partition switch")?;
        switch.0.kill()?;
        switch.0.wait()?;
        let denial = src.challenge(
            &mut cc,
            &profile,
            "if ! ping -c 1 -W 3 10.0.2.2; then printf 'isolated-%s done-%s\\n' $token now; fi",
            "done-now",
        )?;
        fs::write(run.dir.join("partition.console"), &denial)?;
        ensure!(
            denial.contains(&format!("isolated-{id}")) && src.status()? == "running",
            "source lost"
        );
        src.quit()?;
        return Ok(json!({"id":id,"scope":"gateway loss, CC survived","transfer_attempted":false}));
    }
    let mut policy = placement::Policy::default();
    if let Some(cluster) = &mut cluster {
        if let Some(board) = &mut resident {
            let load = board.decide(run, &mut policy, &mut src, false)?;
            #[cfg(target_os = "linux")]
            cluster.bind_capacity(
                run,
                load,
                match resident_mode {
                    Some(resident::Mode::StaleReserve) => Some("reserved-1"),
                    Some(resident::Mode::StaleCommit) => Some("target-2"),
                    Some(resident::Mode::StaleRelease | resident::Mode::Reconcile(_)) => {
                        Some("released")
                    }
                    _ => None,
                },
            )?;
            #[cfg(not(target_os = "linux"))]
            let _ = load;
        } else {
            let mut recommended = false;
            for _ in 0..3 {
                sleep(Duration::from_millis(250));
                let mib = src.capacity()?;
                recommended = policy.recommend(Instant::now(), mib, 2048, 4096);
                run.event(
                    json!({"reserved_mib":mib,"budgets_mib":[2048,4096],"recommend":recommended}),
                )?;
            }
            ensure!(recommended, "no stable allocation imbalance");
        }
        if let Err(error) = cluster.reserve(run) {
            run.event(json!({"phase":"reservation-refused","source":src.status()?}))?;
            return Err(error);
        }
    }
    let writer = "i=0; (while test $i -lt 120 && test ! -e /tmp/stop; do echo $i >>/tmp/count || exit 1; \
        i=$((i+1)); sleep 1; done; touch /tmp/written) & while ! test -s /tmp/count; do sleep 1; done; \
        printf 'writer-%s\\n' started";
    src.challenge(&mut cc, &profile, writer, "writer-started")?;
    let requested = Instant::now();
    let mut dst = Node::start(run, sockets.path(), Boot::BoardStream, None)?;
    ensure!(
        src.capacity()? == dst.capacity()?
            && src.monitor.call("query-version", json!({}))?
                == dst.monitor.call("query-version", json!({}))?,
        "incompatible receiver"
    );
    let interrupted = matches!(suite, Suite::Interrupted);
    let timing = transfer(
        run,
        &mut src,
        &mut dst,
        sockets.path(),
        suite,
        cluster.as_mut(),
    )?;
    run.event(timing.clone())?;
    if matches!(suite, Suite::Storage) {
        return Ok(json!({"scope":"local receipt ENOSPC","id":id,"transfer":timing}));
    }
    if cluster.is_some() {
        policy.moved(Instant::now());
        if let Some(board) = &mut resident {
            board.decide(run, &mut policy, &mut dst, true)?;
            run.event(json!({"allocated_percent":[50,50],"reverse":false}))?;
        } else {
            for _ in 0..3 {
                sleep(Duration::from_millis(250));
                ensure!(
                    !policy.recommend(Instant::now(), dst.capacity()?, 4096, 2048),
                    "reverse migration"
                );
            }
            run.event(json!({"allocated_percent":[0,50],"reverse":false}))?;
        }
    }
    #[cfg(target_os = "linux")]
    let reaped_source = if let Some(resident::Mode::Reconcile(mode)) = resident_mode {
        ensure!(
            src.vm.0.try_wait()?.is_some_and(|s| s.success()),
            "source still active"
        );
        Some((src.vm.0.id(), mode))
    } else {
        None
    };
    let (active, mut remote) = if interrupted {
        (&mut src, cc)
    } else {
        drop(cc);
        let remote = dst.connect()?;
        (&mut dst, remote)
    };
    peer.write_all(&body.as_bytes()[body.len() / 2..])?;
    let data = active.challenge(
        &mut remote,
        &profile,
        "while ! test -e /tmp/fetched; do sleep 1; done; sha256sum /tmp/data && printf 'transfer-%s\\n' done",
        "transfer-done",
    )?;
    fs::write(run.dir.join("payload.console"), &data)?;
    ensure!(data.contains(&digest), "guest payload mismatch");
    run.event(json!({"request_to_payload_ms":requested.elapsed().as_millis()}))?;
    let written = active.challenge(
        &mut remote,
        &profile,
        "sleep 2; touch /tmp/stop; while ! test -e /tmp/written; do sleep 1; done; cat /tmp/count && printf 'writes-%s\\n' done",
        "writes-done",
    )?;
    fs::write(run.dir.join("writes.console"), &written)?;
    let numbers: Vec<_> = written
        .lines()
        .filter_map(|l| l.trim().parse::<usize>().ok())
        .collect();
    ensure!(
        (2..120).contains(&numbers.len()) && numbers.iter().copied().eq(0..numbers.len()),
        "writer sequence"
    );
    run.event(json!({"volatile_writes":numbers.len()}))?;
    peer.set_nonblocking(true)?;
    let mut extra = [0];
    match peer.read(&mut extra) {
        Ok(0) => {}
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        _ => bail!("unexpected HTTP retry"),
    }
    run.event(json!({"http_bytes":body.len(),"sha256":digest}))?;
    let after=active.challenge(&mut remote,&profile,"read now z </proc/uptime; test \"$token\" = \"$(cat /tmp/w)\" && ping -c 3 -W 5 10.0.2.2 && printf 'after-%s %s %s END-%s\\n' $token $$ $now resumed","END-resumed")?;
    fs::write(run.dir.join("after.console"), &after)?;
    let (pid, t) = witness(&before, &format!("before-{id}"))?;
    let (pid2, t2) = witness(&after, &format!("after-{id}"))?;
    ensure!(pid == pid2 && t2 >= t, "shell or clock discontinuity");
    let retired = resident
        .map(|board| board.finish(run, &profile, &id))
        .transpose()?;
    #[cfg(not(target_os = "linux"))]
    let _ = retired;
    #[cfg(target_os = "linux")]
    if let Some((source, mode)) = reaped_source {
        let store = cluster.as_mut().context("missing quorum")?;
        store.probe_live_release(run)?;
        if mode == quorum::PairRecovery::ExpireLive {
            store.cooldown(run)?;
            store.probe_expired_release(run)?;
            let text=active.challenge(&mut remote,&profile,
                r#"test "$token" = "$(cat /tmp/w)" && read now z </proc/uptime && printf 'late-%s %s %s END-%s\n' "$token" $$ $now late"#,"END-late")?;
            fs::write(run.dir.join("late.console"), &text)?;
            let (current, now) = witness(&text, &format!("late-{id}"))?;
            ensure!(current == pid && now > t2, "guest changed after expiry");
            run.event(json!({"phase":"live-after-expiry","shell":pid,"uptime":now}))?;
        }
        ensure!(active.status()? == "running", "target lost before exit");
        active.quit()?;
        store.retire_pair(
            run,
            [
                source,
                retired.context("no resident exit")?,
                active.vm.0.id(),
            ],
            mode,
        )?;
        return Ok(
            json!({"scope":"local pair release after voter restart","id":id,"shell":pid,"time":[t,t2],"transfer":timing}),
        );
    }
    if matches!(suite, Suite::ClusterRestart) {
        let store = cluster.as_mut().context("missing control store")?;
        let start = Instant::now();
        let records = store.crash_store(run)?;
        let mut last = t2;
        let mut probe = |phase: &str| -> Result<()> {
            let response = active.challenge(&mut remote, &profile,
                &format!("test \"$token\" = \"$(cat /tmp/w)\" && ping -c 2 -W 5 10.0.2.2 && read now z </proc/uptime && printf '{phase}-%s %s %s END-%s\\n' $token $$ $now {phase}"),
                &format!("END-{phase}"))?;
            fs::write(run.dir.join(format!("{phase}.console")), &response)?;
            let (current, now) = witness(&response, &format!("{phase}-{id}"))?;
            ensure!(current == pid && now > last, "guest changed during {phase}");
            last = now;
            run.event(json!({"guest":phase,"shell":pid,"uptime":now}))
        };
        probe("offline")?;
        store.restart_store(run, records)?;
        let restored = start.elapsed().as_millis();
        probe("online")?;
        active.quit()?;
        ensure!(active.vm.0.try_wait()?.is_some(), "target still running");
        store.release(run)?;
        return Ok(json!({"scope":"etcd process loss, controller survived",
            "restore_probe_ms":restored,"id":id,"shell":pid,"time":[t,t2,last],"transfer":timing}));
    }
    if matches!(suite, Suite::ClusterCooldown) {
        let store = cluster.as_mut().context("missing control store")?;
        let elapsed = store.cooldown(run)?;
        let response=active.challenge(&mut remote,&profile,
            "test \"$token\" = \"$(cat /tmp/w)\" && ping -c 2 -W 5 10.0.2.2 && read now z </proc/uptime && printf 'stable-%s %s %s END-%s\\n' $token $$ $now stable",
            "END-stable")?;
        fs::write(run.dir.join("stable.console"), &response)?;
        let (current, now) = witness(&response, &format!("stable-{id}"))?;
        ensure!(
            current == pid && now > t2,
            "guest changed while cooling down"
        );
        active.quit()?;
        ensure!(active.vm.0.try_wait()?.is_some(), "target still running");
        store.release_after_expiry(run)?;
        return Ok(
            json!({"scope":"emulated board, real lease expiry, no reverse launch",
            "cooldown_observed_ms":elapsed,"id":id,"shell":pid,"time":[t,t2,now],"transfer":timing}),
        );
    }
    if matches!(suite, Suite::Recovery) {
        let start = Instant::now();
        active.crash()?;
        run.event(json!({"phase":"target-reaped","owner":null}))?;
        // Fresh gateway and sockets. A cold boot cannot inherit a TCP session.
        drop(switch);
        let fresh = private_dir().tempdir()?;
        let (_gateway, _peer) = network(run, fresh.path())?;
        fs::rename(
            run.dir.join("source.serial"),
            run.dir.join("original.serial"),
        )?;
        let mut cold = Node::start(run, fresh.path(), Boot::Source, None)?;
        let mut client = cold.connect()?;
        wait_for_guest_console_login_on_cc(
            &cold.cc,
            &mut client,
            0,
            "buildroot",
            Some(&profile),
            Duration::from_secs(120),
            &mut cold.vm.0,
            None,
        )?;
        let report = cold.challenge(&mut client,&profile,
            "test ! -e /tmp/w && test ! -e /tmp/data && ping -c 3 -W 5 10.0.2.2 && printf 'cold-%s\\n' empty", "cold-empty")?;
        fs::write(run.dir.join("cold.console"), report)?;
        run.event(json!({"phase":"cold","epoch":3,"owner":"source","elapsed_ms":start.elapsed().as_millis()}))?;
        cold.quit()?;
    } else {
        active.quit()?;
        if let Some(cluster) = &mut cluster {
            cluster.release(run)?;
        }
    }
    Ok(
        json!({"scope":if resident_mode.is_some() {"two local emulated boards, one moving, volatile Buildroot"} else {"one local emulated board, volatile Buildroot, no persistent volumes"},"id":id,"shell":pid,"time":[t,t2],"transfer":timing}),
    )
}

pub(super) fn witness(s: &str, marker: &str) -> Result<(u32, f64)> {
    let mut fields = s
        .split_once(marker)
        .context("missing instance")?
        .1
        .split_whitespace();
    let pid = fields.next().context("pid")?.parse()?;
    let time: f64 = fields.next().context("time")?.parse()?;
    ensure!(pid > 0 && time.is_finite() && time >= 0., "bad witness");
    Ok((pid, time))
}
fn buildroot_profile(run: &Run) -> Result<HostProfilePlan> {
    let profiles = run.root.join("guest-profiles");
    let mut profile = cmd_guest_profile::host_profile_plan(&profiles, Path::new("buildroot.toml"))?;
    // Allow bounded ARP/link startup. Every subsequent operation still needs live TCP and ICMP.
    profile.console.probe_line = Some("ifconfig eth0 10.0.2.15 up && ping -c 3 -W 5 10.0.2.2 && printf 'agentos-net-%s\\n' roundtrip".into());
    Ok(profile)
}

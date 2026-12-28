use super::*;

#[cfg(target_os = "linux")]
fn dispatch_guard(id: &str, owner: &str, epoch: u32, pid: u32, cut: &str) -> String {
    format!(
        r#"value("owner") = "{id}-{owner}"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
value("fence/{id}/destination-{epoch}") = "{pid}-{cut}"
version("fence/{id}/destination-{epoch}") = "1"
version("fence/{id}/retired-{epoch}") = "0"
version("activation/{id}/{owner}") = "0""#
    )
}

// Fault injection only. Probe both predicates without publishing intent.
#[cfg(target_os = "linux")]
fn rewrite_paused_grant(run: &Run, store: &mut quorum::Cluster, cut: &str, pid: u32) -> Result<()> {
    let id = &store.instance;
    let guard = dispatch_guard(id, "target-2", 2, pid, cut);
    let grant = format!("fence/{id}/destination-2");
    let old = format!(
        r#"value("owner") = "{id}-target-2"
value("{grant}") = "{pid}-{cut}"
version("fence/{id}/retired-2") = "0"
version("activation/{id}/target-2") = "0""#
    );
    store.transition(
        run,
        Some("target-2"),
        Some("rewrite-grant"),
        true,
        &guard,
        &format!("put {grant} {pid}-{cut}"),
    )?;
    store.transition(
        run,
        Some("target-2"),
        Some("value-only-probe"),
        true,
        &old,
        "get owner",
    )?;
    store.transition(
        run,
        Some("target-2"),
        Some("dispatch-probe"),
        false,
        &guard,
        "get owner",
    )?;
    run.event(json!({"phase":"rewritten-grant-refused","pid":pid,"cut":cut}))
}

#[derive(Clone, Copy)]
pub(super) enum SeedStage {
    Serial,
    Parallel,
    Damage,
    Fence,
    FenceDamage,
    Verified(FenceRead),
}

// Irreversible before the first possible receiver execution. Never
// infer non-execution from an absent event or a dead controller.
#[cfg(target_os = "linux")]
fn target_dispatch(
    run: &Run,
    store: &mut quorum::Cluster,
    cut: &str,
    pid: u32,
    recovered: bool,
) -> Result<()> {
    if recovered && store.delegated_activation(cut, pid)? {
        return run.event(
            json!({"phase":"dispatch-intent","epoch":3,"pid":pid,"cut":cut,"observer":true}),
        );
    }
    let id = &store.instance;
    let (owner, epoch) = if recovered {
        ("recovered-3", 3)
    } else {
        ("target-2", 2)
    };
    let record = format!("activation/{id}/{owner}");
    let guard = dispatch_guard(id, owner, epoch, pid, cut);
    let op = format!("put {record} {pid}-{cut}");
    store.transition(run, Some(owner), Some("dispatch"), true, &guard, &op)?;
    if recovered || store.storage_trial() {
        store.transition(run, Some(owner), Some("dispatch"), false, &guard, &op)?;
    }
    run.event(json!({"phase":"dispatch-intent","epoch":epoch,"pid":pid,"cut":cut}))
}

pub(super) enum Reload {
    Disabled,
    Sealed(tempfile::TempDir, String),
    // Only the original private network sockets survive the reload.
    Admitted(PathBuf),
}

pub(super) struct Live<'a> {
    pub reload: Reload,
    pub final_stop: Option<(u128, u128)>,
    pub vectors: bool,
    pub stock: Option<(u32, u64, u64)>,
    pub reader: Option<fp::Reader>,
    pub pair: Option<fp::Pair>,
    pub version: u64,
    pub damage_vectors: bool,
    // One already admitted receiver. The flag injects damage on it too.
    pub fp_spare: Option<(warm::Standby, bool)>,
    pub fp_stage: Option<bool>,
    pub seed_stage: Option<SeedStage>,
    pub replacement: Option<Value>,
    pub parallel_verify: bool,
    pub damage_seed: bool,
    pub disk_after_commit: bool,
    pub application_receipt: bool,
    pub held_since: Option<Instant>,
    pub controller: Option<quorum::Trial>,
    pub recovery: Option<RecoveryBoot>,
    pub(super) cold_loss: Option<ColdLoss>,
    pub last_write: Option<writes::Window>,
    pub writer: Option<u32>,
    pub image: String,
    pub cluster: Option<&'a mut quorum::Cluster>,
    // The replacement lacks a host timestamp for the last pre-crash write.
    pub admission: Option<(u64, u64)>,
    pub grant_loss: bool,
    pub grant_rewrite: bool,
    pub loss: bool,
    pub standby: Option<warm::Standby>,
    pub peer: UnixStream,
    pub profile: &'a HostProfilePlan,
    pub pid: u32,
    pub uptime: f64,
    pub start: Instant,
}

// Frame addresses and host extent layout are local. Include the guest
// component digests and frozen counter state in the ownership transaction.
pub(super) fn cut_id(id: &str, image: &str, guest: &Value, disk: &str) -> String {
    let mut fields = json!([
        "independent-v1",
        id,
        image,
        disk,
        guest["format"],
        guest["ram_sha256"],
        guest["cpu_sha256"],
        guest["devices_sha256"],
        guest["interrupts_sha256"],
        guest["counter_hz"],
        guest["virtual_ticks"]
    ]);
    if let Some(pin) = guest.get("fp_sha256") {
        fields.as_array_mut().unwrap().push(pin.clone());
    }
    format!("{:x}", Sha256::digest(fields.to_string().as_bytes()))
}

pub(super) fn receiver_services(profile: &str) -> Result<Vec<&'static str>> {
    let mut services = Vec::new();
    let combined = matches!(
        profile,
        "seven"
            | "seven-vcpu"
            | "seven-vmm"
            | "seven-refill"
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
            | "seven-net10-guest36"
            | "eight"
    );
    if combined || profile == "net" {
        services.extend(["net_pd", "net_virt"]);
    }
    if combined || profile == "serial" {
        services.extend(["serial_pd", "serial_virt"]);
    }
    if combined || profile == "block" {
        services.extend(["virtio_blk", "blk_virt", "block_pd"]);
    }
    if matches!(profile, "eight" | "log") {
        services.push("log_drain");
    }
    ensure!(
        !services.is_empty() || profile == "default",
        "unknown receiver period profile"
    );
    services.sort_unstable();
    Ok(services)
}

pub(in super::super::super) fn check_period(serial: &str, profile: &str) -> Result<Value> {
    let mut cadence = serial
        .lines()
        .filter_map(|s| s.strip_prefix("[rt] receiver primary VMM and guest "));
    let fast = profile == "seven-refill-10ms";
    let io10 = profile == "seven-io10";
    let ring = matches!(
        profile,
        "seven-ring"
            | "seven-path"
            | "seven-net20"
            | "seven-net20-guest36"
            | "seven-net20-guest56"
            | "seven-net20-guest56-blk2"
            | "seven-net20-guest36-blk50"
            | "seven-net10-guest36"
    );
    ensure!(
        serial
            .lines()
            .filter(|line| *line == "[import] receiver private log ring ready")
            .count()
            == usize::from(ring),
        "receiver ring configuration mismatch"
    );
    let guest40 = profile == "seven-guest40" || io10 || ring;
    let refill = profile == "seven-refill" || fast || guest40;
    let monitor = profile == "seven-vmm" || profile == "seven-refill" || guest40;
    let mut capacity = serial
        .lines()
        .filter_map(|s| s.strip_prefix("[rt] receiver guest extra refills "));
    ensure!(
        capacity.next()
            == refill.then_some(
                if matches!(
                    profile,
                    "seven-net20-guest36" | "seven-net20-guest36-blk50" | "seven-net10-guest36"
                ) {
                    "56 3600/10000"
                } else if profile == "seven-net20-guest56-blk2" {
                    "56 5600/10000 secondary 2000/100000"
                } else if profile == "seven-net20-guest56" {
                    "56 5600/10000 secondary 5000/100000"
                } else if guest40 {
                    "56 40000/100000"
                } else if fast {
                    "56 2500/10000"
                } else {
                    "56 25000/100000"
                }
            )
            && capacity.next().is_none(),
        "unexpected receiver guest refill capacity"
    );
    let mut monitors = serial
        .lines()
        .filter_map(|s| s.strip_prefix("[rt] receiver primary VMM only "));
    ensure!(
        monitors.next() == monitor.then_some(if guest40 { "1000/10000" } else { "2500/10000" })
            && monitors.next().is_none(),
        "unexpected receiver VMM-only scheduling period"
    );
    let short = profile == "seven-vcpu" || fast;
    ensure!(
        cadence.next() == short.then_some("2500/10000") && cadence.next().is_none(),
        "unexpected receiver VMM or guest scheduling period"
    );
    let mut bound = Vec::new();
    for line in serial
        .lines()
        .filter_map(|s| s.strip_prefix("[rt] receiver "))
    {
        if line.as_bytes().first().is_some_and(u8::is_ascii_digit) {
            let (share, name) = line.split_once(' ').context("missing receiver service")?;
            let expected = if io10 {
                "100/10000"
            } else if profile == "seven-net20-guest56-blk2"
                && matches!(name, "block_pd" | "blk_virt" | "virtio_blk")
            {
                "2000/100000"
            } else if profile == "seven-net20-guest36-blk50"
                && matches!(name, "block_pd" | "blk_virt" | "virtio_blk")
            {
                "500/50000"
            } else if matches!(name, "net_pd" | "net_virt") {
                match profile {
                    "seven-net10-guest36" => "300/10000",
                    "seven-net20-guest56"
                    | "seven-net20-guest56-blk2"
                    | "seven-net20-guest36"
                    | "seven-net20-guest36-blk50" => "600/20000",
                    "seven-net20" => "200/20000",
                    _ => "1000/100000",
                }
            } else {
                "1000/100000"
            };
            ensure!(
                share == expected,
                "wrong receiver service reservation for {name}"
            );
            bound.push(name);
        }
    }
    bound.sort_unstable();
    ensure!(
        bound == receiver_services(profile)?,
        "receiver period mismatch for {profile}: {bound:?}"
    );
    let mut result = json!({"receiver_period":profile,"short_services":bound,"short_vcpu":short,"short_monitor_only":monitor,"guest_extra_refills":if refill {56}else{0},"extra_sc_bytes":(bound.len() + usize::from(monitor || fast) + usize::from(refill)) * (1024 - 128)});
    let mut markers = serial.match_indices("[import] standby block");
    if let Some((pos, _)) = markers.next() {
        ensure!(
            profile == "seven-net20-guest36"
                && markers.next().is_none()
                && serial[..pos].ends_with('\n')
                && serial[pos..].lines().next() == Some("[import] standby block zero verified")
                && serial[pos..].contains("[import] receiver private log ring ready"),
            "invalid standby read marker"
        );
        result["standby_read"] = json!(true);
    }
    Ok(result)
}

fn period_profile() -> Result<String> {
    let value = std::env::var_os("AOS_RECEIVER_PERIOD").unwrap_or_else(|| "default".into());
    let profile = value
        .into_string()
        .map_err(|_| anyhow::anyhow!("invalid receiver period"))?;
    receiver_services(&profile)?;
    ensure!(
        !matches!(
            profile.as_str(),
            "seven-ring"
                | "seven-path"
                | "seven-net20"
                | "seven-net20-guest36"
                | "seven-net20-guest56"
                | "seven-net20-guest56-blk2"
                | "seven-net20-guest36-blk50"
                | "seven-net10-guest36"
        ) || guest_clock::live(),
        "diagnostic logging requires live pages"
    );
    Ok(profile)
}

fn ipc_pressure() -> Result<bool> {
    match std::env::var_os("AOS_RECEIVER_IPC").as_deref() {
        None => Ok(false),
        Some(v) if v == "1" => Ok(true),
        Some(v) if v == "0" => Ok(false),
        _ => bail!("AOS_RECEIVER_IPC must be 0 or 1"),
    }
}

fn ipc_rounds(serial: &str) -> Result<u32> {
    ensure!(
        !serial.contains("[native-rust] FAIL"),
        "native IPC denial or payload failure"
    );
    let mut rounds = 0u32;
    for line in serial.split_inclusive('\n').filter(|s| s.ends_with('\n')) {
        if let Some((_, value)) = line.split_once("[receiver-ipc] ") {
            let value = value.trim_end();
            rounds = rounds.checked_add(16).context("IPC counter overflow")?;
            ensure!(
                value.len() == 8 && u32::from_str_radix(value, 16)? == rounds,
                "native IPC sequence gap"
            );
        }
    }
    Ok(rounds)
}

const SCHEDULE_OBJECTS: [(&str, u32); 4] = [
    ("rt_main.o", 1),
    ("vm_manager.o", 2),
    ("root_task.elf", 1),
    ("vm_manager.elf", 2),
];
pub(crate) fn receiver_records(dir: &Path, profile: &str) -> Result<Value> {
    if profile == "seven-net20-guest56-blk2" {
        schedule_records(dir, "", [5600, 10000], 2000)
    } else if profile == "seven-net20-guest56" {
        schedule_records(dir, "", [5600, 10000], 5000)
    } else {
        schedule_records(dir, "", [3600, 10000], 25000)
    }
}

pub(crate) fn source_records(dir: &Path, period: &str) -> Result<Value> {
    let primary = match period {
        "live-100-refill" => [25000, 100000],
        "live-100-share45" => return schedule_records(dir, "source-", [45000, 100000], 5000),
        "live-100-split35" => [35000, 100000],
        "live-100-vcpu50" => [12500, 50000],
        _ => bail!("unknown compiled source reservation"),
    };
    schedule_records(dir, "source-", primary, 25000)
}

fn schedule_records(dir: &Path, prefix: &str, primary: [u32; 2], secondary: u32) -> Result<Value> {
    for (name, role) in SCHEDULE_OBJECTS {
        let raw = fs::read(dir.join(format!("{prefix}{name}.schedule")))
            .with_context(|| format!("missing schedule for {prefix}{name}"))?;
        let expected = [role, primary[0], primary[1], secondary, 100000, 10, 150];
        ensure!(
            raw.into_iter()
                .eq(expected.into_iter().flat_map(u32::to_le_bytes)),
            "wrong compiled schedule for {prefix}{name}"
        );
    }
    Ok(
        json!({"primary_us":primary,"secondary_us":[secondary,100000],
        "sc_bits":10,"priority":150}),
    )
}

pub(super) fn inspect_source(run: &Run, period: &str) -> Result<Value> {
    extract_schedule(run, &run.root.join("_build/qemu_virt_aarch64"), "source-")?;
    source_records(&run.dir, period)
}

fn extract_schedule(run: &Run, build: &Path, prefix: &str) -> Result<()> {
    let scratch = private_dir().tempdir_in(&run.dir)?;
    for (name, _) in SCHEDULE_OBJECTS {
        let record = run.dir.join(format!("{prefix}{name}.schedule"));
        ensure!(!record.try_exists()?, "existing schedule");
        // Always specify a separate output. Without one, objcopy can
        // replace the input object or executable.
        run.step(
            &format!("schedule-{prefix}{name}"),
            Command::new("llvm-objcopy")
                .arg("--dump-section")
                .arg(format!(".aos_guest_schedule={}", record.display()))
                .arg(build.join(name))
                .arg(scratch.path().join(name)),
            30,
        )?;
    }
    Ok(())
}

pub(super) fn build_receiver(run: &Run, execute: bool, version: u64) -> Result<String> {
    let profile = period_profile()?;
    ensure!(
        execute || profile == "default",
        "short periods require execute receiver"
    );
    let period = format!("AOS_RECEIVER_PERIOD={profile}");
    let mut args = vec![
        "build",
        "TARGET_ARCH=aarch64",
        "GUEST_OS=buildroot",
        "GUEST_EXPORT_TEST=1",
        "GUEST_IMPORT_TEST=1",
        &period,
        if execute {
            "GUEST_EXECUTE_TEST=1"
        } else {
            "GUEST_EXECUTE_TEST=0"
        },
    ];
    if ipc_pressure()? {
        ensure!(execute, "IPC pressure requires execute receiver");
        args.push("NATIVE_RUST_TEST=receiver");
    }
    if version == 7 {
        args.push("GUEST_FP_TEST=7");
    } else if version == 6 {
        args.push("GUEST_FP_TEST=1");
    }
    let resume = std::env::var_os("AOS_LIVE_RESUME_LOG");
    if let Some(mode) = &resume {
        ensure!(
            execute
                && version == 7
                && (profile == "seven-net20-guest36"
                    || (matches!(
                        profile.as_str(),
                        "seven-net10-guest36" | "seven-net20-guest56" | "seven-net20-guest56-blk2"
                    ) && mode == "serial"))
                && guest_clock::live()
                && std::env::var_os("AOS_LIVE_RUNNER_SHA256").is_some(),
            "resume logging requires fenced live guest36"
        );
        args.push(match mode.to_str() {
            Some("ring") => "AOS_RECEIVER_RESUME_RING=1",
            Some("serial") => "AOS_RECEIVER_RESUME_RING=0",
            _ => bail!("expected AOS_LIVE_RESUME_LOG=serial or ring"),
        });
    }
    let standby_read = std::env::var_os("AOS_LIVE_STANDBY_READ");
    if let Some(mode) = &standby_read {
        ensure!(
            profile == "seven-net20-guest36" && mode == "1" && resume.is_some(),
            "standby read requires fenced guest36 and AOS_LIVE_STANDBY_READ=1"
        );
        args.push("AOS_RECEIVER_STANDBY_READ=1");
    } else {
        args.push("AOS_RECEIVER_STANDBY_READ=0");
    }
    run.make("receiver-build", &args)?;
    let build = run.root.join("_build/qemu_virt_aarch64");
    let image = sha256_file(&build.join("agentos.img"))?;
    let mut event = json!({"receiver_image":image,"execute":execute});
    if standby_read.is_some() {
        event["standby_read"] = json!(true);
    }
    if let Some(mode) = resume {
        event["resume_log"] = json!(mode.to_str());
    }
    if matches!(
        profile.as_str(),
        "seven-net20-guest36"
            | "seven-net20-guest56"
            | "seven-net20-guest56-blk2"
            | "seven-net20-guest36-blk50"
            | "seven-net10-guest36"
    ) {
        extract_schedule(run, &build, "")?;
        event["compiled_schedule"] = receiver_records(&run.dir, &profile)?;
    }
    run.event(event)?;
    Ok(image)
}

fn wait_state(dst: &mut Node, mem: &File, page: u64, expected: u64) -> Result<()> {
    wait_paused(dst, mem, page, expected, false).map(|_| ())
}

// The test VMM waits at most one counter millisecond after a rejection
// before yielding its MCS refill. Never spin throughout a slow operation.
fn reread(fast: bool, elapsed: Duration, reads: u32) -> bool {
    fast && elapsed < Duration::from_millis(1) && reads < 1024
}

#[test]
fn rejection_reread_has_two_independent_limits() {
    assert!(reread(true, Duration::from_micros(999), 1023));
    assert!(!reread(true, Duration::from_millis(1), 0));
    assert!(!reread(true, Duration::ZERO, 1024));
    assert!(!reread(false, Duration::ZERO, 0));
}

fn wait_paused(
    dst: &mut Node,
    mem: &File,
    page: u64,
    expected: u64,
    fast: bool,
) -> Result<[u64; 4]> {
    let start = Instant::now();
    let mut immediate = 0;
    let mut sleeps = 0;
    loop {
        let mut b = [0; 8];
        mem.read_exact_at(&mut b, page + 48)?;
        let status = u64::from_le_bytes(b);
        ensure!(status != 8, "VMM import failed before state {expected}");
        if status == expected {
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(20) && dst.vm.0.try_wait()?.is_none(),
            "receiver status {status}, expected {expected}"
        );
        if reread(fast, start.elapsed(), immediate) {
            immediate += 1;
        } else {
            sleep(Duration::from_micros(250));
            sleeps += 1;
        }
    }
    let observed = Instant::now();
    dst.monitor.call("stop", json!({}))?;
    ensure!(dst.status()? == "paused", "receiver not stopped");
    Ok([
        immediate.into(),
        sleeps,
        observed.duration_since(start).as_micros() as u64,
        observed.elapsed().as_micros() as u64,
    ])
}

pub(super) fn receiver(
    run: &Run,
    dir: &Path,
    boot: Boot,
    disk: &Path,
) -> Result<(Node, File, u64)> {
    const BASE: u64 = 0x40000000;
    #[cfg(target_os = "linux")]
    let destination = if boot == Boot::Standby && std::env::var_os("AOS_FP_STORAGE").is_some() {
        Some(volume::epoch::destination::Target::start(run, disk)?)
    } else {
        None
    };
    #[cfg(target_os = "linux")]
    let uri = destination.as_ref().map(|d| d.uri());
    #[cfg(not(target_os = "linux"))]
    let uri = None;
    let mut dst = Node::start_inner(run, dir, boot, Some(disk), uri)?;
    #[cfg(target_os = "linux")]
    {
        dst.destination = destination;
    }
    let mem = File::options()
        .read(true)
        .write(true)
        .open(dir.join("receiver.memory"))?;
    // Both processes now own references. A killed harness should not
    // leave a named file containing the receiver's memory.
    fs::remove_file(dir.join("receiver.memory"))?;
    ensure!(
        mem.metadata()?.len() == 2 << 30,
        "wrong receiver memory size"
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    let page = loop {
        ensure!(
            Instant::now() < deadline && dst.vm.0.try_wait()?.is_none(),
            "receiver startup deadline"
        );
        let serial = fs::read_to_string(run.dir.join("target.serial"))?;
        if let Some(line) = serial
            .split_inclusive('\n')
            .filter_map(|s| s.strip_suffix('\n'))
            .find_map(|s| s.strip_prefix("[rt] export page=0x"))
        {
            let p = u64::from_str_radix(line.trim(), 16)?;
            ensure!(
                (BASE..BASE + (2 << 30)).contains(&p) && p % 4096 == 0,
                "bad receiver page"
            );
            break p - BASE;
        }
        sleep(Duration::from_millis(20));
    };

    if boot == Boot::Standby {
        // IMPORT_READY and the mux run on independent scheduling contexts.
        // Stopping on the VMM alone can freeze the mux before its first wake.
        let path = run.dir.join("target.serial");
        let wake_deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let bytes = fs::read(&path)?;
            if warm::driver_wake(&String::from_utf8_lossy(&bytes)) {
                break;
            }
            ensure!(
                Instant::now() < wake_deadline && dst.vm.0.try_wait()?.is_none(),
                "missing precommit driver wake"
            );
            sleep(Duration::from_millis(5));
        }
    }
    wait_state(&mut dst, &mem, page, 2)?;
    let serial = fs::read_to_string(run.dir.join("target.serial"))?;
    let period = check_period(&serial, &period_profile()?)?;
    ensure!(
        period.get("standby_read").is_some() == std::env::var_os("AOS_LIVE_STANDBY_READ").is_some(),
        "standby read build mismatch"
    );
    run.event(period)?;
    Ok((dst, mem, page))
}

pub(super) fn receiver_frames(mem: &File, page: u64) -> Result<(u64, Vec<u64>)> {
    receiver_map(mem, page, 2)
}

fn receiver_map(mem: &File, page: u64, state: u64) -> Result<(u64, Vec<u64>)> {
    const BASE: u64 = 0x40000000;
    const BLOCK: u64 = 2 << 20;
    let mut control = [0; 4096];
    mem.read_exact_at(&mut control, page)?;
    let word = |i: usize| u64::from_le_bytes(control[8 * i..8 * i + 8].try_into().unwrap());
    ensure!(
        word(0) == 0x414f534558503031
            && matches!((state, word(1)), (2, 5..=7) | (7, 7))
            && word(2) == 256
            && word(3) == BASE
            && word(6) == state,
        "unexpected receiver ABI"
    );
    let mut seen = std::collections::HashSet::new();
    let dist = word(399);
    ensure!(
        (BASE..BASE + (2 << 30)).contains(&dist) && dist % 4096 == 0 && dist != page + BASE,
        "bad receiver distributor"
    );
    let mut offsets = Vec::new();
    for i in 7..263 {
        let p = word(i);
        ensure!(
            (BASE..BASE + (2 << 30)).contains(&p)
                && p % BLOCK == 0
                && p / BLOCK != (page + BASE) / BLOCK
                && p / BLOCK != dist / BLOCK
                && seen.insert(p),
            "invalid receiver frame"
        );
        offsets.push(p - BASE);
    }
    Ok((dist, offsets))
}

// The full import readback precedes timer translation and the recovery
// transaction. Check the paused board itself again before writer admission.
#[cfg(target_os = "linux")]
fn committed_ram(mem: &File, page: u64, dist: u64, offsets: &[u64], pin: &str) -> Result<()> {
    let (current, frames) = receiver_map(mem, page, 7)?;
    ensure!(
        current == dist && frames == offsets,
        "committed receiver frame map changed"
    );
    precopy::readback(mem, &frames, pin).context("committed receiver RAM changed")
}

// Only the dedicated corrupt-spare experiment changes its primary input.
// The gated receiver must reject the same stream as an ordinary import.
pub(super) fn reject_primary(
    run: &Run,
    dir: &Path,
    primary: &mut warm::Standby,
    pin: &Value,
) -> Result<()> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    const END: u64 = (512 << 20) - 1;
    ensure!(
        primary.node.status()? == "paused",
        "primary already running"
    );
    let (_, offsets) = receiver_frames(&primary.mem, primary.page)?;
    let file = File::options()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(dir.join("ram.bin"))?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1 && meta.len() == END + 1,
        "unsafe primary RAM fault target"
    );
    let mut byte = [0];
    file.read_exact_at(&mut byte, END)?;
    byte[0] ^= 1;
    file.write_all_at(&byte, END)?;
    let result = stage_ram(file, &primary.mem, &offsets, 2 << 20, pin);
    ensure!(
        result.is_err_and(|e| e.is::<RamMismatch>()),
        "missing primary digest rejection"
    );
    ensure!(primary.node.status()? == "paused", "corrupt primary ran");
    run.event(json!({"phase":"primary-ram-rejected","offset":END,"pid":primary.node.vm.0.id(),"activated":false}))
}
fn component(path: &Path, bytes: u64) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() == bytes,
        "invalid component size or type"
    );
    Ok(file)
}

fn fixed_state<const N: usize>(path: &Path, pin: &Value) -> Result<[u8; N]> {
    let mut input = component(path, N as u64)?;
    let mut buf = [0; N];
    input.read_exact(&mut buf)?;
    ensure!(
        input.read(&mut [0])? == 0 && format!("{:x}", Sha256::digest(&buf)) == *pin,
        "modified {}",
        path.display()
    );
    Ok(buf)
}

#[derive(Debug)]
pub(super) struct RamMismatch;
impl std::fmt::Display for RamMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("guest RAM digest mismatch")
    }
}

// The caller owns a paused, disposable receiver. Hash exactly the
// buffers written into its validated frame map. Never resume on error.
fn stage_ram(
    mut input: impl Read,
    mem: &File,
    offsets: &[u64],
    frame: usize,
    pin: &Value,
) -> Result<()> {
    let mut digest = Sha256::new();
    let mut buf = vec![0; frame];
    for &offset in offsets {
        input.read_exact(&mut buf)?;
        digest.update(&buf);
        mem.write_all_at(&buf, offset)?;
    }
    ensure!(input.read(&mut [0])? == 0, "excess RAM data");
    if format!("{:x}", digest.finalize()) != *pin {
        return Err(anyhow::Error::msg(RamMismatch));
    }
    Ok(())
}

fn pipeline_ram(
    mut input: impl Read,
    mem: &File,
    offsets: &[u64],
    frame: usize,
    pin: &Value,
) -> Result<()> {
    let mut digest = Sha256::new();
    pipeline_frames(
        offsets,
        frame,
        |offset, buf| {
            input.read_exact(buf)?;
            mem.write_all_at(buf, offset)?;
            Ok(())
        },
        |buf| digest.update(buf),
    )?;
    ensure!(input.read(&mut [0])? == 0, "excess RAM data");
    if format!("{:x}", digest.finalize()) != *pin {
        return Err(anyhow::Error::msg(RamMismatch));
    }
    Ok(())
}

// One I/O owner, one ordered digest consumer. Only two frame buffers
// circulate. Neither the reader nor the hasher can mutate a buffer
// while the other side owns it. Keep the return queue large enough
// for both buffers, including on early I/O failure.
pub(super) fn pipeline_frames(
    offsets: &[u64],
    frame: usize,
    mut transfer: impl FnMut(u64, &mut [u8]) -> Result<()>,
    mut hash: impl FnMut(&[u8]) + Send,
) -> Result<()> {
    use std::sync::mpsc::sync_channel;
    let (recycle, ready) = sync_channel(2);
    let (submit, work) = sync_channel::<Vec<u8>>(2);
    for _ in 0..2 {
        recycle.send(vec![0; frame])?;
    }
    std::thread::scope(|scope| -> Result<()> {
        let worker = std::thread::Builder::new().spawn_scoped(scope, move || -> Result<()> {
            for buf in work {
                hash(&buf);
                recycle
                    .send(buf)
                    .map_err(|_| anyhow::anyhow!("RAM producer closed"))?;
            }
            Ok(())
        })?;
        let copy = (|| -> Result<()> {
            for &offset in offsets {
                let mut buf = ready.recv()?;
                transfer(offset, &mut buf)?;
                submit
                    .send(buf)
                    .map_err(|_| anyhow::anyhow!("RAM digest consumer closed"))?;
            }
            Ok(())
        })();
        drop(submit);
        let digest = worker
            .join()
            .map_err(|_| anyhow::anyhow!("RAM digest worker panicked"))?;
        copy?;
        digest
    })
}

#[test]
fn pipelined_frames_preserve_order_and_join_on_error() -> Result<()> {
    let bytes = b"abcdefgh12345678";
    let pin = json!(format!("{:x}", Sha256::digest(bytes)));
    let mem = tempfile::tempfile()?;
    let map = [8, 0, 12, 4];
    pipeline_ram(&bytes[..], &mem, &map, 4, &pin)?;
    let mut actual = [0; 16];
    mem.read_exact_at(&mut actual, 0)?;
    assert_eq!(&actual, b"efgh5678abcd1234");
    assert!(pipeline_ram(&bytes[..15], &mem, &map, 4, &pin).is_err());
    assert!(pipeline_ram(&bytes[..], &mem, &map[..3], 4, &pin).is_err());
    assert!(pipeline_ram(&bytes[..], &mem, &[8, 0, u64::MAX, 4], 4, &pin).is_err());
    assert!(pipeline_ram(&bytes[..], &mem, &map, 4, &json!("wrong"))
        .unwrap_err()
        .is::<RamMismatch>());
    Ok(())
}

// Only the caller controls QMP, quorum, provider probes and the run log.
// Join the memory or volume worker even on controller failure.
pub(super) fn stage_pair(
    parallel: bool,
    disk: impl FnOnce() -> Result<()>,
    ram: impl FnOnce() -> Result<()> + Send,
) -> Result<(u128, u128)> {
    let copy = || {
        let at = Instant::now();
        ram()?;
        Ok::<_, anyhow::Error>(at.elapsed().as_micros())
    };
    std::thread::scope(|scope| {
        let start = Instant::now();
        if !parallel {
            disk()?;
            return Ok((start.elapsed().as_micros(), copy()?));
        }
        let worker = std::thread::Builder::new().spawn_scoped(scope, copy)?;
        let at = Instant::now();
        let result = disk();
        let disk_us = at.elapsed().as_micros();
        let ram_us = worker
            .join()
            .map_err(|_| anyhow::anyhow!("staging worker panicked"))?;
        result?;
        Ok((disk_us, ram_us?))
    })
}

// Only frozen files. The attached descriptor is still independently
// verified around commit. No worker receives QMP or quorum access.
fn verify_frozen(paths: &[&Path], expected: &str, parallel: bool) -> Result<()> {
    ensure!((2..=3).contains(&paths.len()), "unexpected disk set");
    let check = |path: &Path| -> Result<()> {
        ensure!(
            sha256_file(path)? == expected,
            "frozen disk digest mismatch"
        );
        Ok(())
    };
    if !parallel {
        return paths.iter().try_for_each(|p| check(p));
    }
    std::thread::scope(|scope| {
        let mut workers = Vec::new();
        for &path in &paths[1..] {
            workers.push(std::thread::Builder::new().spawn_scoped(scope, move || check(path))?);
        }
        let mut result = check(paths[0]);
        for worker in workers {
            let joined = worker
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("disk reader panicked")));
            result = result.and(joined);
        }
        result
    })
}

// Only the outer Linux crash lab constructs a replacement admission.
// Kill this process so the guardian must fence the entire disposable lab.
fn restore_loss(run: &Run, replacement: bool, point: &str) -> Result<()> {
    if replacement
        && std::env::var_os("AOS_RESTORE_LOSS").as_deref() == Some(std::ffi::OsStr::new(point))
    {
        run.event(json!({"replacement_loss":point}))?;
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("replacement custodian survived SIGKILL");
    }
    Ok(())
}

// Private IMPORT_VOLUME_VA scratch, outside all serialized checkpoints.
const VOLUME_SAMPLE: u64 = 505 * 8;

fn volume_ticks(mem: &File, page: u64, id: &str) -> Result<u64> {
    let mut sample = [0; 24];
    mem.read_exact_at(&mut sample, page + VOLUME_SAMPLE)?;
    let ticks = u64::from_le_bytes(sample[..8].try_into()?);
    ensure!(
        ticks > 0 && sample[8..] == *id.as_bytes(),
        "receiver did not read the staged volume instance"
    );
    Ok(ticks)
}

#[test]
fn require_fresh_volume_observation() -> Result<()> {
    let file = tempfile::tempfile()?;
    let id = "1234567890abcdef";
    assert!(volume_ticks(&file, 4096, id).is_err());
    for fill in [0, 255] {
        file.write_all_at(&[fill; 24], 4096 + VOLUME_SAMPLE)?;
        assert!(volume_ticks(&file, 4096, id).is_err());
    }
    file.write_all_at(&51_u64.to_le_bytes(), 4096 + VOLUME_SAMPLE)?;
    file.write_all_at(id.as_bytes(), 4096 + VOLUME_SAMPLE + 8)?;
    assert_eq!(volume_ticks(&file, 4096, id)?, 51);
    assert!(volume_ticks(&file, 4096, "1234567890abcdee").is_err());
    file.write_all_at(&[0; 8], 4096 + VOLUME_SAMPLE)?;
    assert!(volume_ticks(&file, 4096, id).is_err());
    Ok(())
}

// An isolated, trusted emulator controller stages only the guest bytes.
// The VMM page and every destination frame come from this new boot.
pub(super) fn import_stopped(
    run: &Run,
    dir: &Path,
    id: &str,
    export: Value,
    hash: &str,
    mut live: Option<Live<'_>>,
) -> Result<Value> {
    const BASE: u64 = 0x40000000;
    const BLOCK: u64 = 2 << 20;
    let begin = Instant::now();
    let mode = live.as_ref().and_then(|l| l.fp_stage);
    let seed_stage = live.as_ref().and_then(|l| l.seed_stage);
    let parallel_verify = live.as_ref().is_some_and(|l| l.parallel_verify);
    let wanted = live.as_ref().map_or_else(
        || {
            if export["format"] == "arm64-le-v7-el0" {
                7
            } else {
                5
            }
        },
        |l| l.version,
    );
    // The fenced standby can check its still-private disk while a worker
    // hashes the prepared image. A missing standby must never skip the pin.
    let pair_image = guest_clock::live()
        && std::env::var_os("AOS_REMOTE_LANES").is_some()
        && matches!(seed_stage, Some(SeedStage::Verified(_)))
        && live.as_ref().is_some_and(|l| l.standby.is_some());
    let mut image_times = None;
    let fast_reject = match std::env::var_os("AOS_LIVE_REJECT_POLL") {
        None => false,
        Some(v) if v == "bounded" && pair_image && wanted == 7 => true,
        Some(_) => bail!("AOS_LIVE_REJECT_POLL requires bounded and a fenced v7 standby"),
    };
    let check_image = |expected: &str| -> Result<()> {
        ensure!(
            sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))? == expected,
            "prepared receiver changed"
        );
        Ok(())
    };
    if let Some(trial) = &live {
        if !pair_image {
            check_image(&trial.image)?;
        }
    } else {
        build_receiver(run, false, wanted)?;
    }
    let seed = live
        .as_mut()
        .and_then(|l| l.standby.as_mut())
        .and_then(|s| s.seed.take());
    let cpu = fixed_state::<{ 60 * 8 }>(&dir.join("cpu.bin"), &export["cpu_sha256"])?;
    let devices = fixed_state::<{ 70 * 8 }>(&dir.join("devices.bin"), &export["devices_sha256"])?;
    let interrupts = fixed_state::<{ 4096 + 70 * 8 }>(
        &dir.join("interrupts.bin"),
        &export["interrupts_sha256"],
    )?;
    ensure!(
        export["occupied_lrs"] == 0,
        "cannot reconstruct occupied hardware list registers"
    );
    let mut staged = None;
    if seed_stage.is_some() {
        ensure!(
            mode.is_none()
                && seed.is_some()
                && wanted == 7
                && live.as_ref().is_some_and(|l| l.vectors && !l.damage_seed)
                && !dir.join("ram.bin").try_exists()?,
            "seed staging requires the original pre-copy receiver"
        );
    }
    let (mut dst, mem, page, disk, port, prep, volume) = if let Some(mut standby) =
        live.as_mut().and_then(|l| l.standby.take())
    {
        ensure!(
            live.as_ref().is_some_and(|l| l.cluster.is_some()),
            "standby requires ownership store"
        );
        if let Some(SeedStage::Verified(token)) = seed_stage {
            ensure!(
                file_id(&standby.mem)? == token.file,
                "receiver file changed"
            );
            let map = receiver_frames(&standby.mem, standby.page)?;
            seed.as_ref().context("missing verified seed")?.check_map(
                map.0,
                &map.1,
                &export["ram_sha256"],
            )?;
            if pair_image {
                let parallel = match std::env::var_os("AOS_LIVE_PARALLEL_IMAGE") {
                    None => false,
                    Some(mode) if mode == "1" => true,
                    _ => bail!("expected AOS_LIVE_PARALLEL_IMAGE=1"),
                };
                let pin = &live.as_ref().context("missing live receiver")?.image;
                let start = Instant::now();
                let (disk_us, image_us) =
                    stage_pair(parallel, || standby.check_ready(), || check_image(pin))?;
                let times = json!({"disk_us":disk_us,"image_us":image_us,
                    "total_us":start.elapsed().as_micros(),"parallel":parallel});
                run.event(json!({"phase":"standby-checks","times":times,"image_pin":pin}))?;
                image_times = Some(times);
                standby.stage_checked(run, &dir.join("target.raw"), hash)?;
            } else {
                standby.stage(run, &dir.join("target.raw"), hash)?;
            }
            staged = Some(map);
        } else if let Some(stage) = seed_stage {
            ensure!(
                !matches!(stage, SeedStage::Fence | SeedStage::FenceDamage),
                "missing fence readback"
            );
            let seed = seed.as_ref().context("missing final seed")?;
            ensure!(standby.recovered_map.is_none(), "unexpected recovered RAM");
            standby.check_ready()?;
            let mem = standby.mem.try_clone()?;
            let map = receiver_frames(&mem, standby.page)?;
            let mut abi = [0; 8];
            mem.read_exact_at(&mut abi, standby.page + 8)?;
            ensure!(u64::from_le_bytes(abi) == 7, "unexpected seed ABI");
            let parallel = !matches!(stage, SeedStage::Serial);
            if matches!(stage, SeedStage::Damage) {
                let offset = *map.1.first().context("empty seed")?;
                let mut byte = [0];
                mem.read_exact_at(&mut byte, offset)?;
                byte[0] ^= 1;
                mem.write_all_at(&byte, offset)?;
                run.event(json!({"phase":"seed-damaged"}))?;
            }
            let start = Instant::now();
            let result = stage_pair(
                parallel,
                || standby.stage_ready(run, &dir.join("target.raw"), hash),
                || seed.verify(&mem, map.0, &map.1, &export["ram_sha256"]),
            );
            let total_us = start.elapsed().as_micros();
            ensure!(standby.node.status()? == "paused", "seed receiver resumed");
            warm::require_idle(&standby.port)?;
            if matches!(stage, SeedStage::Damage) {
                ensure!(
                    result.is_err_and(|err| err.is::<RamMismatch>()),
                    "expected damaged seed"
                );
                live.as_mut()
                    .and_then(|l| l.cluster.as_mut())
                    .context("missing seed ownership")?
                    .require_staged(run)?;
                run.event(json!({"phase":"seed-rejected","owner":"staged-1","paused":true}))?;
                bail!("damaged seed refused before CPU import");
            }
            let (disk_us, ram_us) = result?;
            run.event(json!({"phase":"seed-stage","parallel":parallel,
                "sha256":export["ram_sha256"],"disk_us":disk_us,"ram_us":ram_us,
                "total_us":total_us,"disk_sha256":hash}))?;
            staged = Some(map);
        } else if let Some(parallel) = mode {
            ensure!(
                seed.is_none()
                    && live.as_ref().is_some_and(|l| l.version == 7 && l.vectors)
                    && export["fp_sha256"].is_string(),
                "invalid FP staging mode"
            );
            standby.check_ready()?;
            let mem = standby.mem.try_clone()?;
            let map = receiver_frames(&mem, standby.page)?;
            let mut version = [0; 8];
            mem.read_exact_at(&mut version, standby.page + 8)?;
            ensure!(u64::from_le_bytes(version) == 7, "wrong FP standby ABI");
            let direct = standby.recovered_map.take();
            let ram = if let Some(prior) = direct {
                ensure!(
                    prior == map
                        && live.as_ref().is_some_and(|l| l.admission.is_some())
                        && !dir.join("ram.bin").try_exists()?,
                    "changed recovery frame map"
                );
                None
            } else {
                Some(component(&dir.join("ram.bin"), BLOCK * map.1.len() as u64)?)
            };
            let readback = ram.is_none();
            let pipeline = live.as_ref().is_some_and(|l| l.admission.is_some())
                && std::env::var_os("AOS_RECOVERY_PIPELINE").is_some();
            let ready_us = begin.elapsed().as_micros();
            let start = Instant::now();
            let (disk_us, ram_us) = stage_pair(
                parallel,
                || standby.stage_ready(run, &dir.join("target.raw"), hash),
                || match ram {
                    Some(file) if pipeline => {
                        pipeline_ram(file, &mem, &map.1, BLOCK as usize, &export["ram_sha256"])
                    }
                    Some(file) => {
                        stage_ram(file, &mem, &map.1, BLOCK as usize, &export["ram_sha256"])
                    }
                    None => precopy::readback(
                        &mem,
                        &map.1,
                        export["ram_sha256"]
                            .as_str()
                            .context("missing recovery digest")?,
                    )
                    .context("recovery readback failed"),
                },
            )?;
            let total_us = start.elapsed().as_micros();
            ensure!(
                standby.node.status()? == "paused",
                "receiver resumed during staging"
            );
            warm::require_idle(&standby.port)?;
            run.event(
                    json!({"phase":"fp-stage","pipelined":pipeline,"recovery_readback":readback,"parallel":parallel,"pid":standby.node.vm.0.id(),
                    "ready_us":ready_us,"disk_us":disk_us,"ram_us":ram_us,"total_us":total_us}),
                )?;
            staged = Some(map);
        } else {
            standby.stage(run, &dir.join("target.raw"), hash)?;
        }
        (
            standby.node,
            standby.mem,
            standby.page,
            standby.path,
            Some(standby.port),
            Some(standby.elapsed_ms),
            Some(standby.volume),
        )
    } else {
        let disk = dir.join("target.raw");
        let (node, mem, page) = receiver(run, dir, Boot::StoppedImport, &disk)?;
        (node, mem, page, disk, None, None, None)
    };
    let stop_at = |dst: &mut Node, expected: u64| wait_state(dst, &mem, page, expected);
    let (dist, offsets) = receiver_frames(&mem, page)?;
    let vectors = live.as_ref().map_or(wanted == 7, |l| l.vectors);
    let mut version = [0; 8];
    mem.read_exact_at(&mut version, page + 8)?;
    ensure!(
        u64::from_le_bytes(version) == wanted && vectors == export["fp_sha256"].is_string(),
        "FP version mismatch"
    );
    ensure!(
        dst.status()? == "paused",
        "receiver running before RAM import"
    );
    let damage = live.as_ref().is_some_and(|l| l.damage_seed);
    ensure!(!damage || seed.is_some(), "missing direct RAM seed");
    if let Some((prior_dist, prior_offsets)) = staged {
        ensure!(
            prior_dist == dist && prior_offsets == offsets,
            "receiver frame map changed"
        );
        if seed_stage.is_some() {
            run.event(json!({"phase":"direct-ram-verified","sha256":export["ram_sha256"],"ram_file":false}))?;
        }
    } else if let Some(seed) = seed {
        ensure!(
            !dir.join("ram.bin").try_exists()?,
            "unexpected RAM fallback"
        );
        if damage {
            let mut byte = [0];
            mem.read_exact_at(&mut byte, offsets[0])?;
            byte[0] ^= 1;
            mem.write_all_at(&byte, offsets[0])?;
        }
        let check = seed.verify(&mem, dist, &offsets, &export["ram_sha256"]);
        if damage {
            ensure!(
                check.is_err_and(|e| e.is::<RamMismatch>()) && dst.status()? == "paused",
                "late RAM fault escaped"
            );
            warm::require_idle(port.as_ref().context("missing isolated NIC")?)?;
            dst.crash()?;
            live.as_mut()
                .and_then(|l| l.cluster.as_mut())
                .context("no ownership store")?
                .require_staged(run)?;
            run.event(json!({"phase":"late-ram-rejected","running_writers":0,"owner":"staged-1"}))?;
            return Ok(
                json!({"instance":id,"scope":"post-fence RAM corruption","activated":false,
                "switch_connected":false,"late_ram_rejected":true,"running_writers":0,"owner":"staged-1"}),
            );
        }
        check?;
        run.event(
            json!({"phase":"direct-ram-verified","sha256":export["ram_sha256"],"ram_file":false}),
        )?;
    } else {
        let ram = component(&dir.join("ram.bin"), BLOCK * offsets.len() as u64)?;
        stage_ram(ram, &mem, &offsets, BLOCK as usize, &export["ram_sha256"])?;
    }
    mem.write_all_at(&interrupts[..4096], dist - BASE)?;
    if vectors {
        let bank = fixed_state::<528>(&dir.join("fp.bin"), &export["fp_sha256"])?;
        let mut damaged = bank;
        damaged[496] ^= 1;
        let fault = dir.join("fp-corrupt.bin");
        fs::write(&fault, damaged)?;
        let rejected = fixed_state::<528>(&fault, &export["fp_sha256"])
            .err()
            .context("FP corruption accepted")?;
        ensure!(
            rejected.to_string() == format!("modified {}", fault.display()),
            "wrong FP refusal"
        );
        fs::remove_file(fault)?;
        run.event(json!({"phase":"fp-corruption-rejected","byte":496}))?;
        mem.write_all_at(&bank, page + 439 * 8)?;
        mem.write_all_at(&interrupts[4096..4096 + 48], page + 400 * 8)?;
        for (i, chunk) in interrupts[4096 + 48..].chunks_exact(8).enumerate() {
            let code = u32::try_from(u64::from_le_bytes(chunk.try_into()?))?;
            mem.write_all_at(&code.to_le_bytes(), page + 406 * 8 + i as u64 * 4)?;
        }
    } else {
        mem.write_all_at(&interrupts[4096..], page + 400 * 8)?;
    }
    ensure!(dst.status()? == "paused", "receiver ran during RAM import");
    run.event(
        json!({"phase":"import-buffers-verified","ram_bytes":BLOCK*offsets.len() as u64,
        "volume_sample_bytes":24}),
    )?;
    let negative_start = Instant::now();
    let hz = export["counter_hz"].as_u64().context("missing frequency")?;
    let ticks = export["virtual_ticks"]
        .as_u64()
        .context("missing pause counter")?;
    let submit_cpu =
        |dst: &mut Node, device_bytes: &[u8], frequency: u64, regs: &[u8; 480]| -> Result<()> {
            mem.write_all_at(&36u64.to_le_bytes(), page + 32)?;
            mem.write_all_at(&24u64.to_le_bytes(), page + 40)?;
            mem.write_all_at(regs, page + 263 * 8)?;
            mem.write_all_at(&device_bytes[..552], page + 323 * 8)?;
            mem.write_all_at(
                &device_bytes[552..],
                page + (if vectors { 438 } else { 470 }) * 8,
            )?;
            mem.write_all_at(&frequency.to_le_bytes(), page + 392 * 8)?;
            mem.write_all_at(&ticks.to_le_bytes(), page + 393 * 8)?;
            // Poison while stopped. Neither stale bytes nor a VMM which
            // omitted the new diagnostic can satisfy the next check.
            mem.write_all_at(&[0xff; 24], page + VOLUME_SAMPLE)?;
            mem.write_all_at(&3u64.to_le_bytes(), page + 48)?;
            dst.monitor.call("cont", json!({}))?;
            Ok(())
        };
    let submit = |dst: &mut Node, bytes: &[u8], frequency| submit_cpu(dst, bytes, frequency, &cpu);
    let mut wrong: [u8; 16] = id.as_bytes().try_into().context("bad lab instance ID")?;
    wrong[0] = if wrong[0] == b'0' { b'1' } else { b'0' };
    mem.write_all_at(&wrong, page + 397 * 8)?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 4)?;
    let rejected_ticks = volume_ticks(&mem, page, id)?;
    let mut challenge = [0; 16];
    mem.read_exact_at(&mut challenge, page + 397 * 8)?;
    ensure!(challenge == wrong, "changed wrong-volume challenge");
    let rejected = json!({"expected":std::str::from_utf8(&challenge)?,"observed":id,
        "ticks":rejected_ticks,"hz":hz});
    run.event(json!({"wrong_volume_rejected":true,"volume_rejection":rejected}))?;
    mem.write_all_at(id.as_bytes(), page + 397 * 8)?;
    let mut samples = Vec::new();
    let mut rejected_state = |dst: &mut Node| -> Result<()> {
        let sample = wait_paused(dst, &mem, page, 4, fast_reject)?;
        let mut cleared = [0; 24];
        mem.read_exact_at(&mut cleared, page + VOLUME_SAMPLE)?;
        ensure!(
            cleared == [0; 24],
            "unexpected volume sample on structural rejection"
        );
        samples.push(sample);
        Ok(())
    };
    if vectors {
        let mut invalid = cpu;
        if wanted == 7 {
            invalid[0] |= 1;
        } else {
            invalid[..8].copy_from_slice(&0x41010cu64.to_le_bytes());
        }
        submit_cpu(&mut dst, &devices, hz, &invalid)?;
        rejected_state(&mut dst)?;
        run.event(json!({"phase":"fp-pc-rejected"}))?;
        if wanted == 7 {
            let mut kernel = cpu;
            kernel[16] = (kernel[16] & !31) | 5;
            submit_cpu(&mut dst, &devices, hz, &kernel)?;
            rejected_state(&mut dst)?;
            run.event(json!({"phase":"fp-kernel-rejected"}))?;
        }
    }
    mem.write_all_at(&[interrupts[4] ^ 1], dist - BASE + 4)?;
    submit(&mut dst, &devices, hz)?;
    rejected_state(&mut dst)?;
    mem.write_all_at(&interrupts[4..5], dist - BASE + 4)?;
    mem.write_all_at(&28u64.to_le_bytes(), page + 401 * 8)?;
    submit(&mut dst, &devices, hz)?;
    rejected_state(&mut dst)?;
    mem.write_all_at(&0u64.to_le_bytes(), page + 401 * 8)?;
    run.event(json!({"incompatible_distributor_rejected":true,"occupied_lr_rejected":true}))?;
    // Reuse the block descriptor address as the first network descriptor.
    let mut bad = devices.clone();
    bad.copy_within(14 * 8..15 * 8, (23 + 14) * 8);
    submit(&mut dst, &bad, hz)?;
    rejected_state(&mut dst)?;
    run.event(json!({"overlap_rejected":true}))?;
    for (offset, mask) in [(557, 1), (558, 1), (559, 2)] {
        let mut bad = devices.clone();
        bad[offset] ^= mask;
        submit(&mut dst, &bad, hz)?;
        rejected_state(&mut dst)?;
    }
    run.event(json!({"wrong_mac_rejected":true,"carrier_mismatch_rejected":true,"bad_status_rejected":true}))?;
    // Fault the staged RAM itself. Derive addresses only after validating
    // the entire wire geometry, including for offline load.
    let mut regions = Vec::new();
    let mut queues = Vec::new();
    for q in [11, 34, 40, 57, 63] {
        let words = std::array::from_fn(|i| {
            let start = (q + i) * 8;
            u64::from_le_bytes(devices[start..start + 8].try_into().unwrap())
        });
        check_queue(words, &mut regions)?;
        queues.push(words);
    }
    let mut cuts = Vec::new();
    // Queue geometry guarantees each aligned field fits in one 2 MiB frame.
    let field_at = |gpa: u64| {
        let off = gpa - BASE;
        offsets[(off / BLOCK) as usize] + off % BLOCK
    };
    for (idx, [_, last, size, desc, avail, used]) in queues.into_iter().enumerate() {
        let rx = matches!(idx, 1 | 3);
        let mut indices = [0u16; 2];
        for (field, addr) in [used, avail].into_iter().enumerate() {
            let at = field_at(addr + 2);
            let mut original = [0u8; 2];
            mem.read_exact_at(&mut original, at)?;
            indices[field] = u16::from_le_bytes(original);
            let delta = if rx && field == 1 { size as u16 + 1 } else { 1 };
            let corrupt = (last as u16).wrapping_add(delta);
            ensure!(indices[field] != corrupt, "already inconsistent ring {idx}");
            mem.write_all_at(&corrupt.to_le_bytes(), at)?;
            submit(&mut dst, &devices, hz)?;
            rejected_state(&mut dst)?;
            mem.write_all_at(&original, at)?;
        }
        let pending = indices[1].wrapping_sub(indices[0]);
        ensure!(
            indices[0] as u64 == last && pending as u64 <= if rx { size } else { 0 },
            "inconsistent ring {idx}"
        );
        let mut rejected = Vec::new();
        if rx && pending >= 2 {
            let slot = |i: u64| field_at(avail + 4 + 2 * ((last + i) % size));
            let mut head = [0; 2];
            mem.read_exact_at(&mut head, slot(0))?;
            let index = u16::from_le_bytes(head) as u64;
            ensure!(index < size, "invalid original head");
            let entry = desc + 16 * index;
            let mut fault = |name, at, bytes: &[u8]| -> Result<()> {
                let mut saved = vec![0; bytes.len()];
                mem.read_exact_at(&mut saved, at)?;
                ensure!(saved != bytes, "ineffective {name} fault");
                mem.write_all_at(bytes, at)?;
                submit(&mut dst, &devices, hz)?;
                rejected_state(&mut dst)?;
                mem.write_all_at(&saved, at)?;
                rejected.push(name);
                Ok(())
            };
            fault("head", slot(0), &(size as u16).to_le_bytes())?;
            fault("duplicate", slot(1), &head)?;
            fault("cycle", field_at(entry + 12), &[3, 0, head[0], head[1]])?;
            fault("direction", field_at(entry + 12), &[0, 0])?;
            fault("metadata", field_at(entry), &used.to_le_bytes())?;
            fault("gpa", field_at(entry), &u64::MAX.to_le_bytes())?;
        }
        cuts.push(json!({"queue":idx,"size":size,"used":last,"posted":pending,
                         "chain_rejections":rejected,
                         "used_mismatch_rejected":true,"invalid_avail_rejected":true}));
    }
    run.event(json!({"ring_cuts":cuts}))?;
    submit(&mut dst, &devices, hz + 1)?;
    rejected_state(&mut dst)?;
    let reject_poll = json!({"bounded":fast_reject,"samples":samples});
    run.event(
        json!({"frequency_mismatch_rejected":true,"volume_sample_cleared":true,
        "reject_poll":reject_poll}),
    )?;
    let corrupt_fp = live.as_ref().is_some_and(|l| l.damage_vectors);
    if corrupt_fp {
        ensure!(
            vectors && dst.status()? == "paused",
            "FP fault requires paused vector receiver"
        );
        let offset = page + 439 * 8 + 496;
        let mut byte = [0];
        mem.read_exact_at(&mut byte, offset)?;
        byte[0] ^= 1;
        mem.write_all_at(&byte, offset)?;
    }
    let negative_us = negative_start.elapsed().as_micros();
    let load_start = Instant::now();
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 1)?;
    let accepted_ticks = volume_ticks(&mem, page, id)?;
    if mode.is_some() {
        run.event(
            json!({"phase":"fp-submit","pid":dst.vm.0.id(),"negative_us":negative_us,
            "load_us":load_start.elapsed().as_micros()}),
        )?;
    }
    if wanted == 7 {
        let mut control = [0; 4096];
        mem.read_exact_at(&mut control, page)?;
        ensure!(control[8..16] == 7u64.to_le_bytes(), "receiver changed ABI");
        let measured = fp::validate(run, &control, id, "receiver-page")?;
        let accepted = measured == export["fp_sha256"];
        run.event(json!({"phase":"fp-verified","accepted":accepted,
            "volume_accepted_ticks":accepted_ticks,"observed_volume":id}))?;
        ensure!(accepted || corrupt_fp, "unverified FP bank");
        ensure!(!corrupt_fp || !accepted, "damaged bank passed verification");
    }
    if corrupt_fp {
        let mut control = [0u8; 4096];
        mem.read_exact_at(&mut control, page)?;
        if wanted == 7 {
            let mut bank = fixed_state::<528>(&dir.join("fp.bin"), &export["fp_sha256"])?;
            bank[496] ^= 1;
            ensure!(
                control[439 * 8..505 * 8] == bank
                    && fp::validate(run, &control, id, "damaged-target")? != export["fp_sha256"],
                "unexpected damaged readback"
            );
        } else {
            fp::require_damage(run, &control, id)?;
        }
        ensure!(dst.status()? == "paused", "damaged receiver ran");
        warm::require_idle(port.as_ref().context("missing isolated NIC")?)?;
        let rejected = dst.vm.0.id();
        warm::verify_disk(
            &mut dst,
            volume.as_ref().context("missing FP disk")?,
            &disk,
            hash,
        )?;
        dst.crash()?;
        ensure!(dst.vm.0.try_wait()?.is_some(), "FP receiver still alive");
        drop((dst, mem, volume, port));
        let verification = Instant::now();
        verify_frozen(
            &[&disk, &dir.join("source.raw"), &dir.join("target.raw")],
            hash,
            parallel_verify,
        )
        .context("FP rejection changed disk")?;
        let verify_us = verification.elapsed().as_micros();
        let mut trial = live.take().context("missing FP trial")?;
        let cut = cut_id(id, &trial.image, &export, hash);
        trial
            .cluster
            .as_mut()
            .context("no ownership store")?
            .check_fp_fence(run, &cut)?;
        run.event(
            json!({"phase":"fp-readback-rejected","running_writers":0,"owner":"staged-1",
            "verify_us":verify_us,"parallel_verify":parallel_verify,
            "reaped_pid":rejected,"cut":cut,"disk_sha256":hash}),
        )?;
        if let Some((mut spare, damage)) = trial.fp_spare.take() {
            let replacement = spare.node.vm.0.id();
            ensure!(
                wanted == 7 && replacement != rejected && spare.path != disk,
                "invalid FP spare"
            );
            spare.check_ready()?;
            run.event(
                json!({"phase":"fp-replace","spare_pid":replacement,"cut":cut,
                "running_writers":0,"elapsed_ms":trial.start.elapsed().as_millis()}),
            )?;
            trial.standby = Some(spare);
            trial.damage_vectors = damage;
            let reload = matches!(trial.reload, Reload::Sealed(..));
            // The spare was consumed above. Re-enter the entire import
            // verifier once, with the original fence, clock and HTTP peer.
            let mut result = import_stopped(run, dir, id, export, hash, Some(trial))?;
            ensure!(
                result["cut"] == cut && result["activated"] == (!damage || reload),
                "FP replacement changed cut or activation"
            );
            result["fp_replacement"] = json!({"primary":rejected,"spare":replacement,
                "exhausted":damage});
            return Ok(result);
        }
        if let Reload::Sealed(package, pin) = std::mem::replace(&mut trial.reload, Reload::Disabled)
        {
            ensure!(
                wanted == 7 && trial.fp_stage.is_some(),
                "unexpected reload mode"
            );
            let fresh = private_dir().tempdir_in(dir)?;
            let manifest = stage_checkpoint(package.path(), &pin, fresh.path())?;
            ensure!(
                manifest["instance"] == id
                    && manifest["disk_sha256"] == hash
                    && manifest["guest"] == export
                    && manifest["execution_image"] == trial.image
                    && manifest["cut"] == cut,
                "reload cut changed"
            );
            ensure!(
                sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))? == trial.image,
                "reload image changed"
            );
            let store = trial.cluster.as_mut().context("no reload quorum")?;
            store.admit_reload(run, &cut)?;
            run.event(json!({"phase":"fp-reload-admitted","cut":cut,"manifest_sha256":pin,
                "owner":"reloading-1","running_writers":0,"elapsed_ms":trial.start.elapsed().as_millis()}))?;
            for suffix in ["serial", "log"] {
                fs::rename(
                    run.dir.join(format!("target.{suffix}")),
                    run.dir.join(format!("rejected-spare.{suffix}")),
                )?;
            }
            let replacement = warm::Standby::prepare(run, fresh.path())?;
            let pid = replacement.node.vm.0.id();
            ensure!(pid != rejected, "reused receiver PID");
            run.event(
                json!({"phase":"fp-reload-ready","pid":pid,"switch_connected":false,
                "elapsed_ms":trial.start.elapsed().as_millis()}),
            )?;
            trial.standby = Some(replacement);
            trial.damage_vectors = false;
            trial.reload = Reload::Admitted(dir.to_owned());
            let mut result = import_stopped(
                run,
                fresh.path(),
                id,
                manifest["guest"].clone(),
                hash,
                Some(trial),
            )?;
            ensure!(
                result["activated"] == true && result["cut"] == cut && result["released"] == true,
                "reload execution incomplete"
            );
            result["fp_reload"] = json!({"pid":pid,"manifest_sha256":pin,"reaped_spare":rejected});
            return Ok(result);
        }
        return Ok(
            json!({"instance":id,"scope":"post-fence FP damage","activated":false,"switch_connected":false,"running_writers":0,"owner":"staged-1","cut":cut}),
        );
    }
    let replacing = live.as_ref().is_some_and(|t| t.replacement.is_some());
    let mut scan_mode = std::env::var("AOS_FP_TARGET_SCAN").ok();
    let damage_spare = replacing && scan_mode.as_deref() == Some("replace-parallel-damage");
    #[cfg(target_os = "linux")]
    if let Some(profile) = scan_mode.as_deref().filter(|s| backing::replace(s)) {
        if !replacing {
            use std::os::unix::process::ExitStatusExt;
            ensure!(
                wanted == 7
                    && job::direct_clock()
                    && matches!(seed_stage, Some(SeedStage::Verified(_)))
                    && dst.status()? == "paused",
                "replacement needs paused imported v7"
            );
            let mut trial = live.take().context("missing replacement trial")?;
            let cut = cut_id(id, &trial.image, &export, hash);
            warm::require_idle(port.as_ref().context("missing private NIC")?)?;
            volume::epoch::denied_write(run, &mut dst, &disk, "target-lost")?;
            let old = dst.vm.0.id();
            let start = Instant::now();
            let provider = dst.destination.take().context("no old provider")?;
            let old_provider = provider.provider_pid();
            let remaining = if backing::storage_loss(profile) {
                // A dead backend does not fence the board. Keep the guest
                // paused and observe an actual block failure before retirement.
                let log = run.dir.join("primary/target.log");
                let before = fs::read(&log)?;
                provider.stop(run)?;
                ensure!(
                    dst.status()? == "paused",
                    "receiver ran after provider loss"
                );
                dst.monitor.call(
                    "human-monitor-command",
                    json!({
                        "command-line":r#"qemu-io hd0 "read 1048576 4096""#
                    }),
                )?;
                let after = fs::read(log)?;
                let added = after
                    .strip_prefix(before.as_slice())
                    .context("changed primary log")?;
                ensure!(
                    std::str::from_utf8(added)?
                        .lines()
                        .filter(|l| *l == "read failed: Input/output error")
                        .count()
                        == 1
                        && dst.status()? == "paused"
                        && sha256_file(&disk)? == hash,
                    "missing paused provider read failure"
                );
                run.event(json!({"phase":"receiver-storage-lost","cut":cut,
                    "pid":old,"provider":old_provider,"disk":hash,"paused":true,
                    "read_errno":"EIO","offset":1048576,"bytes":4096}))?;
                None
            } else {
                Some(provider)
            };
            dst.crash()?;
            ensure!(
                dst.vm
                    .0
                    .try_wait()?
                    .is_some_and(|s| s.signal() == Some(libc::SIGKILL)),
                "receiver death not confirmed"
            );
            if let Some(provider) = remaining {
                provider.stop(run)?;
            }
            ensure!(sha256_file(&disk)? == hash, "lost receiver changed disk");
            drop((dst, volume, port));
            run.event(
                json!({"phase":"receiver-lost","pid":old,"provider":old_provider,
                "cut":cut,"reaped":true,"mode":profile}),
            )?;
            let store = trial
                .cluster
                .as_mut()
                .context("missing replacement quorum")?;
            store.check_fp_fence(run, &cut)?;
            let rescue = dir.join("rescue.bin");
            let frozen = dir.join("target.raw");
            let reserved = backing::reserved(profile);
            if matches!(profile, "replace-bad-ram" | "replace-bad-disk") {
                let path = if profile == "replace-bad-ram" {
                    &rescue
                } else {
                    &frozen
                };
                let mut byte = [0];
                let file = File::options().read(true).write(true).open(path)?;
                let offset = file
                    .metadata()?
                    .len()
                    .checked_sub(1)
                    .context("empty replacement input")?;
                file.read_exact_at(&mut byte, offset)?;
                file.write_all_at(&[byte[0] ^ 1], offset)?;
                file.sync_all()?;
            }
            if !rescue_matches(
                &mut component(&rescue, 512 << 20)?,
                export["ram_sha256"]
                    .as_str()
                    .context("missing rescue pin")?,
            )? || sha256_file(&frozen)? != hash
            {
                store.require_staged(run)?;
                run.event(json!({"phase":"replacement-refused","mode":profile,"cut":cut,"owner":"staged-1"}))?;
                bail!("damaged replacement input, staged owner retained");
            }
            ensure!(
                (profile == "replace" || reserved) && !dir.join("ram.bin").try_exists()?,
                "invalid replacement input"
            );
            fs::rename(rescue, dir.join("ram.bin"))?;
            File::open(dir)?.sync_all()?;
            let next;
            let fresh = if reserved {
                store.require_spare()?;
                let (mut ready, damage) =
                    trial.fp_spare.take().context("missing reserved receiver")?;
                ensure!(!damage, "invalid replacement profile");
                ready.check_ready()?;
                if matches!(profile, "replace-ready-lost" | "replace-storage-lost") {
                    let pid = ready.node.vm.0.id();
                    ready.node.crash()?;
                    ensure!(
                        ready
                            .node
                            .vm
                            .0
                            .try_wait()?
                            .is_some_and(|s| s.signal() == Some(libc::SIGKILL)),
                        "spare death not confirmed"
                    );
                    let service = ready
                        .node
                        .destination
                        .take()
                        .context("missing spare provider")?;
                    let provider = service.provider_pid();
                    service.stop(run)?;
                    store.check_fp_fence(run, &cut)?;
                    run.event(json!({"phase":"reserved-receiver-lost","pid":pid,"provider":provider,"reaped":true,"cut":cut,"owner":"staged-1","slot":3}))?;
                    bail!("both receivers reaped, staged owner retained");
                }
                ready
            } else {
                for name in ["target.log", "target.serial", "provider-destination.log"] {
                    fs::rename(run.dir.join(name), run.dir.join(format!("lost-{name}")))?;
                }
                next = private_dir().tempdir_in(dir)?;
                warm::Standby::prepare(run, next.path())?
            };
            let pid = fresh.node.vm.0.id();
            let provider = fresh
                .node
                .destination
                .as_ref()
                .context("missing fresh provider")?
                .provider_pid();
            ensure!(
                pid != old && provider != old_provider && file_id(&mem)? != file_id(&fresh.mem)?,
                "receiver resources reused"
            );
            drop(mem);
            let mut record = json!({"phase":"receiver-replaced","cut":cut,"pid":pid,"provider":provider,
                "old_pid":old,"old_provider":old_provider,"boot_us":start.elapsed().as_micros()});
            if reserved {
                record["reserved"] = json!(true);
                if backing::storage_loss(profile) {
                    record["storage_first"] = json!(true);
                    if backing::concurrent_rescue(profile) {
                        record["concurrent_rescue"] = json!(true);
                    }
                }
                let elapsed = record.as_object_mut().unwrap().remove("boot_us").unwrap();
                record["handoff_us"] = elapsed;
            }
            run.event(record.clone())?;
            trial.replacement = Some(record);
            trial.standby = Some(fresh);
            trial.seed_stage = None;
            if backing::parallel_spare(profile) {
                trial.fp_stage = Some(true);
            }
            return import_stopped(run, dir, id, export, hash, Some(trial));
        }
        scan_mode = Some(
            if backing::parallel_spare(profile) {
                "compare-parallel"
            } else {
                "compare"
            }
            .to_owned(),
        );
    }
    // A fault inside either parallel reader would race the other one.
    // Inject once on the controller before handing out read access.
    let damage = if scan_mode.as_deref() == Some("planned-parallel-damage") {
        ensure!(
            !replacing && matches!(seed_stage, Some(SeedStage::Verified(_))),
            "planned damage requires a verified primary"
        );
        scan_mode = Some("planned-parallel".to_owned());
        Some("planned-damaged")
    } else if damage_spare {
        Some("spare-damaged")
    } else {
        None
    };
    if let Some(phase) = damage {
        ensure!(dst.status()? == "paused", "damage requires paused receiver");
        let last = offsets[255] + BLOCK - 1;
        let mut byte = [0];
        mem.read_exact_at(&mut byte, last)?;
        mem.write_all_at(&[byte[0] ^ 1], last)?;
        run.event(json!({"phase":phase,"pid":dst.vm.0.id()}))?;
    }
    let readback = private_dir().tempdir_in(dir)?;
    #[cfg(target_os = "linux")]
    let recovery_scan = live
        .as_ref()
        .is_some_and(|t| t.admission.is_some() && t.held_since.is_some())
        && dst.destination.is_some()
        && std::env::var_os("AOS_RECOVERY_SCAN").is_some();
    #[cfg(not(target_os = "linux"))]
    let recovery_scan = false;
    if recovery_scan {
        let mode = std::env::var("AOS_RECOVERY_SCAN")?;
        ensure!(
            wanted == 7
                && scan_mode.is_none()
                && !replacing
                && seed_stage.is_none()
                && matches!(mode.as_str(), "compare-parallel" | "file"),
            "invalid recovery scan"
        );
        scan_mode = Some(mode);
    }
    let target = if let Some(mode) = scan_mode.as_deref() {
        ensure!(
            wanted == 7
                && (recovery_scan
                    || (job::direct_clock()
                        && (replacing || matches!(seed_stage, Some(SeedStage::Verified(_))))))
                && (matches!(
                    mode,
                    "compare" | "compare-parallel" | "planned-parallel" | "file" | "damage"
                ) || backing::protected(mode)),
            "invalid final receiver scan"
        );
        Some(backing::Target {
            mem: &mem,
            page,
            dist,
            offsets: &offsets,
            mode,
            expected: export["ram_sha256"]
                .as_str()
                .context("missing final RAM pin")?,
        })
    } else {
        None
    };
    // Verify the opened rescue descriptor
    // concurrently with the paused receiver, then hash it again on restore.
    let protected_mode = scan_mode.as_deref().filter(|m| backing::protected(m));
    let precheck = guest_clock::live() && protected_mode.is_some();
    let verify = || {
        export_guest(
            run,
            readback.path(),
            &mut dst,
            id,
            Snapshot::Receiver(target),
        )
    };
    let (mut received, checked) = if precheck {
        let mode = protected_mode.context("missing live protection")?;
        let path = dir.join("rescue.bin");
        let pin = export["ram_sha256"]
            .as_str()
            .context("missing rescue pin")?;
        std::thread::scope(|scope| -> Result<_> {
            let reader = std::thread::Builder::new()
                .spawn_scoped(scope, move || open_rescue(&path, pin, mode))?;
            let result = verify();
            let rescue = reader
                .join()
                .map_err(|_| anyhow::anyhow!("rescue reader panicked"))??;
            ensure!(
                rescue.1 || result.is_err(),
                "live rescue changed during receiver verification"
            );
            Ok((result, Some(rescue)))
        })?
    } else {
        (verify(), None)
    };
    let mut repaired = None;
    if let Some(mode) = scan_mode.as_deref().filter(|m| backing::protected(m)) {
        if received.as_ref().is_err_and(|e| e.is::<RamMismatch>()) {
            let started = Instant::now();
            let trial = live.as_mut().context("missing rescue trial")?;
            let cut = cut_id(id, &trial.image, &export, hash);
            let store = trial.cluster.as_mut().context("missing rescue quorum")?;
            ensure!(dst.status()? == "paused", "receiver ran before repair");
            warm::require_idle(port.as_ref().context("missing rescue NIC")?)?;
            store.check_fp_fence(run, &cut)?;
            let path = dir.join("rescue.bin");
            let pin = export["ram_sha256"]
                .as_str()
                .context("missing rescue pin")?;
            let (input, valid) = match checked {
                Some(rescue) => rescue,
                None => open_rescue(&path, pin, mode)?,
            };
            if !valid {
                run.event(json!({"phase":"rescue-invalid","cut":cut}))?;
            } else {
                ensure!(mode != "repair-bad", "corrupted rescue accepted");
                if guest_clock::live() {
                    pipeline_ram(input, &mem, &offsets, BLOCK as usize, &export["ram_sha256"])?;
                } else {
                    stage_ram(input, &mem, &offsets, BLOCK as usize, &export["ram_sha256"])?;
                }
                let fresh = private_dir().tempdir_in(dir)?;
                let retry = backing::Target {
                    mem: &mem,
                    page,
                    dist,
                    offsets: &offsets,
                    expected: pin,
                    mode: if mode == "repair-repeat" {
                        "damage"
                    } else if guest_clock::live() {
                        "planned-parallel"
                    } else {
                        "compare"
                    },
                };
                received = export_guest(
                    run,
                    fresh.path(),
                    &mut dst,
                    id,
                    Snapshot::Receiver(Some(retry)),
                );
                if received.is_ok() {
                    ensure!(
                        mode != "repair-repeat" && dst.status()? == "paused",
                        "bad receiver retry"
                    );
                    warm::require_idle(port.as_ref().context("missing rescue NIC")?)?;
                    store.check_fp_fence(run, &cut)?;
                    let record = json!({"phase":"receiver-repaired","mode":mode,"pid":dst.vm.0.id(),
                        "cut":cut,"sha256":pin,"bytes":512<<20,"repair_us":started.elapsed().as_micros()});
                    run.event(record.clone())?;
                    repaired = Some(record);
                }
            }
        }
    }
    if received
        .as_ref()
        .is_err_and(|error| error.is::<RamMismatch>())
    {
        ensure!(dst.status()? == "paused", "mismatched receiver ran");
        warm::require_idle(port.as_ref().context("missing private NIC")?)?;
        let store = live
            .as_mut()
            .and_then(|trial| trial.cluster.as_mut())
            .context("missing staged owner")?;
        store.require_staged(run)?;
        #[cfg(target_os = "linux")]
        {
            dst.destination
                .as_mut()
                .context("missing fenced volume")?
                .readback(run, id, "early", hash)?;
            volume::epoch::denied_write(run, &mut dst, &disk, "target-early")?;
        }
        dst.crash()?;
        ensure!(
            dst.vm.0.try_wait()?.is_some(),
            "damaged receiver still alive"
        );
        store.require_staged(run)?;
        run.event(json!({"phase":"receiver-scan-rejected","owner":"staged-1","reaped":true}))?;
        bail!("final receiver RAM mismatch, staged owner retained");
    }
    let mut received = received?;
    // Keep local measurement metadata outside the serialized guest image.
    // The complete image must still equal the original at recovery release.
    let recovery_readback = if recovery_scan {
        Some(
            received
                .as_object_mut()
                .and_then(|r| r.remove("receiver_scan"))
                .context("missing recovery scan receipt")?,
        )
    } else {
        None
    };
    ensure!(
        damage.is_none(),
        "injected corruption escaped final verification"
    );
    if let Some(record) = repaired {
        received["repair"] = record;
    }
    for field in [
        "fp_sha256",
        "format",
        "mac",
        "carrier",
        "net_status_negotiated",
        "gpa",
        "ram_bytes",
        "user_words",
        "vcpu_words",
        "ram_sha256",
        "cpu_sha256",
        "devices_sha256",
        "interrupts_sha256",
        "counter_hz",
        "virtual_ticks",
    ] {
        ensure!(
            received[field] == export[field],
            "receiver mismatch: {field}"
        );
    }
    // Keep the verified v7 import isolated from subsequent board writes.
    #[cfg(target_os = "linux")]
    let mut state_pin = [0u8; 505 * 8];
    #[cfg(target_os = "linux")]
    mem.read_exact_at(&mut state_pin, page)?;
    mem.write_all_at(&6u64.to_le_bytes(), page + 48)?;
    dst.monitor.call("cont", json!({}))?;
    stop_at(&mut dst, 7)?;
    let mut clock = [0u8; 24];
    mem.read_exact_at(&mut clock, page + 394 * 8)?;
    let read = |i: usize| u64::from_le_bytes(clock[i * 8..i * 8 + 8].try_into().unwrap());
    let cval = u64::from_le_bytes(cpu[57 * 8..58 * 8].try_into().unwrap());
    ensure!(
        read(0).wrapping_sub(read(1)) == ticks && read(2) == cval,
        "timer translation mismatch"
    );
    let verification = Instant::now();
    verify_frozen(&[&disk, &dir.join("source.raw")], hash, parallel_verify)
        .context("disk changed during import")?;
    let verify_us = verification.elapsed().as_micros();
    let mut receipt = json!({"instance":id,"scope":"fresh stopped seL4 receiver","board_stream":false,
        "reject_poll":reject_poll,
        "volume_rejection":rejected,"volume_accepted_ticks":accepted_ticks,
        "wrong_volume_rejected":true,"boot_block_instance_verified":true,"ring_cuts":cuts,
        "wrong_mac_rejected":true,"carrier_mismatch_rejected":true,"bad_status_rejected":true,
        "incompatible_distributor_rejected":true,"occupied_lr_rejected":true,
        "clock":{"receiver_counter":read(0),"cntvoff":read(1),"cval":cval,"frequency_mismatch_rejected":true},
        "export":export,"readback":received,"disk_sha256":hash,"overlap_rejected":true,"activated":false});
    if let Some(scan) = recovery_readback {
        receipt["recovery_scan"] = scan;
    }
    if replacing {
        let trial = live.as_mut().context("no replacement")?;
        let cut = cut_id(id, &trial.image, &received, hash);
        let record = trial
            .replacement
            .take()
            .context("no replacement identity")?;
        ensure!(
            record["cut"] == cut && record["pid"] == dst.vm.0.id() && dst.status()? == "paused",
            "changed replacement"
        );
        trial
            .cluster
            .as_mut()
            .context("missing replacement quorum")?
            .check_fp_fence(run, &cut)?;
        receipt["replacement"] = record;
        receipt["fence_read"] = json!(true);
    } else if matches!(seed_stage, Some(SeedStage::Verified(_))) {
        receipt["fence_read"] = json!(true);
    } else if let Some(stage) = seed_stage {
        receipt["parallel_seed"] = json!(matches!(stage, SeedStage::Parallel));
    }
    if let Some(times) = image_times {
        receipt["standby_checks"] = times;
    }
    if let Some(ms) = prep {
        receipt["standby_ms"] = json!(ms);
        receipt["switch_connected"] = json!(false);
    }
    if let Some(mut live) = live {
        #[cfg(target_os = "linux")]
        let recovered = live.admission.is_some() && dst.destination.is_some();
        #[cfg(not(target_os = "linux"))]
        let recovered = false;
        let network_dir = match &live.reload {
            Reload::Admitted(path) => path.as_path(),
            Reload::Disabled => dir,
            Reload::Sealed(..) => bail!("reload requires both receiver refusals"),
        };
        run.event(json!({"phase":"verified-before-activation","elapsed_ms":live.start.elapsed().as_millis(),
            "parallel_verify":parallel_verify,"verify_us":verify_us}))?;
        if let Some(store) = &mut live.cluster {
            ensure!(
                dst.status()? == "paused" && dst.capacity()? == 2048,
                "unready receiver"
            );
            #[cfg(target_os = "linux")]
            let paired = guest_clock::live() && std::env::var_os("AOS_REMOTE_LANES").is_some();
            #[cfg(not(target_os = "linux"))]
            let paired = false;
            #[cfg(target_os = "linux")]
            if paired {
                if std::env::var("AOS_RESOURCE_INTERRUPT").as_deref() == Ok("volume") {
                    warm::damage(volume.as_ref().context("missing fault volume")?, &disk)?;
                    run.event(json!({"phase":"trial-volume-damaged","offset":(64<<20)-1}))?;
                }
                receipt["destination_pair"] = warm::verify_before_commit(
                    run,
                    &mut dst,
                    volume.as_ref().context("missing attached volume")?,
                    &disk,
                    hash,
                    id,
                )?;
            }
            if !paired {
                if let Some(fd) = &volume {
                    warm::verify_disk(&mut dst, fd, &disk, hash)?;
                } else {
                    ensure!(sha256_file(&disk)? == hash, "unverified receiver disk");
                }
                #[cfg(target_os = "linux")]
                if let Some(target) = &mut dst.destination {
                    target.readback(run, id, "early", hash)?;
                }
            }
            #[cfg(target_os = "linux")]
            if dst.destination.is_some() {
                volume::epoch::denied_write(run, &mut dst, &disk, "target-early")?;
            }
            #[cfg(target_os = "linux")]
            if paired {
                ensure!(
                    std::env::var("AOS_RESOURCE_INTERRUPT").as_deref() != Ok("volume"),
                    "damaged disk passed readback"
                );
                warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                let lanes =
                    PathBuf::from(std::env::var_os("AOS_REMOTE_LANES").context("missing lanes")?);
                run.event(json!({"phase":"validation-ready","disk":hash}))?;
                File::create_new(lanes.join("validated"))?;
            }
            let digest = cut_id(id, &live.image, &received, hash);
            if let Some(nic) = &port {
                warm::require_idle(nic)?;
            }
            if let Some(trial) = live.controller {
                receipt["controller"] = store.replace_controller(run, &digest, trial, || {
                    ensure!(dst.status()? == "paused", "receiver ran without readback");
                    warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                    ensure!(sha256_file(&disk)? == hash, "disk changed during minority");
                    run.event(
                        json!({"phase":"readback-fenced","cut":digest,"disk_sha256":hash,
                        "receiver_paused":true,"private_nic_idle":true}),
                    )
                })?;
                warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                ensure!(sha256_file(&disk)? == hash, "paused receiver disk changed");
            } else if recovered {
                store.confirm_recovery(
                    run,
                    &digest,
                    live.admission.context("missing storage admission")?,
                )?;
            } else {
                store.commit_cut(
                    run,
                    &digest,
                    live.admission.is_some() || matches!(live.reload, Reload::Admitted(_)),
                    live.admission,
                )?;
            }
            ensure!(dst.status()? == "paused", "receiver ran during commit");
            run.event(json!({"phase":"commit","epoch":if recovered {3}else{2},"cut":digest,"activated":false}))?;
            store.barrier(run, quorum::supervisor::Phase::Committed, dir)?;
            restore_loss(run, live.admission.is_some(), "commit")?;
            receipt["cut"] = json!(digest);
            let fault_at = Instant::now();
            #[cfg(target_os = "linux")]
            if let Some(target) = &dst.destination {
                target.boundary(run, "committed")?;
                store.storage_stop(run, dir, "committed")?;
                if target.damage() {
                    warm::damage(volume.as_ref().context("missing standby disk")?, &disk)?;
                    run.event(json!({"phase":"destination-damaged"}))?;
                }
            }
            #[cfg(target_os = "linux")]
            if let Some(fault @ (ColdLoss::Recover | ColdLoss::Damage)) = live.cold_loss {
                ensure!(
                    !recovered
                        && live.controller.is_none()
                        && live.writer.is_some()
                        && dst.status()? == "paused",
                    "invalid cold loss boundary"
                );
                warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                let boot = live.recovery.as_ref().context("missing recovery boot")?;
                let target = dst.destination.take().context("missing storage provider")?;
                let pid = dst.vm.0.id();
                let provider = target.provider_pid();
                dst.crash()?;
                target.stop(run)?;
                store.require_fenced(run)?;
                let source = dir.join("source.raw");
                ensure!(
                    sha256_file(&source)? == hash && sha256_file(&disk)? == hash,
                    "disk changed before cold recovery"
                );
                let count = writes::verify_source(dir, id)?;
                run.event(json!({"phase":"pre-grant-loss","cut":digest,"reaped":pid,
                    "provider_stopped":provider,"running_writers":0,"source_records":count,
                    "disk_sha256":hash}))?;
                if matches!(fault, ColdLoss::Damage) {
                    warm::damage(&File::options().read(true).write(true).open(&disk)?, &disk)?;
                    run.event(json!({"phase":"pre-grant-disk-damaged"}))?;
                }
                receipt["recovery"] = recover(
                    run,
                    store,
                    live.profile,
                    id,
                    RecoveryDisks {
                        admission: Admission::Frozen(&digest),
                        current: &disk,
                        stale: &source,
                        digest: hash,
                        old: hash,
                    },
                    fault_at,
                    Some((boot, count)),
                )?;
                receipt["scope"] = json!("cold boot after committed receiver loss before grant");
                receipt["volatile_state_preserved_after_loss"] = json!(false);
                receipt["released"] = json!(true);
                return Ok(receipt);
            }
            if live.disk_after_commit {
                warm::damage(
                    volume.as_ref().context("no attached standby volume")?,
                    &disk,
                )?;
            }
            if let Some(fd) = &volume {
                let check = warm::verify_disk(&mut dst, fd, &disk, hash);
                if live.disk_after_commit {
                    ensure!(
                        check.is_err_and(|e| e.is::<warm::DiskMismatch>())
                            && dst.status()? == "paused",
                        "expected postcommit disk rejection while paused"
                    );
                    warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                    dst.crash()?;
                    store.require_fenced(run)?;
                    ensure!(
                        sha256_file(&dir.join("source.raw"))? == hash
                            && sha256_file(&dir.join("target.raw"))? == hash,
                        "frozen disk changed after commit"
                    );
                    receipt["postcommit_disk_rejected"] = json!(true);
                    receipt["running_writers"] = json!(0);
                    receipt["committed_owner"] = json!("target-2");
                    let count = writes::verify_source(dir, id)?;
                    receipt["source_records"] = json!(count);
                    run.event(json!({"phase":"committed-disk-rejected","running_writers":0,"switch_connected":false}))?;
                    if let Some(boot) = &live.recovery {
                        if live.controller.is_some() {
                            store.undispatched(run, &digest, hash, false)?;
                            store.require_fenced(run)?;
                            receipt["uncertain_dispatch_refused"] = json!(true);
                        } else {
                            receipt["recovery"] = recover(
                                run,
                                store,
                                live.profile,
                                id,
                                RecoveryDisks {
                                    admission: Admission::Frozen(&digest),
                                    current: &dir.join("target.raw"),
                                    stale: &dir.join("source.raw"),
                                    digest: hash,
                                    old: hash,
                                },
                                fault_at,
                                Some((boot, count)),
                            )?;
                            receipt["scope"] = json!("cold boot from undispatched frozen cut");
                            receipt["volatile_state_preserved_after_loss"] = json!(false);
                            receipt["released"] = json!(true);
                        }
                    }
                    return Ok(receipt);
                }
                check?;
                run.event(json!({"phase":"committed-disk-verified","pid":dst.vm.0.id(),"disk_sha256":hash}))?;
            }
            #[cfg(target_os = "linux")]
            if recovered {
                let nic = port.as_ref().context("recovery NIC missing")?;
                warm::require_idle(nic)?;
                ensure!(
                    dst.status()? == "paused",
                    "receiver running before commit scan"
                );
                let pin = export["ram_sha256"]
                    .as_str()
                    .context("missing recovery RAM hash")?;
                let fault = std::env::var("AOS_FP_PREBOOT").ok();
                // Re-read live VMM state before the RAM scan, since the
                // trusted FP capture stub temporarily borrows guest RAM.
                let started = Instant::now();
                let damage = fault.as_deref() == Some("commit-timer");
                let request = if damage { 13u64 } else { 12u64 };
                mem.write_all_at(&request.to_le_bytes(), page + 48)?;
                dst.monitor.call("cont", json!({}))?;
                stop_at(&mut dst, 7)?;
                warm::require_idle(nic)?;
                state_pin[48..56].copy_from_slice(&7u64.to_le_bytes());
                state_pin[394 * 8..397 * 8].copy_from_slice(&clock);
                state_pin[321 * 8..322 * 8].copy_from_slice(&read(1).to_le_bytes());
                let mut current = [0u8; 505 * 8];
                let mut distributor = [0u8; 4096];
                mem.read_exact_at(&mut current, page)?;
                mem.read_exact_at(&mut distributor, dist - BASE)?;
                let changed = current
                    .iter()
                    .zip(state_pin.iter())
                    .position(|(a, b)| a != b)
                    .map(|i| i / 8);
                let irq_changed = distributor != interrupts[..4096];
                if changed.is_some() || irq_changed {
                    dst.destination
                        .as_mut()
                        .context("missing recovered destination")?
                        .readback(run, id, "committed", hash)?;
                    run.event(
                        json!({"phase":"committed-state-rejected","cut":digest,"pid":dst.vm.0.id(),
                        "word":changed,"distributor_changed":irq_changed,"timer_fault":damage,
                        "paused":true,"nic_idle":true}),
                    )?;
                    bail!("committed receiver state changed at word {changed:?}, distributor={irq_changed}");
                }
                ensure!(!damage, "timer fault undetected");
                run.event(json!({"phase":"committed-state-verified","cut":digest,"pid":dst.vm.0.id(),
                    "elapsed_us":started.elapsed().as_micros(),"words":505,"distributor_bytes":4096}))?;
                match fault.as_deref() {
                    Some("commit-damage") => {
                        let at = offsets[255] + BLOCK - 1;
                        let mut byte = [0];
                        mem.read_exact_at(&mut byte, at)?;
                        mem.write_all_at(&[byte[0] ^ 1], at)?;
                        run.event(json!({"phase":"committed-ram-damaged","byte":256*BLOCK-1}))?;
                    }
                    Some("commit-map") => {
                        let mut entries = [0; 16];
                        mem.read_exact_at(&mut entries, page + 7 * 8)?;
                        entries.rotate_left(8);
                        mem.write_all_at(&entries, page + 7 * 8)?;
                        run.event(json!({"phase":"committed-map-swapped","frames":[0,1]}))?;
                    }
                    _ => {}
                }
                let start = Instant::now();
                let scan = committed_ram(&mem, page, dist, &offsets, pin);
                let elapsed = start.elapsed().as_micros();
                ensure!(
                    dst.status()? == "paused",
                    "receiver resumed during commit scan"
                );
                warm::require_idle(nic)?;
                if let Err(err) = scan {
                    dst.destination
                        .as_mut()
                        .context("missing recovered destination")?
                        .readback(run, id, "committed", hash)?;
                    run.event(json!({"phase":"committed-ram-rejected","cut":digest,"pid":dst.vm.0.id(),
                        "error":err.to_string(),"elapsed_us":elapsed,"paused":true,"nic_idle":true}))?;
                    return Err(err);
                }
                ensure!(
                    !matches!(fault.as_deref(), Some("commit-damage" | "commit-map")),
                    "commit fault undetected"
                );
                run.event(json!({"phase":"committed-ram-verified","cut":digest,"pid":dst.vm.0.id(),
                        "elapsed_us":elapsed,"ram_sha256":pin,"frames":offsets.len(),"bytes":BLOCK*offsets.len() as u64}))?;
            }
            #[cfg(target_os = "linux")]
            if let Some(target) = &mut dst.destination {
                target.admit(run, id, &digest, hash, dst.vm.0.id(), store, recovered)?;
                ensure!(dst.status()? == "paused", "receiver ran during grant");
                store.storage_stop(run, dir, "granted")?;
                if live.grant_rewrite {
                    ensure!(
                        live.grant_loss
                            && !recovered
                            && live.controller.is_none()
                            && guest_clock::live(),
                        "invalid rewrite injection"
                    );
                    rewrite_paused_grant(run, store, &digest, dst.vm.0.id())?;
                    receipt["rewrite_refused"] = json!(true);
                }
                if !live.grant_loss {
                    target_dispatch(run, store, &digest, dst.vm.0.id(), recovered)?;
                    store.storage_stop(run, dir, "intent")?;
                }
                if live.grant_loss || (guest_clock::live() && live.loss) {
                    ensure!(
                        !recovered
                            && live.controller.is_none()
                            && live.writer.is_some()
                            && dst.status()? == "paused",
                        "invalid grant loss boundary"
                    );
                    warm::require_idle(port.as_ref().context("missing private NIC")?)?;
                    let pid = dst.vm.0.id();
                    let mut target = dst.destination.take().context("missing storage provider")?;
                    dst.crash()?;
                    run.event(json!({"phase":"granted-loss","pid":pid,"cut":digest,"paused":true,"nic_idle":true}))?;
                    target.revoke_paused(run, id, &disk, pid, hash)?;
                    target.stop(run)?;
                    store.require_fenced(run)?;
                    // A grant is insufficient once dispatch intent is published.
                    // Probe the exact retirement guard without writing in either case.
                    store.check_grant_only(
                        run,
                        &digest,
                        hash,
                        pid,
                        live.grant_loss && !live.grant_rewrite,
                    )?;
                    store.undispatched(run, &digest, hash, false)?;
                    store.require_fenced(run)?;
                    ensure!(
                        sha256_file(&disk)? == hash
                            && sha256_file(&dir.join("source.raw"))? == hash,
                        "disk changed after grant loss"
                    );
                    if let Some(
                        fault @ (ColdLoss::Retire
                        | ColdLoss::RetireDamage
                        | ColdLoss::Cancel
                        | ColdLoss::CancelDamage),
                    ) = live.cold_loss
                    {
                        // Only this branch holds the original paused child continuously
                        // from target_dispatch through reap. No resume has been sent.
                        let cancel = matches!(fault, ColdLoss::Cancel | ColdLoss::CancelDamage);
                        let grant = if cancel {
                            ensure!(live.loss && !live.grant_loss, "missing dispatch intent");
                            quorum::PausedGrant::ReapedBeforeResume(pid)
                        } else {
                            ensure!(live.grant_loss, "dispatch intent forbids grant retirement");
                            quorum::PausedGrant::BeforeIntent(pid)
                        };
                        let boot = live.recovery.as_ref().context("missing recovery boot")?;
                        let count = writes::verify_source(dir, id)?;
                        run.event(json!({"phase":"retirement-ready","pid":pid,"cut":digest,
                            "disk_sha256":hash,"source_records":count,"running_writers":0}))?;
                        if matches!(fault, ColdLoss::RetireDamage | ColdLoss::CancelDamage) {
                            warm::damage(
                                &File::options().read(true).write(true).open(&disk)?,
                                &disk,
                            )?;
                            run.event(json!({"phase":"retirement-disk-damaged"}))?;
                        }
                        receipt["recovery"] = recover(
                            run,
                            store,
                            live.profile,
                            id,
                            RecoveryDisks {
                                admission: Admission::Retired(&digest, grant),
                                current: &disk,
                                stale: &dir.join("source.raw"),
                                digest: hash,
                                old: hash,
                            },
                            fault_at,
                            Some((boot, count)),
                        )?;
                        if cancel {
                            receipt["scope"] =
                                json!("cold boot after cancelling unconsumed dispatch");
                            receipt["dispatch_cancelled"] = json!(true);
                        } else {
                            receipt["scope"] =
                                json!("cold boot after retiring paused receiver grant");
                        }
                        receipt["volatile_state_preserved_after_loss"] = json!(false);
                        receipt["grant_revoked"] = json!(true);
                        receipt["released"] = json!(true);
                        return Ok(receipt);
                    }
                    let (phase, scope) = if live.grant_loss {
                        (
                            "granted-cold-refused",
                            "granted receiver lost before dispatch",
                        )
                    } else {
                        (
                            "post-intent-cold-refused",
                            "granted receiver lost after dispatch intent",
                        )
                    };
                    run.event(json!({"phase":phase,"cut":digest,"disk":hash,"running_writers":0}))?;
                    receipt["scope"] = json!(scope);
                    receipt["grant_revoked"] = json!(true);
                    receipt["running_writers"] = json!(0);
                    receipt["source_records"] = json!(writes::verify_source(dir, id)?);
                    receipt["committed_owner"] = json!("target-2");
                    return Ok(receipt);
                }
            }
            ensure!(!live.grant_loss, "missing granted receiver");
            if live.loss
                || matches!(
                    live.controller,
                    Some(quorum::Trial::LostPermit | quorum::Trial::ClaimTimeout)
                )
            {
                dst.crash()?;
                store.require_fenced(run)?;
                ensure!(
                    sha256_file(&disk)? == hash && sha256_file(&dir.join("source.raw"))? == hash,
                    "disk changed after receiver loss"
                );
                if guest_clock::live() && live.loss {
                    // The old disk digest still matches, but a dispatch
                    // intent makes a frozen takeover inadmissible.
                    store.undispatched(run, &digest, hash, false)?;
                    store.require_fenced(run)?;
                    run.event(json!({"phase":"post-intent-cold-refused","cut":digest}))?;
                }
                receipt["scope"] = if matches!(live.controller, Some(quorum::Trial::ClaimTimeout)) {
                    json!("claim timed out, receiver fenced without activation")
                } else if live.controller.is_some() {
                    json!("controller died after claim, receiver fenced without activation")
                } else {
                    json!("independent receiver loss before activation")
                };
                receipt["running_writers"] = json!(0);
                if live.writer.is_some() {
                    receipt["source_records"] = json!(writes::verify_source(dir, id)?);
                }
                receipt["committed_owner"] = json!("target-2");
                return Ok(receipt);
            }
        }
        let link = if let Some(port) = port {
            let link = warm::Link::connect(
                network_dir,
                port,
                live.application_receipt.then_some(live.start),
            )?;
            receipt["switch_connected"] = json!(true);
            run.event(
                json!({"phase":"standby-linked","elapsed_ms":live.start.elapsed().as_millis()}),
            )?;
            Some(link)
        } else {
            None
        };
        let watch = live
            .last_write
            .as_ref()
            .map(|last| writes::Observer::start(&disk, id, last.index + 1))
            .transpose()?;
        let mut report = live
            .application_receipt
            .then(|| UnixStream::connect(network_dir.join("receipt")))
            .transpose()?;
        let pressure = ipc_pressure()?;
        let read_rounds = || ipc_rounds(&fs::read_to_string(run.dir.join("target.serial"))?);
        let initial = if pressure { read_rounds()? } else { 0 };
        #[cfg(target_os = "linux")]
        let cpu_probe = std::env::var_os("AOS_RECEIVER_CPU")
            .map(|_| scheduling::Probe::start(&mut dst, live.start))
            .transpose()?;
        let activation = live.start.elapsed().as_micros();
        mem.write_all_at(&9u64.to_le_bytes(), page + 48)?;
        dst.monitor.call("cont", json!({}))?;
        stop_at(&mut dst, 10)?;
        let activated = live.start.elapsed().as_micros();
        dst.monitor.call("cont", json!({}))?;
        let dispatch = live.start.elapsed().as_millis();
        if let Some((request, suspended)) = live.final_stop {
            receipt["final_stop"] = json!({"request_us":request,"suspended_us":suspended,
                "activation_us":activation,"activated_us":activated,
                "min_us":activation-suspended,"max_us":activated-request});
        }
        run.event(json!({"phase":"dispatched","elapsed_ms":dispatch}))?;
        if let Some(store) = &live.cluster {
            store.storage_stop(run, dir, "dispatched")?;
        }
        restore_loss(run, live.admission.is_some(), "dispatch")?;
        let reconnect = live.admission.is_some() && live.held_since.is_none();
        let body = if reconnect {
            format!("restore-{id}").repeat(1024)
        } else {
            id.repeat(1024)
        };
        if let Some(port) = &report {
            warm::require_idle(port)?;
        }
        let submit = live.start.elapsed().as_micros();
        if !reconnect {
            if let Some(held) = live.held_since {
                warm::require_idle(&live.peer)?;
                receipt["prefix_hold_us"] = json!(held.elapsed().as_micros());
            }
            live.peer.write_all(&body.as_bytes()[body.len() / 2..])?;
        }
        let submitted = live.start.elapsed().as_micros();
        let collect = |link: warm::Link| -> Result<Value> {
            let traces = link.finish()?;
            let [outbound, inbound] = traces.as_slice() else {
                bail!("missing private relay trace");
            };
            let intervals = relay::intervals(outbound, inbound, submit, body.len() / 2);
            if intervals
                .as_ref()
                .is_none_or(|v| v["download_tail"].is_null())
            {
                run.event(json!({"phase":"ambiguous-download",
                    "relative":relay::download_ranges(outbound, inbound, body.len() / 2)}))?;
            }
            let event = json!({"phase":"relay","submit_us":submit,"submitted_us":submitted,
                              "intervals_us":intervals,"outbound":outbound,"inbound":inbound});
            run.event(event.clone())?;
            Ok(event)
        };
        if let Some(port) = &mut report {
            let arrival_us = match warm::application_receipt(port, body.as_bytes(), live.start) {
                Ok(elapsed) => elapsed,
                Err(error) => {
                    if let Some(link) = link {
                        collect(link)
                            .context(format!("callback failed ({error}), collecting trace"))?;
                    }
                    return Err(error);
                }
            };
            let elapsed = arrival_us / 1000;
            receipt["application_us"] = json!(arrival_us);
            receipt["application_ms"] = json!(elapsed);
            run.event(json!({"phase":"application-receipt","elapsed_ms":elapsed}))?;
        }
        #[cfg(target_os = "linux")]
        let cpu_trace = cpu_probe.map(|p| p.finish(run)).transpose()?;
        let mut cc = dst.connect()?;
        run.event(json!({"phase":"target-cc","elapsed_ms":live.start.elapsed().as_millis()}))?;
        // Collect the register witness even if a later shell check fails.
        if live.stock.is_some() {
            fp::stock(run, &mut dst, &mut cc, live.profile, live.stock)?;
            if let Some(reader) = live.reader {
                fp::close_stream(
                    run,
                    &mut dst,
                    &mut cc,
                    live.profile,
                    id,
                    reader,
                    "destination",
                )?;
                receipt["stock_stream"] = json!(true);
            }
        } else if live.vectors {
            if let Some(times) = live.pair {
                fp::pair_finish(run, &mut dst, &mut cc, live.profile, id, times)?;
                fp::owner(run, id, &cpu, &export["fp_sha256"])?;
            }
            fp::finish(run, &mut dst, &mut cc, live.profile, id, false)?;
            if guest_clock::enabled() {
                receipt["clock_sampled"] = json!(true);
            }
        }
        // Avoid command substitutions while the background HTTP job
        // exits. Keep the delay and require both independent guest tokens.
        let after = dst.challenge(&mut cc,live.profile,
            "if ! read -r saved </tmp/w; then reason=read; \
             elif test \"$saved\" != \"$token\"; then reason=token; \
             elif ! sleep 1; then reason=sleep; \
             elif ! read up rest </proc/uptime; then reason=clock; \
             else reason=ok; fi; \
             if test \"$reason\" = ok; then printf 'awake-%s %s %s END-%s\\n' \"$token\" $$ \"$up\" awake; \
             else printf 'wake-failed-%s END-%s\\n' \"$reason\" awake; fi",
            "END-awake")?;
        fs::write(run.dir.join("awake.console"), &after)?;
        ensure!(
            !after.lines().any(|s| s.trim().starts_with("wake-failed-")),
            "guest rejected wake challenge, see awake.console"
        );
        let (pid, t) = witness(&after, &format!("awake-{id}"))?;
        ensure!(
            pid == live.pid && t > live.uptime,
            "shell or clock mismatch"
        );
        let awake = live.start.elapsed().as_millis();
        run.event(json!({"phase":"awake","pid":pid,"uptime":t,"elapsed_ms":awake}))?;
        let pages = id.repeat(16384);
        let pages_digest = format!("{:x}", Sha256::digest(pages.as_bytes()));
        let memory = dst.challenge(&mut cc,live.profile,
            "sha256sum /tmp/pages && dd if=/tmp/pages of=/dev/vda bs=4096 seek=1024 && sync && printf 'pages-%s\\n' saved",
            "pages-saved")?;
        fs::write(run.dir.join("pages-after.console"), &memory)?;
        ensure!(
            memory.contains(&pages_digest),
            "restored memory workload mismatch"
        );
        let io = dst.challenge(&mut cc,live.profile,
            "echo 3 >/proc/sys/vm/drop_caches && test \"$(dd if=/dev/vda bs=512 skip=2048 count=1 2>/dev/null | head -1)\" = \"$token\" && \
             echo $token | dd of=/dev/vda bs=512 seek=4096 && sync && ping -c 2 -W 4 10.0.2.2 && printf 'io-%s\\n' complete",
            "io-complete")?;
        fs::write(run.dir.join("io.console"), &io)?;
        let payload = if reconnect {
            // The old switch and half-completed download died with the
            // supervisor. Use a distinct path, output file and payload.
            fresh_request(
                run,
                &mut dst,
                &mut cc,
                live.profile,
                &mut live.peer,
                &format!("restore-{id}"),
                &body,
            )?
        } else {
            dst.challenge(&mut cc,live.profile,
            "while ! test -e /tmp/fetched; do sleep 1; done; sha256sum /tmp/data && printf 'transfer-%s\\n' done",
            "transfer-done")?
        };
        fs::write(run.dir.join("payload.console"), &payload)?;
        let digest = format!("{:x}", Sha256::digest(body.as_bytes()));
        ensure!(payload.contains(&digest), "TCP payload mismatch");
        if reconnect {
            receipt["fresh_http_verified_ms"] = json!(live.start.elapsed().as_millis());
            run.event(json!({"phase":"fresh-http","digest":digest,"elapsed_ms":receipt["fresh_http_verified_ms"]}))?;
        }
        if live.application_receipt {
            let times = dst.challenge(&mut cc, live.profile,
                "sha256sum /tmp/response && read a b c </tmp/http-times && printf 'clock-%s %s %s %s END-%s\\n' \"$token\" \"$a\" \"$b\" \"$c\" http",
                "END-http")?;
            let expected_reply = format!("{:x}", Sha256::digest(b"ok"));
            ensure!(
                times.contains(&expected_reply),
                "wrong HTTP response in guest"
            );
            receipt["http_response_sha256"] = json!(expected_reply);
            let times = relay::guest_clock(&times, id, live.uptime)?;
            receipt["http_guest_uptime_s"] = json!(times);
            if job::direct_clock() && job::profile()?.as_deref() == Some("background-plain") {
                receipt["fp_nice"] = json!(10);
                receipt["fp_plain"] = json!(true);
            }
            if job::traced()? {
                let counters = job::collect(&mut dst, &mut cc, live.profile, id)?;
                if job::direct_clock() {
                    receipt["fp_nice"] = json!(job::nice()?.context("missing FP priority")?);
                }
                run.event(json!({"phase":"guest-job","counters":counters}))?;
                receipt["guest_job"] = counters;
            }
            let trace = rx::snapshot(&mem, dist - BASE, hz)?;
            run.event(json!({"phase":"receiver-rx","trace":trace}))?;
            rx::require_progress(&trace)?;
            receipt["receiver_rx"] = trace;
        }
        drop(mem);
        if let Some(boot) = &live.recovery {
            boot.check()?;
            ensure!(live.cluster.is_some(), "recovery requires quorum");
            writes::still_running(
                run,
                &mut dst,
                &mut cc,
                live.profile,
                live.writer.context("recovery requires active writer")?,
                &mut live.peer,
            )?;
        } else if let Some(writer) = live.writer {
            if let Some(store) = live.cluster.as_ref().filter(|s| s.writing_barrier()) {
                writes::still_running(
                    run,
                    &mut dst,
                    &mut cc,
                    live.profile,
                    writer,
                    &mut live.peer,
                )?;
                store.barrier(run, quorum::supervisor::Phase::Writing, dir)?;
                bail!("missed active writer crash");
            }
            writes::stop(run, &mut dst, &mut cc, live.profile, writer, &mut live.peer)?;
        }
        #[cfg(target_os = "linux")]
        if let Some(mut target) = dst.destination.take() {
            dst.monitor.call("stop", json!({}))?;
            ensure!(dst.status()? == "paused", "destination still running");
            let proof = target.revoke(run, id, &disk, &dir.join("source.raw"), dst.vm.0.id())?;
            if guest_clock::live() && std::env::var_os("AOS_LIVE_HOLD").is_some() {
                receipt["destination_log"] = proof;
            }
            volume::epoch::denied_write(run, &mut dst, &disk, "target-revoked")?;
            dst.destination = Some(target);
        }
        let challenge = live.start.elapsed().as_millis();
        let lost_at = Instant::now();
        if live.recovery.is_some() {
            dst.crash()?;
            run.event(json!({"phase":"active-writer-loss","running_writers":0,
                "elapsed_ms":challenge,"previous_owner":"target-2"}))?;
        } else {
            dst.quit()?;
        }
        #[cfg(target_os = "linux")]
        if let Some(target) = dst.destination.take() {
            target.stop(run)?;
        }
        if pressure {
            let completed = read_rounds()?;
            // Discard the first potentially in-flight serial batch at the cut.
            ensure!(
                completed.saturating_sub(initial) >= 32,
                "native IPC stalled across activation"
            );
            receipt["native_ipc"] = json!({"before":initial,"after":completed,
                "complete_rounds_min":completed-initial-16,
                "malformed_denials_min":4*u64::from(completed-initial-16),
                "network_refusals_min":completed-initial-16});
        }
        if live.application_receipt {
            receipt["relay"] = collect(link.context("missing private relay")?)?;
            if live.held_since.is_some() {
                ensure!(
                    receipt["relay"]["intervals_us"]["download_tail"].is_object(),
                    "missing TCP suffix continuity evidence"
                );
            }
            #[cfg(target_os = "linux")]
            if let Some(trace) = cpu_trace {
                if let Ok(mode) = std::env::var("AOS_LIVE_VCPU_PAIR") {
                    receipt["vcpu_pair"] = json!(mode);
                }
                if let Ok(mode) = std::env::var("AOS_LIVE_SOURCE_TCG") {
                    receipt["source_tcg"] = json!(mode);
                }
                receipt["receiver_cpu"] = trace.report(
                    submit,
                    receipt["application_us"]
                        .as_u64()
                        .context("no callback timestamp")?
                        .into(),
                    &receipt["relay"]["intervals_us"],
                )?;
            }
        }
        let expected = dir.join("expected.raw");
        fs::copy(dir.join("source.raw"), &expected)?;
        File::options()
            .write(true)
            .open(&expected)?
            .write_all_at(pages.as_bytes(), 4 << 20)?;
        File::options()
            .write(true)
            .open(&expected)?
            .write_all_at(format!("{id}\n").as_bytes(), 2 << 20)?;
        if let Some(writer) = live.writer {
            receipt["records"] = writes::verify(
                run,
                dir,
                &disk,
                &expected,
                id,
                writer,
                live.recovery.is_some(),
            )?;
            let before = receipt["records"]["source"]
                .as_u64()
                .context("missing source count")?;
            if reconnect {
                receipt["records"]["http_retry_seen"] = Value::Null;
            } else if live.admission.is_none() {
                receipt["records"]["visibility_gap"] = writes::visibility(
                    live.last_write.context("missing source observation")?,
                    watch.context("missing target observer")?.finish()?,
                    before as usize,
                )?;
            }
        }
        let written = sha256_file(&disk)?;
        ensure!(
            written == sha256_file(&expected)? && sha256_file(&dir.join("source.raw"))? == hash,
            "unexpected disk delta"
        );
        receipt["scope"] = json!("disposable independent execution experiment");
        if let Some(store) = &mut live.cluster {
            ensure!(
                dst.vm.0.try_wait()?.is_some(),
                "live receiver during release"
            );
            if let Some(boot) = &live.recovery {
                let count = receipt["records"]["target"]
                    .as_u64()
                    .context("missing target count")?;
                receipt["recovery"] = recover(
                    run,
                    store,
                    live.profile,
                    id,
                    RecoveryDisks {
                        admission: Admission::Active(None),
                        current: &disk,
                        stale: &dir.join("source.raw"),
                        digest: &written,
                        old: hash,
                    },
                    lost_at,
                    Some((boot, count as usize)),
                )?;
                receipt["volatile_state_preserved_after_loss"] = json!(false);
                receipt["scope"] =
                    json!("cold restart after independent guest execution and active writer loss");
            } else {
                store.barrier(run, quorum::supervisor::Phase::Exited, dir)?;
                if recovered {
                    store.release_recovery(run)?;
                } else {
                    store.release(run)?;
                }
            }
            receipt["released"] = json!(true);
        }
        let period = period_profile()?;
        if matches!(
            period.as_str(),
            "seven-ring"
                | "seven-path"
                | "seven-net20"
                | "seven-net20-guest36"
                | "seven-net20-guest56"
                | "seven-net20-guest56-blk2"
                | "seven-net20-guest36-blk50"
                | "seven-net10-guest36"
        ) {
            use crate::cmd_test::qualification::receiver_series;
            let output = fs::read_to_string(run.dir.join("target.serial"))?;
            receiver_series::check_ring_output(&output)?;
            if matches!(
                period.as_str(),
                "seven-path"
                    | "seven-net20"
                    | "seven-net20-guest36"
                    | "seven-net20-guest56"
                    | "seven-net20-guest56-blk2"
                    | "seven-net20-guest36-blk50"
                    | "seven-net10-guest36"
            ) {
                receipt["receiver_path"] =
                    receiver_series::receiver_path(&output, &receipt["receiver_rx"])?;
                if let Ok(mode) = std::env::var("AOS_LIVE_RESUME_LOG") {
                    receipt["resume_log"] =
                        receiver_series::resume_log(&output, &receipt["receiver_rx"], &mode)?;
                }
            }
        }
        receipt["activated"] = json!(true);
        receipt["execution"] = json!({"pid":pid,"uptime":[live.uptime,t],"awake_ms":awake,"dispatch_ms":dispatch,"within_dispatch_target":dispatch<5000,"memory_sha256":pages_digest,"memory_bytes":pages.len(),
           "challenge_ms":challenge,"payload_sha256":digest,"written_sha256":written});
    } else {
        dst.quit()?;
    }
    Ok(receipt)
}

// Linux lab only. Hold the directory open through staging so replacing
// a path cannot redirect later opens. Names are constants, never supplied
// by the manifest. Bind every hash to the operator's out-of-band pin.
pub(super) fn input_file(root: &File, name: &str, max: u64) -> Result<File> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(format!("/proc/self/fd/{}/{name}", root.as_raw_fd()))?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.uid() == root.metadata()?.uid() && m.len() <= max && m.nlink() == 1,
        "unsafe or oversized {name}"
    );
    Ok(file)
}

// An offline package never grants a lease. Bind the v7 components to
// the original execution image even though this boot cannot activate.
pub(super) fn offline_version(m: &Value) -> Result<u64> {
    let g = &m["guest"];
    match g["format"].as_str() {
        Some("arm64-le-v5")
            if g.get("fp_sha256").is_none()
                && m.get("cut").is_none()
                && m.get("execution_image").is_none() =>
        {
            Ok(5)
        }
        Some("arm64-le-v7-el0") => {
            let image = m["execution_image"]
                .as_str()
                .context("missing execution image")?;
            let fp = g["fp_sha256"].as_str().context("missing FP digest")?;
            ensure!(
                [image, fp].iter().all(|s| s.len() == 64
                    && s.bytes()
                        .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())),
                "invalid v7 digest"
            );
            let cut = cut_id(
                m["instance"].as_str().context("missing instance")?,
                image,
                g,
                m["disk_sha256"].as_str().context("missing disk digest")?,
            );
            ensure!(m["cut"] == cut, "inconsistent retained cut");
            Ok(7)
        }
        _ => bail!("incompatible stopped guest"),
    }
}

pub(in super::super::super) fn stage_checkpoint(
    input: &Path,
    pin: &str,
    dir: &Path,
) -> Result<Value> {
    stage_parts(input, pin, dir, None)
}

fn stage_parts(
    input: &Path,
    pin: &str,
    dir: &Path,
    mut direct: Option<&mut dyn FnMut(&Value, File) -> Result<()>>,
) -> Result<Value> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let root = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(input)?;
    let m = root.metadata()?;
    // SAFETY: geteuid has no preconditions and reads only process identity.
    ensure!(
        m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "checkpoint must be owner-private"
    );
    let mut data = Vec::new();
    input_file(&root, "manifest.json", 16384)?
        .take(16385)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() <= 16384 && format!("{:x}", Sha256::digest(&data)) == pin,
        "checkpoint manifest digest mismatch"
    );
    let m: Value = serde_json::from_slice(&data)?;
    let id = m["instance"].as_str().context("missing instance")?;
    let g = &m["guest"];
    let version = offline_version(&m)?;
    ensure!(
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && g["restorable"] == false
            && g["gpa"] == 0x40000000
            && g["ram_bytes"] == 512 << 20
            && g["counter_hz"] == 62_500_000
            && g["virtual_ticks"].is_u64()
            && g["user_words"] == 36
            && g["vcpu_words"] == 24
            && g["occupied_lrs"] == 0,
        "incompatible stopped guest"
    );
    let mut components = vec![
        ("cpu.bin", 480, &g["cpu_sha256"]),
        ("devices.bin", 560, &g["devices_sha256"]),
        ("interrupts.bin", 4656, &g["interrupts_sha256"]),
        ("disk.raw", 64 << 20, &m["disk_sha256"]),
        ("ram.bin", 512 << 20, &g["ram_sha256"]),
    ];
    if version == 7 {
        components.insert(1, ("fp.bin", 528, &g["fp_sha256"]));
    }
    for (file, len, digest) in components {
        let source = input_file(&root, file, len)?;
        if file == "ram.bin" {
            if let Some(load) = direct.take() {
                load(&m, source)?;
                continue;
            }
        }
        let mut source = source.take(len + 1);
        let dest = dir.join(if file == "disk.raw" {
            "source.raw"
        } else {
            file
        });
        let mut out = File::create_new(&dest)?;
        ensure!(
            std::io::copy(&mut source, &mut out)? == len && sha256_file(&dest)? == *digest,
            "bad checkpoint component {file}"
        );
        if version == 7 && file == "cpu.bin" {
            let cpu = fs::read(&dest)?;
            ensure!(fp::eligible(&cpu)?, "invalid retained EL0 cut");
            fp::timer_asserted(u64::from_le_bytes(cpu[56 * 8..57 * 8].try_into()?), 1)?;
        }
        if file == "disk.raw" {
            let mut token = [0; 17];
            out.sync_all()?;
            File::open(&dest)?.read_exact_at(&mut token, 1 << 20)?;
            ensure!(
                &token[..16] == id.as_bytes() && token[16] == b'\n',
                "wrong volume instance"
            );
        }
    }
    let target = dir.join("target.raw");
    fs::copy(dir.join("source.raw"), &target)?;
    File::open(&target)?.sync_all()?;
    ensure!(
        sha256_file(&target)? == m["disk_sha256"],
        "invalid staged volume"
    );
    Ok(m)
}

// Exercise the real offline verifier on private copies only, before QEMU
// starts. The original pinned stage remains untouched for the final boot.
fn offline_faults(run: &Run, staged: &Path, m: &Value) -> Result<()> {
    use std::os::unix::fs::symlink;
    ensure!(
        offline_version(m)? == 7,
        "fault sweep requires a v7 checkpoint"
    );
    let temp = private_dir().tempdir()?;
    let root = temp.path();
    let manifest = root.join("manifest.json");
    let write_manifest = |value: &Value| -> Result<String> {
        fs::write(&manifest, serde_json::to_vec(value)?)?;
        sha256_file(&manifest)
    };
    let reject = |pin: &str, reason: &str| -> Result<()> {
        let scratch = private_dir().tempdir()?;
        let err = stage_checkpoint(root, pin, scratch.path())
            .err()
            .context("invalid offline package accepted")?;
        ensure!(
            err.to_string() == reason,
            "unexpected checkpoint refusal: {err:#}"
        );
        run.event(json!({"phase":"offline-rejected","reason":reason}))
    };
    let mut altered = m.clone();
    altered["guest"]["format"] = json!("arm64-le-v5");
    reject(&write_manifest(&altered)?, "incompatible stopped guest")?;
    altered = m.clone();
    altered["cut"] = json!("stale");
    reject(&write_manifest(&altered)?, "inconsistent retained cut")?;
    let pin = write_manifest(m)?;
    reject("wrong", "checkpoint manifest digest mismatch")?;
    for name in [
        "cpu.bin",
        "fp.bin",
        "devices.bin",
        "interrupts.bin",
        "disk.raw",
        "ram.bin",
    ] {
        let file = root.join(name);
        let source = staged.join(if name == "disk.raw" {
            "source.raw"
        } else {
            name
        });
        if name == "fp.bin" {
            symlink(&source, &file)?;
            let scratch = private_dir().tempdir()?;
            let err = stage_checkpoint(root, &pin, scratch.path())
                .err()
                .context("linked FP file accepted")?;
            ensure!(
                err.downcast_ref::<std::io::Error>()
                    .and_then(|e| e.raw_os_error())
                    == Some(libc::ELOOP),
                "unexpected FP link refusal: {err:#}"
            );
            fs::remove_file(&file)?;
            run.event(json!({"phase":"offline-rejected","reason":"FP symlink"}))?;
        }
        let len = fs::copy(&source, &file)?;
        let copy = File::options().read(true).write(true).open(&file)?;
        let offset = len.checked_sub(1).context("empty staged file")?;
        let mut byte = [0];
        copy.read_exact_at(&mut byte, offset)?;
        copy.write_all_at(&[byte[0] ^ 1], offset)?;
        reject(&pin, &format!("bad checkpoint component {name}"))?;
        copy.write_all_at(&byte, offset)?;
    }
    let scratch = private_dir().tempdir()?;
    ensure!(
        stage_checkpoint(root, &pin, scratch.path())? == *m,
        "repaired checkpoint differs"
    );
    run.event(json!({"phase":"offline-repaired"}))
}

pub(in super::super) fn load(run: &Run) -> Result<Value> {
    let input =
        PathBuf::from(std::env::var_os("AOS_CHECKPOINT_DIR").context("set AOS_CHECKPOINT_DIR")?);
    let pin = std::env::var("AOS_MANIFEST_SHA256")
        .context("set AOS_MANIFEST_SHA256 from trusted exporter")?;
    load_from(run, &input, &pin, None)
}

#[cfg(target_os = "linux")]
pub(in super::super::super) struct RecoveryLink {
    pub gateway: (PathBuf, UnixStream, Instant),
    pub spare: Option<RecoverySpare>,
}

// Keep the observer's blank board outside the failed controller's tree.
// Its backing directory must outlive its monitor, process and provider.
#[cfg(target_os = "linux")]
#[derive(Debug)]
enum StagedRam {
    Copied,
    Pending(File),
    Loaded,
}
#[cfg(target_os = "linux")]
#[derive(Debug)]
struct StagedRecovery {
    pin: String,
    manifest: Value,
    ram: StagedRam,
}

#[cfg(target_os = "linux")]
pub(in super::super::super) struct RecoverySpare {
    loaded: Option<StagedRecovery>,
    board: warm::Standby,
    dir: tempfile::TempDir,
    image: String,
    slot: u64,
    pub children: [i32; 2],
}

#[cfg(target_os = "linux")]
fn copy_and_retire(
    input: &Path,
    pin: &str,
    dir: &Path,
    direct: bool,
    retire: impl FnOnce() -> Result<String>,
) -> Result<(String, StagedRecovery, u128, u128, u128)> {
    let start = Instant::now();
    let (retired, manifest, retire_us, copy_start, copy_end) =
        std::thread::scope(|scope| -> Result<_> {
            let worker = std::thread::Builder::new().spawn_scoped(scope, || -> Result<_> {
                let begin = start.elapsed().as_micros();
                // Direct loading keeps the opened descriptor, never a pathname.
                // Hash and install RAM only after the ownership checks.
                let mut ram = StagedRam::Copied;
                let manifest = if direct {
                    stage_parts(
                        input,
                        pin,
                        dir,
                        Some(&mut |_, file| {
                            ram = StagedRam::Pending(file);
                            Ok(())
                        }),
                    )?
                } else {
                    stage_checkpoint(input, pin, dir)?
                };
                Ok((
                    StagedRecovery {
                        pin: pin.into(),
                        manifest,
                        ram,
                    },
                    begin,
                    start.elapsed().as_micros(),
                ))
            });
            let retired = retire();
            let elapsed = start.elapsed().as_micros();
            let copied = worker?
                .join()
                .map_err(|_| anyhow::anyhow!("recovery file worker panicked"))?;
            let retired = retired?;
            let (manifest, begin, end) = copied?;
            Ok((retired, manifest, elapsed, begin, end))
        })?;

    Ok((retired, manifest, retire_us, copy_start, copy_end))
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn failed_copy_still_retires_provider() -> Result<()> {
    let input = private_dir().tempdir()?;
    let dir = private_dir().tempdir()?;
    fs::write(input.path().join("manifest.json"), b"{}")?;
    let mut retired = false;
    let error = copy_and_retire(input.path(), "wrong", dir.path(), false, || {
        retired = true;
        Ok("retired".into())
    })
    .unwrap_err();
    assert!(retired);
    assert_eq!(error.to_string(), "checkpoint manifest digest mismatch");
    assert!(fs::read_dir(dir.path())?.next().is_none());
    let error = copy_and_retire(input.path(), "wrong", dir.path(), false, || {
        bail!("retirement failed")
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "retirement failed");
    Ok(())
}

#[cfg(target_os = "linux")]
impl RecoverySpare {
    // The copy thread knows only two private directories and the pin.
    // It never sees the provider, QMP, store, guest memory or a grant.
    pub fn stage_during_retirement(
        &mut self,
        run: &Run,
        input: &Path,
        pin: &str,
        id: &str,
        cut: &str,
        slot: u64,
        direct: bool,
        retire: impl FnOnce() -> Result<String>,
    ) -> Result<String> {
        ensure!(
            self.slot == slot
                && self.loaded.is_none()
                && self.board.recovered_map.is_none()
                && self.board.seed.is_none()
                && !self.dir.path().join("destination/writer").try_exists()?,
            "invalid file staging spare"
        );
        let dir = self.dir.path();
        let (retired, staged, retire_us, copy_start, copy_end) =
            copy_and_retire(input, pin, dir, direct, retire)?;
        let manifest = &staged.manifest;
        ensure!(
            offline_version(manifest)? == 7
                && manifest["instance"] == id
                && manifest["cut"] == cut
                && manifest["execution_image"] == self.image,
            "wrong staged file recovery package"
        );
        run.event(
            json!({"phase":"recovery-files-staged","deferred_ram":direct,"pin":pin,"cut":cut,
            "pid":self.board.node.vm.0.id(),"slot_revision":slot,
            "retire_us":retire_us,"copy_us":copy_end-copy_start,
            "overlap_us":copy_end.min(retire_us).saturating_sub(copy_start)}),
        )?;
        self.loaded = Some(staged);
        Ok(retired)
    }

    // Stage only into a blank, isolated receiver. Possession of the
    // package or its verified frames does not grant execution authority.
    pub fn load_frames(
        &mut self,
        run: &Run,
        input: &Path,
        pin: &str,
        id: &str,
        cut: &str,
        slot: u64,
    ) -> Result<Value> {
        let started = Instant::now();
        let prepared = self.loaded.take();
        ensure!(
            self.slot == slot
                && self.board.recovered_map.is_none()
                && self.board.seed.is_none()
                && !self.dir.path().join("destination/writer").try_exists()?,
            "invalid direct spare"
        );
        self.board.check_ready()?;
        let map = receiver_frames(&self.board.mem, self.board.page)?;
        let mut abi = [0; 8];
        self.board
            .mem
            .read_exact_at(&mut abi, self.board.page + 8)?;
        ensure!(
            u64::from_le_bytes(abi) == 7 && map.1.len() == 256,
            "invalid recovery map"
        );
        let mut load = |m: &Value, ram: File| -> Result<()> {
            ensure!(
                offline_version(m)? == 7
                    && m["instance"] == id
                    && m["cut"] == cut
                    && m["execution_image"] == self.image,
                "wrong direct recovery package"
            );
            if std::env::var_os("AOS_RECOVERY_PIPELINE").is_some() {
                return pipeline_ram(
                    ram,
                    &self.board.mem,
                    &map.1,
                    2 << 20,
                    &m["guest"]["ram_sha256"],
                );
            }
            stage_ram(
                ram,
                &self.board.mem,
                &map.1,
                2 << 20,
                &m["guest"]["ram_sha256"],
            )
        };
        let manifest = if let Some(staged) = prepared {
            ensure!(staged.pin == pin, "changed recovery manifest");
            let StagedRam::Pending(ram) = staged.ram else {
                bail!("unexpected direct staging state")
            };
            load(&staged.manifest, ram)?;
            staged.manifest
        } else {
            stage_parts(input, pin, self.dir.path(), Some(&mut load))?
        };
        self.board.check_ready()?;
        ensure!(
            !self.dir.path().join("ram.bin").try_exists()?,
            "unexpected recovery RAM copy"
        );
        run.event(
            json!({"phase":"sealed-frames-loaded","cut":cut,"pin":pin,"children":self.children,
            "ram_sha256":manifest["guest"]["ram_sha256"],"frames":map.1.len(),
            "bytes":512<<20,"elapsed_us":started.elapsed().as_micros()}),
        )?;
        if std::env::var("AOS_FP_PREBOOT").as_deref() == Ok("ram-damage") {
            let offset = map.1[255] + (2 << 20) - 1;
            let mut byte = [0];
            self.board.mem.read_exact_at(&mut byte, offset)?;
            byte[0] ^= 1;
            self.board.mem.write_all_at(&byte, offset)?;
            run.event(json!({"phase":"recovery-frame-damaged","frame":255}))?;
        }
        self.board.recovered_map = Some(map);
        self.loaded = Some(StagedRecovery {
            pin: pin.to_owned(),
            manifest: manifest.clone(),
            ram: StagedRam::Loaded,
        });
        Ok(manifest)
    }
    pub fn prepare(run: &Run, image: String, slot: u64) -> Result<Self> {
        let path = run.root.join("_build/qemu_virt_aarch64/agentos.img");
        ensure!(sha256_file(&path)? == image, "wrong preboot image");
        let dir = private_dir().tempdir()?;
        let mut board = warm::Standby::prepare(run, dir.path())?;
        board.check_ready()?;
        ensure!(sha256_file(&path)? == image, "preboot image changed");
        let children = [
            board.node.vm.0.id() as i32,
            board
                .node
                .destination
                .as_ref()
                .context("no spare provider")?
                .provider_pid() as i32,
        ];
        run.event(
            json!({"phase":"recovery-preboot","slot_revision":slot,"image":image,
            "children":children,"boot_ms":board.elapsed_ms,"connected":false}),
        )?;
        Ok(Self {
            board,
            loaded: None,
            dir,
            image,
            slot,
            children,
        })
    }
}

#[cfg(target_os = "linux")]
pub(in super::super::super) fn restore_sealed(
    run: &Run,
    worker: &Path,
    input: &Path,
    pin: &str,
    store: &mut quorum::Cluster,
    cut: &str,
    admission: (u64, u64),
    link: Option<RecoveryLink>,
    start: Instant,
) -> Result<Value> {
    let (gateway, spare) = match link {
        Some(link) => (Some(link.gateway), link.spare),
        None => (None, None),
    };
    let (tmp, prepared, loaded) = if let Some(spare) = spare {
        (
            spare.dir,
            Some((spare.board, spare.image, spare.slot, spare.children)),
            spare.loaded,
        )
    } else {
        (private_dir().tempdir()?, None, None)
    };
    let dir = tmp.path();
    let m = if let Some(staged) = loaded {
        let direct = match staged.ram {
            StagedRam::Pending(_) => bail!("unverified pending RAM"),
            StagedRam::Loaded => true,
            StagedRam::Copied => false,
        };
        ensure!(
            staged.pin == pin
                && dir.join("ram.bin").try_exists()? != direct
                && prepared
                    .as_ref()
                    .is_some_and(|(board, _, _, _)| board.recovered_map.is_some() == direct),
            "changed recovery pin or staging mode"
        );
        staged.manifest
    } else {
        stage_checkpoint(input, pin, dir)?
    };
    let id = store.instance.clone();
    ensure!(
        offline_version(&m)? == 7 && m["instance"] == id && m["cut"] == cut,
        "sealed recovery identity mismatch"
    );
    let image = sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))?;
    ensure!(
        m["execution_image"] == image,
        "sealed execution image changed"
    );
    let hash = m["disk_sha256"].as_str().context("missing disk digest")?;
    let (pid, uptime) = witness(
        &fs::read_to_string(worker.join("before.console"))?,
        &format!("before-{id}"),
    )?;
    let mut writer = None;
    for line in fs::read_to_string(worker.join("events.jsonl"))?.lines() {
        let row: Value = serde_json::from_str(line)?;
        if let Some(value) = row["event"]["writer_started"].as_u64() {
            ensure!(
                writer.replace(u32::try_from(value)?).is_none(),
                "ambiguous writer"
            );
        }
    }
    let writer = writer.context("missing writer")?;
    fs::copy(
        worker.join("fp-start.console"),
        run.dir.join("fp-start.console"),
    )?;
    if guest_clock::supervised() {
        fs::copy(
            worker.join("clock-start.console"),
            run.dir.join("clock-start.console"),
        )?;
    }
    let profile = buildroot_profile(run)?;
    let (_switch, peer, held_since) = if let Some((base, peer, held)) = gateway {
        warm::require_idle(&peer)?;
        for name in ["target", "receipt"] {
            std::os::unix::fs::symlink(base.join(name), dir.join(name))?;
        }
        (None, peer, Some(held))
    } else {
        let (switch, peer) = network(run, dir)?;
        (Some(switch), peer, None)
    };
    let standby = if let Some((mut board, expected, slot, children)) = prepared {
        ensure!(
            slot == admission.1 && image == expected,
            "stale preboot binding"
        );
        if std::env::var("AOS_FP_PREBOOT").as_deref() == Ok("damage") {
            warm::damage(&board.volume, &board.path)?;
            run.event(json!({"phase":"preboot-damaged"}))?;
        }
        board.check_ready().context("preboot readiness lost")?;
        ensure!(
            board.node.vm.0.try_wait()?.is_none()
                && !dir.join("destination/writer").try_exists()?,
            "invalid spare custody"
        );
        run.event(json!({"phase":"preboot-reused","children":children,"slot_revision":slot,"cut":cut,"elapsed_us":start.elapsed().as_micros()}))?;
        board
    } else {
        warm::Standby::prepare(run, dir)?
    };
    run.event(
        json!({"phase":"replacement-ready","cut":cut,"manifest_sha256":pin,
        "admission":admission,"elapsed_ms":start.elapsed().as_millis()}),
    )?;
    let live = Live {
        replacement: None,
        reload: Reload::Disabled,
        final_stop: None,
        vectors: true,
        stock: None,
        reader: None,
        pair: None,
        version: 7,
        damage_vectors: false,
        fp_spare: None,
        fp_stage: Some(true),
        seed_stage: None,
        parallel_verify: true,
        damage_seed: false,
        disk_after_commit: false,
        application_receipt: held_since.is_some(),
        held_since,
        controller: None,
        recovery: None,
        cold_loss: None,
        last_write: None,
        writer: Some(writer),
        image,
        cluster: Some(store),
        admission: Some(admission),
        grant_loss: false,
        grant_rewrite: false,
        loss: false,
        standby: Some(standby),
        peer,
        profile: &profile,
        pid,
        uptime,
        start,
    };
    let mut result = import_stopped(run, dir, &id, m["guest"].clone(), hash, Some(live))?;
    ensure!(
        result["cut"] == cut
            && result["activated"] == true
            && result["released"] == true
            && if held_since.is_some() {
                result["application_us"].is_number()
                    && result["records"]["http_retry_seen"] == false
                    && result["prefix_hold_us"].is_number()
            } else {
                result["fresh_http_verified_ms"].is_number()
            },
        "incomplete service recovery"
    );
    result["scope"] = if held_since.is_some() {
        json!("supervisor loss with surviving gateway")
    } else {
        json!("supervisor loss with new network connection")
    };
    result["connection_preserved"] = json!(held_since.is_some());
    result["manifest_sha256"] = json!(pin);
    Ok(result)
}

#[cfg(target_os = "linux")]
pub(in super::super::super) fn load_sealed(
    run: &Run,
    input: &Path,
    pin: &str,
    id: &str,
    cut: &str,
) -> Result<Value> {
    load_from(run, input, pin, Some((id, cut)))
}

fn load_from(run: &Run, input: &Path, pin: &str, expected: Option<(&str, &str)>) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let m = stage_checkpoint(input, pin, dir)?;
    if let Some((id, cut)) = expected {
        ensure!(
            offline_version(&m)? == 7 && m["instance"] == id && m["cut"] == cut,
            "sealed recovery identity mismatch"
        );
    }
    match std::env::var_os("AOS_CHECKPOINT_FAULTS").as_deref() {
        None => (),
        Some(v) if v == "1" => offline_faults(run, dir, &m)?,
        _ => bail!("AOS_CHECKPOINT_FAULTS expects 1 or unset"),
    }
    let id = m["instance"].as_str().context("missing instance")?;
    let hash = m["disk_sha256"].as_str().context("missing disk hash")?;
    run.event(json!({"manifest_sha256":pin,"instance":id,"source_boot":false}))?;
    let (_switch, _peer) = network(run, dir)?;
    let mut result = import_stopped(run, dir, id, m["guest"].clone(), hash, None)?;
    if offline_version(&m)? == 7 {
        let cut = cut_id(
            id,
            m["execution_image"]
                .as_str()
                .context("missing execution image")?,
            &result["readback"],
            hash,
        );
        ensure!(
            m["cut"] == cut && result["activated"] == false,
            "offline readback cut mismatch"
        );
        result["cut"] = json!(cut);
    }
    result["manifest_sha256"] = json!(pin);
    result["source_boot"] = json!(false);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[cfg(target_os = "linux")]
    #[test]
    fn committed_map_is_ordered_and_clock_checked() -> Result<()> {
        let file = tempfile::tempfile()?;
        file.set_len(4096)?;
        let put = |index: u64, val: u64| file.write_all_at(&val.to_le_bytes(), index * 8);
        let base = 0x40000000u64;
        let frame = 2 << 20;
        let dist = base + frame;
        for (i, v) in [
            (0, 0x414f534558503031),
            (1, 7),
            (2, 256),
            (3, base),
            (6, 2),
            (399, dist),
        ] {
            put(i, v)?;
        }
        for i in 0..256 {
            put(7 + i, base + (2 + i) * frame)?;
        }
        let (_, expected) = receiver_frames(&file, 0)?;
        assert!(receiver_map(&file, 0, 7).is_err());
        put(6, 7)?;
        assert_eq!(receiver_map(&file, 0, 7)?, (dist, expected.clone()));
        assert!(receiver_frames(&file, 0).is_err());
        put(1, 6)?;
        assert!(receiver_map(&file, 0, 7).is_err());
        put(1, 7)?;
        put(7, base + expected[1])?;
        assert!(receiver_map(&file, 0, 7).is_err());
        put(8, base + expected[0])?;
        assert!(receiver_map(&file, 0, 7).is_ok());
        assert_eq!(
            committed_ram(&file, 0, dist, &expected, "")
                .unwrap_err()
                .to_string(),
            "committed receiver frame map changed"
        );
        Ok(())
    }

    #[test]
    fn parallel_stage_joins_before_returning_errors() -> Result<()> {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc::channel,
        };
        for failure in ["disk", "ram", "none"] {
            let (started, ready) = channel();
            let (release, resume) = channel();
            let finished = AtomicBool::new(false);
            let flag = &finished;
            let result = stage_pair(
                true,
                || {
                    ready.recv_timeout(Duration::from_secs(3))?;
                    release.send(())?;
                    ensure!(failure != "disk", "disk");
                    Ok(())
                },
                move || {
                    started.send(())?;
                    resume.recv_timeout(Duration::from_secs(3))?;
                    flag.store(true, Ordering::Release);
                    ensure!(failure != "ram", "ram");
                    Ok(())
                },
            );
            assert!(finished.load(Ordering::Acquire));
            if failure == "none" {
                result?;
            } else {
                assert_eq!(result.unwrap_err().to_string(), failure);
            }
        }
        Ok(())
    }

    #[test]
    fn import_hashes_the_consumed_state_in_frame_order() -> Result<()> {
        let src = b"abcdEFGH";
        let pin = json!(format!("{:x}", Sha256::digest(src)));
        let dir = private_dir().tempdir()?;
        let state = dir.path().join("cpu.bin");
        fs::write(&state, src)?;
        let buf = fixed_state::<8>(&state, &pin)?;
        let link = dir.path().join("link");
        symlink(&state, &link)?;
        assert!(fixed_state::<8>(&link, &pin).is_err());
        let mem = tempfile::tempfile()?;
        for bad in [&b"abcdEFGx"[..], b"abcdEFG", b"abcdEFGHx"] {
            fs::write(&state, bad)?;
            assert!(fixed_state::<8>(&state, &pin).is_err());
            let err = stage_ram(bad, &mem, &[8, 0], 4, &pin).unwrap_err();
            assert_eq!(err.is::<RamMismatch>(), bad.len() == src.len());
        }
        assert_eq!(&buf, src);
        stage_ram(&src[..], &mem, &[8, 0], 4, &pin)?;
        let mut data = [0; 12];
        mem.read_exact_at(&mut data, 0)?;
        assert_eq!(&data, b"EFGH\0\0\0\0abcd");
        Ok(())
    }

    #[test]
    fn native_ipc_requires_contiguous_completed_batches() {
        let batch = "[receiver-ipc] 00000010\r\n";
        assert_eq!(ipc_rounds(batch).unwrap(), 16);
        assert_eq!(ipc_rounds("[receiver-ipc] 00000010").unwrap(), 0);
        assert!(ipc_rounds(&batch.repeat(2)).is_err());
        assert!(ipc_rounds("[receiver-ipc] 00000020\n").is_err());
        assert!(ipc_rounds("[receiver-ipc] rubbish!\n").is_err());
        assert!(ipc_rounds("[native-rust] FAIL: wrong error response").is_err());
    }

    #[test]
    fn source_refills_require_both_schedulers() -> Result<()> {
        for (period, budget, interval, secondary, other) in [
            ("live-100-share45", 45000, 100000, 5000, "live-100-refill"),
            ("live-100-refill", 25000, 100000, 25000, "live-100-split35"),
            ("live-100-split35", 35000, 100000, 25000, "live-100-refill"),
            ("live-100-vcpu50", 12500, 50000, 25000, "live-100-refill"),
        ] {
            let dir = tempfile::tempdir()?;
            for (name, role) in SCHEDULE_OBJECTS {
                assert!(source_records(dir.path(), period).is_err());
                let raw: Vec<_> = [role, budget, interval, secondary, 100000, 10, 150]
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect();
                fs::write(dir.path().join(format!("source-{name}.schedule")), raw)?;
            }
            source_records(dir.path(), period)?;
            assert!(source_records(dir.path(), other).is_err());
            for (name, _) in SCHEDULE_OBJECTS {
                let file = dir.path().join(format!("source-{name}.schedule"));
                let raw = fs::read(&file)?;
                for field in 0..7 {
                    let mut changed = raw.clone();
                    changed[field * 4] ^= 1;
                    fs::write(&file, changed)?;
                    assert!(source_records(dir.path(), period).is_err());
                }
                fs::write(&file, raw)?;
            }
        }
        Ok(())
    }

    #[test]
    fn guest36_requires_both_compiled_contracts() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let record = |role: u32| {
            [role, 3600, 10000, 25000, 100000, 10, 150]
                .into_iter()
                .flat_map(u32::to_le_bytes)
                .collect::<Vec<_>>()
        };
        for (name, role) in SCHEDULE_OBJECTS {
            assert!(receiver_records(dir.path(), "seven-net20-guest36").is_err());
            fs::write(dir.path().join(format!("{name}.schedule")), record(role))?;
        }
        receiver_records(dir.path(), "seven-net20-guest36")?;
        for (name, role) in SCHEDULE_OBJECTS {
            let path = dir.path().join(format!("{name}.schedule"));
            let mut raw = record(role);
            for i in (0..raw.len()).step_by(4) {
                raw[i] ^= 1;
                fs::write(&path, &raw)?;
                assert!(receiver_records(dir.path(), "seven-net20-guest36").is_err());
                raw[i] ^= 1;
            }
            fs::write(&path, raw.repeat(2))?;
            assert!(receiver_records(dir.path(), "seven-net20-guest36").is_err());
            fs::write(&path, raw)?;
        }
        Ok(())
    }

    #[test]
    fn receiver_requires_exact_service_set() {
        let net = "[rt] receiver 1000/100000 net_virt\n[rt] receiver 1000/100000 net_pd\n";
        assert_eq!(check_period(net, "net").unwrap()["extra_sc_bytes"], 1792);
        assert_eq!(check_period("", "default").unwrap()["extra_sc_bytes"], 0);
        assert!(check_period(net, "default").is_err());
        assert!(check_period("", "net").is_err());
        assert!(check_period(net, "serial").is_err());
        assert!(check_period(&net.repeat(2), "net").is_err());
        assert!(check_period("", "unknown").is_err());
        assert_eq!(receiver_services("seven").unwrap().len(), 7);
        let services = receiver_services("seven")
            .unwrap()
            .into_iter()
            .map(|name| format!("[rt] receiver 1000/100000 {name}\n"))
            .collect::<String>();
        let only = "[rt] receiver primary VMM only 2500/10000\n";
        let monitor = format!("{services}{only}");
        assert_eq!(
            check_period(&monitor, "seven-vmm").unwrap()["extra_sc_bytes"],
            7168
        );
        let capacity = "[rt] receiver guest extra refills 56 25000/100000\n";
        let extended = format!("{monitor}{capacity}");
        let split = extended
            .replace("only 2500/", "only 1000/")
            .replace("56 25000/", "56 40000/");
        let pair = check_period(&split, "seven-guest40").unwrap();
        let ring = format!("{split}[import] receiver private log ring ready\n");
        assert!(check_period(&ring, "seven-ring").is_ok());
        let net20 = ring.replace("1000/100000 net_", "200/20000 net_");
        assert!(check_period(&net20, "seven-net20").is_ok());
        let guest10 = net20
            .replace("200/20000 net_", "600/20000 net_")
            .replace("56 40000/100000", "56 3600/10000");
        assert!(check_period(&guest10, "seven-net20-guest36").is_ok());
        let guest56 = guest10.replace("56 3600/10000", "56 5600/10000 secondary 5000/100000");
        check_period(&guest56, "seven-net20-guest56").unwrap();
        let profile = "seven-net20-guest56-blk2";
        let mut boosted = guest56.replace("secondary 5000", "secondary 2000");
        for name in ["block_pd", "blk_virt", "virtio_blk"] {
            assert!(check_period(&boosted, profile).is_err());
            boosted = boosted.replace(
                &format!("1000/100000 {name}"),
                &format!("2000/100000 {name}"),
            );
        }
        check_period(&boosted, profile).unwrap();
        assert!(check_period(&boosted, "seven-net20-guest56").is_err());
        assert!(check_period(
            &boosted.replace("secondary 2000", "secondary 5000"),
            profile
        )
        .is_err());
        assert!(check_period(&guest10, "seven-net20-guest56").is_err());
        assert!(check_period(&guest56, "seven-net20-guest36").is_err());
        let net10 = guest10.replace("600/20000 net_", "300/10000 net_");
        check_period(&net10, "seven-net10-guest36").unwrap();
        assert!(check_period(&net10, "seven-net20-guest36").is_err());
        assert!(check_period(&guest10, "seven-net10-guest36").is_err());
        for service in ["net_pd", "net_virt"] {
            let wrong = net10.replace(
                &format!("300/10000 {service}"),
                &format!("600/20000 {service}"),
            );
            assert!(check_period(&wrong, "seven-net10-guest36").is_err());
        }
        let marker = "[import] standby block zero verified\n";
        let read = guest10.replace("[import]", &format!("{marker}[import]"));
        assert_eq!(
            check_period(&read, "seven-net20-guest36").unwrap()["standby_read"],
            true
        );
        for bad in [
            format!("{guest10}{marker}"),
            format!("{read}{marker}"),
            read.replace("zero verified", "nonzero"),
        ] {
            assert!(check_period(&bad, "seven-net20-guest36").is_err());
        }
        assert!(check_period(&guest10, "seven-net20-guest36-blk50").is_err());
        let mut guest10 = guest10;
        for name in ["virtio_blk", "block_pd", "blk_virt"] {
            guest10 = guest10.replace(&format!("1000/100000 {name}"), &format!("500/50000 {name}"));
        }
        for name in [
            "virtio_blk",
            "block_pd",
            "blk_virt",
            "serial_pd",
            "serial_virt",
            "net_pd",
            "net_virt",
        ] {
            let changed = guest10.replace(&format!("00 {name}\n"), &format!("01 {name}\n"));
            assert!(check_period(&changed, "seven-net20-guest36-blk50").is_err());
        }
        assert!(check_period(&guest10, "seven-net20-guest36").is_err());
        assert!(check_period(&guest10, "seven-net20-guest36-blk50").is_ok());
        assert!(check_period(&net20, "seven-net20-guest36-blk50").is_err());
        assert!(check_period(&guest10, "seven-net20").is_err());
        assert!(check_period(
            &guest10.replace("56 3600/", "56 3601/"),
            "seven-net20-guest36-blk50"
        )
        .is_err());
        assert!(check_period(&net20, "seven-path").is_err());
        assert!(check_period(&ring, "seven-net20").is_err());
        assert!(check_period(
            &net20.replace("1000/100000 serial_pd", "200/20000 serial_pd"),
            "seven-net20"
        )
        .is_err());
        assert!(check_period(&split, "seven-ring").is_err());
        assert!(check_period(&ring, "seven-guest40").is_err());
        let io = split.replace("1000/100000 ", "100/10000 ");
        assert_eq!(
            check_period(&io, "seven-io10").unwrap()["extra_sc_bytes"],
            8064
        );
        assert!(check_period(&io, "seven-guest40").is_err());
        assert!(check_period(&split, "seven-io10").is_err());
        assert!(check_period(&format!("{io}{net}"), "seven-io10").is_err());
        assert!(check_period(&io.replacen("100/10000 ", "101/10000 ", 1), "seven-io10").is_err());
        assert_eq!(pair["extra_sc_bytes"], 8064);
        assert!(check_period(&split, "seven-refill").is_err());
        for wrong in [
            &extended,
            &split.replace("only 1000/", "only 2500/"),
            &split.replace("56 40000/", "56 25000/"),
        ] {
            assert!(check_period(wrong, "seven-guest40").is_err());
        }
        assert_eq!(
            check_period(&extended, "seven-refill").unwrap()["extra_sc_bytes"],
            8064
        );
        assert!(check_period(&extended, "seven-vmm").is_err());
        assert!(check_period(&monitor, "seven-refill").is_err());
        assert!(check_period(&format!("{extended}{capacity}"), "seven-refill").is_err());
        assert!(check_period(&extended.replace("56 ", "55 "), "seven-refill").is_err());
        assert!(check_period(&monitor, "seven").is_err());
        assert!(check_period(&services, "seven-vmm").is_err());
        assert!(check_period(&format!("{monitor}{only}"), "seven-vmm").is_err());
        assert!(check_period(&monitor.replace("2500/", "2501/"), "seven-vmm").is_err());
        let marker = "[rt] receiver primary VMM and guest 2500/10000\n";
        let short = format!("{services}{marker}");
        let fast = format!("{short}[rt] receiver guest extra refills 56 2500/10000\n");
        let check = check_period(&fast, "seven-refill-10ms").unwrap();
        assert_eq!(check["extra_sc_bytes"], 8064);
        assert_eq!(check["short_vcpu"], true);
        assert_eq!(check["short_monitor_only"], false);
        for wrong in [&short, &extended, &format!("{short}{capacity}")] {
            assert!(check_period(wrong, "seven-refill-10ms").is_err());
        }
        assert!(check_period(&fast, "seven-refill").is_err());
        assert_eq!(
            check_period(&short, "seven-vcpu").unwrap()["short_vcpu"],
            true
        );
        assert!(check_period(&services, "seven-vcpu").is_err());
        assert!(check_period(&short, "seven").is_err());
        assert!(check_period(&format!("{short}{marker}"), "seven-vcpu").is_err());
        assert!(check_period(&short.replace("2500/", "2501/"), "seven-vcpu").is_err());
        assert_eq!(receiver_services("eight").unwrap().len(), 8);
    }

    #[test]
    fn ownership_binds_guest_and_time_but_not_local_frame_layout() {
        let keys = [
            "format",
            "ram_sha256",
            "cpu_sha256",
            "devices_sha256",
            "interrupts_sha256",
            "counter_hz",
            "virtual_ticks",
        ];
        let mut guest = json!({});
        for key in keys {
            guest[key] = json!(key);
        }
        let digest = cut_id("instance", "image", &guest, "disk");
        let mut fp = guest.clone();
        fp["fp_sha256"] = json!("a");
        let first = cut_id("instance", "image", &fp, "disk");
        assert_ne!(digest, first);
        fp["fp_sha256"] = json!("b");
        assert_ne!(first, cut_id("instance", "image", &fp, "disk"));
        for key in keys {
            let mut altered = guest.clone();
            altered[key] = json!("different");
            assert_ne!(digest, cut_id("instance", "image", &altered, "disk"));
        }
        assert_ne!(digest, cut_id("other", "image", &guest, "disk"));
        assert_ne!(digest, cut_id("instance", "other", &guest, "disk"));
        assert_ne!(digest, cut_id("instance", "image", &guest, "other"));
        guest["extents"] = json!(256);
        assert_eq!(digest, cut_id("instance", "image", &guest, "disk"));
    }

    #[test]
    fn frozen_verification_requires_every_disk() -> Result<()> {
        let temp = private_dir().tempdir()?;
        let paths = ["a", "b", "c"].map(|name| temp.path().join(name));
        let files = paths.each_ref().map(|p| p.as_path());
        let pin = format!("{:x}", Sha256::digest(b"good"));
        for file in files {
            fs::write(file, b"good")?;
        }
        for parallel in [true, false] {
            assert!(verify_frozen(&[], &pin, parallel).is_err());
            for n in 2..=3 {
                verify_frozen(&files[..n], &pin, parallel)?;
                for file in &files[..n] {
                    fs::write(file, b"evil")?;
                    assert!(verify_frozen(&files[..n], &pin, parallel).is_err());
                    fs::remove_file(file)?;
                    assert!(verify_frozen(&files[..n], &pin, parallel).is_err());
                    fs::write(file, b"good")?;
                }
            }
        }
        Ok(())
    }

    #[test]
    fn offline_fp_requires_original_cut_and_version() -> Result<()> {
        let image = "1".repeat(64);
        let disk = "2".repeat(64);
        let id = "0123456789abcdef";
        let guest = json!({"format":"arm64-le-v7-el0","fp_sha256":"3".repeat(64)});
        let cut = cut_id(id, &image, &guest, &disk);
        let package = json!({"instance":id,"disk_sha256":disk,"guest":guest,
                             "execution_image":image,"cut":cut});
        assert_eq!(offline_version(&package)?, 7);
        for key in ["instance", "disk_sha256", "execution_image", "cut"] {
            let mut altered = package.clone();
            altered[key] = json!("4".repeat(64));
            assert!(offline_version(&altered).is_err());
        }
        let mut altered = package;
        altered["guest"]["fp_sha256"] = json!("5".repeat(64));
        assert!(offline_version(&altered).is_err());
        altered["guest"]["fp_sha256"] = Value::Null;
        assert!(offline_version(&altered).is_err());
        altered["guest"]["format"] = json!("arm64-le-v5");
        assert!(offline_version(&altered).is_err());
        assert_eq!(
            offline_version(&json!({"guest":{"format":"arm64-le-v5"}}))?,
            5
        );
        Ok(())
    }

    #[test]
    fn refuses_unpinned_or_exposed_snapshot() {
        let input = private_dir().tempdir().unwrap();
        let dest = private_dir().tempdir().unwrap();
        let manifest = input.path().join("manifest.json");
        fs::write(
            &manifest,
            br#"{"instance":"0000000000000000","guest":{"format":"arm64-le-v3"}}"#,
        )
        .unwrap();
        let pin = sha256_file(&manifest).unwrap();
        let reject = |p: &str| {
            stage_checkpoint(input.path(), p, dest.path())
                .unwrap_err()
                .to_string()
        };
        assert!(reject(&pin).contains("incompatible"));
        assert!(reject("bad").contains("manifest digest"));
        fs::set_permissions(input.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(reject(&pin).contains("owner-private"));
        assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
    }

    #[test]
    fn refuses_links_and_oversized_components() {
        let input = private_dir().tempdir().unwrap();
        let root = File::open(input.path()).unwrap();
        let cpu = input.path().join("cpu.bin");
        fs::write(&cpu, [0u8; 481]).unwrap();
        assert!(input_file(&root, "cpu.bin", 480).is_err());
        symlink(&cpu, input.path().join("link")).unwrap();
        assert!(input_file(&root, "link", 481).is_err());
        fs::hard_link(&cpu, input.path().join("alias")).unwrap();
        assert!(input_file(&root, "cpu.bin", 481).is_err());
    }
}

// Issued only after the local source fence, successful quorum staging
// and a full readback. The original file stays open through import.
#[derive(Clone, Copy)]
pub(super) struct FenceRead {
    file: (u64, u64),
}

pub(super) fn file_id(file: &File) -> Result<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata()?;
    Ok((meta.dev(), meta.ino()))
}

pub(super) fn read_during_fence(
    run: &Run,
    standby: &mut warm::Standby,
    hash: &Value,
    cut: &str,
    damage: bool,
    stage: impl FnOnce() -> Result<()>,
) -> Result<SeedStage> {
    ensure!(standby.recovered_map.is_none(), "unexpected recovered RAM");
    ensure!(standby.node.status()? == "paused", "live receiver");
    warm::require_idle(&standby.port)?;
    let seed = standby.seed.as_ref().context("missing frozen seed")?;
    let mem = &standby.mem;
    let map = receiver_frames(mem, standby.page)?;
    seed.check_map(map.0, &map.1, hash)?;
    if damage {
        let offset = *map.1.first().context("empty seed")?;
        let mut byte = [0];
        mem.read_exact_at(&mut byte, offset)?;
        byte[0] ^= 1;
        mem.write_all_at(&byte, offset)?;
        run.event(json!({"phase":"fence-seed-damaged"}))?;
    }
    let start = Instant::now();
    let result = stage_pair(true, stage, || seed.verify(mem, map.0, &map.1, hash));
    let total = start.elapsed().as_micros();
    ensure!(
        standby.node.status()? == "paused",
        "receiver resumed during staging"
    );
    warm::require_idle(&standby.port)?;
    let (stage_us, ram_us) = result?;
    ensure!(!damage, "missed damaged RAM");
    run.event(json!({"phase":"fence-read","cut":cut,"sha256":hash,
        "stage_us":stage_us,"ram_us":ram_us,"total_us":total}))?;
    Ok(SeedStage::Verified(FenceRead {
        file: file_id(mem)?,
    }))
}

// Pin the opened descriptor before writing any guest frame. stage_ram
// checks the complete input again while restoring the paused receiver.
fn rescue_matches(input: &mut File, pin: &str) -> Result<bool> {
    use std::io::Seek;
    let mut hash = Sha256::new();
    std::io::copy(input, &mut hash)?;
    input.rewind()?;
    Ok(format!("{:x}", hash.finalize()) == pin)
}

#[test]
fn rescue_rechecks_the_pinned_descriptor_during_restore() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("rescue.bin");
    let bytes = b"0123456789abcdef";
    let pin = format!("{:x}", Sha256::digest(bytes));
    fs::write(&path, bytes)?;
    assert!(component(&path, 15).is_err());
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&path, &link)?;
    assert!(component(&link, 16).is_err());
    let mut input = component(&path, 16)?;
    assert!(rescue_matches(&mut input, &pin)?);
    let mem = tempfile::tempfile()?;
    stage_ram(&mut input, &mem, &[8, 0], 8, &json!(pin))?;
    let mut contents = [0; 16];
    mem.read_exact_at(&mut contents, 0)?;
    assert_eq!(&contents, b"89abcdef01234567");
    let mut input = component(&path, 16)?;
    assert!(rescue_matches(&mut input, &pin)?);
    File::options()
        .write(true)
        .open(&path)?
        .write_all_at(b"X", 15)?;
    let error = stage_ram(input, &mem, &[8, 0], 8, &json!(pin)).unwrap_err();
    assert!(error.is::<RamMismatch>());
    assert!(!rescue_matches(&mut component(&path, 16)?, &pin)?);
    Ok(())
}
fn open_rescue(path: &Path, pin: &str, mode: &str) -> Result<(File, bool)> {
    if mode == "repair-bad" {
        use std::os::unix::fs::OpenOptionsExt;
        let mut byte = [0];
        component(path, 512 << 20)?.read_exact_at(&mut byte, 0)?;
        File::options()
            .write(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)?
            .write_all_at(&[byte[0] ^ 1], 0)?;
    }
    let mut input = component(path, 512 << 20)?;
    let valid = rescue_matches(&mut input, pin)?;
    Ok((input, valid))
}

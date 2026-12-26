// SPDX-License-Identifier: BSD-2-Clause
//! Pre-open the four management connections while the source is running.
//! The controller supplies sequencing only. The servers sign in separately
//! to the quorum and validate all state transitions themselves.
use super::*;
use std::os::fd::OwnedFd;

struct Pending {
    job: Process,
    stdin: UnixStream,
    log: PathBuf,
    role: String,
    transcript: String,
}
impl Pending {
    fn arm(run: &Run, node: &Machine, command: String) -> Result<Self> {
        let (stdin, remote) = UnixStream::pair()?;
        let name = format!("live-{}", node.role);
        let job = run.launch_input(
            node.tunnel().arg(command),
            &name,
            Stdio::from(OwnedFd::from(remote)),
            true,
        )?;
        let mut lane = Self {
            job,
            stdin,
            log: run.dir.join(format!("{name}.log")),
            role: node.role.clone(),
            transcript: String::new(),
        };
        lane.expect(run, "prepared", false)?;
        Ok(lane)
    }
    fn expect(&mut self, run: &Run, reply: &str, last: bool) -> Result<()> {
        self.transcript.push_str(reply);
        self.transcript.push('\n');
        let start = Instant::now();
        if last {
            self.job
                .finish(10)
                .with_context(|| format!("{} {reply}", self.role))?;
        }
        loop {
            let seen = fs::read_to_string(&self.log)?;
            if seen == self.transcript {
                break;
            }
            ensure!(
                !last
                    && self.transcript.starts_with(&seen)
                    && start.elapsed() < Duration::from_secs(10)
                    && self.job.0.try_wait()?.is_none(),
                "{} missing {reply}, got {seen:?}",
                self.role
            );
            sleep(Duration::from_millis(2));
        }
        run.event(json!({"phase":"live-barrier","role":self.role,"reply":reply}))
    }
}
pub(super) enum Transfer {
    Granted(Process, u32, u32),
    Interrupted(Process, String),
}
pub(super) fn transfer(
    run: &Run,
    links: &Links,
    nodes: [&Machine; 4],
    first: &str,
) -> Result<Transfer> {
    let fault = std::env::var("AOS_RESOURCE_INTERRUPT").unwrap_or_default();
    ensure!(
        matches!(fault.as_str(), "" | "before" | "during" | "after"),
        "invalid live fault"
    );
    let [storage, network, arbiter, beta] = nodes;
    let mut disk = Pending::arm(run, storage, "/bin/aos-custody cutover".into())?;
    let mut net = Pending::arm(run, network, "/bin/aos-custody cutover".into())?;
    let cmd = format!("/bin/aos-owner {} 2 {}", links.id, links.service);
    let mut owner = Pending::arm(run, arbiter, format!("{cmd} live-owner"))?;
    let mut writer = Pending::arm(run, beta, format!("{cmd} live-start"))?;
    // Make may rebuild xtask between controller startup and guest launch.
    // Compare the running executables, independent of their path on disk.
    let runner = sha256_file(Path::new("/proc/self/exe"))?;
    run.event(json!({"phase":"live-runner","sha256":runner}))?;
    let mut child = run.launch(
        Command::new("make")
            .arg("qualification-live-migration")
            .env("AOS_LIVE_RUNNER_SHA256", runner)
            .env_remove("AOS_LAB_PARENT")
            .env_remove("AOS_RESOURCE_FENCE")
            .env("TMPDIR", "/var/tmp")
            .env("AOS_REMOTE_LANES", &links.dir),
        "transfer",
    )?;
    let started = Instant::now();
    while !links.dir.join("cut").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && started.elapsed() < Duration::from_secs(480),
            "transfer failed before remote cut"
        );
        sleep(Duration::from_millis(2));
    }
    let cut = Instant::now();
    run.event(json!({"phase":"remote-cut","instance":links.id}))?;
    let (a, b) = if first == "storage" {
        (&mut disk, &mut net)
    } else {
        (&mut net, &mut disk)
    };
    a.stdin.write_all(b"-")?;
    a.expect(run, "sealed", false)?;
    owner.stdin.write_all(b"?")?;
    owner.expect(run, "partial refused", false)?;
    b.stdin.write_all(b"-")?;
    b.expect(run, "sealed", false)?;
    if fault == "before" {
        return Ok(Transfer::Interrupted(child, fault));
    }
    owner.stdin.write_all(b"!")?;
    owner.expect(run, "ownership committed", true)?;
    if fault == "during" {
        return Ok(Transfer::Interrupted(child, fault));
    }
    writer.stdin.write_all(b"!")?;
    writer.expect(run, "start permitted", true)?;
    disk.stdin.write_all(b"+")?;
    net.stdin.write_all(b"+")?;
    disk.expect(run, "granted", true)?;
    net.expect(run, "granted", true)?;
    if fault == "after" {
        return Ok(Transfer::Interrupted(child, fault));
    }
    File::create_new(links.dir.join("granted"))?;
    run.event(
        json!({"phase":"remote-ready","instance":links.id,"elapsed_us":cut.elapsed().as_micros()}),
    )?;
    let promoted = progress(run, links.service, &links.id, 2, 0)?;
    let log = fs::read_to_string(run.dir.join("live-storage.log"))?;
    ensure!(log == "prepared\nsealed\ngranted\n", "invalid receipt");
    let sealed = fs::read_to_string(run.dir.join("live-storage.stderr"))?;
    let frozen = sealed
        .lines()
        .find_map(|s| s.strip_prefix("sealed-next "))
        .context("missing seal")?
        .parse()?;
    Ok(Transfer::Granted(child, frozen, promoted))
}

// Reuse all v7 replay checks, including the raw clock samples and relay
// reconstruction. No separate, more permissive deadline for remote runs.
fn evidence(run: &Run) -> Result<PathBuf> {
    let text = fs::read_to_string(run.dir.join("transfer.log"))?;
    let mut paths = text
        .lines()
        .filter_map(|s| s.strip_prefix("Qualification evidence: "));
    let path = Path::new(paths.next().context("missing transfer evidence")?);
    ensure!(
        paths.next().is_none()
            && path.parent() == run.dir.parent()
            && path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("checkpoint-fp-move-")),
        "unexpected transfer evidence"
    );
    Ok(path.to_owned())
}
pub(super) fn replay(run: &Run) -> Result<Value> {
    let path = evidence(run)?;
    let row = crate::cmd_test::qualification::receiver_series::fp_trial(&path, false)?;
    ensure!(row["live"].is_object(), "missing live workload");
    fs::write(
        run.dir.join("transfer.json"),
        serde_json::to_vec_pretty(&row)?,
    )?;
    run.event(json!({"phase":"remote-replay","instance":row["instance"],"evidence":path.file_name(),"cut":row["cut"],
        "transfer_us":row["live"]["transfer_us"],"stop_us":row["final_stop"]["through_dispatch_max_us"],
        "application_us":row["application_us"],"deadline":row["live"]["under_limit"]==true && row["under_limit"]==true}))?;
    Ok(row)
}

// The resource owner can commit before start, and both can commit
// before the receiver is told to dispatch. Never infer authority from
// a missing SSH response. Re-read the quorum and both actual services.
pub(super) fn interrupted(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&Machine; 2],
    mut child: Process,
    fault: &str,
) -> Result<Value> {
    ensure!(
        !links.dir.join("granted").try_exists()?,
        "released during fault"
    );
    File::create_new(links.dir.join("abort"))?;
    let _ = child.finish(100);
    ensure!(
        child.0.try_wait()?.is_some_and(|s| !s.success()),
        "transfer not aborted"
    );
    let dir = evidence(run)?;
    let report: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    ensure!(
        report["passed"] == false
            && report["error"]
                .as_str()
                .is_some_and(|e| e.contains("remote release interrupted"))
            && report["cleanup"]["children_remaining"] == 0
            && report["cleanup"]["scratch_removed"] == true,
        "unrelated failure or cleanup error: {}",
        report["error"]
    );
    let mut reaped = 0;
    let mut source_hash = None;
    for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
        let row: Value = serde_json::from_str(&line?)?;
        let event = &row["event"];
        match event["phase"].as_str() {
            Some("source-reaped") => reaped += 1,
            Some("storage-revoked") => source_hash = event["disk"].as_str().map(str::to_owned),
            Some("destination-writer" | "remote-grant") => bail!("unexpected dispatch"),
            _ => {}
        }
    }
    ensure!(
        reaped == 1 && !links.dir.join("final-volume").try_exists()?,
        "missing source fence"
    );
    let owner = if fault == "before" { 1 } else { 2 };
    let active = if fault == "after" { 2 } else { 0 };
    for key in ["owner", "start/2", "grant/storage/2", "grant/network/2"] {
        let actual =
            output(
                store
                    .ctl("root")
                    .args(["get", key, "--consistency=l", "--print-value-only"]),
            )?;
        let expected = if key == "owner" {
            format!("{}-{owner}", links.id)
        } else if active == 0 {
            String::new()
        } else if key == "start/2" {
            format!("{}-2", links.id)
        } else {
            links.id.clone()
        };
        ensure!(actual == expected, "wrong {key} after {fault}: {actual:?}");
        run.event(json!({"phase":"interrupted-authority","key":key,"value":actual}))?;
    }
    for node in nodes {
        let [epoch, _, denied, ..] = status(run, node, "interrupted")?;
        let counts = guest::sample(run, links, &node.role, node.admin, "interrupted")?;
        ensure!(
            epoch == active
                && denied > 0
                && counts[0] > 0
                && counts[1] == 0
                && counts[2] > 0
                && (node.role != "storage" || counts[4] > 0),
            "unexpected authority after {fault} on {}",
            node.role
        );
    }
    let hash = source_hash.context("missing source image")?;
    run.event(json!({"phase":"interrupted","fault":fault,"source_sha256":hash,"active":active,"owner":owner}))?;
    Ok(json!({"fault":fault,"active":active,"owner":owner,"source_sha256":hash}))
}

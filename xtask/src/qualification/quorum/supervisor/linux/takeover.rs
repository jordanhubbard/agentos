//! Process-loss lab. The outer test owns the etcd processes and the lifetime
//! of the private directory, but never holds the guest's QMP connection.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Write;
pub(super) mod consumed;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in super::super) enum Loss {
    Consumed,
    Witnessed,
    Before,
    Admitted,
    Finished,
}

impl Loss {
    fn owner(self) -> &'static str {
        if self == Self::Before {
            "fenced-2"
        } else {
            "recovered-3"
        }
    }
}

#[derive(Serialize, Deserialize)]
pub(in super::super) enum Job {
    ColdStop {
        admission: u64,
        pin: String,
        send: bool,
    },
    Original(Loss),
    Witnessed,
    WitnessedStaleOwner,
    WitnessedStaleSlot,
    Replace,
    StaleOwner,
    StaleSlot,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Inventory {
    instance: String,
    process: u32,
    stage: Loss,
    started_ms: u64,
    proof: Fence,
    owner_revision: u64,
    source: String,
    source_id: (u64, u64),
    final_id: Option<(u64, u64)>,
    target: String,
    boot: [String; 2],
    records: Value,
    completed: Option<Value>,
}

fn identity(file: &File) -> Result<(u64, u64)> {
    let info = file.metadata()?;
    Ok((info.dev(), info.ino()))
}

fn snapshot(path: &Path) -> Result<(String, Vec<u8>)> {
    let mut bytes = Vec::new();
    File::open(path)?.take(16385).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 16384, "oversized inventory");
    Ok((format!("{:x}", Sha256::digest(&bytes)), bytes))
}

fn monotonic_ms() -> Result<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    ensure!(
        unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) } == 0,
        "no monotonic clock"
    );
    Ok(ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000)
}

fn journal() -> PathBuf {
    std::env::temp_dir().join("inventory.json")
}

fn read(store: &Cluster, key: &str) -> Result<String> {
    output(
        store
            .ctl("controller")
            .args(["get", key, "--consistency=l", "--print-value-only"]),
    )
}

// Never use an unguarded put. Publication and replacement both require
// the exact owner, target fence, supervisor audit and capacity generation.
fn transact(store: &Cluster, inv: &Inventory, hash: &str, claiming: bool) -> Result<bool> {
    let id = &store.instance;
    let anchor = format!("audit/{id}/inventory");
    let claim = format!("audit/{id}/takeover");
    let mut file = tempfile::tempfile()?;
    writeln!(
        file,
        "value(\"owner\") = \"{id}-{}\"\nmod(\"owner\") = \"{}\"",
        inv.stage.owner(),
        inv.owner_revision
    )?;
    writeln!(file, "value(\"fence/{id}/target-2\") = \"{}\"", inv.target)?;
    writeln!(
        file,
        "value(\"audit/{id}/supervisor-fenced\") = \"target-2-{}\"",
        inv.proof.revision
    )?;
    if store.spare {
        writeln!(
            file,
            "value(\"slots/3\") = \"{id}\"\nmod(\"slots/3\") = \"{}\"",
            inv.proof.slot_revision
        )?;
    } else {
        writeln!(file, "version(\"slots/3\") = \"0\"")?;
    }
    writeln!(file, "version(\"{claim}\") = \"0\"")?;
    if claiming {
        writeln!(
            file,
            "value(\"{anchor}\") = \"{hash}\"\n\nput {claim} {hash}-{}",
            std::process::id()
        )?;
    } else {
        writeln!(file, "version(\"{anchor}\") = \"0\"\n\nput {anchor} {hash}")?;
    }
    writeln!(file, "\nget owner\n")?;
    file.rewind()?;
    match output(store.ctl("controller").arg("txn").stdin(file))?
        .lines()
        .next()
    {
        Some("SUCCESS") => Ok(true),
        Some("FAILURE") => Ok(false),
        _ => bail!("missing custody decision"),
    }
}

pub(super) fn publish(
    run: &Run,
    store: &mut Cluster,
    req: &Request,
    stage: Loss,
    records: Value,
    start: Instant,
) -> Result<Value> {
    let proof = req.fence.as_ref().context("missing fence")?.clone();
    let dir = &proof.directory;
    let source = sha256_file(&dir.join("source.raw"))?;
    let target = sha256_file(&dir.join("standby.raw"))?;
    let boot = serde_json::from_reader(File::open(run.dir.join("worker/boot.json"))?)?;
    let started_ms = monotonic_ms()?
        .checked_sub(start.elapsed().as_millis() as u64)
        .context("clock error")?;
    let completed = match stage {
        Loss::Consumed | Loss::Witnessed => bail!("consumed activation cannot restart"),
        Loss::Before => None,
        Loss::Admitted => {
            store.admit_fenced(run, &source, &target)?;
            None
        }
        Loss::Finished => Some(handoff::restart_fenced(
            run,
            store,
            dir,
            &req.instance,
            records["target"].as_u64().context("missing target count")? as usize,
            start,
            handoff::Restart::DeferRelease,
        )?),
    };
    let final_id = if let Some(result) = &completed {
        let retained = PathBuf::from(
            result["retained"]
                .as_str()
                .context("missing recovery directory")?,
        );
        Some(identity(&disk(&retained.join("recover.raw"))?)?)
    } else {
        None
    };
    let inv = Inventory {
        instance: req.instance.clone(),
        process: std::process::id(),
        stage,
        started_ms,
        owner_revision: revision(store, "owner")?,
        source_id: identity(&disk(&dir.join("source.raw"))?)?,
        final_id,
        proof,
        source,
        target,
        boot,
        records,
        completed,
    };
    let path = journal();
    let file = File::create_new(&path)?;
    serde_json::to_writer(&file, &inv)?;
    file.sync_all()?;
    File::open(std::env::temp_dir())?.sync_all()?;
    let hash = sha256_file(&path)?;
    ensure!(
        transact(store, &inv, &hash, false)?,
        "inventory publication refused"
    );
    run.event(
        json!({"published":hash,"stage":stage,"owner_revision":inv.owner_revision,
                     "slot_revision":inv.proof.slot_revision,"custodian":inv.process}),
    )?;
    unsafe {
        libc::raise(libc::SIGSTOP);
    }
    bail!("custodian unexpectedly resumed")
}

fn absent(pid: u32) -> Result<()> {
    ensure!(
        pid > 1 && !Path::new(&format!("/proc/{pid}")).try_exists()?,
        "live custodian or emulator"
    );
    Ok(())
}

fn boot_files(dir: &Path) -> [PathBuf; 2] {
    let root = dir.join("boot/_build/qemu_virt_aarch64");
    [root.join("loader.elf"), root.join("agentos.img")]
}

fn resume(run: &Run, store: &mut Cluster, req: &Request, job: Job) -> Result<Value> {
    let (hash, bytes) = snapshot(&journal())?;
    ensure!(
        read(store, &format!("audit/{}/inventory", req.instance))? == hash,
        "unauthenticated inventory"
    );
    let mut inv: Inventory = serde_json::from_slice(&bytes)?;
    ensure!(
        inv.instance == req.instance
            && (inv.stage == Loss::Finished) == inv.completed.is_some()
            && inv.final_id.is_some() == inv.completed.is_some(),
        "wrong inventory"
    );
    absent(inv.process)?;
    let proof = &inv.proof;
    let mut locks = custody(req, proof)?;
    let dir = &proof.directory;
    let source = dir.join("source.raw");
    let src = disk(&source)?;
    ensure!(identity(&src)? == inv.source_id, "replaced source disk");
    ensure!(exclusive(&src)?, "live source disk");
    locks.push(src);
    ensure!(
        sha256_file(&source)? == inv.source && sha256_file(&dir.join("standby.raw"))? == inv.target,
        "changed custody disk"
    );
    let boot: [String; 2] = serde_json::from_reader(File::open(run.dir.join("worker/boot.json"))?)?;
    ensure!(boot == inv.boot, "changed boot manifest");
    for (file, digest) in boot_files(dir).iter().zip(&boot) {
        ensure!(sha256_file(file)? == *digest, "changed custody boot");
    }
    let records = handoff::fenced_records(
        &locks[1],
        &locks[0],
        &req.instance,
        &fs::read_to_string(run.dir.join("worker/active.console"))?,
    )?;
    ensure!(records == inv.records, "changed record prefix");
    if let Some(result) = &inv.completed {
        let pids: [u32; 2] = serde_json::from_value(result["pids"].clone())?;
        for pid in pids {
            absent(pid)?;
        }
        let retained = PathBuf::from(result["retained"].as_str().context("missing final media")?);
        let err = UnixStream::connect(retained.join("http"))
            .err()
            .context("live recovery switch")?;
        ensure!(
            matches!(
                err.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
            ),
            "uncertain recovery switch"
        );
        let final_disk = retained.join("recover.raw");
        let file = disk(&final_disk)?;
        ensure!(
            exclusive(&file)?
                && Some(identity(&file)?) == inv.final_id
                && result["recovered_disk"] == sha256_file(&final_disk)?
                && result["durable_disk"] == inv.target
                && result["running_writers"] == 0,
            "unverified final disk"
        );
        locks.push(file);
    }
    match job {
        Job::StaleOwner => inv.owner_revision += 1,
        Job::StaleSlot => inv.proof.slot_revision += 1,
        Job::Replace => {}
        _ => bail!("unexpected custodian role"),
    }
    ensure!(transact(store, &inv, &hash, true)?, "takeover refused");
    ensure!(matches!(job, Job::Replace), "stale takeover accepted");
    ensure!(
        !transact(store, &inv, &hash, true)?,
        "duplicate takeover accepted"
    );
    let elapsed = monotonic_ms()?
        .checked_sub(inv.started_ms)
        .context("clock regression")?;
    let start = Instant::now()
        .checked_sub(Duration::from_millis(elapsed))
        .context("invalid elapsed time")?;
    run.event(json!({"takeover":hash,"duplicate_denied":true,"replacement":std::process::id(),"stage":inv.stage,"elapsed_ms":elapsed}))?;
    let result = if let Some(mut result) = inv.completed {
        store.release_recovery(run)?;
        result
            .as_object_mut()
            .context("invalid recovery report")?
            .remove("retained");
        result
    } else {
        let mode = if inv.stage == Loss::Before {
            handoff::Restart::Normal
        } else {
            handoff::Restart::AlreadyAdmitted
        };
        handoff::restart_fenced(
            run,
            store,
            &inv.proof.directory,
            &req.instance,
            records["target"].as_u64().context("no count")? as usize,
            start,
            mode,
        )?
    };
    Ok(
        json!({"stage":inv.stage,"records":records,"recovery":result,"supervisor_loss_to_release_ms":start.elapsed().as_millis()}),
    )
}

pub(in super::super) fn worker(mut req: Request, mut store: Cluster) -> Result<()> {
    ensure!(
        (req.phase == Phase::Recovering || req.phase.consumed()) && req.fence.is_none(),
        "invalid custody request"
    );
    let run = Run {
        root: repo_root()?,
        dir: req.evidence.clone(),
        start: Instant::now(),
    };
    let job = req.job.take().context("missing custody request")?;
    store.seq = 100;
    if let Job::ColdStop {
        admission,
        pin,
        send,
    } = job
    {
        ensure!(req.phase.consumed(), "invalid stop phase");
        return consumed::stop::worker(&store, admission, &pin, send);
    }
    if let Job::Original(loss) = job {
        ensure!(
            req.phase.consumed() == matches!(loss, Loss::Consumed | Loss::Witnessed),
            "wrong custodian role"
        );
        ensure!(
            unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
            "custodian subreaper unavailable"
        );
        exercise(&run, store, req, &std::env::temp_dir(), Some(loss))?;
        bail!("missed custodian barrier");
    }
    store.seq = 200;
    if req.phase.consumed() {
        return consumed::replace(&req, &store, job);
    }
    let result = resume(&run, &mut store, &req, job)?;
    // The login helper also writes diagnostics to stdout. Keep the receipt separate.
    let file = File::create_new(run.dir.join("replacement.json"))?;
    serde_json::to_writer(&file, &result)?;
    file.sync_all()?;
    Ok(())
}

// Only operates on disposable files in the outer harness's private directory.
fn damage(
    req: &Request,
    run: &Run,
    tmp: &Path,
    path: &Path,
    label: &str,
    expected: &str,
) -> Result<()> {
    ensure!(
        path.canonicalize()?.starts_with(tmp),
        "outside lab directory"
    );
    let file = File::options().read(true).write(true).open(path)?;
    let mut byte = [0];
    file.read_exact_at(&mut byte, 0)?;
    file.write_all_at(&[byte[0] ^ 1], 0)?;
    let outcome = decide(req, run, tmp, label, expected);
    file.write_all_at(&byte, 0)?;
    outcome
}

pub(super) fn trial(
    run: &Run,
    store: Cluster,
    mut req: Request,
    tmp: &Path,
    loss: Loss,
) -> Result<Value> {
    let mut feed = notifications::Feed::start(run, &req.instance)?;
    req.job = Some(Job::Original(loss));
    let original = roles::client_files(&store, "controller")?;
    req.credentials = original.path().to_owned();
    let mut custodian = req.spawn(run, "custodian", tmp)?;
    wait_stop(&mut custodian)?;
    let pid = custodian.0.id();
    ensure!(
        children(pid)?.is_empty(),
        "incomplete custodian process inventory"
    );
    let path = tmp.join("inventory.json");
    let (hash, bytes) = snapshot(&path)?;
    let id = req.instance.clone();
    ensure!(
        read(&store, &format!("audit/{id}/inventory"))? == hash,
        "unpublished custody"
    );
    let inv: Inventory = serde_json::from_slice(&bytes)?;
    ensure!(
        inv.process == pid && inv.stage == loss && inv.instance == id,
        "wrong custodian barrier"
    );
    let recovery = roles::rotate(run, &store)?;
    feed.rotate();
    req.credentials = recovery.path().to_owned();
    req.job = Some(Job::Replace);
    decide(
        &req,
        run,
        tmp,
        "live-custodian",
        "live custodian or emulator",
    )?;
    let start = Instant::now();
    custodian.0.kill()?;
    ensure!(
        custodian.0.wait()?.signal() == Some(libc::SIGKILL),
        "custodian survived"
    );
    run.event(json!({"custodian_reaped":pid,"loss":loss,"inventory":hash}))?;
    let dir = &inv.proof.directory;
    let volume = dir.join("standby.raw");
    fs::write(&path, &bytes[..bytes.len() / 2])?;
    let partial = decide(
        &req,
        run,
        tmp,
        "short-inventory",
        "unauthenticated inventory",
    );
    fs::write(&path, &bytes)?;
    partial?;
    let source = dir.join("source.raw");
    let original = dir.join("original.raw");
    fs::rename(&source, &original)?;
    fs::copy(&original, &source)?;
    let changed = decide(&req, run, tmp, "replaced-source", "replaced source disk");
    fs::rename(&original, &source)?;
    changed?;
    damage(
        &req,
        run,
        tmp,
        &path,
        "bad-inventory",
        "unauthenticated inventory",
    )?;
    damage(
        &req,
        run,
        tmp,
        &volume,
        "bad-volume",
        "changed custody disk",
    )?;
    damage(
        &req,
        run,
        tmp,
        &boot_files(dir)[1],
        "bad-boot",
        "changed custody boot",
    )?;
    if let Some(result) = &inv.completed {
        damage(
            &req,
            run,
            tmp,
            &PathBuf::from(result["retained"].as_str().context("missing disk")?)
                .join("recover.raw"),
            "bad-final",
            "unverified final disk",
        )?;
    }
    let guard = disk(&volume)?;
    ensure!(exclusive(&guard)?, "unexpected writer");
    decide(&req, run, tmp, "held-volume", "live or replaced disk")?;
    drop(guard);
    let peer = store.members[(store.index + 1) % 3].0.id() as i32;
    ensure!(
        unsafe { libc::kill(peer, libc::SIGSTOP) } == 0,
        "cannot isolate peer"
    );
    let minority = decide(&req, run, tmp, "minority-takeover", "quorum timeout");
    ensure!(
        unsafe { libc::kill(peer, libc::SIGCONT) } == 0,
        "cannot resume peer"
    );
    minority?;
    store.confirm(run, loss.owner())?;
    req.job = Some(Job::StaleOwner);
    decide(&req, run, tmp, "old-owner", "takeover refused")?;
    if req.spare {
        req.job = Some(Job::StaleSlot);
        decide(&req, run, tmp, "old-slot", "takeover refused")?;
    }
    ensure!(
        revision(&store, "owner")? == inv.owner_revision
            && (!req.spare || revision(&store, "slots/3")? == inv.proof.slot_revision)
            && read(&store, &format!("audit/{id}/takeover"))?.is_empty(),
        "unexpected takeover"
    );
    req.job = Some(Job::Replace);
    let mut replacement = req.spawn(run, "replacement", tmp)?;
    let next = replacement.0.id();
    ensure!(next != pid, "ambiguous replacement identity");
    replacement.finish(160)?;
    let report: Value = serde_json::from_reader(File::open(run.dir.join("replacement.json"))?)?;
    ensure!(
        report["stage"] == json!(loss)
            && report["recovery"]["running_writers"] == 0
            && report["recovery"]["epoch"] == 3
            && report["records"] == inv.records,
        "wrong replacement receipt"
    );
    let verified = start.elapsed().as_millis();
    decide(&req, run, tmp, "replay-takeover", "takeover refused")?;
    ensure!(
        read(&store, &format!("audit/{id}/takeover"))? == format!("{hash}-{next}")
            && read(&store, &format!("audit/{id}/released"))? == "recovered-3",
        "wrong release audit"
    );
    for key in ["owner", "slots/3"] {
        let data: Value = serde_json::from_str(&output(
            store.ctl("controller").args(["get", key, "-w", "json"]),
        )?)?;
        ensure!(
            data["header"]["revision"].is_number() && data.get("kvs").is_none(),
            "retained capacity"
        );
    }
    roles::revoke(run, &store)?;
    let notifications = feed.released()?;
    Ok(
        json!({"instance":id,"spare":req.spare,"scope":"same-host custodian replacement","custodian":pid,"scoped_recovery":true,
        "replacement":next,"inventory":hash,"loss":loss,"custodian_loss_to_receipt_ms":verified,"report":report,"notifications":notifications}),
    )
}

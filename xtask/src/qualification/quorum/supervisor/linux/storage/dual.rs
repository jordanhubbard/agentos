// A second process performs real retirement and recovery. Only the
// subreaper retains the original evidence, voters and authority to retry.
use super::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(in super::super::super) struct Job {
    pub(in super::super) sealed: PathBuf,
    pub(super) pin: String,
    pub(super) cut: String,
    pub(super) epoch: u64,
    pub(super) slot: u64,
    pub(super) pid: i32,
}

pub(in super::super) fn enabled(mode: &str) -> bool {
    matches!(
        mode,
        "dual-before"
            | "dual-reply"
            | "dual-retired"
            | "dual-admitted"
            | "dual-writer"
            | "dual-rewrite"
            | "dual-intent"
            | "dual-write"
            | "dual-grant-reply"
            | "dual-activation-reply"
            | "dual-cancel"
    )
}

impl Job {
    pub(super) fn common(&self, id: &str) -> String {
        let Self { cut, slot, pid, .. } = self;
        format!(
            r#"value("slots/3") = "{id}"
mod("slots/3") = "{slot}"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
value("fence/{id}/destination-2") = "{pid}-{cut}"
version("fence/{id}/destination-2") = "1"
version("activation/{id}/target-2") = "0"
version("fence/{id}/retired-3") = "0""#
        )
    }
    pub(super) fn pending(&self, id: &str) -> String {
        format!(
            r#"{}
value("owner") = "{id}-target-2"
mod("owner") = "{}"
version("audit/{id}/recovered-3") = "0"
version("fence/{id}/destination-3") = "0"
version("activation/{id}/recovered-3") = "0""#,
            self.common(id),
            self.epoch
        )
    }
    pub(super) fn retire(&self, run: &Run, store: &mut Cluster, expected: bool) -> Result<()> {
        let id = &store.instance;
        store.transition(
            run,
            Some("target-2"),
            Some("retired-2"),
            expected,
            &format!(
                "{}\nversion(\"fence/{id}/retired-2\") = \"0\"",
                self.pending(id)
            ),
            &format!("put fence/{id}/retired-2 {}", self.cut),
        )
    }
}

pub(in super::super::super) fn worker(mut run: Run, job: Job, mut store: Cluster) -> Result<()> {
    let worker = run.dir.clone();
    run.dir.set_file_name("custodian");
    store.barrier = None;
    store.admission_socket = Some(std::env::temp_dir().join("admit"));
    ensure!(
        job.pid > 1
            && job.cut.len() == 64
            && job.cut.bytes().all(|b| b.is_ascii_hexdigit())
            && sha256_file(&job.sealed.join("manifest.json"))? == job.pin,
        "bad custody"
    );
    let start = Instant::now();
    store.request_retirement(&job.cut)?;
    run.event(json!({"phase":"retirement-confirmed","cut":job.cut}))?;
    handoff::restore_sealed(
        &run,
        &worker,
        &job.sealed,
        &job.pin,
        &mut store,
        &job.cut,
        (job.epoch, job.slot),
        None,
        start,
    )?;
    bail!("missed custodian fault")
}

struct Receiver {
    dir: PathBuf,
    volume: File,
    pid: i32,
    provider: i32,
}

fn register(
    run: &Run,
    child: &mut Process,
    tmp: &Path,
    log: &Path,
    pins: &mut race::Pins,
) -> Result<Receiver> {
    race::wait_for(
        child,
        || {
            Ok((log.is_file()
                && fs::read_to_string(log)?.contains("\"phase\":\"replacement-ready\""))
            .then_some(()))
        },
        180,
    )?;
    let mut dirs = fs::read_dir(tmp)?
        .collect::<std::io::Result<Vec<_>>>()?
        .into_iter()
        .map(|e| e.path().join("destination"))
        .filter(|p| p.join("work.raw").is_file());
    let dir = dirs.next().context("missing replacement")?;
    ensure!(
        dirs.next().is_none() && dir.canonicalize()? == dir,
        "ambiguous replacement"
    );
    let volume = disk(&dir.join("work.raw"))?;
    let meta = volume.metadata()?;
    let mut roles = std::collections::BTreeMap::new();
    for pid in children(child.0.id())? {
        let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
        let role = exe
            .file_name()
            .and_then(|n| n.to_str())
            .context("unknown child")?
            .to_owned();
        ensure!(roles.insert(role, pid).is_none(), "duplicate role");
        pins.registered.push(jail::Handle::open(pid as u32)?);
    }
    let pid = *roles
        .get("qemu-system-aarch64")
        .context("missing replacement board")?;
    let provider = *roles.get("nbdkit").context("missing replacement export")?;
    ensure!(
        roles.len() == 3
            && roles.contains_key("qemu-system-x86_64")
            && fs::read_dir(format!("/proc/{provider}/fd"))?
                .flatten()
                .any(|e| fs::metadata(e.path())
                    .is_ok_and(|m| m.dev() == meta.dev() && m.ino() == meta.ino())),
        "invalid custody"
    );
    run.event(json!({"phase":"replacement-pinned","roles":roles,"custodian":child.0.id()}))?;
    Ok(Receiver {
        dir,
        volume,
        pid,
        provider,
    })
}

pub(super) fn trial(
    run: &Run,
    store: &mut Cluster,
    mut req: Request,
    tmp: &Path,
    job: Job,
    mode: &str,
    observers: race::Observers,
    direct: Option<&mut handoff::RecoverySpare>,
) -> Result<Option<Value>> {
    // Use exactly the writer-only kill point. Mutate the decision only
    // after both workers are reaped and storage custody has been proved.
    let rewrite = mode == "dual-rewrite";
    let mode = if rewrite { "dual-writer" } else { mode };
    let id = req.instance.clone();
    let cut = &job.cut;
    let scratch = private_dir().tempdir_in(tmp)?;
    let server = placement::Server::bind(scratch.path())?;
    let foreign = std::os::unix::net::UnixStream::connect(scratch.path().join("placement"))?;
    let listener = std::os::unix::net::UnixListener::bind(scratch.path().join("admit"))?;
    let path = run.dir.join("custodian");
    let log = path.join("events.jsonl");
    let (existing, voters) = race::observer_children(store, None, observers)?;
    run.event(json!({"phase":"custodian-children","gateway":observers.gateway,"spare":observers.spare,"voters":voters}))?;
    req.custody = Some(job.clone());
    let _client = scope::activate(run, store, &mut req, true)?;
    let mut child = req.spawn(run, "custodian", scratch.path())?;
    let mut pins = race::Pins {
        controller: jail::Handle::open(child.0.id())?,
        registered: vec![],
        existing,
    };
    server.reject_foreign(run, &mut child, foreign)?;
    let mut interrupted = server.retirement(run, store, &mut child, &job, mode)?;
    let receiver = if interrupted.is_some() {
        None
    } else {
        let r = register(run, &mut child, scratch.path(), &log, &mut pins)?;
        if mode != "dual-retired" {
            admission::serve(run, store, &mut child, listener, cut, job.epoch, job.slot)?;
            if mode != "dual-admitted" {
                interrupted = server.authorize(
                    run,
                    store,
                    &mut child,
                    &job,
                    r.pid,
                    &r.dir,
                    false,
                    mode == "dual-grant-reply",
                )?;
                if interrupted.is_none() && mode != "dual-writer" {
                    interrupted = server.authorize(
                        run,
                        store,
                        &mut child,
                        &job,
                        r.pid,
                        &r.dir,
                        true,
                        mode == "dual-activation-reply",
                    )?;
                }
            }
        }
        race::wait_for(
            &mut child,
            || {
                if interrupted.is_some() {
                    return Ok(Some(()));
                }
                let hit = match mode {
                    "dual-retired" => {
                        fs::read_to_string(&log)?.contains("\"phase\":\"destination-readback\"")
                    }
                    "dual-admitted" => fs::read_to_string(&log)?.contains("\"phase\":\"commit\""),
                    "dual-writer" => r.dir.join("writer").try_exists()?,
                    "dual-intent" => {
                        fs::read_to_string(&log)?.contains("\"phase\":\"dispatch-intent\"")
                    }
                    "dual-write" => fs::read_to_string(path.join("provider-destination.log"))?
                        .contains(&format!("synced peer={} ", r.pid)),
                    _ => bail!("unknown second loss"),
                };
                Ok(hit.then_some(()))
            },
            90,
        )?;
        Some(r)
    };
    pins.controller.signal(libc::SIGKILL)?;
    ensure!(
        child.0.wait()?.signal() == Some(libc::SIGKILL),
        "custodian survived"
    );
    drop(interrupted);
    pins.check(run)?;
    scope::revoke(run, store, true)?;
    ensure!(
        !path.join("paused.json").try_exists()?,
        "cooperative second loss"
    );
    let scratch_verify = private_dir().tempdir()?;
    let manifest = if let Some(spare) = direct {
        ensure!(
            receiver.is_none() && matches!(mode, "dual-before" | "dual-reply"),
            "direct recovery requires unused slot"
        );
        spare.load_frames(run, &job.sealed, &job.pin, &id, cut, job.slot)?
    } else {
        handoff::stage_checkpoint(&job.sealed, &job.pin, scratch_verify.path())?
    };
    let hash = manifest["disk_sha256"].as_str().context("missing disk")?;
    let original = job.sealed.parent().context("missing original")?;
    ensure!(
        manifest["instance"] == id
            && manifest["cut"] == *cut
            && sha256_file(&original.join("source.raw"))? == hash
            && sha256_file(&original.join("destination/work.raw"))? == hash,
        "changed cut"
    );
    run.event(json!({"phase":"custodian-reaped","mode":mode,"pid":child.0.id(),"seal":job.pin,"disk":hash}))?;
    let prior = output(store.ctl("controller").args([
        "get",
        &format!("fence/{id}/retired-2"),
        "--consistency=l",
        "--print-value-only",
    ]))?;
    ensure!(prior.is_empty() || prior == *cut, "foreign retirement");
    ensure!(
        prior.is_empty() == (mode == "dual-before"),
        "missed retirement window"
    );
    if mode == "dual-reply" {
        ensure!(
            !log.exists()
                || !race::complete(&fs::read(&log)?)?
                    .iter()
                    .any(|r| r["phase"] == "retirement-confirmed"),
            "missed reply loss"
        );
    }
    if prior.is_empty() {
        job.retire(run, store, true)?;
    }
    job.retire(run, store, false)?;
    let mut pid = 0;
    if let Some(r) = receiver {
        pid = r.pid;
        let rows = race::complete(&fs::read(&log)?)?;
        let read = one_early(&rows)?;
        if matches!(mode, "dual-grant-reply" | "dual-activation-reply") {
            ensure!(
                rows.iter()
                    .all(|v| v["phase"] != "dispatch-intent" && v["phase"] != "dispatched"),
                "unconfirmed dispatch"
            );
        }
        ensure!(
            read["disk"] == hash
                && read["provider"] == r.provider
                && read["probe_write_denied"] == true,
            "bad replacement disk receipt"
        );
        let stat = r.volume.metadata()?;
        let disk = r.dir.join("work.raw");
        let now = fs::symlink_metadata(&disk)?;
        ensure!(
            exclusive(&r.volume)? && (stat.dev(), stat.ino()) == (now.dev(), now.ino()),
            "volume custody lost"
        );
        let published = matches!(
            mode,
            "dual-writer" | "dual-intent" | "dual-write" | "dual-activation-reply"
        );
        let writer = r.dir.join("writer");
        ensure!(
            writer.try_exists()? == published
                && (!published || fs::read(writer)? == i64::from(pid).to_ne_bytes()),
            "unexpected replacement writer"
        );
        let audit = Run {
            root: run.root.clone(),
            dir: run.dir.join("second-fence"),
            start: run.start,
        };
        fs::create_dir(&audit.dir)?;
        let retired = handoff::volume::epoch::retire(&audit, &r.dir, &id)?;
        let before = handoff::frozen_records(&original.join("source.raw"), &id)?;
        let after = handoff::verify_journal(scratch_verify.path(), &disk, &id)?;
        ensure!(
            if mode == "dual-write" {
                retired != hash && after > before
            } else {
                retired == hash && after == before
            },
            "unexpected writeback"
        );
        run.event(json!({"phase":"second-fence","before":before,"after":after,"disk":retired,"writer":published}))?;
    }
    let retired = format!("value(\"fence/{id}/retired-2\") = \"{cut}\"");
    let owner = output(store.ctl("controller").args([
        "get",
        "owner",
        "--consistency=l",
        "--print-value-only",
    ]))?;
    let pending = owner == format!("{id}-target-2");
    ensure!(
        pending || owner == format!("{id}-recovered-3"),
        "foreign owner"
    );
    ensure!(
        pending == matches!(mode, "dual-before" | "dual-retired" | "dual-reply"),
        "missed admission window"
    );
    run.event(json!({"phase":"custody-decision","owner":owner,"retirement_seen":!prior.is_empty(),"retry":pending}))?;
    if pending {
        store.transition(
            run,
            Some("target-2"),
            None,
            true,
            &format!("{}\n{retired}", job.pending(&id)),
            "get owner",
        )?;
        return Ok(None);
    }
    ensure!(pid > 1, "missing admitted receiver");
    let writer = race::recorded(store, &format!("fence/{id}/destination-3"), pid, cut)?;
    let active = race::recorded(store, &format!("activation/{id}/recovered-3"), pid, cut)?;
    ensure!(
        writer == (mode != "dual-admitted")
            && active == matches!(mode, "dual-intent" | "dual-write" | "dual-activation-reply"),
        "missed grant or activation window"
    );
    let compare = |key: String, set: bool| {
        if set {
            published_once(&key, &format!("{pid}-{cut}"))
        } else {
            format!("version(\"{key}\") = \"0\"")
        }
    };
    let guard = format!(
        r#"{}
{retired}
value("owner") = "{id}-recovered-3"
value("audit/{id}/recovered-3") = "target-2"
{}
{}"#,
        job.common(&id),
        compare(format!("fence/{id}/destination-3"), writer),
        compare(format!("activation/{id}/recovered-3"), active)
    );
    if rewrite {
        ensure!(writer && !active, "wrong rewrite boundary");
        let key = format!("fence/{id}/destination-3");
        store.transition(
            run,
            Some("recovered-3"),
            Some("rewrite-writer"),
            true,
            &guard,
            &format!("put {key} {pid}-{cut}"),
        )?;
        store.transition(
            run,
            Some("recovered-3"),
            Some("retired-3"),
            false,
            &guard,
            &format!("put fence/{id}/retired-3 {cut}"),
        )?;
        // Confirm that only the publication count changed, and that the
        // failed retirement left both ownership and activation untouched.
        let check = guard.replace(
            &format!("version(\"{key}\") = \"1\""),
            &format!("version(\"{key}\") = \"2\""),
        );
        ensure!(check != guard, "missing writer publication count");
        store.transition(
            run,
            Some("recovered-3"),
            Some("rewrite-readback"),
            true,
            &check,
            "get owner",
        )?;
        return Ok(Some(json!({"instance":id,"mode":"dual-rewrite","cut":cut,
            "writer":writer,"intent":active,"owner_retained":"recovered-3",
            "retirement_refused":true})));
    }
    for expected in [true, false] {
        store.transition(
            run,
            Some("recovered-3"),
            Some("retired-3"),
            expected,
            &guard,
            &format!("put fence/{id}/retired-3 {cut}"),
        )?;
    }
    for key in [
        format!("activation/{id}/recovered-3"),
        format!("fence/{id}/destination-3"),
    ] {
        store.transition(
            run,
            Some("recovered-3"),
            None,
            false,
            &format!("version(\"fence/{id}/retired-3\") = \"0\"\nversion(\"{key}\") = \"0\""),
            &format!("put {key} {pid}-{cut}"),
        )?;
    }
    Ok(Some(
        json!({"instance":id,"mode":mode,"cut":cut,"writer":writer,"intent":active,"owner_retained":"recovered-3","retry_denied":true}),
    ))
}

fn one_early(rows: &[Value]) -> Result<&Value> {
    let mut reads = rows
        .iter()
        .filter(|v| v["phase"] == "destination-readback" && v["point"] == "early");
    let read = reads.next().context("missing replacement read")?;
    ensure!(reads.next().is_none(), "duplicate early read");
    Ok(read)
}

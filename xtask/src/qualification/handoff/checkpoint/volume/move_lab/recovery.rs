//! Inject worker failure before dispatch, while writing or after guest exit.
//! The custodian retains the parent directory lock and the original quorum.
use super::*;
pub(super) mod park;
mod unused;
use quorum::roles::volume::Access;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Point {
    Staged,
    Commit,
    Published,
    Unconfirmed,
    Writing,
    Durable,
    Retry,
}

impl Point {
    pub(super) fn requested() -> Result<Option<Self>> {
        let retry = std::env::var("AOS_MOVE_RESUME").as_deref() == Ok("retry");
        ensure!(
            !retry || std::env::var_os("AOS_RELAY_FAULT").is_some(),
            "retry requires relay loss"
        );
        if let Some(fault) = std::env::var_os("AOS_UNUSED_FAULT") {
            ensure!(
                retry
                    && matches!(
                        fault.to_str(),
                        Some("generation" | "dispatch" | "crash" | "ambiguous")
                    ),
                "invalid unused dispatch fault"
            );
        }
        if let Some(fault) = std::env::var_os("AOS_RELAY_FAULT") {
            ensure!(
                matches!(
                    (fault.to_str(), std::env::var("AOS_MOVE_RESUME").as_deref()),
                    (
                        Some("before" | "during" | "saturated"),
                        Ok("durable" | "retry")
                    ) | (Some("next-during"), Ok("published"))
                ) && std::env::var_os("AOS_JOURNAL_FAULT").is_none(),
                "invalid relay fault"
            );
        }
        if let Some(fault) = std::env::var_os("AOS_JOURNAL_FAULT") {
            ensure!(
                matches!(fault.to_str(), Some("prefix" | "tail" | "unconfirmed"))
                    && std::env::var("AOS_MOVE_RESUME").as_deref() == Ok("durable"),
                "invalid durable recovery fault"
            );
        }
        if let Some(fault) = std::env::var_os("AOS_MOVE_SCRATCH_FAULT") {
            ensure!(
                fault == "extra-sector"
                    && std::env::var("AOS_MOVE_RESUME").as_deref() == Ok("writing"),
                "extra-sector requires writing recovery"
            );
        }
        let Some(value) = std::env::var_os("AOS_MOVE_RESUME") else {
            return Ok(None);
        };
        ensure!(
            std::env::var_os("AOS_MOVE_LOSS").is_none(),
            "choose one move failure mode"
        );
        Ok(Some(serde_json::from_value(json!(value
            .to_str()
            .context("invalid point")?))?))
    }
    pub(super) fn access(self) -> Access {
        if self.named() {
            Access::Initial
        } else {
            Access::Checkpoint
        }
    }
    fn advances(self) -> bool {
        matches!(self, Self::Published | Self::Unconfirmed | Self::Durable)
    }
    fn named(self) -> bool {
        matches!(
            self,
            Self::Published | Self::Unconfirmed | Self::Writing | Self::Durable | Self::Retry
        )
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(in super::super::super::super::super) struct Job {
    pub(super) stage: PathBuf,
    pub(super) target: PathBuf,
    pub(super) point: Point,
    pub(super) replacement: bool,
    pub(super) source: Value,
}

fn pending(path: &Path) -> Result<Store> {
    let store = Store::exclusive(path)?;
    let m = fs::symlink_metadata(store.path().join(".incoming"))?;
    ensure!(
        m.is_file() && m.len() == 0 && m.nlink() == 1,
        "invalid pending marker"
    );
    Ok(store)
}

fn pin(value: &Value) -> Result<&str> {
    let hash = value["volume"]["manifest_sha256"]
        .as_str()
        .context("missing manifest")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid manifest hash"
    );
    Ok(hash)
}

impl Job {
    // Publication belongs to the custodian. The child never sees the
    // destination parent or the retired source.
    pub(in super::super::super::super::super) fn isolate(
        &mut self,
    ) -> Result<(PathBuf, &'static str)> {
        let job = &*self;
        if job.replacement != job.point.named() {
            let parent = directory(job.target.parent().context("missing destination parent")?)?;
            ensure!(
                job.stage.parent()
                    == Some(fs::canonicalize(job.target.parent().unwrap())?.as_path()),
                "stage outside parent"
            );
            let src = std::ffi::CString::new(
                job.stage
                    .file_name()
                    .context("missing stage")?
                    .as_encoded_bytes(),
            )?;
            let dst = std::ffi::CString::new(
                job.target
                    .file_name()
                    .context("missing target")?
                    .as_encoded_bytes(),
            )?;
            let fd = parent.as_raw_fd();
            if unsafe {
                libc::renameat2(fd, src.as_ptr(), fd, dst.as_ptr(), libc::RENAME_NOREPLACE)
            } != 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
            parent.sync_all()?;
        }

        let volume = if self.replacement || self.point.named() {
            self.target.clone()
        } else {
            self.stage.clone()
        };
        let store = pending(&volume)?;
        store.latest()?;
        self.stage = "/volume".into();
        self.target = self.stage.clone();
        Ok((
            volume,
            if self.replacement {
                "replacement-volume"
            } else {
                "first-volume"
            },
        ))
    }
    fn stop(&self, run: &Run, point: Point) -> Result<()> {
        if !self.replacement && self.point == point {
            run.event(json!({"worker_loss":point}))?;
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("worker survived");
        }
        Ok(())
    }
    fn path(&self) -> &Path {
        if self.replacement && self.point.named() {
            &self.target
        } else {
            &self.stage
        }
    }
}

// A replacement must never dispatch from an unacknowledged generation.
// Only an atomic comparison against the surviving quorum authorizes it.
fn admission(id: &str, job: &Job, head: &str) -> Result<(String, String, &'static str)> {
    let origin = pin(&job.source)?;
    let key = format!("move/{id}");
    let prior = if job.replacement && job.point == Point::Retry {
        ensure!(head == origin, "unused dispatch head changed");
        unused::guard(id, origin, true)
    } else if job.replacement && job.point == Point::Writing {
        ensure!(head == origin, "unconfirmed generation");
        format!(
            r#"value("{key}/initial") = "{origin}"
version("{key}/ack") = "0"
value("{key}/reaped") = "{origin}""#
        )
    } else if job.replacement && job.point == Point::Durable {
        format!(
            r#"value("{key}/initial") = "{origin}"
value("{key}/reaped") = "{origin}"
value("{key}/ack") = "{head}""#
        )
    } else if job.replacement && job.point.named() {
        format!("value(\"{key}/initial\") = \"{origin}\"\nvalue(\"{key}/ack\") = \"{head}\"")
    } else {
        ensure!(origin == head, "unconfirmed volume change");
        format!("version(\"{key}/initial\") = \"0\"\nversion(\"{key}/ack\") = \"0\"")
    };
    let slot = if job.replacement {
        "replacement"
    } else {
        "initial"
    };
    let compare = format!(
        r#"value("owner") = "{id}-target-2"
value("audit/{id}/staged-1") = "reserved-1"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "{origin}"
version("{key}/replacement") = "0"
{prior}"#
    );
    let op = format!("put {key}/{slot} {head}");
    Ok((compare, op, slot))
}
fn dispatch(run: &Run, cluster: &mut quorum::Cluster, job: &Job, head: &str) -> Result<()> {
    let origin = pin(&job.source)?;
    let (compare, op, slot) = admission(&cluster.instance, job, head)?;
    let key = format!("move/{}", cluster.instance);
    let mut wrong = origin.to_owned();
    wrong.replace_range(..1, if origin.starts_with('0') { "1" } else { "0" });
    if job.replacement && job.point.advances() {
        ensure!(head != origin, "destination did not advance");
        let rollback = compare.replace(head, origin);
        cluster.transition(
            run,
            Some("target-2"),
            Some("volume-rollback"),
            false,
            &rollback,
            &format!("put {key}/{slot} {origin}"),
        )?;
        run.event(json!({"rollback_denied":origin,"latest":head}))?;
    }
    let stale = compare.replace(origin, &wrong);
    for (guard, accepted) in [(&stale, false), (&compare, true), (&compare, false)] {
        if accepted && job.replacement && job.point == Point::Unconfirmed {
            cluster.transition(
                run,
                Some("target-2"),
                Some("volume-dispatch"),
                false,
                guard,
                &op,
            )?;
            run.event(json!({"quarantined_unconfirmed":head}))?;
            bail!("quorum did not acknowledge latest destination generation");
        }
        cluster.transition(
            run,
            Some("target-2"),
            Some("volume-dispatch"),
            accepted,
            guard,
            &op,
        )?;
    }
    run.event(json!({"dispatch":slot,"head":head,"replay_denied":true,"wrong_pin_denied":true}))
}

pub(in super::super::super::super::super) fn worker(
    mut run: Run,
    job: Job,
    cluster: quorum::Cluster,
) -> Result<()> {
    run.dir.set_file_name(if job.replacement {
        "replacement-volume"
    } else {
        "first-volume"
    });
    quorum::supervisor::probe(&run)?;
    let id = cluster.instance.clone();
    let origin = pin(&job.source)?;
    let n = job.source["volume"]["generation"]
        .as_u64()
        .context("missing generation")?;
    header(n, origin)?;
    ensure!(
        job.source["volume"]["instance"] == id,
        "wrong recovery instance"
    );
    let store = pending(job.path())?;
    let current = store.latest()?;
    let advanced = job.replacement && job.point.advances();
    ensure!(
        current == n + u64::from(advanced),
        "unexpected recovery generation"
    );
    let d = directory(&store.path().join(format!("gen-{current}")))?;
    let mut data = Vec::new();
    import::input_file(&d, "manifest.json", 4096)?
        .take(4097)
        .read_to_end(&mut data)?;
    let head = format!("{:x}", Sha256::digest(&data));
    let manifest: Manifest = serde_json::from_slice(&data)?;
    ensure!(
        manifest.instance == id
            && (if advanced {
                manifest.parent.as_deref() == Some(origin)
            } else {
                head == origin
            }),
        "recovery chain diverged"
    );
    verify_chain(&store, current, &head)?;
    let access = if job.replacement {
        Access::Replacement
    } else {
        job.point.access()
    };
    quorum::supervisor::verify_grant(&run, &cluster, access, &head)?;
    ensure!(
        job.replacement || job.point != Point::Retry,
        "unexpected retry permit"
    );
    job.stop(&run, Point::Staged)?;
    job.stop(&run, Point::Commit)?;
    let mode = match (job.point, job.replacement) {
        (Point::Durable, false) => WriteMode::Durable,
        (Point::Writing, false) => WriteMode::Writing,
        (Point::Writing, true) => WriteMode::Retry,
        _ => WriteMode::Publish,
    };
    let after = board(&run, "destination", &store, head.clone(), mode)?;
    ensure!(
        after["volume"]["parent"] == head
            && after["records_sha256"] == job.source["records_sha256"],
        "replacement integrity"
    );
    job.stop(&run, Point::Unconfirmed)?;
    serde_json::to_writer(File::create_new(run.dir.join("receipt.json"))?, &after)?;
    if !job.replacement {
        ensure!(
            job.point == Point::Published,
            "unexpected first worker exit"
        );
        drop(store);
        run.event(json!({"worker_loss":Point::Published}))?;
        unsafe {
            libc::raise(libc::SIGSTOP);
        }
        bail!("published worker resumed");
    }
    Ok(())
}

fn acknowledge(run: &Run, cluster: &mut quorum::Cluster, job: &Job, after: &Value) -> Result<()> {
    let store = pending(&job.target)?;
    let current = pin(after)?;
    let manifest = store.stage(current, private_dir().tempdir()?.path())?;
    let head = manifest.parent.as_deref().context("missing predecessor")?;
    // A self-consistent digest supplied by the child is insufficient.
    // Recompute the sole permitted change from the dispatched disk.
    let tmp = private_dir().tempdir()?;
    let prior = store.stage_generation(head, tmp.path(), manifest.generation - 1)?;
    let path = tmp.path().join("work.raw");
    let line = format!("{}-{}\n", cluster.instance, manifest.generation);
    let mut sector = [0; 512];
    sector[..line.len()].copy_from_slice(line.as_bytes());
    File::options()
        .write(true)
        .open(&path)?
        .write_all_at(&sector, 5 << 20)?;
    ensure!(
        sha256_file(&path)? == manifest.disk_sha256
            && prior.boot == manifest.boot
            && prior.records == manifest.records
            && prior.instance == manifest.instance
            && prior.journal == manifest.journal,
        "unauthorized successor change"
    );
    ensure!(
        after["volume"]["generation"] == manifest.generation
            && after["volume"]["disk_sha256"] == manifest.disk_sha256
            && manifest.instance == cluster.instance
            && after["volume"]["parent"] == head
            && after["records_sha256"] == job.source["records_sha256"]
            && after["running_writers"] == 0,
        "bad worker result"
    );
    let id = &cluster.instance;
    let (slot, ack) = if job.replacement {
        ("replacement", "done")
    } else {
        ("initial", "ack")
    };
    let compare = format!(
        r#"value("owner") = "{id}-target-2"
value("move/{id}/{slot}") = "{head}"
value("fence/{id}/source-1") = "{}"
version("move/{id}/{ack}") = "0""#,
        pin(&job.source)?
    );
    run.event(json!({"verified_successor":current,"prior":head,"slot":slot}))?;
    let op = format!("put move/{id}/{ack} {current}");
    cluster.transition(
        run,
        Some("target-2"),
        Some("acknowledged"),
        true,
        &compare,
        &op,
    )
}

// Slots are created by the custodian. Never follow worker links or
// block on a pipe while consuming a receipt or a crash marker.
pub(in super::super::super::super::super) fn output_file(
    dir: &Path,
    name: &str,
) -> Result<impl Read> {
    let root = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(dir)?;
    Ok(import::input_file(&root, name, 65536)?.take(65537))
}

#[test]
fn reject_indirect_worker_output() -> Result<()> {
    use std::os::unix::fs::symlink;
    let tmp = private_dir().tempdir()?;
    let path = tmp.path();
    let receipt = path.join("receipt");
    fs::write(&receipt, "ok")?;
    let mut body = String::new();
    output_file(path, "receipt")?.read_to_string(&mut body)?;
    assert_eq!(body, "ok");
    symlink(&receipt, path.join("alias"))?;
    symlink(path, path.join("link"))?;
    assert!(output_file(path, "alias").is_err());
    assert!(output_file(&path.join("link"), "receipt").is_err());
    File::options().write(true).open(&receipt)?.set_len(65537)?;
    assert!(output_file(path, "receipt").is_err());
    Ok(())
}

pub(super) fn resume(
    run: &Run,
    cluster: &mut quorum::Cluster,
    mut job: Job,
    voters: Option<park::Mode>,
) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let live = matches!(job.point, Point::Writing | Point::Durable);
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "missing worker subreaper"
    );
    let origin = pin(&job.source)?;
    cluster.stage_cut(run, origin)?;
    if job.point != Point::Staged {
        cluster.require_staged(run)?;
        cluster.commit_volume_worker(run, origin)?;
        cluster.require_fenced(run)?;
        if job.point.named() {
            dispatch(run, cluster, &job, origin)?;
        }
    }
    let access = job.point.access();
    let launch = quorum::supervisor::volume_process(
        run,
        cluster,
        tmp.path(),
        job.clone(),
        access,
        "move-first",
    )?;
    let pid;
    if job.point == Point::Retry {
        let quorum::supervisor::VolumeLaunch::Unused(id) = launch else {
            bail!("missing unused dispatch evidence")
        };
        pid = id;
        job.replacement = true;
        unused::record(run, cluster, &job)?;
    } else {
        let mut first = launch.ready()?;
        pid = first.0.id();
        if live {
            job.replacement = true;
            let origin = pin(&job.source)?;
            let (compare, op, _) = admission(&cluster.instance, &job, origin)?;
            let durable = (job.point == Point::Durable).then_some(job.target.as_path());
            if let Some((disk, count, hash)) = quorum::supervisor::fence_writer(
                run,
                cluster,
                &mut first,
                tmp.path(),
                &job.source,
                (&compare, &op),
                durable,
            )? {
                let store = pending(&job.target)?;
                let receipt = journal::publish(run, &store, origin, &disk, count, &hash)?;
                let digest = receipt["manifest_sha256"]
                    .as_str()
                    .context("missing journal receipt")?;
                let id = &cluster.instance;
                let guard = format!(
                    r#"value("owner") = "{id}-target-2"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "{origin}"
value("move/{id}/initial") = "{origin}"
value("move/{id}/prefix") = "{count}-{hash}"
version("move/{id}/ack") = "0"
version("move/{id}/reaped") = "0"
version("move/{id}/replacement") = "0""#
                );
                let op = format!("put move/{id}/reaped {origin}\nput move/{id}/ack {digest}");
                let (compare, dispatch, _) = admission(id, &job, digest)?;
                cluster.transition(
                    run,
                    Some("target-2"),
                    Some("unconfirmed-dispatch"),
                    false,
                    &compare,
                    &dispatch,
                )?;
                ensure!(
                    std::env::var_os("AOS_JOURNAL_FAULT").is_none(),
                    "durable manifest not acknowledged"
                );
                for expected in [true, false] {
                    cluster.transition(
                        run,
                        Some("target-2"),
                        Some("writer-reaped"),
                        expected,
                        &guard,
                        &op,
                    )?;
                }
            }
        } else {
            if job.point == Point::Published {
                let stopped = quorum::supervisor::stopped(&mut first)?;
                let receipt: Value = serde_json::from_reader(output_file(
                    &run.dir.join("first-volume"),
                    "receipt.json",
                )?)?;
                acknowledge(run, cluster, &job, &receipt)?;
                stopped.kill()?;
            }
            quorum::supervisor::finish_volume(&mut first, 130, true)?;
            let mut log = String::new();
            output_file(&run.dir.join("first-volume"), "events.jsonl")?.read_to_string(&mut log)?;
            let last: Value = serde_json::from_str(log.lines().last().context("missing barrier")?)?;
            ensure!(
                last["event"]["worker_loss"] == json!(job.point),
                "wrong crash point"
            );
            job.replacement = true;
        }
    }
    ensure!(
        Store::lock(job.path()).is_err_and(|e| e.to_string() == "volume pending admission"),
        "restart enabled before admission"
    );
    let phase = if job.point == Point::Staged {
        "staged-1"
    } else {
        "target-2"
    };
    run.event(json!({"reaped_move_worker":pid,"point":job.point,"owner":phase}))?;
    cluster.minority_read(run, "recovery-minority", phase)?;
    if job.point == Point::Durable {
        cluster.restart_volume(run)?;
        access.denied(run, cluster)?;
    }
    if job.point == Point::Staged {
        cluster.require_staged(run)?;
        cluster.commit_volume_worker(run, origin)?;
    }
    cluster.require_fenced(run)?;
    if let Some(park::Mode::Save(root)) = voters {
        return park::save(run, cluster, job, root);
    }
    replace(run, cluster, job)
}

fn replace(run: &Run, cluster: &mut quorum::Cluster, job: Job) -> Result<Value> {
    let head = {
        let store = pending(job.path())?;
        let n = store.latest()?;
        let d = directory(&store.path().join(format!("gen-{n}")))?;
        let mut data = Vec::new();
        import::input_file(&d, "manifest.json", 4096)?
            .take(4097)
            .read_to_end(&mut data)?;
        let head = format!("{:x}", Sha256::digest(&data));
        store.stage(&head, private_dir().tempdir()?.path())?;
        head
    };
    dispatch(run, cluster, &job, &head)?;
    if std::env::var("AOS_UNUSED_FAULT").as_deref() == Ok("crash") {
        run.event(json!({"custodian_loss_after_dispatch":head}))?;
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("custodian survived");
    }
    ensure!(
        std::env::var_os("AOS_UNUSED_FAULT").is_none(),
        "interrupted unused replacement dispatch"
    );
    let next_tmp = private_dir().tempdir()?;
    let mut next = quorum::supervisor::volume_process(
        run,
        cluster,
        next_tmp.path(),
        job.clone(),
        Access::Replacement,
        "move-next",
    )?
    .ready()?;
    run.event(json!({"replacement_worker":next.0.id()}))?;
    quorum::supervisor::finish_volume(&mut next, 130, false)?;
    let after: Value = serde_json::from_reader(output_file(
        &run.dir.join("replacement-volume"),
        "receipt.json",
    )?)?;
    acknowledge(run, cluster, &job, &after)?;
    let store = pending(&job.target)?;
    let current = pin(&after)?;
    let id = &cluster.instance;
    let compare = format!(
        r#"value("owner") = "{id}-target-2"
value("fence/{id}/source-1") = "{}"
value("move/{id}/done") = "{current}""#,
        pin(&job.source)?
    );
    cluster.transition(
        run,
        Some("target-2"),
        Some("target-2"),
        true,
        &compare,
        "get owner",
    )?;
    cluster.release(run)?;
    fs::remove_file(store.path().join(".incoming"))?;
    store.0.sync_all()?;
    Ok(after)
}

#[test]
fn pending_marker_does_not_grant_normal_access() -> Result<()> {
    // A concurrent fork can retain a flock until exec. Give each
    // rejection a fresh inode and require the intended failure.
    let fresh = |data: &[u8]| -> Result<tempfile::TempDir> {
        let root = private_dir().tempdir()?;
        fs::write(root.path().join(".incoming"), data)?;
        Ok(root)
    };
    assert!(pending(private_dir().tempdir()?.path()).is_err_and(|e| e
        .downcast_ref::<std::io::Error>()
        .is_some_and(|e| e.kind() == std::io::ErrorKind::NotFound)));
    let invalid = |e: anyhow::Error| e.to_string() == "invalid pending marker";
    assert!(pending(fresh(b"x")?.path()).is_err_and(invalid));
    let alias = fresh(b"")?;
    fs::hard_link(alias.path().join(".incoming"), alias.path().join("alias"))?;
    assert!(pending(alias.path()).is_err_and(invalid));
    assert!(
        Store::lock(fresh(b"")?.path()).is_err_and(|e| e.to_string() == "volume pending admission")
    );
    let root = fresh(b"")?;
    let _held = pending(root.path())?;
    assert!(pending(root.path()).is_err_and(|e| e.to_string() == "volume lock unavailable"));
    Ok(())
}

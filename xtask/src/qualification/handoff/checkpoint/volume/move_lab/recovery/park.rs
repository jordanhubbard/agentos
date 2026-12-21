//! Only a successful, clean local park supplies the external restart pin.
use super::*;
use quorum::persist;

pub(in super::super) enum Mode {
    Save(Store),
    Open(Store),
    Audit(Store),
}

pub(in super::super) fn mode(target: &Path, point: Option<Point>) -> Result<Option<Mode>> {
    ensure!(
        std::env::var_os("AOS_WITNESS_PIN").is_some()
            == (std::env::var("AOS_VOTER_MODE").as_deref() == Ok("recover")),
        "recover requires a separate witness pin"
    );
    let Some(mode) = std::env::var_os("AOS_VOTER_MODE") else {
        ensure!(
            std::env::var_os("AOS_VOTER_PIN").is_none(),
            "missing voter mode"
        );
        return Ok(None);
    };
    ensure!(
        std::env::var_os("AOS_MOVE_LOSS").is_none_or(|loss| mode == "open"
            && matches!(
                loss.to_str(),
                Some("opened" | "witness" | "orphan" | "unguarded" | "late")
            ))
            && std::env::var_os("AOS_RELAY_FAULT").is_none()
            && std::env::var_os("AOS_JOURNAL_FAULT").is_none(),
        "incompatible voter options"
    );
    let parent = target.parent().context("no voter parent")?;
    ensure!(
        parent.canonicalize()? == parent && target.file_name().is_some_and(|n| n != "voters"),
        "invalid voter parent"
    );
    let root = Store::lock(&parent.join("voters"))?;
    match mode.to_str() {
        Some("park") => {
            ensure!(
                point == Some(Point::Durable)
                    && std::env::var_os("AOS_VOTER_PIN").is_none()
                    && fs::read_dir(root.path())?.next().is_none(),
                "park requires durable move and empty voters"
            );
            Ok(Some(Mode::Save(root)))
        }
        Some("open" | "audit" | "recover") => {
            ensure!(
                point.is_none() && std::env::var_os("AOS_VOTER_PIN").is_some(),
                "open requires voter pin and no move injection"
            );
            Ok(Some(if mode == "audit" {
                Mode::Audit(root)
            } else {
                Mode::Open(root)
            }))
        }
        _ => bail!("unknown voter mode"),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    format: String,
    voters: persist::Voters,
    roots: [(u64, u64); 3],
    source: Value,
    generation: u64,
    head: String,
}

fn roots(source: &Store, dest: &Store, voters: &Store) -> Result<[(u64, u64); 3]> {
    let identity = |s: &Store| -> Result<_> {
        let m = s.0.metadata()?;
        Ok((m.dev(), m.ino()))
    };
    Ok([identity(source)?, identity(dest)?, identity(voters)?])
}
fn verify(source: &Store, store: &Store, job: &Job, head: &str, n: u64) -> Result<()> {
    let retired: Value =
        serde_json::from_reader(import::input_file(&source.0, "retired.json", 4096)?)?;
    ensure!(
        retired == job.source["volume"] && retired["generation"] == n - 1,
        "retired source changed"
    );
    let origin = pin(&job.source)?;
    verify_chain(source, n - 1, origin)?;
    ensure!(store.latest()? == n, "pending generation changed");
    verify_chain(store, n, head)?;
    let m = store.stage(head, private_dir().tempdir()?.path())?;
    ensure!(
        m.parent.as_deref() == Some(origin)
            && m.journal.is_some()
            && job.source["volume"]["instance"] == m.instance,
        "wrong pending workload"
    );
    Ok(())
}

pub(super) fn save(
    run: &Run,
    cluster: &mut quorum::Cluster,
    job: Job,
    root: Store,
) -> Result<Value> {
    let source = Store::open()?;
    let store = pending(&job.target)?;
    let n = store.latest()?;
    let dir = directory(&store.path().join(format!("gen-{n}")))?;
    let mut bytes = Vec::new();
    import::input_file(&dir, "manifest.json", 4096)?.read_to_end(&mut bytes)?;
    let head = format!("{:x}", Sha256::digest(bytes));
    verify(&source, &store, &job, &head, n)?;
    let id = cluster.instance.clone();
    let (guard, _, _) = admission(&id, &job, &head)?;
    let guard = format!("{guard}\nversion(\"move/{id}/parked\") = \"0\"");
    let op = format!("put move/{id}/parked {n}-{head}");
    cluster.transition(run, Some("target-2"), Some("parked"), true, &guard, &op)?;
    let voters = persist::park(run, cluster, &root.path().join("data"))?;
    let state = Receipt {
        format: "arm-local-v1".into(),
        voters,
        roots: roots(&source, &store, &root)?,
        source: job.source,
        generation: n,
        head: head.clone(),
    };
    let path = root.path().join("park.json");
    let f = File::create_new(&path)?;
    serde_json::to_writer(&f, &state)?;
    f.sync_all()?;
    root.0.sync_all()?;
    Ok(
        json!({"voter_pin":sha256_file(&path)?,"volume_pin":head,"generation":n,"instance":id,"voters_running":0}),
    )
}

pub(in super::super) fn open(
    run: &Run,
    source: &Store,
    target: PathBuf,
    root: Store,
) -> Result<Value> {
    let recover = std::env::var_os("AOS_WITNESS_PIN").is_some();
    ensure!(
        recover == root.path().join("claimed").try_exists()?
            && !root.path().join("recovered").try_exists()?,
        "voter receipt consumed"
    );
    let mut data = Vec::new();
    import::input_file(&root.0, "park.json", 65536)?
        .take(65537)
        .read_to_end(&mut data)?;
    ensure!(
        format!("{:x}", Sha256::digest(&data)) == std::env::var("AOS_VOTER_PIN")?,
        "untrusted voter receipt"
    );
    let state: Receipt = serde_json::from_slice(&data)?;
    ensure!(
        state.format == "arm-local-v1"
            && (2..=MAX_GENERATIONS + 1).contains(&state.generation)
            && state.head == std::env::var("AOS_VOLUME_PIN")?,
        "wrong parked generation"
    );
    let store = pending(&target)?;
    ensure!(
        state.roots == roots(source, &store, &root)?,
        "parked roots changed"
    );
    let job = Job {
        stage: target.clone(),
        target,
        point: Point::Durable,
        replacement: true,
        source: state.source,
    };
    let head = &state.head;
    verify(source, &store, &job, head, state.generation)?;
    let id = job.source["volume"]["instance"]
        .as_str()
        .context("missing instance")?
        .to_owned();
    ensure!(
        id.len() == 16 && id.bytes().all(|x| x.is_ascii_hexdigit()),
        "bad instance"
    );
    let path = fs::canonicalize(root.path())?.join("data");
    let voters = if recover {
        let prior: String = serde_json::from_reader(import::input_file(&root.0, "claimed", 128)?)?;
        ensure!(prior == *head, "different claimed generation");
        state.voters.witnessed(&root.path(), &id, head)?
    } else {
        state.voters
    };
    voters.verify(&path)?;
    run.event(json!({"park_preflight":head,"instance":id,"generation":state.generation}))?;
    let claim = File::create_new(
        root.path()
            .join(if recover { "recovered" } else { "claimed" }),
    )?;
    serde_json::to_writer(&claim, &head)?;
    claim.sync_all()?;
    root.0.sync_all()?;
    let mut cluster = voters.reopen(run, &id, &path)?;
    cluster.require_fenced(run)?;
    Access::Initial.denied(run, &cluster)?;
    Access::Replacement.denied(run, &cluster)?;
    let (compare, _, _) = admission(&id, &job, head)?;
    let (phase, condition, value) = if recover {
        (
            "witnessed",
            format!(
                "version(\"move/{id}/opened\") = \"1\"\nvalue(\"move/{id}/opened\") = \"{head}\""
            ),
            format!("witnessed-{}", std::env::var("AOS_WITNESS_PIN")?),
        )
    } else {
        (
            "opened",
            format!("version(\"move/{id}/opened\") = \"0\""),
            head.clone(),
        )
    };
    let compare = format!(
        "{compare}\nvalue(\"move/{id}/parked\") = \"{}-{head}\"\n{condition}",
        state.generation
    );
    let op = format!("put move/{id}/opened {value}");
    let conflict = compare.replacen("target-2", "reserved-1", 1);
    for (guard, expected) in [(&conflict, false), (&compare, true), (&compare, false)] {
        cluster.transition(run, Some("target-2"), Some(phase), expected, guard, &op)?;
    }
    barrier(run, "opened")?;
    if let Ok(fault) = std::env::var("AOS_MOVE_LOSS") {
        if fault == "late" {
            dispatch(run, &mut cluster, &job, head)?;
        }
        persist::pause_opened(run, &cluster, &path, &fault)?;
    }
    drop(store);
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "missing worker subreaper"
    );
    let saved = job.source.clone();
    let dest = job.target.clone();
    let after = replace(run, &mut cluster, job)?;
    let store = Store::lock(&dest)?;
    let latest = pin(&after)?;
    let n = store.latest()?;
    ensure!(n == state.generation + 1, "unexpected release generation");
    verify_chain(&store, n, latest)?;
    let voters = persist::released(run, &mut cluster, &path)?;
    let release = Receipt {
        format: "arm-release-v1".into(),
        voters,
        roots: roots(source, &store, &root)?,
        source: saved,
        generation: n,
        head: latest.into(),
    };
    let file = root.path().join("release.json");
    let f = File::create_new(&file)?;
    serde_json::to_writer(&f, &release)?;
    f.sync_all()?;
    root.0.sync_all()?;
    let release_pin = sha256_file(&file)?;
    Ok(
        json!({"destination":after,"release_pin":release_pin,"parked_head":head,"source_retired":true,"released":true,"running_writers":0,"voters_running":0,"cold":true}),
    )
}

pub(in super::super) fn audit(
    run: &Run,
    source: &Store,
    target: PathBuf,
    root: Store,
) -> Result<Value> {
    let mut bytes = Vec::new();
    import::input_file(&root.0, "release.json", 65536)?
        .take(65537)
        .read_to_end(&mut bytes)?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == std::env::var("AOS_VOTER_PIN")?,
        "untrusted release receipt"
    );
    let release: Receipt = serde_json::from_slice(&bytes)?;
    let store = Store::lock(&target)?;
    ensure!(
        release.format == "arm-release-v1"
            && release.head == std::env::var("AOS_VOLUME_PIN")?
            && release.generation == store.latest()?
            && release.roots == roots(source, &store, &root)?,
        "stale release receipt"
    );
    let retired: Value =
        serde_json::from_reader(import::input_file(&source.0, "retired.json", 4096)?)?;
    ensure!(
        release.source["volume"] == retired && retired["generation"] == release.generation - 2,
        "retired source mismatch"
    );
    verify_chain(source, release.generation - 2, pin(&release.source)?)?;
    verify_chain(&store, release.generation, &release.head)?;
    let id = retired["instance"].as_str().context("no instance")?;
    release
        .voters
        .audit(run, id, &root.path().join("data"), &release.head)?;
    Ok(
        json!({"released":true,"manifest":release.head,"generation":release.generation,"instance":id,"voters_running":0,"running_writers":0,"board_started":false}),
    )
}

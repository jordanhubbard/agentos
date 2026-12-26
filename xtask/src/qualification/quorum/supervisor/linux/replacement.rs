//! Keep the three voters and subreaper outside the replacement QMP owner.
//! A killed writer may have advanced beyond the last console acknowledgement.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in super::super) struct Job {
    pub(super) input: PathBuf,
    pub(super) pin: String,
    pub(super) cut: String,
    pub(super) admission: (u64, u64),
}

pub(in super::super) fn worker(dir: &Path, job: Job, mut store: Cluster) -> Result<()> {
    ensure!(
        store.spare && matches!(store.barrier, Some(Phase::Writing | Phase::Committed)),
        "invalid replacement barrier"
    );
    let run = Run {
        root: repo_root()?,
        dir: dir.join("replacement"),
        start: Instant::now(),
    };
    fs::create_dir(&run.dir)?;
    handoff::restore_sealed(
        &run,
        &dir.join("worker"),
        &job.input,
        &job.pin,
        &mut store,
        &job.cut,
        job.admission,
        None,
        run.start,
    )?;
    bail!("replacement missed loss barrier")
}

fn claim(run: &Run, store: &mut Cluster, proof: &Fence, job: &Job, digest: &str) -> Result<()> {
    let id = store.instance.clone();
    let (epoch, slot) = job.admission;
    let cut = &job.cut;
    ensure!(
        cut.len() == 64
            && cut.bytes().all(|b| b.is_ascii_hexdigit())
            && proof.slot_revision == slot
            && proof.revision > epoch
            && slot > 0,
        "invalid replacement epochs"
    );
    let op = format!("put owner {id}-recovered-3\nput fence/{id}/target-2 {digest}\nput audit/{id}/recovered-3 target-2");
    for (owner, spare, expected) in [
        (epoch, slot, false),
        (proof.revision, slot - 1, false),
        (proof.revision, slot, true),
        (proof.revision, slot, false),
    ] {
        let compare = format!(
            r#"value("owner") = "{id}-target-2"
mod("owner") = "{owner}"
value("slots/3") = "{id}"
mod("slots/3") = "{spare}"
value("fence/{id}/source-1") = "{cut}"
mod("audit/{id}/supervisor-fenced") = "{epoch}"
mod("audit/{id}/reloading-1") = "{epoch}"
value("audit/{id}/target-2") = "reloading-1"
mod("audit/{id}/target-2") = "{owner}"
version("fence/{id}/target-2") = "0"
version("audit/{id}/recovered-3") = "0""#
        );
        store.transition(
            run,
            Some("target-2"),
            Some("recovered-3"),
            expected,
            &compare,
            &op,
        )?;
    }
    store.cas(run, Some("target-2"), None, false)?;
    store.confirm(run, "recovered-3")?;
    let key = format!("fence/{id}/target-2");
    ensure!(
        output(
            store
                .ctl("controller")
                .args(["get", &key, "--print-value-only"])
        )? == digest
            && revision(store, &key)? == revision(store, "owner")?,
        "unconfirmed volume fence"
    );
    Ok(())
}

pub(super) fn trial(
    run: &Run,
    store: &mut Cluster,
    mut req: Request,
    tmp: &Path,
    job: Job,
) -> Result<Value> {
    let manifest = job.input.join("manifest.json");
    ensure!(
        sha256_file(&manifest)? == job.pin,
        "replacement manifest changed"
    );
    let m: Value = serde_json::from_reader(File::open(&manifest)?)?;
    let id = req.instance.clone();
    ensure!(
        m["instance"] == id && m["cut"] == job.cut,
        "wrong replacement cut"
    );
    let boot = job
        .input
        .parent()
        .context("missing boot root")?
        .join("boot");
    req.replacement = Some(job);
    let mut controller = req.spawn(run, "replacement-controller", tmp)?;
    wait_stop(&mut controller)?;
    let pid = controller.0.id();
    let proof = inspect(&req, store, pid, tmp)?;
    let dir = &proof.directory;
    let source = dir.join("source.raw");
    let target = dir.join("standby.raw");
    let frozen = req.phase == Phase::Committed;
    ensure!(
        custody(&req, &proof).is_err_and(|e| e.to_string() == "live or ambiguous PID"),
        "live replacement accepted"
    );
    run.event(
        json!({"replacement_stop":req.phase,"pid":pid,"children":proof.children,
        "disks":proof.disks,"owner_revision":proof.revision,"slot_revision":proof.slot_revision}),
    )?;
    let start = Instant::now();
    controller.0.kill()?;
    ensure!(
        controller.0.wait()?.signal() == Some(libc::SIGKILL),
        "replacement survived"
    );
    for &child in &proof.children {
        reap(child)?;
    }
    let reap_ms = start.elapsed().as_millis();
    let locked = disk(&target)?;
    ensure!(
        exclusive(&locked)?
            && custody(&req, &proof).is_err_and(|e| e.to_string() == "live or replaced disk"),
        "conflicting volume accepted"
    );
    drop(locked);
    let locks = custody(&req, &proof)?;
    locks[0].sync_all()?;
    let old = disk(&source)?;
    ensure!(
        exclusive(&old)? && m["disk_sha256"] == sha256_file(&source)?,
        "frozen source changed"
    );
    let (records, count, restart) = if frozen {
        let n = handoff::frozen_records(&source, &id)?;
        ensure!(
            n >= 3 && m["disk_sha256"] == sha256_file(&target)?,
            "committed volume changed before dispatch"
        );
        (
            json!({"source":n,"target":n}),
            n,
            handoff::Restart::FrozenAdmitted,
        )
    } else {
        let records = handoff::fenced_records(
            &old,
            &locks[0],
            &id,
            &fs::read_to_string(run.dir.join("replacement/active.console"))?,
        )?;
        let n = records["target"].as_u64().context("missing active count")? as usize;
        (records, n, handoff::Restart::ActiveAdmitted)
    };
    if std::env::var_os("AOS_RESTORE_TAKEOVER").as_deref() == Some(std::ffi::OsStr::new("damage")) {
        ensure!(!frozen, "damage requires active writes");
        // Fault only the inventoried, reaped and exclusively locked private
        // QEMU disk. Leave the record prefix intact to test the whole image.
        let offset = 4 << 20;
        let mut byte = [0];
        locks[0].read_exact_at(&mut byte, offset)?;
        locks[0].write_all_at(&[byte[0] ^ 1], offset)?;
        locks[0].sync_all()?;
        run.event(json!({"replacement_damage":offset,"records":records,"reaped":proof.children}))?;
    }
    let digest = handoff::verify_replacement(dir, &id, count, restart)?;
    fs::rename(boot, dir.join("boot"))?;
    let job = req
        .replacement
        .as_ref()
        .context("missing replacement job")?;
    run.event(
        json!({"replacement_reaped":pid,"children_reaped":proof.children,"reap_ms":reap_ms,
        "records":records,"disk_sha256":digest,"live_denied":true,"conflict_denied":true}),
    )?;
    store.minority_read(run, "replacement-minority", "target-2")?;
    claim(run, store, &proof, job, &digest)?;
    let recovered = handoff::restart_fenced(run, store, dir, &id, count, start, restart)?;
    ensure!(
        recovered["durable_disk"] == digest
            && recovered["epoch"] == 3
            && recovered["running_writers"] == 0,
        "cold recovery used a different disk"
    );
    Ok(
        json!({"second_loss":req.phase,"volatile_state_preserved":false,"connection_preserved":false,
        "reap_ms":reap_ms,"records":records,"cold":recovered}),
    )
}

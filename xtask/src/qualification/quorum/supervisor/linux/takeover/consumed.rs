// Terminal cleanup after the supervisor and then its custodian die.
// The fixture retains the voters. No activation credential is issued.
use super::*;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Journal {
    id: String,
    phase: Phase,
    spare: bool,
    publisher: u32,
    proof: Fence,
    source: (u64, u64),
    hashes: [String; 2],
}

pub(in super::super) struct Pin {
    digest: String,
    source: (u64, u64),
    hashes: [String; 2],
}

// Hash the actual locked descriptions. Never reopen either pathname
// between checking file identity and taking the digest.
fn hashes(source: &File, targets: &[File]) -> Result<[String; 2]> {
    let [target] = targets else {
        bail!("expected one fenced receiver")
    };
    let mut bytes = vec![0; 1 << 20];
    let mut hash = |file: &File| -> Result<String> {
        let mut h = Sha256::new();
        for offset in 0..64 {
            file.read_exact_at(&mut bytes, offset << 20)?;
            h.update(&bytes);
        }
        ensure!(file.metadata()?.len() == 64 << 20, "changed volume length");
        Ok(format!("{:x}", h.finalize()))
    };
    Ok([hash(source)?, hash(target)?])
}

impl Pin {
    pub(in super::super) fn verify(&self, proof: &Fence, targets: &[File]) -> Result<File> {
        let src = disk(&proof.directory.join("source.raw"))?;
        ensure!(identity(&src)? == self.source, "replaced source disk");
        ensure!(exclusive(&src)?, "live source disk");
        ensure!(
            hashes(&src, targets)? == self.hashes,
            "changed custody disk"
        );
        Ok(src)
    }
    pub(in super::super) fn bind(&self, id: &str, compare: &mut String, action: &mut String) {
        compare.push_str(&format!(
            r#"
version("audit/{id}/inventory") = "1"
value("audit/{id}/inventory") = "{}"
version("audit/{id}/takeover") = "0""#,
            self.digest
        ));
        action.push_str(&format!(
            "\nput audit/{id}/takeover {}-{}",
            self.digest,
            std::process::id()
        ));
    }
}

pub(in super::super) fn publish(
    run: &Run,
    store: &Cluster,
    req: &Request,
    proof: Fence,
) -> Result<Value> {
    let _target = custody(req, &proof)?;
    let source = disk(&proof.directory.join("source.raw"))?;
    ensure!(exclusive(&source)?, "live source disk");
    source.sync_all()?;
    _target[0].sync_all()?;
    let id = &req.instance;
    let inv = Journal {
        id: id.clone(),
        phase: req.phase,
        spare: req.spare,
        publisher: std::process::id(),
        hashes: hashes(&source, &_target)?,
        source: identity(&source)?,
        proof,
    };
    let path = journal();
    let file = File::create_new(&path)?;
    serde_json::to_writer(&file, &inv)?;
    file.sync_all()?;
    File::open(std::env::temp_dir())?.sync_all()?;
    let hash = sha256_file(&path)?;
    let fence: Value = serde_json::from_reader(File::open(run.dir.join("worker/fence.json"))?)?;
    let cut = fence["cut"].as_str().context("missing source fence")?;
    ensure!(
        cut.len() == 64
            && cut.bytes().all(|b| b.is_ascii_hexdigit())
            && fence["instance"] == *id
            && fence["source_reaped"] == true,
        "invalid source fence"
    );
    let mut compare = format!(
        r#"value("owner") = "{id}-target-2"
mod("owner") = "{}"
value("fence/{id}/source-1") = "{cut}"
version("audit/{id}/inventory") = "0"
version("audit/{id}/supervisor-fenced") = "0""#,
        inv.proof.revision
    );
    if req.spare {
        compare.push_str(&format!(
            "\nvalue(\"slots/3\") = \"{id}\"\nmod(\"slots/3\") = \"{}\"",
            inv.proof.slot_revision
        ));
    } else {
        compare.push_str("\nversion(\"slots/3\") = \"0\"");
    }
    activation::guard(req, &inv.proof, cut, &mut compare, &mut String::new())?;
    let mut f = tempfile::tempfile()?;
    writeln!(
        f,
        "{compare}\n\nput audit/{id}/inventory {hash}\n\nget owner\n"
    )?;
    f.rewind()?;
    ensure!(
        output(store.ctl("controller").arg("txn").stdin(f))?
            .lines()
            .next()
            == Some("SUCCESS"),
        "inventory publication refused"
    );
    run.event(json!({"published":hash,"custodian":inv.publisher,"phase":req.phase,"owner_revision":inv.proof.revision}))?;
    // Drop both locks before stopping, so a live publisher must be
    // refused even when the volumes appear free.
    drop(source);
    drop(_target);
    unsafe {
        libc::raise(libc::SIGSTOP);
    }
    bail!("original custodian resumed")
}

pub(super) fn replace(req: &Request, store: &Cluster, job: Job) -> Result<()> {
    let (digest, bytes) = snapshot(&journal())?;
    ensure!(
        read(store, &format!("audit/{}/inventory", req.instance))? == digest,
        "unauthenticated inventory"
    );
    let mut inv: Journal = serde_json::from_slice(&bytes)?;
    ensure!(
        req.instance == inv.id
            && req.phase == inv.phase
            && req.spare == inv.spare
            && inv.proof.directory.canonicalize()?.parent() == Some(std::env::temp_dir().as_path()),
        "wrong custody inventory"
    );
    absent(inv.publisher)?;
    match job {
        Job::StaleOwner => inv.proof.revision += 1,
        Job::StaleSlot => inv.proof.slot_revision += 1,
        Job::Replace => (),
        Job::Original(_) => bail!("wrong custody job"),
    }
    let pin = Pin {
        digest,
        source: inv.source,
        hashes: inv.hashes,
    };
    release(req, &inv.proof, Some(&pin))
}

pub(in super::super) fn trial(
    run: &Run,
    store: Cluster,
    mut req: Request,
    tmp: &Path,
) -> Result<Value> {
    let id = req.instance.clone();
    let original = roles::client_files(&store, "controller")?;
    req.credentials = original.path().to_owned();
    req.job = Some(Job::Original(Loss::Consumed));
    let mut custodian = req.spawn(run, "custodian", tmp)?;
    wait_stop(&mut custodian)?;
    let pid = custodian.0.id();
    ensure!(children(pid)?.is_empty(), "live descendant");
    let path = tmp.join("inventory.json");
    let (hash, bytes) = snapshot(&path)?;
    let anchor = format!("audit/{id}/inventory");
    let claim = format!("activation/{id}/target-2");
    ensure!(read(&store, &anchor)? == hash, "inventory anchor missing");
    let inv: Journal = serde_json::from_slice(&bytes)?;
    ensure!(
        inv.id == id
            && inv.publisher == pid
            && inv.phase == req.phase
            && inv.spare == req.spare
            && inv.proof.directory.canonicalize()?.parent() == Some(tmp),
        "wrong publisher"
    );
    let recovery = roles::rotate(run, &store)?;
    let principal = format!("restore-{id}");
    for user in ["controller", &principal] {
        roles::deny(run, &store, user, &["del", &claim])?;
    }
    roles::deny(
        run,
        &store,
        &principal,
        &["put", &format!("audit/{id}/target-2"), "other"],
    )?;
    req.credentials = recovery.path().to_owned();
    req.job = Some(Job::Replace);
    decide(
        &req,
        run,
        tmp,
        "live-publisher",
        "live custodian or emulator",
    )?;
    let start = Instant::now();
    custodian.0.kill()?;
    ensure!(
        custodian.0.wait()?.signal() == Some(libc::SIGKILL),
        "custodian survived"
    );
    run.event(json!({"custodian_reaped":pid,"inventory":hash}))?;
    let dir = &inv.proof.directory;
    let src = dir.join("source.raw");
    let volume = dir.join("standby.raw");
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
    let backup = dir.join("original.raw");
    fs::rename(&src, &backup)?;
    fs::copy(&backup, &src)?;
    let result = decide(&req, run, tmp, "substituted", "replaced source disk");
    fs::rename(&backup, &src)?;
    result?;
    fs::rename(&volume, &backup)?;
    fs::copy(&backup, &volume)?;
    let result = decide(
        &req,
        run,
        tmp,
        "substituted-receiver",
        "live or replaced disk",
    );
    fs::rename(&backup, &volume)?;
    result?;
    damage(&req, run, tmp, &src, "bad-source", "changed custody disk")?;
    let guard = disk(&src)?;
    ensure!(exclusive(&guard)?, "test source lock unavailable");
    decide(&req, run, tmp, "busy-source", "live source disk")?;
    drop(guard);
    let peer = store.members[(store.index + 1) % 3].0.id() as i32;
    ensure!(
        unsafe { libc::kill(peer, libc::SIGSTOP) } == 0,
        "peer pause failed"
    );
    let result = decide(&req, run, tmp, "minority", "quorum timeout");
    ensure!(
        unsafe { libc::kill(peer, libc::SIGCONT) } == 0,
        "peer resume failed"
    );
    result?;
    store.confirm(run, "target-2")?;
    req.job = Some(Job::StaleOwner);
    decide(&req, run, tmp, "stale-publisher-owner", "denied")?;
    if req.spare {
        req.job = Some(Job::StaleSlot);
        decide(&req, run, tmp, "stale-publisher-slot", "denied")?;
    }
    req.job = Some(Job::Replace);
    let next = decide_pid(
        &req,
        run,
        tmp,
        "replacement",
        if req.spare {
            "lost fence reply"
        } else {
            "released"
        },
    )?;
    decide(&req, run, tmp, "replayed-inventory", "denied")?;
    let key = format!("audit/{id}/takeover");
    let epoch = revision(&store, &key)?;
    let released = format!("audit/{id}/supervisor-fenced");
    ensure!(
        read(&store, &key)? == format!("{hash}-{next}")
            && revision(&store, &released)? == epoch
            && read(&store, &released)? == format!("target-2-{}", inv.proof.revision)
            && read(&store, &anchor)? == hash
            && revision(&store, &anchor)? < epoch,
        "wrong takeover audit"
    );
    activation::verify(&store, req.phase, &inv.proof, run, epoch)?;
    for k in ["owner", "slots/3"] {
        let reply: Value = serde_json::from_str(&output(
            store.ctl("controller").args(["get", k, "-w", "json"]),
        )?)?;
        ensure!(
            reply["header"]["revision"]
                .as_u64()
                .is_some_and(|r| r >= epoch)
                && reply.get("kvs").is_none(),
            "retained reservation"
        );
    }
    let elapsed = start.elapsed().as_millis();
    roles::revoke(run, &store)?;
    Ok(
        json!({"instance":id,"phase":req.phase,"spare":req.spare,"publisher":pid,"replacement":next,
        "inventory":hash,"release_revision":epoch,"lost_reply":req.spare,"running_writers":0,
        "restarted":false,"kill_to_verified_release_ms":elapsed,"scope":"local consumed activation retirement"}),
    )
}

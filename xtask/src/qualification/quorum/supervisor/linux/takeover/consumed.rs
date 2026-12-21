// Terminal cleanup after the supervisor and then its custodian die.
// The fixture retains the voters. No activation credential is issued.
use super::*;
mod cold;
pub(super) mod stop;
mod witness;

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
    witnessed: bool,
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
        let (anchor, unused) = anchors(id, self.witnessed);
        compare.push_str(&format!(
            r#"
version("{unused}") = "0"
version("{anchor}") = "1"
value("{anchor}") = "{}"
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

fn anchors(id: &str, witnessed: bool) -> (String, String) {
    let normal = format!("audit/{id}/inventory");
    let observer = format!("witness/{id}");
    if witnessed {
        (observer, normal)
    } else {
        (normal, observer)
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
    anchor(run, store, req, &inv, &hash, false)?;
    run.event(json!({"published":hash,"custodian":inv.publisher,"phase":req.phase,"owner_revision":inv.proof.revision}))?;
    drop(source);
    drop(_target);
    unsafe {
        libc::raise(libc::SIGSTOP);
    }
    bail!("original custodian resumed")
}

fn anchor(
    run: &Run,
    store: &Cluster,
    req: &Request,
    inv: &Journal,
    hash: &str,
    witnessed: bool,
) -> Result<()> {
    let id = &req.instance;
    let (key, _) = anchors(id, witnessed);
    ensure!(
        hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid inventory digest"
    );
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
version("witness/{id}") = "0"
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
    writeln!(f, "{compare}\n\nput {key} {hash}\n\nget owner\n")?;
    f.rewind()?;
    ensure!(
        output(
            store
                .ctl(if witnessed { "witness" } else { "controller" })
                .arg("txn")
                .stdin(f)
        )?
        .lines()
        .next()
            == Some("SUCCESS"),
        "inventory publication refused"
    );
    Ok(())
}

pub(super) fn replace(req: &Request, store: &Cluster, job: Job) -> Result<()> {
    let (digest, bytes) = snapshot(&journal())?;
    let witnessed = matches!(
        job,
        Job::Witnessed | Job::WitnessedStaleOwner | Job::WitnessedStaleSlot
    );
    let (key, unused) = anchors(&req.instance, witnessed);
    ensure!(
        read(store, &key)? == digest && read(store, &unused)?.is_empty(),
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
        Job::StaleOwner | Job::WitnessedStaleOwner => inv.proof.revision += 1,
        Job::StaleSlot | Job::WitnessedStaleSlot => inv.proof.slot_revision += 1,
        Job::Replace | Job::Witnessed => (),
        Job::Original(_) | Job::ColdStop { .. } => bail!("wrong custody job"),
    }
    let pin = Pin {
        witnessed,
        digest,
        source: inv.source,
        hashes: inv.hashes,
    };
    release(req, &inv.proof, Some(&pin))
}

pub(in super::super) fn trial(
    run: &Run,
    mut store: Cluster,
    mut req: Request,
    tmp: &Path,
    loss: Loss,
) -> Result<Value> {
    let id = req.instance.clone();
    let original = roles::client_files(&store, "controller")?;
    req.credentials = original.path().to_owned();
    req.job = Some(Job::Original(loss));
    let mut custodian = req.spawn(run, "custodian", tmp)?;
    wait_stop(&mut custodian)?;
    let pid = custodian.0.id();
    let path = tmp.join("inventory.json");
    let witnessed = loss == Loss::Witnessed;
    let boot_pin = std::env::var_os("AOS_CUSTODY_COLD")
        .map(|_| sha256_file(&run.dir.join("worker/boot.json")))
        .transpose()?;
    let observed = if witnessed {
        Some(witness::observe(run, &store, &req, tmp, pid, &path)?)
    } else {
        ensure!(children(pid)?.is_empty(), "live descendant");
        None
    };
    let (hash, bytes) = snapshot(&path)?;
    ensure!(
        observed.is_none_or(|d| d == hash),
        "witness inventory changed"
    );
    let (key, unused) = anchors(&id, witnessed);
    let claim = format!("activation/{id}/target-2");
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
        roles::deny(
            run,
            &store,
            user,
            &["put", &format!("witness/{id}"), "forged"],
        )?;
    }
    roles::deny(
        run,
        &store,
        &principal,
        &["put", &format!("audit/{id}/target-2"), "other"],
    )?;
    req.credentials = recovery.path().to_owned();
    req.job = Some(if witnessed {
        Job::Witnessed
    } else {
        Job::Replace
    });
    if !witnessed {
        decide(
            &req,
            run,
            tmp,
            "live-publisher",
            "live custodian or emulator",
        )?;
    } else {
        ensure!(
            read(&store, &key)?.is_empty() && read(&store, &unused)?.is_empty(),
            "premature anchor"
        );
    }
    let start = Instant::now();
    custodian.0.kill()?;
    ensure!(
        custodian.0.wait()?.signal() == Some(libc::SIGKILL),
        "custodian survived"
    );
    run.event(json!({"custodian_reaped":pid,"inventory":hash}))?;
    if witnessed {
        witness::reap_tree(run, &inv)?;
        decide(&req, run, tmp, "unanchored", "unauthenticated inventory")?;
        ensure!(snapshot(&path)?.0 == hash, "lost witness bytes");
        witness::publish(run, &store, &req, &inv, &hash)?;
    }
    ensure!(
        read(&store, &key)? == hash && read(&store, &unused)?.is_empty(),
        "inventory anchor missing"
    );
    req.job = Some(if witnessed {
        Job::Replace
    } else {
        Job::Witnessed
    });
    decide(
        &req,
        run,
        tmp,
        "wrong-authority",
        "unauthenticated inventory",
    )?;
    req.job = Some(if witnessed {
        Job::Witnessed
    } else {
        Job::Replace
    });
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
    req.job = Some(if witnessed {
        Job::WitnessedStaleOwner
    } else {
        Job::StaleOwner
    });
    decide(&req, run, tmp, "stale-publisher-owner", "denied")?;
    if req.spare {
        req.job = Some(if witnessed {
            Job::WitnessedStaleSlot
        } else {
            Job::StaleSlot
        });
        decide(&req, run, tmp, "stale-publisher-slot", "denied")?;
    }
    req.job = Some(if witnessed {
        Job::Witnessed
    } else {
        Job::Replace
    });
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
    let anchor = key;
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
    if let Some(pin) = boot_pin {
        ensure!(witnessed, "missing independent witness");
        return cold::recover(run, &mut store, &mut req, &inv, &hash, &pin, epoch, start);
    }
    Ok(
        json!({"instance":id,"phase":req.phase,"spare":req.spare,"publisher":pid,"replacement":next,
        "inventory":hash,"witnessed":witnessed,"release_revision":epoch,"lost_reply":req.spare,"running_writers":0,
        "restarted":false,"kill_to_verified_release_ms":elapsed,"scope":"local consumed activation retirement"}),
    )
}

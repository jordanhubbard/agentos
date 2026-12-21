use super::*;
mod activation;
pub(super) mod grant;
pub(super) mod jail;
pub(super) mod link;
pub(super) mod replacement;
pub(super) mod storage;
pub(super) mod takeover;
pub(super) mod volume;
use std::os::fd::AsRawFd;
use std::os::unix::{
    fs::{FileExt, MetadataExt, OpenOptionsExt},
    process::ExitStatusExt,
};

fn lose_fence_reply(phase: Phase, spare: bool) -> bool {
    phase == Phase::Restore || (spare && (phase == Phase::Recovering || phase.consumed()))
}

fn disk(path: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let stat = file.metadata()?;
    ensure!(
        stat.is_file() && stat.len() == 64 << 20 && stat.nlink() == 1,
        "invalid disk"
    );
    Ok(file)
}

fn exclusive(file: &File) -> Result<bool> {
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = libc::F_WRLCK as _;
    lock.l_whence = libc::SEEK_SET as _;
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &lock) } == 0 {
        return Ok(true);
    }
    let e = std::io::Error::last_os_error();
    ensure!(
        matches!(e.raw_os_error(), Some(libc::EAGAIN | libc::EACCES)),
        "disk lock failed: {e}"
    );
    Ok(false)
}

fn children(pid: u32) -> Result<Vec<i32>> {
    let mut found = Vec::new();
    for task in fs::read_dir(format!("/proc/{pid}/task"))? {
        let list = fs::read_to_string(task?.path().join("children"))?;
        for s in list.split_whitespace() {
            let child = s.parse::<i32>()?;
            ensure!(child > 1 && !found.contains(&child), "ambiguous child PID");
            found.push(child);
        }
    }
    Ok(found)
}

fn wait_stop(child: &mut Process) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(600);
    loop {
        ensure!(
            child.0.try_wait()?.is_none(),
            "supervisor exited before barrier"
        );
        let mut state = 0;
        let pid = child.0.id() as i32;
        let n = unsafe { libc::waitpid(pid, &mut state, libc::WNOHANG | libc::WUNTRACED) };
        if n == pid {
            ensure!(
                libc::WIFSTOPPED(state) && libc::WSTOPSIG(state) == libc::SIGSTOP,
                "unexpected supervisor status"
            );
            return Ok(());
        }
        ensure!(
            n == 0 && Instant::now() < deadline,
            "supervisor deadline or wait error"
        );
        sleep(Duration::from_millis(50));
    }
}

fn reap(pid: i32) -> Result<()> {
    let status = wait_adopted(pid)?;
    ensure!(
        libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL,
        "unexpected child exit"
    );
    Ok(())
}

fn wait_adopted(pid: i32) -> Result<i32> {
    ensure!(pid > 1, "invalid adopted child");
    let start = Instant::now();
    loop {
        let mut status = 0;
        let n = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
        if n == pid {
            return Ok(status);
        }
        ensure!(
            n == 0 && start.elapsed() < Duration::from_secs(10),
            "missing or live orphan {pid}"
        );
        sleep(Duration::from_millis(10));
    }
}

fn revision(store: &Cluster, key: &str) -> Result<u64> {
    let response: Value = serde_json::from_str(&output(
        store.ctl("controller").args(["get", key, "-w", "json"]),
    )?)?;
    response["kvs"][0]["mod_revision"]
        .as_u64()
        .context("missing durable reservation")
}

fn inspect(req: &Request, store: &Cluster, pid: u32, tmp: &Path) -> Result<Fence> {
    let receipt = if req.replacement.is_some() {
        "replacement/paused.json"
    } else {
        "worker/paused.json"
    };
    let (phase, dir): (Phase, PathBuf) =
        serde_json::from_reader(File::open(req.evidence.join(receipt))?)?;
    ensure!(
        phase == req.phase && dir.canonicalize()?.parent() == Some(tmp),
        "wrong barrier directory"
    );
    let children = children(pid)?;
    let names = phase.disks(req.spare);
    ensure!(
        children.len() == names.len() + 1,
        "unexpected supervisor children: {children:?}"
    );
    let mut boards = Vec::new();
    let mut switches = 0;
    for child in &children {
        let exe = fs::read_link(format!("/proc/{child}/exe"))?;
        match exe.file_name().and_then(|s| s.to_str()) {
            Some("qemu-system-x86_64") => switches += 1,
            Some("qemu-system-aarch64") => boards.push(*child),
            _ => bail!("unrecognized child {exe:?}"),
        }
    }
    ensure!(switches == 1, "missing switch");
    let mut disks = vec![];
    for name in names {
        let file = disk(&dir.join(name))?;
        let stat = file.metadata()?;
        let mut holders = vec![];
        for board in &boards {
            for fd in fs::read_dir(format!("/proc/{board}/fd"))? {
                if let Ok(m) = fs::metadata(fd?.path()) {
                    if (m.dev(), m.ino()) == (stat.dev(), stat.ino()) {
                        holders.push(*board);
                        break;
                    }
                }
            }
        }
        ensure!(
            holders.len() == 1 && !exclusive(&file)?,
            "ambiguous or unlocked disk {name}"
        );
        boards.retain(|p| *p != holders[0]);
        disks.push((name.to_owned(), stat.dev(), stat.ino()));
    }
    ensure!(boards.is_empty(), "unaccounted board");
    if phase == Phase::Exited {
        let file = disk(&dir.join("standby.raw"))?;
        let stat = file.metadata()?;
        disks.push(("standby.raw".into(), stat.dev(), stat.ino()));
    }
    Ok(Fence {
        activation: if phase.consumed() {
            Some(activation::read(store, phase)?)
        } else {
            None
        },
        sealed_cut: if phase.sealed() {
            let m: Value = serde_json::from_reader(File::open(dir.join("sealed/manifest.json"))?)?;
            Some(m["cut"].as_str().context("missing sealed cut")?.to_owned())
        } else {
            None
        },
        supervisor: pid,
        children,
        directory: dir,
        disks,
        revision: revision(store, "owner")?,
        slot_revision: if req.spare {
            revision(store, "slots/3")?
        } else {
            0
        },
    })
}

fn custody(req: &Request, proof: &Fence) -> Result<Vec<File>> {
    let names = req.phase.disks(req.spare);
    ensure!(
        proof.supervisor > 1 && proof.children.len() == names.len() + 1,
        "incomplete inventory"
    );
    let mut seen = std::collections::HashSet::new();
    for pid in std::iter::once(proof.supervisor as i32).chain(proof.children.iter().copied()) {
        ensure!(
            pid > 1 && seen.insert(pid) && !PathBuf::from(format!("/proc/{pid}")).try_exists()?,
            "live or ambiguous PID"
        );
    }
    let err = UnixStream::connect(proof.directory.join("http"))
        .err()
        .context("switch still reachable")?;
    ensure!(
        matches!(
            err.kind(),
            std::io::ErrorKind::ConnectionRefused | std::io::ErrorKind::NotFound
        ),
        "uncertain switch state"
    );
    let expected = if req.phase == Phase::Exited {
        vec!["standby.raw"]
    } else {
        names
    };
    ensure!(
        proof.disks.len() == expected.len(),
        "incomplete disk inventory"
    );
    let mut guards = vec![];
    for ((name, dev, ino), want) in proof.disks.iter().zip(expected) {
        ensure!(name == want, "wrong disk name");
        let file = disk(&proof.directory.join(name))?;
        let stat = file.metadata()?;
        ensure!(
            (stat.dev(), stat.ino()) == (*dev, *ino) && exclusive(&file)?,
            "live or replaced disk"
        );
        guards.push(file);
    }
    let mut token = [0; 16];
    disk(&proof.directory.join("source.raw"))?.read_exact_at(&mut token, 1 << 20)?;
    ensure!(token == req.instance.as_bytes(), "wrong source disk");
    Ok(guards)
}

pub(super) fn reconcile(req: &Request, proof: &Fence) -> Result<()> {
    release(req, proof, None)
}

fn release(
    req: &Request,
    proof: &Fence,
    inventory: Option<&takeover::consumed::Pin>,
) -> Result<()> {
    let _locks = custody(req, proof)?;
    let _source = inventory
        .map(|pin| pin.verify(proof, &_locks))
        .transpose()?;
    let id = &req.instance;
    let old = req.phase.owner();
    let record = format!("audit/{id}/supervisor-fenced");
    // A timed-out write may still commit. Test quorum loss on a
    // linearizable read first. The final transaction repeats all guards.
    let observed = output(client(&req.endpoint, &req.credentials, "controller").args([
        "get",
        "owner",
        "--consistency=l",
        "--print-value-only",
    ]))?;
    if observed != format!("{id}-{old}") {
        println!("denied");
        return Ok(());
    }
    let mut compare = format!(
        "value(\"owner\") = \"{id}-{old}\"\nmod(\"owner\") = \"{}\"\nversion(\"{record}\") = \"0\"",
        proof.revision
    );
    let restarting = req.phase == Phase::Recovering;
    let mut action = format!("put {record} {old}-{}", proof.revision);
    if let Some(pin) = inventory {
        pin.bind(id, &mut compare, &mut action);
    } else if req.phase.consumed() {
        compare.push_str(&format!(
            "\nversion(\"audit/{id}/inventory\") = \"0\"\nversion(\"witness/{id}\") = \"0\""
        ));
    }
    if req.phase.sealed() {
        let cut = proof
            .sealed_cut
            .as_deref()
            .context("missing recovery cut")?;
        ensure!(
            req.spare && cut.len() == 64 && cut.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid sealed cut"
        );
        compare.push_str(&format!("\nvalue(\"fence/{id}/source-1\") = \"{cut}\"\nversion(\"audit/{id}/target-2\") = \"0\"\nvalue(\"audit/{id}/staged-1\") = \"reserved-1\""));
        if req.phase == Phase::Restore {
            compare.push_str(&format!("\nversion(\"audit/{id}/reloading-1\") = \"0\""));
            action.push_str(&format!(
                "\nput owner {id}-reloading-1\nput audit/{id}/reloading-1 staged-1"
            ));
        } else {
            action.push_str(&format!("\nput owner {id}-inspecting-1"));
        }
    } else if restarting {
        let key = format!("fence/{id}/target-2");
        _locks[0].sync_all()?;
        let digest = sha256_file(&proof.directory.join("standby.raw"))?;
        compare.push_str(&format!("\nversion(\"{key}\") = \"0\""));
        action.push_str(&format!("\nput owner {id}-fenced-2\nput {key} {digest}"));
    } else {
        action.push_str("\ndel owner");
    }
    if req.spare {
        compare.push_str(&format!(
            "\nvalue(\"slots/3\") = \"{id}\"\nmod(\"slots/3\") = \"{}\"",
            proof.slot_revision
        ));
        if !restarting && !req.phase.sealed() {
            action.push_str("\ndel slots/3");
        }
    } else {
        compare.push_str("\nversion(\"slots/3\") = \"0\"");
    }
    if req.phase != Phase::Running {
        let fence: Value =
            serde_json::from_reader(File::open(req.evidence.join("worker/fence.json"))?)?;
        let digest = fence["cut"].as_str().context("missing cut")?;
        ensure!(
            fence["instance"] == *id
                && fence["source_reaped"] == true
                && digest.len() == 64
                && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "bad source fence"
        );
        compare.push_str(&format!("\nvalue(\"fence/{id}/source-1\") = \"{digest}\""));
        if req.phase.consumed() {
            activation::guard(req, proof, digest, &mut compare, &mut action)?;
        } else if req.phase == Phase::Committed {
            compare.push_str(&format!("\nversion(\"activation/{id}/target-2\") = \"0\""));
        }
    }
    let mut input = tempfile::tempfile()?;
    writeln!(input, "{compare}\n\n{action}\n\nget owner\n")?;
    input.rewind()?;
    let reply = output(
        client(&req.endpoint, &req.credentials, "controller")
            .arg("txn")
            .stdin(input),
    )?;
    match reply.lines().next() {
        Some("SUCCESS") if lose_fence_reply(req.phase, req.spare) => {
            // Lose the fence reply after commit, before returning to the custodian.
            eprintln!("fault after fence");
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("reconciler survived SIGKILL");
        }
        Some("SUCCESS") if restarting || req.phase == Phase::Sealed => println!("fenced"),
        Some("SUCCESS") => println!("released"),
        Some("FAILURE") => println!("denied"),
        _ => bail!("missing transaction result"),
    }
    Ok(())
}

fn decide(req: &Request, run: &Run, tmp: &Path, name: &str, expected: &str) -> Result<()> {
    decide_pid(req, run, tmp, name, expected).map(|_| ())
}

fn decide_pid(req: &Request, run: &Run, tmp: &Path, name: &str, expected: &str) -> Result<u32> {
    let mut child = req.spawn(run, name, tmp)?;
    let pid = child.0.id();
    let result = child.finish(15);
    let reply = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    let err = fs::read_to_string(run.dir.join(format!("{name}.stderr")))?;
    let expected = if expected == "quorum timeout" {
        decision::quorum_timeout(&err)?
    } else {
        expected
    };
    if expected == "lost fence reply" {
        ensure!(
            result.is_err()
                && reply.is_empty()
                && err == "fault after fence\n"
                && child.0.try_wait()?.and_then(|s| s.signal()) == Some(libc::SIGKILL),
            "wrong fence reply failure"
        );
    } else if matches!(expected, "released" | "denied" | "fenced") {
        result.with_context(|| format!("{name}: {err}"))?;
        ensure!(
            reply.trim() == expected,
            "unexpected reconciliation response"
        );
    } else {
        ensure!(
            result.is_err()
                && child.0.try_wait()?.is_some()
                && reply.is_empty()
                && err.trim_end().ends_with(expected),
            "wrong refusal {name}: {reply} {err}"
        );
    }
    run.event(json!({"reconciler":pid,"probe":name,"observed":expected}))?;
    Ok(pid)
}

pub(super) fn trial(run: &Run, phase: Phase, spare: bool) -> Result<Value> {
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "subreaper unavailable"
    );
    let id = format!(
        "{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    );
    if let Some(point) = std::env::var_os("AOS_RESTORE_LOSS") {
        ensure!(
            phase == Phase::Restore && matches!(point.to_str(), Some("commit" | "dispatch")),
            "AOS_RESTORE_LOSS requires restore and commit or dispatch"
        );
    }
    let loss = std::env::var_os("AOS_CUSTODY_LOSS");
    if std::env::var_os("AOS_COLD_LEDGER").is_some() {
        ensure!(
            std::env::var_os("AOS_CUSTODY_COLD").is_some()
                && std::env::var_os("AOS_VOLUME_ROOT").is_some(),
            "cold ledger requires witnessed volume"
        );
    }
    if let Some(mode) = std::env::var_os("AOS_CUSTODY_COLD") {
        ensure!(
            phase.consumed()
                && loss.as_deref() == Some(std::ffi::OsStr::new("witnessed"))
                && match mode.to_str() {
                    Some("1") => true,
                    Some("pending" | "crash") => std::env::var_os("AOS_VOLUME_ROOT").is_some(),
                    Some("stop-loss" | "stop-before" | "stop-conflict") =>
                        std::env::var_os("AOS_COLD_LEDGER").is_some(),
                    Some("damage" | "boot" | "late") =>
                        std::env::var_os("AOS_VOLUME_ROOT").is_none(),
                    _ => false,
                },
            "cold recovery requires witnessed activation loss and private storage"
        );
    }
    if let Some(point) = std::env::var_os("AOS_RESTORE_TAKEOVER") {
        ensure!(
            phase == Phase::Restore
                && matches!(point.to_str(), Some("commit" | "writing" | "damage"))
                && loss.is_none()
                && std::env::var_os("AOS_RESTORE_LOSS").is_none(),
            "AOS_RESTORE_TAKEOVER requires restore and commit, writing or damage without other loss modes"
        );
    }
    let store = if loss.is_some() {
        ensure!(!storage::scope::enabled(), "incompatible custody profiles");
        roles::start_custody(run, &id, spare, phase.consumed())?
    } else if phase == Phase::Storage && storage::scope::enabled() {
        storage::scope::start(run, &id, spare)?
    } else {
        Cluster::start(run, &id, spare)?
    };
    let scratch = private_dir().tempdir_in(std::env::temp_dir().canonicalize()?)?;
    let tmp = scratch.path();
    let req = Request {
        volume: None,
        job: None,
        replacement: None,
        custody: None,
        hidden: None,
        instance: id.clone(),
        endpoint: store.endpoints[store.index].clone(),
        credentials: store.private.path().to_owned(),
        evidence: run.dir.clone(),
        phase,
        spare,
        fence: None,
    };
    if let Some(value) = loss {
        let loss = serde_json::from_value(json!(value.to_str().context("invalid loss point")?))?;
        let consumed = matches!(loss, takeover::Loss::Consumed | takeover::Loss::Witnessed);
        if phase.consumed() && consumed {
            return takeover::consumed::trial(run, store, req, tmp, loss);
        }
        ensure!(
            phase == Phase::Recovering && !consumed,
            "wrong custody loss phase"
        );
        return takeover::trial(run, store, req, tmp, loss);
    }
    if phase == Phase::Storage {
        return storage::trial(run, store, req, tmp);
    }
    exercise(run, store, req, tmp, None)
}

fn exercise(
    run: &Run,
    mut store: Cluster,
    mut req: Request,
    tmp: &Path,
    loss: Option<takeover::Loss>,
) -> Result<Value> {
    let (phase, spare, id) = (req.phase, req.spare, req.instance.clone());
    let mut supervisor = req.spawn(run, "supervisor", tmp)?;
    wait_stop(&mut supervisor)?;
    if loss == Some(takeover::Loss::Witnessed) {
        unsafe {
            libc::raise(libc::SIGSTOP);
        }
        bail!("unpublished custodian unexpectedly resumed");
    }
    let pid = supervisor.0.id();
    let proof = inspect(&req, &store, pid, tmp)?;
    run.event(json!({"phase":phase,"supervisor":pid,"children":proof.children,"owner_revision":proof.revision,
        "slot_revision":proof.slot_revision,"disks":proof.disks,"slot_count":if spare{3}else{2}}))?;
    let pin = if phase.sealed() {
        let pin = sha256_file(&proof.directory.join("sealed/manifest.json"))?;
        let log = fs::read_to_string(run.dir.join("worker/events.jsonl"))?;
        let mut matched = 0;
        for line in log.lines() {
            let row: Value = serde_json::from_str(line)?;
            if row["event"]["phase"] == "fp-sealed" {
                ensure!(
                    row["event"]["manifest_sha256"] == pin,
                    "sealed pin mismatch"
                );
                matched += 1;
            }
        }
        ensure!(matched == 1, "missing or ambiguous seal");
        Some(pin)
    } else {
        None
    };
    req.fence = Some(proof.clone());
    decide(&req, run, tmp, "live", "live or ambiguous PID")?;
    let start = Instant::now();
    supervisor.0.kill()?;
    ensure!(
        supervisor.0.wait()?.signal() == Some(libc::SIGKILL),
        "supervisor survived"
    );
    for p in &proof.children {
        reap(*p)?;
    }
    let fence_ms = start.elapsed().as_millis();
    run.event(json!({"reaped":proof.children,"kill_to_reap_ms":fence_ms}))?;
    let mut bad = proof.clone();
    bad.children[0] = std::process::id() as i32;
    req.fence = Some(bad);
    decide(&req, run, tmp, "ambiguous", "live or ambiguous PID")?;
    let listener = std::os::unix::net::UnixListener::bind(tmp.join("http"))?;
    let mut bad = proof.clone();
    bad.directory = tmp.to_owned();
    req.fence = Some(bad);
    decide(&req, run, tmp, "reachable", "switch still reachable")?;
    drop(listener);
    req.fence = Some(proof.clone());
    // Deliberately retain a conflicting write lock across a fresh recovery attempt.
    let guard = disk(&proof.directory.join(&proof.disks[0].0))?;
    ensure!(exclusive(&guard)?, "disk not fenced");
    let restarting = phase == Phase::Recovering;
    let records = if phase == Phase::Writing || restarting {
        let log = fs::read_to_string(run.dir.join("worker/active.console"))?;
        handoff::fenced_records(
            &disk(&proof.directory.join("source.raw"))?,
            &guard,
            &id,
            &log,
        )?
    } else {
        Value::Null
    };
    decide(&req, run, tmp, "locked", "live or replaced disk")?;
    drop(guard);
    if loss.is_none() {
        let other = &store.members[(store.index + 1) % 3];
        let peer = other.0.id() as i32;
        ensure!(
            unsafe { libc::kill(peer, libc::SIGSTOP) } == 0,
            "cannot isolate member"
        );
        let minority = decide(&req, run, tmp, "minority-cleanup", "quorum timeout");
        ensure!(
            unsafe { libc::kill(peer, libc::SIGCONT) } == 0,
            "cannot resume member"
        );
        minority?;
    }
    store.confirm(run, phase.owner())?;
    ensure!(
        revision(&store, "owner")? == proof.revision,
        "ambiguous ownership after outage"
    );
    req.fence.as_mut().unwrap().revision += 1;
    decide(&req, run, tmp, "stale", "denied")?;
    req.fence = Some(proof.clone());
    if phase.consumed() {
        req.phase = Phase::Committed;
        req.fence.as_mut().unwrap().activation = None;
        decide(&req, run, tmp, "omitted-claim", "denied")?;
        req.phase = phase;
        let mut bad = proof.clone();
        bad.activation.as_mut().context("missing activation")?.0 += 1;
        req.fence = Some(bad);
        decide(&req, run, tmp, "stale-claim", "denied")?;
        let mut bad = proof.clone();
        bad.activation.as_mut().context("missing activation")?.1 = if phase == Phase::Claimed {
            "retired"
        } else {
            "203"
        }
        .to_owned();
        req.fence = Some(bad);
        decide(
            &req,
            run,
            tmp,
            "wrong-disposition",
            "wrong activation disposition",
        )?;
        req.fence = Some(proof.clone());
    }
    if spare {
        req.fence.as_mut().unwrap().slot_revision += 1;
        decide(&req, run, tmp, "stale-slot", "denied")?;
        req.fence = Some(proof.clone());
    }
    if phase.sealed() {
        req.fence.as_mut().unwrap().sealed_cut = Some("0".repeat(64));
        decide(&req, run, tmp, "wrong-cut", "denied")?;
        req.fence = Some(proof.clone());
    }
    if loss == Some(takeover::Loss::Consumed) {
        return takeover::consumed::publish(run, &store, &req, proof);
    }
    decide(
        &req,
        run,
        tmp,
        "cleanup",
        if lose_fence_reply(phase, spare) {
            "lost fence reply"
        } else if restarting || phase == Phase::Sealed {
            "fenced"
        } else {
            "released"
        },
    )?;
    decide(&req, run, tmp, "replay", "denied")?;
    let audit_key = format!("audit/{id}/supervisor-fenced");
    let read_audit = || {
        output(store.ctl("controller").args([
            "get",
            &audit_key,
            "--consistency=l",
            "--print-value-only",
        ]))
    };
    let prior = read_audit()?;
    ensure!(
        prior == format!("{}-{}", phase.owner(), proof.revision),
        "missing fence audit"
    );
    run.event(json!({"fence_audit":prior,"reply_lost":lose_fence_reply(phase,spare)}))?;
    let recovery = if phase == Phase::Restore {
        let _media = custody(&req, &proof)?;
        store.confirm(run, "reloading-1")?;
        let epoch = revision(&store, &audit_key)?;
        ensure!(
            revision(&store, "owner")? == epoch
                && revision(&store, &format!("audit/{id}/reloading-1"))? == epoch
                && revision(&store, "slots/3")? == proof.slot_revision,
            "replacement admission changed"
        );
        let cut = proof
            .sealed_cut
            .as_deref()
            .context("missing recovery cut")?;
        let pin = pin.context("missing pin")?;
        if let Some(point) = std::env::var_os("AOS_RESTORE_TAKEOVER") {
            let job = replacement::Job {
                input: proof.directory.join("sealed"),
                pin,
                cut: cut.to_owned(),
                admission: (epoch, proof.slot_revision),
            };
            req.phase = if point == "commit" {
                Phase::Committed
            } else {
                Phase::Writing
            };
            req.fence = None;
            replacement::trial(run, &mut store, req, tmp, job)?
        } else {
            handoff::restore_sealed(
                run,
                &run.dir.join("worker"),
                &proof.directory.join("sealed"),
                &pin,
                &mut store,
                cut,
                (epoch, proof.slot_revision),
                None,
                start,
            )?
        }
    } else if let Some(pin) = pin {
        let _media = custody(&req, &proof)?;
        store.confirm(run, "inspecting-1")?;
        // Both writes belong to the same transaction. Reject a replacement
        // owner even when it has been recreated with the same string.
        let epoch = revision(&store, &audit_key)?;
        ensure!(
            epoch == revision(&store, "owner")?
                && proof.slot_revision == revision(&store, "slots/3")?,
            "inspection reservation changed"
        );
        let cut = proof.sealed_cut.as_deref().context("missing cut")?;
        run.event(json!({"inspection_epoch":epoch,"cut":cut,"manifest_sha256":pin}))?;
        let result = handoff::load_sealed(run, &proof.directory.join("sealed"), &pin, &id, cut)?;
        ensure!(
            result["activated"] == false && result["cut"] == cut,
            "unsafe inspection"
        );
        let slot = proof.slot_revision;
        for (attempt, requested, expected) in [
            ("stale", proof.revision, "FAILURE"),
            ("release", epoch, "SUCCESS"),
            ("replay", epoch, "FAILURE"),
        ] {
            let mut input = tempfile::tempfile()?;
            writeln!(
                input,
                r#"value("owner") = "{id}-inspecting-1"
mod("owner") = "{requested}"
value("slots/3") = "{id}"
mod("slots/3") = "{slot}"
value("{audit_key}") = "{prior}"
mod("{audit_key}") = "{epoch}"
value("fence/{id}/source-1") = "{cut}"
version("audit/{id}/inspected") = "0"

put audit/{id}/inspected {cut}
del owner
del slots/3

get owner
"#
            )?;
            input.rewind()?;
            let reply = output(store.ctl("controller").arg("txn").stdin(input))?;
            ensure!(
                reply.lines().next() == Some(expected),
                "unexpected inspection retirement result for {attempt}"
            );
            run.event(json!({"inspection_retirement":attempt,"result":expected}))?;
        }
        let receipt = output(store.ctl("controller").args([
            "get",
            &format!("audit/{id}/inspected"),
            "--print-value-only",
        ]))?;
        ensure!(receipt == cut, "inspection audit missing");
        result
    } else if restarting {
        store.confirm(run, "fenced-2")?;
        if spare {
            ensure!(
                revision(&store, "slots/3")? == proof.slot_revision,
                "spare changed"
            );
        }
        let _media = custody(&req, &proof)?;
        let count = records["target"].as_u64().context("missing target count")?;
        if let Some(point) = loss {
            return takeover::publish(run, &mut store, &req, point, records, start);
        }
        handoff::restart_fenced(
            run,
            &mut store,
            &proof.directory,
            &id,
            count as usize,
            start,
            handoff::Restart::Normal,
        )?
    } else {
        Value::Null
    };
    for key in ["owner", "slots/3"] {
        let result: Value = serde_json::from_str(&output(
            store.ctl("controller").args(["get", key, "-w", "json"]),
        )?)?;
        ensure!(
            result["header"]["revision"].is_number() && result.get("kvs").is_none(),
            "retained {key}"
        );
    }
    let audit = output(
        store
            .ctl("controller")
            .args(["get", &audit_key, "--print-value-only"]),
    )?;
    ensure!(audit == prior, "bad audit");
    if phase.consumed() {
        activation::verify(&store, phase, &proof, run, revision(&store, &audit_key)?)?;
    }
    Ok(
        json!({"phase":phase,"instance":id,"spare":spare,"supervisor":pid,"children_reaped":proof.children,
        "kill_to_reap_ms":fence_ms,"kill_to_verified_release_ms":start.elapsed().as_millis(),"audit":audit,
        "scope":if phase == Phase::Restore {"local guest service recovery"} else if phase == Phase::Sealed {"local stopped reimport"} else if restarting {"local cold restart"} else {"local fenced retirement"},
        "running_writers":0,"restarted":restarting || phase == Phase::Restore,"records":records,"recovery":recovery}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_disk_lock_and_alias_refusal() -> Result<()> {
        let dir = private_dir().tempdir()?;
        let path = dir.path().join("disk");
        let first = File::create_new(&path)?;
        assert!(disk(&path).is_err());
        first.set_len(64 << 20)?;
        let second = disk(&path)?;
        assert!(exclusive(&first)?);
        assert!(!exclusive(&second)?);
        let duplicate = first.try_clone()?;
        drop(first);
        // The lock belongs to the open file description. A concurrent
        // fork in another test can also hold it until close-on-exec.
        assert!(!exclusive(&second)?);
        drop(duplicate);
        let start = Instant::now();
        while !exclusive(&second)? {
            ensure!(start.elapsed() < Duration::from_secs(1), "disk lock leaked");
            sleep(Duration::from_millis(1));
        }
        assert!(!exclusive(&disk(&path)?)?);
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        assert!(disk(&link).is_err());
        fs::hard_link(&path, dir.path().join("alias"))?;
        assert!(disk(&path).is_err());
        Ok(())
    }

    #[test]
    fn two_slot_retry_only_needs_one_receiver_before_loss() {
        assert_eq!(
            Phase::Running.disks(false),
            ["source.raw", "first/standby.raw"]
        );
        assert_eq!(Phase::Running.disks(true).len(), 3);
        assert_eq!(Phase::Staged.disks(false), ["first/standby.raw"]);
        assert_eq!(Phase::Staged.disks(true).len(), 2);
        assert_eq!(
            Phase::Sealed.disks(true),
            ["first/standby.raw", "standby.raw"]
        );
        assert_eq!(Phase::Sealed.owner(), "staged-1");
        assert!(Phase::Restore.sealed());
        assert_eq!(Phase::Restore.owner(), "staged-1");
        assert_eq!(Phase::Restore.disks(true), Phase::Sealed.disks(true));
        for spare in [false, true] {
            assert_eq!(Phase::Committed.disks(spare), ["standby.raw"]);
            assert!(Phase::Exited.disks(spare).is_empty());
        }
    }
}

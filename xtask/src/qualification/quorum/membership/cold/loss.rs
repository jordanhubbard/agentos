//! Publication requires direct waits or independent pre-pinned process handles.
//! A replacement consumes the root-only quorum record, never a PID log.
use super::*;
mod observer;
use std::os::unix::process::ExitStatusExt;

pub(super) struct Fence {
    owner: String,
    pair: [String; 2],
}

fn tokens(store: &Cluster) -> Result<[String; 2]> {
    let read = |name: &str| -> Result<String> {
        let token = get(store, &format!("nodes/{name}/state"))?;
        let cert = certificate(store.private.path(), name)?;
        ensure!(token.strip_prefix(&format!("{cert}-1-")).is_some_and(|tail|tail.len()==32 && tail.bytes().all(|b|b.is_ascii_hexdigit())),"wrong incarnation");
        ensure!(
            get(store, &format!("nodes/seen/{token}"))? == name,
            "unseen incarnation"
        );
        Ok(token)
    };
    Ok([read(PC)?, read(ARM)?])
}

pub(super) fn interrupt(
    run: &Run,
    store: &Cluster,
    req: &Request,
    child: &mut Process,
) -> Result<Fence> {
    if std::env::var_os("AOS_TEST_HOLD_OPERATOR").is_some() {
        sleep(Duration::from_secs(180));
        bail!("missed live operator kill");
    }
    if std::env::var_os("AOS_TEST_PIN_BEFORE_LOSS").is_some() {
        let deadline = Instant::now() + Duration::from_secs(150);
        while !run.dir.join("pinned").try_exists()? {
            ensure!(
                child.0.try_wait()?.is_none() && Instant::now() < deadline,
                "missed observer"
            );
            sleep(Duration::from_millis(50));
        }
    }
    witness(run, store, req, child, false)
}

fn witness(
    run: &Run,
    store: &Cluster,
    req: &Request,
    child: &mut Process,
    ancestor: bool,
) -> Result<Fence> {
    let deadline = Instant::now() + Duration::from_secs(150);
    while !req.evidence.join("active").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "launcher failed before live cut"
        );
        sleep(Duration::from_millis(50));
    }
    let parent = child.0.id();
    let pid = if ancestor {
        let children = fs::read_to_string(format!("/proc/{parent}/task/{parent}/children"))?;
        let pid = children
            .trim()
            .parse::<u32>()
            .context("expected one launcher")?;
        ensure!(
            pid > 1 && fs::read_link(format!("/proc/{pid}/exe"))? == std::env::current_exe()?,
            "unexpected launcher"
        );
        pid
    } else {
        parent
    };
    let pair = tokens(store)?;
    ensure!(get(store, OWNER)? == req.nonce, "wrong live owner");
    let records = fs::read_to_string(req.evidence.join("events.jsonl"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut ids = Vec::new();
    let children = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))?
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(children.len() == 2, "unexpected child count");
    for ((name, exe), token) in [(PC, "qemu-system-x86_64"), (ARM, "qemu-system-aarch64")]
        .into_iter()
        .zip(&pair)
    {
        let event = records
            .iter()
            .map(|r| &r["event"])
            .find(|e| e["boot"] == name && e["instance"] == *token)
            .context("missing live boot")?;
        let id = i32::try_from(event["pid"].as_u64().context("missing PID")?)?;
        ensure!(
            id > 1
                && children.contains(&id)
                && !ids.contains(&id)
                && fs::read_link(format!("/proc/{id}/exe"))?.ends_with(exe)
                && records
                    .iter()
                    .any(|r| r["event"]["running"] == name && r["event"]["member"] == *token),
            "unverified live PID"
        );
        ids.push(id);
    }
    // Both launchers and boards are our own processes. Parent-death
    // signals stop the emulators. Never signal an event-supplied PID.
    child.0.kill()?;
    ensure!(
        child.0.wait()?.signal() == Some(libc::SIGKILL),
        "missed child kill"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut adopted = ids.clone();
    if ancestor {
        adopted.insert(0, i32::try_from(pid)?);
    }
    for &id in &adopted {
        loop {
            let mut status = 0;
            let got = unsafe { libc::waitpid(id, &mut status, libc::WNOHANG) };
            if got == id {
                ensure!(
                    libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL,
                    "unexpected adopted exit"
                );
                break;
            }
            ensure!(
                got == 0 && Instant::now() < deadline,
                "missing adopted process {id}"
            );
            sleep(Duration::from_millis(20));
        }
    }
    ensure!(
        get(store, OWNER)? == req.nonce && tokens(store)? == pair,
        "lost active state"
    );
    run.event(json!({"attempt":"active-loss","nonce":req.nonce,"killed":parent,"operator_loss":ancestor,"reaped_launcher":pid,"adopted_qemu":ids,"signal":"SIGKILL","members":pair}))?;
    Ok(Fence {
        owner: req.nonce.clone(),
        pair,
    })
}

impl Fence {
    fn guards(&self) -> String {
        let owner = &self.owner;
        let [pc, arm] = &self.pair;
        format!("value(\"{OWNER}\") = \"{owner}\"\nvalue(\"nodes/{PC}/state\") = \"{pc}\"\nvalue(\"nodes/{ARM}/state\") = \"{arm}\"\nversion(\"nodes/fenced/{owner}\") = \"0\"")
    }

    fn seal(&self) -> String {
        format!("v1-reaped-{}-{}", self.pair[0], self.pair[1])
    }

    fn publish(&self, run: &Run, store: &mut Cluster) -> Result<()> {
        let key = format!("fences/cold/{}", self.owner);
        let checks = format!("{}\nversion(\"{key}\") = \"0\"", self.guards());
        let writes = format!("put {key} {}", self.seal());
        store.transition_as(
            run,
            ("root", store.ctl("root")),
            Some(&self.owner),
            Some("sealed"),
            true,
            (&checks, &writes),
        )
    }

    fn commit(&self, run: &Run, store: &mut Cluster, expected: bool) -> Result<()> {
        let owner = &self.owner;
        let [pc, arm] = &self.pair;
        let key = format!("fences/cold/{owner}");
        let checks = format!("{}\nvalue(\"{key}\") = \"{}\"", self.guards(), self.seal());
        let writes=format!("put nodes/{PC}/state retired-{pc}\nput nodes/{ARM}/state retired-{arm}\ndel {OWNER}\nput nodes/fenced/{owner} reaped-pair\nput {key} consumed");
        store.transition_as(
            run,
            ("root", store.ctl("root")),
            Some(owner),
            Some("reaped-pair"),
            expected,
            (&checks, &writes),
        )
    }
}

// Separate executable for each operator. The replacement obtains the
// owner and member identities from quorum, without an inherited request ID.
pub fn operator(resume: bool) -> Result<()> {
    let req: Request = serde_json::from_reader(std::io::stdin().take(16384))?;
    let run = Run {
        root: std::env::current_dir()?,
        dir: req.evidence.clone(),
        start: Instant::now(),
    };
    let private = private_dir().tempdir()?;
    for name in ["root", PC, ARM, NEXT] {
        for ext in ["key", "crt"] {
            if resume && ext == "key" && name != "root" {
                continue;
            }
            let file = format!("{name}.{ext}");
            std::os::unix::fs::symlink(req.secret.join(&file), private.path().join(file))?;
        }
    }
    std::os::unix::fs::symlink(
        req.secret.join("member.crt"),
        private.path().join("member.crt"),
    )?;
    let mut store = client_store(&req, private);
    run.event(json!({"operator":std::process::id(),"resume":resume}))?;
    if resume {
        let owner = get(&store, OWNER)?;
        ensure!(
            owner.len() == 32 && owner.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid owner"
        );
        let candidate = Fence {
            owner,
            pair: tokens(&store)?,
        };
        return candidate.commit(&run, &mut store, true);
    }
    crate::cmd_test::qualification::cleanup::subreaper()?;
    let proof = launch_attempt(&run, &store, &req, NEXT, "active-loss", "reserved", true)?
        .context("missing process fence")?;
    if std::env::var_os("AOS_TEST_HOLD_UNSEALED").is_some() {
        // Synchronization only. Never pass the wait status to a successor.
        fs::write(run.dir.join("unsealed"), b"ready")?;
        sleep(Duration::from_secs(30));
        bail!("missed last witness fault");
    }
    proof.commit(&run, &mut store, false)?;
    proof.publish(&run, &mut store)?;
    fs::write(run.dir.join("published"), b"ready")?;
    sleep(Duration::from_secs(30));
    bail!("missed operator fault")
}

#[derive(Clone, Copy, PartialEq)]
enum Cut {
    Live,
    Observed,
    Unsealed,
    Published,
    Resume,
}

fn spawn(run: &Run, req: &Request, tmp: &Path, cut: Cut) -> Result<Process> {
    let resume = cut == Cut::Resume;
    let label = if resume { "replacement" } else { "publisher" };
    let mut request = req.clone();
    request.evidence = run.dir.join(label);
    fs::create_dir(&request.evidence)?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("PATH")?)
        .env("TMPDIR", tmp)
        .arg("qualification-fence-operator");
    if cut == Cut::Live {
        cmd.env("AOS_TEST_HOLD_OPERATOR", "1");
    } else if matches!(cut, Cut::Unsealed | Cut::Observed) {
        cmd.env("AOS_TEST_HOLD_UNSEALED", "1");
        if cut == Cut::Observed {
            cmd.env("AOS_TEST_PIN_BEFORE_LOSS", "1");
        }
    }
    if resume {
        cmd.arg("--resume");
        request.nonce = "0".repeat(32);
        request.retired = [None, None];
    }
    let mut f = tempfile::tempfile()?;
    serde_json::to_writer(&mut f, &request)?;
    f.rewind()?;
    run.launch_input(&mut cmd, label, f.into(), true)
}

pub(super) fn recover(run: &Run, store: &mut Cluster, req: &mut Request) -> Result<()> {
    scenario(run, store, req, Cut::Published)?;
    crate::cmd_test::qualification::cleanup::subreaper()?;
    for (label, cut) in [
        ("live-operator", Cut::Live),
        ("observed", Cut::Observed),
        ("last-witness", Cut::Unsealed),
    ] {
        let nested = Run {
            root: run.root.clone(),
            dir: run.dir.join(label),
            start: Instant::now(),
        };
        fs::create_dir(&nested.dir)?;
        scenario(&nested, store, req, cut)?;
    }
    Ok(())
}

fn scenario(run: &Run, store: &mut Cluster, req: &mut Request, cut: Cut) -> Result<()> {
    req.retired = [prior(store, NEXT, PC)?, prior(store, NEXT, ARM)?];
    issue(store, req, NEXT, 180)?;
    let key = format!("fences/cold/{}", req.nonce);
    for role in [PC, ARM, NEXT] {
        roles::deny(run, store, role, &["put", &key, "forged"])?;
        roles::deny(run, store, role, &["del", &key])?;
    }
    let tmp = private_dir().tempdir()?;
    let mut publisher = spawn(run, req, tmp.path(), cut)?;
    if cut == Cut::Live {
        let mut live = req.clone();
        live.evidence = run.dir.join("publisher/active-loss");
        let proof = witness(run, store, &live, &mut publisher, true)?;
        ensure!(get(store, &key)?.is_empty(), "premature proof");
        proof.commit(run, store, false)?;
        proof.publish(run, store)?;
    } else {
        let deadline = Instant::now() + Duration::from_secs(210);
        let pinned = if cut == Cut::Observed {
            Some(observer::observe(run, store, req, &mut publisher)?)
        } else {
            None
        };
        let marker = if matches!(cut, Cut::Unsealed | Cut::Observed) {
            "publisher/unsealed"
        } else {
            "publisher/published"
        };
        while !run.dir.join(marker).try_exists()? {
            ensure!(
                publisher.0.try_wait()?.is_none() && Instant::now() < deadline,
                "publisher failed before cut"
            );
            sleep(Duration::from_millis(50));
        }
        publisher.0.kill()?;
        ensure!(
            publisher.0.wait()?.signal() == Some(libc::SIGKILL),
            "missed publisher kill"
        );
        if let Some(handles) = pinned {
            ensure!(get(store, &key)?.is_empty(), "premature proof");
            handles.publish(run, store)?;
        }
    }
    tmp.close()?;
    if cut == Cut::Unsealed {
        return require_hold(run, store, req, publisher.0.id());
    }
    enrollment::restart_as(run, store, "sealed", NEXT)?;
    let proof = Fence {
        owner: req.nonce.clone(),
        pair: tokens(store)?,
    };
    ensure!(
        get(store, &key)? == proof.seal() && get(store, OWNER)? == proof.owner,
        "lost sealed owner"
    );
    issue(store, req, NEXT, 180)?;
    attempt(run, store, req, NEXT, "active-unfenced", "refused")?;
    let mut stale = Fence {
        owner: proof.owner.clone(),
        pair: proof.pair.clone(),
    };
    stale.pair[1] = req.retired[1].clone().context("missing stale token")?;
    stale.commit(run, store, false)?;
    ensure!(
        tokens(store)? == proof.pair && get(store, OWNER)? == proof.owner,
        "stale fence changed state"
    );
    let tmp = private_dir().tempdir()?;
    let mut replacement = spawn(run, req, tmp.path(), Cut::Resume)?;
    replacement.finish(45)?;
    run.event(json!({"killed_publisher":publisher.0.id(),"replacement":replacement.0.id(),"owner":proof.owner}))?;
    proof.commit(run, store, false)?;
    ensure!(
        get(store, OWNER)?.is_empty()
            && get(store, &key)? == "consumed"
            && get(store, &format!("nodes/fenced/{}", proof.owner))? == "reaped-pair",
        "missing fence"
    );
    attempt(run, store, req, NEXT, "stale-pair", "refused")?;
    req.retired = [prior(store, NEXT, PC)?, prior(store, NEXT, ARM)?];
    ensure!(
        req.retired == proof.pair.clone().map(Some),
        "retirement mismatch"
    );
    issue(store, req, NEXT, 180)?;
    attempt(run, store, req, NEXT, "after-loss", "reserved")?;
    for (name, old) in [PC, ARM].into_iter().zip(proof.pair) {
        ensure!(
            prior(store, NEXT, name)?.context("no retirement")? != old,
            "reused incarnation"
        );
    }
    run.event(json!({"recovered":proof.owner,"old_pair_refused":true}))
}

fn require_hold(run: &Run, store: &mut Cluster, req: &mut Request, killed: u32) -> Result<()> {
    let owner = req.nonce.clone();
    let pair = tokens(store)?;
    let unchanged = |s: &Cluster| -> Result<()> {
        ensure!(
            get(s, OWNER)? == owner
                && tokens(s)? == pair
                && get(s, &format!("fences/cold/{owner}"))?.is_empty()
                && get(s, &format!("nodes/fenced/{owner}"))?.is_empty(),
            "lost unsealed owner or pair"
        );
        Ok(())
    };
    unchanged(store)?;
    enrollment::restart_as(run, store, "unsealed", NEXT)?;
    unchanged(store)?;
    let tmp = private_dir().tempdir()?;
    let mut replacement = spawn(run, req, tmp.path(), Cut::Resume)?;
    ensure!(
        replacement.finish(45).is_err()
            && replacement.0.try_wait()?.and_then(|s| s.code()) == Some(1),
        "replacement did not refuse unsealed owner"
    );
    // A missing executable, transport error or timeout is not a refusal.
    let raw = fs::read_to_string(run.dir.join("replacement/events.jsonl"))?;
    let rows = raw
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut txns = rows
        .iter()
        .map(|v| &v["event"])
        .filter(|v| v.get("transaction").is_some());
    let txn = txns.next().context("missing release attempt")?;
    ensure!(
        txns.next().is_none()
            && txn["actor"] == "root"
            && txn["from"] == owner
            && txn["to"] == "reaped-pair"
            && txn["result"] == "FAILURE",
        "wrong release rejection"
    );
    unchanged(store)?;
    issue(store, req, NEXT, 180)?;
    attempt(run, store, req, NEXT, "unsealed-retry", "refused")?;
    unchanged(store)?;
    run.event(
        json!({"killed_last_witness":killed,"replacement":replacement.0.id(),
        "owner_retained":owner,"pair":pair,"release":txn,"requires_external_fence":true}),
    )
}

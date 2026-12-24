//! One operator, three durable voters and independently executed launchers.
//! A lease limits acquisition. Losing a lease can never free an owner.
use super::*;
mod loss;
pub(in super::super::super) mod node;
mod service;
pub use service::monitor;
pub(in super::super::super) use service::test as service_test;
use std::io::{Read, Seek};
const GRANT: &str = "enrollment/boot";
const OWNER: &str = "nodes/cold-owner";
const NEXT: &str = "next-controller";

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Request {
    endpoint: String,
    input: PathBuf,
    secret: PathBuf,
    evidence: PathBuf,
    nonce: String,
    revisions: [u64; 2],
    retired: [Option<String>; 2],
    cut: bool,
}

fn certificate(dir: &Path, name: &str) -> Result<String> {
    sha256_file(&dir.join(format!("{name}.crt")))
}
fn grant(req: &Request, cert: &str) -> String {
    format!(
        "{}-{cert}-{}-{}-{}-{}",
        req.nonce,
        req.revisions[0],
        req.revisions[1],
        req.retired[0].as_deref().unwrap_or("empty"),
        req.retired[1].as_deref().unwrap_or("empty")
    )
}
fn txn(run: &Run, store: &Cluster, guards: &[String], writes: &str) -> Result<String> {
    txn_as(run, store, "controller", OWNER, guards, writes)
}

fn txn_as(
    run: &Run,
    store: &Cluster,
    role: &str,
    fallback: &str,
    guards: &[String],
    writes: &str,
) -> Result<String> {
    let mut f = tempfile::tempfile()?;
    let body = format!("{}\n\n{writes}\n\nget {fallback}\n\n", guards.join("\n"));
    fs::write(run.dir.join("reservation.in"), &body)?;
    f.write_all(body.as_bytes())?;
    f.rewind()?;
    // etcdctl 3.5.16 txn can outlive --command-timeout without quorum.
    // A missing reply never authorizes a boot or an automatic retry.
    let mut child = run.launch_input(store.ctl(role).arg("txn"), "reservation", f.into(), true)?;
    let result = child.finish(9);
    if child.0.try_wait()?.is_none() {
        child.0.kill()?;
        let status = child.0.wait()?;
        run.event(json!({"reservation_deadline_s":9,"reaped":status.to_string()}))?;
        return Ok("unconfirmed".into());
    }
    if result.is_err() {
        let stderr = fs::read_to_string(run.dir.join("reservation.stderr"))?;
        if decision_timeout(&stderr) {
            return Ok("unconfirmed".into());
        }
        if stderr.lines().last() == Some("Error: etcdserver: permission denied") {
            return Ok("revoked".into());
        }
        bail!("reservation error: {stderr}");
    }
    match fs::read_to_string(run.dir.join("reservation.log"))?
        .lines()
        .next()
    {
        Some("SUCCESS") => Ok("reserved".into()),
        Some("FAILURE") => Ok("refused".into()),
        _ => bail!("unknown reservation reply"),
    }
}
fn get(store: &Cluster, key: &str) -> Result<String> {
    output(store.ctl("root").args(["get", key, "--print-value-only"]))
}
fn prior(store: &Cluster, role: &str, name: &str) -> Result<Option<String>> {
    let state = output(store.ctl(role).args([
        "get",
        &format!("nodes/{name}/state"),
        "--print-value-only",
    ]))?;
    if state.is_empty() {
        return Ok(None);
    }
    let token = state.strip_prefix("retired-").context("unretired node")?;
    ensure!(
        token.len() == 99 && token.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit()),
        "invalid prior state"
    );
    Ok(Some(token.to_owned()))
}

pub fn serve() -> Result<()> {
    let req: Request = serde_json::from_reader(std::io::stdin().take(16384))?;
    ensure!(
        req.nonce.len() == 32 && req.nonce.bytes().all(|b| b.is_ascii_hexdigit()),
        "bad request"
    );
    let tmp = std::env::temp_dir();
    supervisor::launcher_jail(&req.secret, &req.input, &req.evidence, &tmp)?;
    let run = Run {
        root: std::env::current_dir()?,
        dir: req.evidence.clone(),
        start: Instant::now(),
    };
    run.event(json!({"pid":std::process::id(),"authority_files_denied":true}))?;
    let private = private_dir().tempdir_in(&tmp)?;
    for file in [
        "controller.crt",
        "controller.key",
        "pc99.crt",
        "pc99.key",
        "armvirt.crt",
        "armvirt.key",
        "member.crt",
    ] {
        fs::copy(tmp.join(file), private.path().join(file))?;
    }
    let mut store = client_store(&req, private);
    let id = &req.nonce;
    let value = grant(&req, &certificate(store.private.path(), "controller")?);
    let mut guards = vec![
        format!(r#"value("{GRANT}") = "{value}""#),
        format!(r#"version("{OWNER}") = "0""#),
        format!(r#"version("nodes/cold-used/{id}") = "0""#),
    ];
    for ((name, rev), old) in [PC, ARM].into_iter().zip(req.revisions).zip(&req.retired) {
        let media = enrollment::media(&req.input, name)?;
        let cert = certificate(store.private.path(), name)?;
        let state = format!("nodes/{name}/state");
        if let Some(token) = old {
            ensure!(
                token
                    .strip_prefix(&format!("{cert}-1-"))
                    .is_some_and(|n| n.len() == 32 && n.bytes().all(|b| b.is_ascii_hexdigit())),
                "bad predecessor"
            );
            guards.push(format!(r#"value("{state}") = "retired-{token}""#));
            guards.push(format!(r#"value("nodes/seen/{token}") = "{name}""#));
        } else {
            guards.push(format!(r#"version("{state}") = "0""#));
        }
        guards.push(format!(
            r#"value("enrollment/{name}") = "v1-{name}-{cert}-{media}""#
        ));
        guards.push(format!(r#"mod("enrollment/{name}") = "{rev}""#));
    }
    let outcome = txn(
        &run,
        &store,
        &guards,
        &format!("put {OWNER} {id}\nput nodes/cold-used/{id} acquired"),
    )?;
    run.event(json!({"reservation":outcome,"nonce":id}))?;
    if outcome != "reserved" {
        return Ok(());
    }
    if req.cut {
        std::process::exit(86);
    }
    let mut boards = Vec::new();
    for (name, old) in [PC, ARM].into_iter().zip(req.retired) {
        let mut b = Board::start(
            &run,
            &store,
            &req.input,
            name,
            name,
            1,
            ArmBoot::Installed(false),
        )?;
        b.propose(&run, &mut store, old.as_deref(), true)?;
        b.probe(&run, &store)?;
        boards.push(b);
    }
    let persistent = std::env::var_os("AOS_INSTALLED_SERVICE").is_some();
    if persistent {
        service::serve(&run, &mut store, id, &mut boards)?;
    } else if std::env::var_os("AOS_TEST_ACTIVE_LOSS").is_some() {
        for b in &mut boards {
            b.probe(&run, &store)?;
        }
        File::create_new(run.dir.join("active"))?;
        sleep(Duration::from_secs(160));
        bail!("launcher loss was not injected");
    }
    for b in &mut boards {
        b.probe(&run, &store)?;
        b.quit()?;
        b.retire(&run, &mut store, true)?;
    }
    store.transition(
        &run,
        Some(id),
        Some("released"),
        true,
        &format!(r#"value("{OWNER}") = "{id}""#),
        &if persistent {
            format!("del {OWNER}\ndel {}", service::STATUS)
        } else {
            format!("del {OWNER}")
        },
    )?;
    run.event(json!({"released":id}))
}

fn attempt(
    run: &Run,
    store: &Cluster,
    req: &Request,
    role: &str,
    label: &str,
    expected: &str,
) -> Result<()> {
    launch_attempt(run, store, req, role, label, expected, false).map(|_| ())
}
enum Mode {
    Once,
    Loss,
    Service,
}

fn start_launcher(
    run: &Run,
    store: &Cluster,
    req: &Request,
    role: &str,
    label: &str,
    mode: Mode,
) -> Result<(Process, tempfile::TempDir, Request)> {
    let mut req = req.clone();
    req.evidence = run.dir.join(label);
    fs::create_dir(&req.evidence)?;
    let tmp = private_dir().tempdir()?;
    for name in [PC, ARM, role] {
        let alias = if name == role { "controller" } else { name };
        for ext in ["key", "crt"] {
            fs::copy(
                store.private.path().join(format!("{name}.{ext}")),
                tmp.path().join(format!("{alias}.{ext}")),
            )?;
        }
    }
    fs::copy(
        store.private.path().join("member.crt"),
        tmp.path().join("member.crt"),
    )?;
    let mut f = tempfile::tempfile()?;
    serde_json::to_writer(&mut f, &req)?;
    f.rewind()?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("PATH")?)
        .env("TMPDIR", tmp.path())
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .arg("qualification-cold-boot");
    match mode {
        Mode::Once => (),
        Mode::Loss => {
            cmd.env("AOS_TEST_ACTIVE_LOSS", "1");
        }
        Mode::Service => {
            cmd.env("AOS_INSTALLED_SERVICE", "1");
        }
    }
    let child = run.launch_input(&mut cmd, label, f.into(), true)?;
    Ok((child, tmp, req))
}

fn launch_attempt(
    run: &Run,
    store: &Cluster,
    req: &Request,
    role: &str,
    label: &str,
    expected: &str,
    active_loss: bool,
) -> Result<Option<loss::Fence>> {
    let (mut child, _tmp, req) = start_launcher(
        run,
        store,
        req,
        role,
        label,
        if active_loss { Mode::Loss } else { Mode::Once },
    )?;
    let pid = child.0.id();
    if active_loss {
        return loss::interrupt(run, store, &req, &mut child).map(Some);
    }
    let status = child.finish(150);
    if req.cut {
        ensure!(
            child.0.try_wait()?.and_then(|s| s.code()) == Some(86),
            "missed cut"
        );
    } else {
        status.with_context(|| format!("see {label}.stderr"))?;
    }
    let events = fs::read_to_string(req.evidence.join("events.jsonl"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ev = |key: &str| events.iter().find_map(|v| v["event"].get(key));
    ensure!(
        ev("authority_files_denied") == Some(&json!(true))
            && ev("pid") == Some(&json!(pid))
            && ev("reservation") == Some(&json!(expected)),
        "unexpected result in {label}"
    );
    if expected == "reserved" && !req.cut {
        ensure!(
            ev("released") == Some(&json!(req.nonce)) && get(store, OWNER)?.is_empty(),
            "owner not released"
        );
        for name in [PC, ARM] {
            let token = events
                .iter()
                .find(|v| v["event"]["node"] == name)
                .context("missing boot")?["event"]["instance"]
                .as_str()
                .context("missing incarnation")?;
            ensure!(
                get(store, &format!("nodes/{name}/state"))? == format!("retired-{token}")
                    && get(store, &format!("nodes/seen/{token}"))? == name,
                "missing durable retirement"
            );
        }
    } else {
        ensure!(
            ev("boot").is_none()
                && !req.evidence.join(PC).exists()
                && !req.evidence.join(ARM).exists(),
            "unexpected launch"
        );
    }
    run.event(json!({"reaped_launcher":pid,"attempt":label,"reservation":expected,"cut":req.cut,"nonce":req.nonce}))?;
    Ok(None)
}

fn revisions(store: &Cluster) -> Result<[u64; 2]> {
    let mut rev = [0; 2];
    for (slot, name) in rev.iter_mut().zip([PC, ARM]) {
        let v: Value = serde_json::from_str(&output(store.ctl("root").args([
            "get",
            &format!("enrollment/{name}"),
            "-w",
            "json",
        ]))?)?;
        *slot = v["kvs"][0]["mod_revision"]
            .as_u64()
            .context("missing enrollment revision")?;
    }
    Ok(rev)
}
fn stage(store: &Cluster, req: &mut Request, role: &str) -> Result<String> {
    req.nonce = output(command("openssl").args(["rand", "-hex", "16"]))?;
    let value = grant(req, &certificate(store.private.path(), role)?);
    ensure!(
        output(store.ctl("root").args(["put", "enrollment/staged", &value]))? == "OK",
        "stage grant"
    );
    Ok(value)
}
fn issue(store: &Cluster, req: &mut Request, role: &str, ttl: u32) -> Result<()> {
    let value = stage(store, req, role)?;
    let response = output(store.ctl("root").args(["lease", "grant", &ttl.to_string()]))?;
    let lease = response
        .split_whitespace()
        .nth(1)
        .context("missing lease")?;
    let mut f = tempfile::tempfile()?;
    write!(f,"value(\"enrollment/staged\") = \"{value}\"\n\nput {GRANT} {value} --lease={lease}\ndel enrollment/staged\n\nget enrollment/staged\n\n")?;
    f.rewind()?;
    ensure!(
        output(store.ctl("root").arg("txn").stdin(f))?
            .lines()
            .next()
            == Some("SUCCESS"),
        "grant superseded"
    );
    ensure!(get(store, GRANT)? == value, "missing leased grant");
    Ok(())
}

pub(in super::super::super) fn test(run: &Run) -> Result<Value> {
    ensure!(
        std::env::var_os("PC99_INSTALLED").is_some(),
        "installed PC disk required"
    );
    let (input, disks) = inputs(run, None)?;
    let disks = disks.context("installed disks required")?;
    let mut store = bootstrap(run, &[NEXT])?;
    enrollment::provision(run, &store, &input)?;
    let mut req = Request {
        endpoint: store.endpoints[0].clone(),
        input,
        secret: store.private.path().to_owned(),
        evidence: PathBuf::new(),
        nonce: "0".repeat(32),
        revisions: revisions(&store)?,
        retired: [None, None],
        cut: false,
    };
    let first = "controller";
    stage(&store, &mut req, first)?;
    attempt(run, &store, &req, first, "unpublished", "refused")?;
    ensure!(get(&store, GRANT)?.is_empty(), "partial grant published");
    issue(&store, &mut req, first, 120)?;
    attempt(run, &store, &req, first, "first", "reserved")?;
    attempt(run, &store, &req, first, "replay", "refused")?;
    enrollment::restart(run, &mut store)?;
    ensure!(revisions(&store)? == req.revisions, "lost enrollment");
    let status = store.status(run, "cold-id")?;
    for endpoint in &store.endpoints {
        let ids = |v: &Value| -> Result<[u64; 2]> {
            let row = v
                .as_array()
                .context("no members")?
                .iter()
                .find(|r| r["Endpoint"] == *endpoint)
                .context("missing member")?;
            let h = &row["Status"]["header"];
            Ok([
                h["cluster_id"].as_u64().context("cluster ID")?,
                h["member_id"].as_u64().context("member ID")?,
            ])
        };
        let before = ids(&store.initial_status)?;
        ensure!(
            before == ids(&status)? && !before.contains(&0),
            "voter identity changed"
        );
        run.event(json!({"preserved_identity":before,"endpoint":endpoint}))?;
    }
    req.retired = [prior(&store, first, PC)?, prior(&store, first, ARM)?];
    ensure!(
        req.retired.iter().all(Option::is_some),
        "missing prior retirement"
    );
    issue(&store, &mut req, first, 2)?;
    let wait = Instant::now();
    while !get(&store, GRANT)?.is_empty() {
        ensure!(
            wait.elapsed() < Duration::from_secs(10),
            "grant did not expire"
        );
        sleep(Duration::from_millis(150));
    }
    attempt(run, &store, &req, first, "expired", "refused")?;
    issue(&store, &mut req, first, 120)?;
    let old = req.clone();
    for i in [1, 2] {
        store.members[i].0.kill()?;
        store.members[i].0.wait()?;
    }
    attempt(run, &store, &req, first, "minority", "unconfirmed")?;
    for i in [1, 2] {
        store.members[i] = run.launch(&mut store.commands[i], &format!("return-{i}"))?;
    }
    store.status(run, "restored")?;
    ensure!(
        get(&store, OWNER)?.is_empty()
            && get(&store, &format!("nodes/cold-used/{}", req.nonce))?.is_empty(),
        "ambiguous minority commit"
    );
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    admin(&["user", "add", NEXT, "--no-password"])?;
    admin(&["user", "revoke-role", first, "controller"])?;
    admin(&["user", "grant-role", NEXT, "controller"])?;
    attempt(run, &store, &req, first, "retired-controller", "revoked")?;
    roles::deny(run, &store, NEXT, &["put", GRANT, "forced"])?;
    issue(&store, &mut req, NEXT, 180)?;
    attempt(run, &store, &old, NEXT, "stale-request", "refused")?;
    // Same bytes at a new revision must invalidate the outstanding grant.
    let key = "enrollment/armvirt";
    let approved = get(&store, key)?;
    admin(&["put", key, &get(&store, "enrollment/pc99")?])?;
    attempt(run, &store, &req, NEXT, "copied", "refused")?;
    admin(&["put", key, &approved])?;
    attempt(run, &store, &req, NEXT, "rewritten", "refused")?;
    req.revisions = revisions(&store)?;
    issue(&store, &mut req, NEXT, 180)?;
    let path = req.input.join("armvirt.bin");
    let original = fs::read(&path)?;
    let mut damaged = original.clone();
    damaged[0] ^= 1;
    fs::write(&path, damaged)?;
    attempt(run, &store, &req, NEXT, "stale-media", "refused")?;
    fs::write(&path, original)?;
    req.cut = true;
    attempt(run, &store, &req, NEXT, "interrupted", "reserved")?;
    let abandoned = req.nonce.clone();
    req.cut = false;
    issue(&store, &mut req, NEXT, 180)?;
    attempt(run, &store, &req, NEXT, "unfenced", "refused")?;
    ensure!(get(&store, OWNER)? == abandoned, "lost reservation");
    // attempt waited for this exact launcher and verified the pre-QEMU cut.
    store.transition_as(
        run,
        ("root", store.ctl("root")),
        Some(&abandoned),
        Some("fenced"),
        true,
        (
            &format!(r#"value("{OWNER}") = "{abandoned}""#),
            &format!("del {OWNER}\nput nodes/fenced/{abandoned} pre-boot"),
        ),
    )?;
    attempt(run, &store, &req, NEXT, "second", "reserved")?;
    loss::recover(run, &mut store, &mut req)?;
    disks.check(run)?;
    Ok(
        json!({"installed":true,"physical":false,"boots":18,"independent_pidfd_observer":true,"unsealed_owner_retained":true,"live_operator_loss":true,"active_launcher_loss":true,"voters":3,"controller_rotated":true,"operator_restart":true,"scope":"cold fencing operators under one Linux test harness"}),
    )
}

pub use loss::operator as fence_operator;

fn client_store(req: &Request, private: tempfile::TempDir) -> Cluster {
    client_at(&req.endpoint, &req.nonce, private)
}

fn client_at(endpoint: &str, nonce: &str, private: tempfile::TempDir) -> Cluster {
    Cluster {
        members: vec![],
        commands: vec![],
        initial_status: Value::Null,
        endpoints: vec![endpoint.to_owned()],
        peer_endpoints: vec![],
        index: 0,
        seq: 0,
        storage_required: false,
        discard_volume_commit: false,
        capacity: None,
        instance: nonce.to_owned(),
        spare: false,
        barrier: None,
        admission_socket: None,
        private,
    }
}

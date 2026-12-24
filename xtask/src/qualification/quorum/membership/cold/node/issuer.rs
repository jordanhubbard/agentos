//! Single trusted administrator. The durable intent and enrollment must
//! originate in one transaction. An acknowledgement is never a grant.
use super::*;
mod contention;
mod inflight;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    name: String,
    endpoint: String,
    media: PathBuf,
    evidence: PathBuf,
    // Only the original publisher may initiate a rotation.
    publish: Option<u64>,
}

fn has_role(store: &Cluster, user: &str, role: &str) -> Result<bool> {
    read_role(&mut store.ctl("root"), user, role)
}

fn read_role(cmd: &mut Command, user: &str, role: &str) -> Result<bool> {
    let row: Value = serde_json::from_str(&output(cmd.args(["user", "get", user, "-w", "json"]))?)?;
    ensure!(row["header"].is_object(), "missing identity response");
    match row.get("roles") {
        None => Ok(false),
        Some(v) if *v == json!([]) => Ok(false),
        Some(v) if *v == json!([role]) => Ok(true),
        _ => bail!("unexpected issuer role set"),
    }
}

fn revision(store: &Cluster, key: &str) -> Result<u64> {
    let row: Value =
        serde_json::from_str(&output(store.ctl("root").args(["get", key, "-w", "json"]))?)?;
    row["kvs"][0]["mod_revision"]
        .as_u64()
        .context("missing rotation revision")
}

fn cut(run: &Run, phase: &str, claim: &str) -> Result<()> {
    run.event(json!({"issuer_cut":phase,"claim":claim}))?;
    File::create_new(run.dir.join("cut"))?;
    sleep(Duration::from_secs(30));
    bail!("missed issuer fault")
}

pub fn serve() -> Result<()> {
    let input: Input = serde_json::from_reader(std::io::stdin().take(16384))?;
    let name = input.name.as_str();
    ensure!(matches!(name, PC | ARM), "invalid node");
    let successor = format!("{name}-next");
    let run = Run {
        root: std::env::current_dir()?,
        dir: input.evidence,
        start: Instant::now(),
    };
    let private = private_dir().tempdir()?;
    for file in [
        "member.crt".into(),
        "root.crt".into(),
        "root.key".into(),
        format!("{name}.crt"),
        format!("{successor}.crt"),
    ] {
        fs::copy(std::env::temp_dir().join(&file), private.path().join(file))?;
    }
    let mut store = client_at(&input.endpoint, name, private);
    let old = certificate(store.private.path(), name)?;
    let new = certificate(store.private.path(), &successor)?;
    let digest = enrollment::media(&input.media, name)?;
    let before = format!("v1-{name}-{old}-{digest}");
    let after = format!("v1-{name}-{new}-{digest}");
    let key = format!("enrollment/{name}");
    let intent = format!("rotation/{name}");
    let lock = format!("rotation-claims/{name}");
    let retired = get(&store, &state(name))?;
    let token = retired
        .strip_prefix("retired-")
        .context("no retired node")?;
    ensure!(
        old != new
            && token
                .strip_prefix(&format!("{old}-1-"))
                .is_some_and(valid_nonce),
        "wrong retirement"
    );
    let pending = format!("pending-{token}-{new}");
    let done = format!("done-{token}-{new}");
    let base = [
        equal(&state(name), &retired),
        equal(&format!("nodes/fenced/{token}"), "reaped"),
        format!("version(\"{}\") = \"0\"", reply(name)),
        format!("version(\"{}\") = \"0\"", control(name)),
    ]
    .join("\n");
    let root = |s: &Cluster| s.ctl("root");
    ensure!(
        !has_role(&store, name, name)?,
        "lost principal still authorized"
    );
    if let Some(prior) = input.publish {
        ensure!(!has_role(&store, &successor, name)?, "premature role");
        let guards = format!(
            "{base}\n{}\nmod(\"{key}\") = \"{prior}\"\nversion(\"{intent}\") = \"0\"\nversion(\"{lock}\") = \"0\"",
            equal(&key, &before)
        );
        store.transition_as(
            &run,
            ("root", root(&store)),
            Some(&old),
            Some(&new),
            true,
            (
                &guards,
                &format!("put {key} {after}\nput {intent} {pending}"),
            ),
        )?;
    }
    let record = get(&store, &intent)?;
    if input.publish.is_none() && record.is_empty() {
        return run.event(json!({"refused":"missing","node":name}));
    }
    if record != pending {
        ensure!(
            input.publish.is_none() && record == done,
            "unknown rotation intent"
        );
        return run.event(json!({"refused":"consumed","node":name}));
    }
    let rev = revision(&store, &intent)?;
    if revision(&store, &key)? != rev {
        return run.event(json!({"refused":"unpaired","node":name}));
    }
    let guards = format!(
        "{base}\n{}\n{}\nmod(\"{key}\") = \"{rev}\"\nmod(\"{intent}\") = \"{rev}\"",
        equal(&key, &after),
        equal(&intent, &pending)
    );
    let nonce = output(command("openssl").args(["rand", "-hex", "16"]))?;
    ensure!(valid_nonce(&nonce), "bad claim nonce");
    let claim = format!("{rev}-{nonce}");
    // A lease timeout cannot fence a delayed administrative RPC.
    // Only the holder can finish, or the guardian at a known safe cut.
    contention::barrier(&run, "ready", "begin")?;
    match txn_as(
        &run,
        &store,
        "root",
        &lock,
        &[guards.clone(), format!("version(\"{lock}\") = \"0\"")],
        &format!("put {lock} {claim}"),
    )?
    .as_str()
    {
        "reserved" => (),
        "refused" => return run.event(json!({"refused":"claim","node":name})),
        _ => bail!("issuer claim unconfirmed"),
    }
    run.event(json!({"claimed":claim,"node":name}))?;
    contention::barrier(&run, "held", "finish")?;
    let guards = format!("{guards}\n{}", equal(&lock, &claim));
    store.transition_as(
        &run,
        ("root", root(&store)),
        Some("claimed"),
        Some("checked"),
        true,
        (&guards, &format!("get {key}")),
    )?;
    if input.publish.is_some() && name == ARM && !inflight::enabled() {
        return cut(&run, "before-grant", &claim);
    }
    let already = has_role(&store, &successor, name)?;
    if input.publish.is_some() && name == ARM && inflight::enabled() {
        ensure!(!already, "unexpected existing grant");
        return inflight::issue(&run, &store, &claim);
    }
    if !already {
        run.event(json!({"grant_attempt":name,"claim":claim}))?;
        output(
            store
                .ctl("root")
                .args(["user", "grant-role", &successor, name]),
        )?;
    }
    if input.publish.is_some() {
        return cut(&run, "after-grant", &claim);
    }
    ensure!(
        !has_role(&store, name, name)? && has_role(&store, &successor, name)?,
        "role readback failed"
    );
    store.transition_as(
        &run,
        ("root", root(&store)),
        Some("checked"),
        Some("done"),
        true,
        (&guards, &format!("put {intent} {done}\ndel {lock}")),
    )?;
    run.event(json!({"reconciled":name,"grant_already_present":already,"revision":rev}))
}

fn spawn(
    run: &Run,
    store: &Cluster,
    init: &Init,
    phase: &str,
    publish: Option<u64>,
    tmp: &Path,
) -> Result<(Process, PathBuf)> {
    let name = &init.node;
    let label = format!("issuer-{name}-{phase}");
    let evidence = run.dir.join(&label);
    fs::create_dir(&evidence)?;
    for file in [
        "member.crt".into(),
        "root.crt".into(),
        "root.key".into(),
        format!("{name}.crt"),
        format!("{name}-next.crt"),
    ] {
        fs::copy(init.secret.join(&file), tmp.join(file))?;
    }
    let mut input = tempfile::tempfile()?;
    serde_json::to_writer(
        &mut input,
        &Input {
            name: name.clone(),
            endpoint: if publish.is_some() && name == ARM && inflight::enabled() {
                store.endpoints[inflight::leader(run, store, "before-grant")?].clone()
            } else {
                store.endpoints[0].clone()
            },
            media: init.media.clone(),
            evidence: evidence.clone(),
            publish,
        },
    )?;
    input.rewind()?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("PATH")?)
        .env("TMPDIR", tmp)
        .arg("qualification-rotation-issuer");
    if publish.is_some() && name == ARM && inflight::enabled() {
        cmd.env("AOS_TEST_GRANT_LOSS", "1");
    }
    if matches!(phase, "race-a" | "race-b") {
        cmd.env("AOS_TEST_ISSUER_RACE", "1");
    }
    Ok((
        run.launch_input(&mut cmd, &label, input.into(), true)?,
        evidence,
    ))
}

fn reconcile(run: &Run, store: &Cluster, init: &Init, phase: &str) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let (mut child, dir) = spawn(run, store, init, phase, None, tmp.path())?;
    child.finish(50)?;
    let log = fs::read_to_string(dir.join("events.jsonl"))?;
    let last: Value = serde_json::from_str(log.lines().last().context("no issuer decision")?)?;
    let event = &last["event"];
    run.event(json!({"issuer":child.0.id(),"phase":phase,"decision":event}))?;
    Ok(event.clone())
}

pub(super) fn exercise(run: &Run, store: &mut Cluster, init: &Init) -> Result<()> {
    use std::os::unix::process::ExitStatusExt;
    let name = &init.node;
    let successor = format!("{name}-next");
    let intent = format!("rotation/{name}");
    let token = prior(store, "controller", name)?.context("missing retired identity")?;
    let orphan = format!("pending-{token}-{}", certificate(&init.secret, &successor)?);
    for reason in ["missing", "unpaired"] {
        if reason == "unpaired" {
            // Fault injection on the disposable quorum. This record has
            // the correct contents but no matching enrollment transaction.
            store.transition_as(
                run,
                ("root", store.ctl("root")),
                None,
                Some("orphan"),
                true,
                (
                    &format!("version(\"{intent}\") = \"0\""),
                    &format!("put {intent} {orphan}"),
                ),
            )?;
        }
        let result = reconcile(run, store, init, reason)?;
        ensure!(
            result["refused"] == reason && !has_role(store, &successor, name)?,
            "invalid intent authorized a grant"
        );
    }
    store.transition_as(
        run,
        ("root", store.ctl("root")),
        Some("orphan"),
        None,
        true,
        (&equal(&intent, &orphan), &format!("del {intent}")),
    )?;
    for principal in [name, successor.as_str(), "controller"] {
        roles::deny(run, store, principal, &["put", &intent, &orphan])?;
        roles::deny(
            run,
            store,
            principal,
            &["del", &format!("rotation-claims/{name}")],
        )?;
    }
    let tmp = private_dir().tempdir()?;
    let (mut original, dir) = spawn(run, store, init, "first", Some(init.revision), tmp.path())?;
    let deadline = Instant::now() + Duration::from_secs(50);
    while !dir.join("cut").try_exists()? {
        ensure!(
            original.0.try_wait()?.is_none() && Instant::now() < deadline,
            "issuer failed before {name} cut"
        );
        sleep(Duration::from_millis(25));
    }
    let held = contention::verify_hold(run, store, init, &dir, "paused")?;
    let interrupted = name == ARM && inflight::enabled();
    if interrupted {
        inflight::interrupt(run, store, &dir, &mut original)?;
    } else {
        original.0.kill()?;
        ensure!(
            original.0.wait()?.signal() == Some(libc::SIGKILL),
            "missed issuer death"
        );
    }
    tmp.close()?;
    let granted = has_role(store, &successor, name)?;
    ensure!(
        (interrupted || granted == (name == PC)) && !has_role(store, name, name)?,
        "unexpected role at cut"
    );
    run.event(json!({"issuer_killed":original.0.id(),"node":name,"granted":granted}))?;
    enrollment::restart_as(run, store, &format!("issuer-{name}"), "controller")?;
    if interrupted {
        inflight::readback(run, store, granted)?;
    }
    ensure!(
        contention::verify_hold(run, store, init, &dir, "restarted")? == held,
        "claim changed across restart"
    );
    contention::recover(run, store, init, &held, granted)?;
    ensure!(
        reconcile(run, store, init, "replay")?["refused"] == "consumed",
        "reused rotation"
    );
    Ok(())
}

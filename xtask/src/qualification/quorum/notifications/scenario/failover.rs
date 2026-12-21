//! Two local processes. Only the trusted parent may advance leadership.
use super::*;

const OWNER: &str = "leadership/owner";

pub(in super::super) fn await_owner(config: &Config, epoch: u64) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(45) {
        match output(
            config
                .ctl()
                .args(["get", OWNER, "--consistency=l", "--print-value-only"]),
        ) {
            Ok(value) if value == epoch.to_string() => return Ok(()),
            Ok(value) if epoch == 2 && value == "1" => {
                fs::write(config.ready.with_extension("waiting"), value)?
            }
            Ok(_) => bail!("unexpected leadership epoch"),
            Err(_) => fs::write(config.ready.with_extension("unavailable"), "no read")?,
        }
        sleep(Duration::from_millis(150));
    }
    bail!("no confirmed leadership")
}

fn wait_for(condition: impl Fn() -> bool) -> Result<()> {
    let start = Instant::now();
    while !condition() {
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "fault barrier timeout"
        );
        sleep(Duration::from_millis(25));
    }
    Ok(())
}

fn promote(lab: &Lab, old: &mut Process) -> Result<bool> {
    ensure!(
        old.0
            .try_wait()?
            .is_some_and(|s| s.signal() == Some(libc::SIGKILL)),
        "missing process fence"
    );
    let mut input = tempfile::tempfile()?;
    input.write_all(
        br#"value("leadership/owner") = "1"
value("notify/head") = "2-0"
value("notify/audit/2-0") = "admin-after-1-1"
version("leadership/audit/2") = "0"

put leadership/owner 2
put leadership/audit/2 alternate-after-2-0

get leadership/owner

"#,
    )?;
    input.rewind()?;
    match output(lab.store.ctl("root").arg("txn").stdin(input))?
        .lines()
        .next()
    {
        Some("SUCCESS") => Ok(true),
        Some("FAILURE") => Ok(false),
        _ => bail!("unknown promotion result"),
    }
}

pub(in super::super::super::super) fn test(run: &Run) -> Result<Value> {
    let lab = Lab::bootstrap(run, &["root", "controller", "alternate"])?;
    let root = |args: &[&str]| output(lab.store.ctl("root").args(args));
    root(&["role", "add", "candidate"])?;
    root(&["role", "grant-permission", "candidate", "read", OWNER])?;
    for name in ["controller", "alternate"] {
        root(&["user", "grant-role", name, "candidate"])?;
    }
    root(&["put", OWNER, "1"])?;
    let alternate = roles::client_files(&lab.store, "alternate")?;
    for file in SUBJECTS
        .map(|n| format!("{n}.crt"))
        .into_iter()
        .chain(["server.key".into(), "server.crt".into()])
    {
        fs::copy(lab.keys.path().join(&file), alternate.path().join(file))?;
    }
    let config = |keys: &Path, epoch| Config {
        keys: keys.to_owned(),
        endpoint: lab.store.endpoints[0].clone(),
        ready: keys.join("address"),
        epoch: Some(epoch),
        interrupt: (epoch == 1).then_some(head(2, 0)),
    };
    let active = config(lab.keys.path(), 1);
    let next = config(alternate.path(), 2);
    let (mut first, addr) =
        Lab::ready(run, "active", &active, Lab::launch(run, "active", &active)?)?;
    let mut second = Lab::launch(run, "standby", &next)?;
    wait_for(|| next.ready.with_extension("waiting").exists())?;
    let (mut reader, session) = lab.open(addr, 1, 0, 0, Value::Null)?;
    lab.push(addr, 1, 1, "queued")?;
    delivered(&mut reader, 1, 1)?;
    let mut admin = lab.connect(addr, "admin")?;
    send(&mut admin, &Request::Rotate { generation: 1 })?;
    let status = format!("/proc/{}/status", first.0.id());
    wait_for(|| fs::read_to_string(&status).is_ok_and(|s| s.contains("State:\tT (stopped)")))?;
    let cut = lab.verify_audit(2, 0, "admin-after-1-1")?;
    ensure!(promote(&lab, &mut first).is_err(), "unfenced promotion");
    run.event(json!({"stopped_after_commit":cut,"standby_pid":second.0.id()}))?;
    for member in &lab.store.members[1..] {
        ensure!(
            unsafe { libc::kill(member.0.id() as i32, libc::SIGSTOP) } == 0,
            "pause"
        );
    }
    let outage = wait_for(|| next.ready.with_extension("unavailable").exists());
    for member in &lab.store.members[1..] {
        ensure!(
            unsafe { libc::kill(member.0.id() as i32, libc::SIGCONT) } == 0,
            "resume"
        );
    }
    outage?;
    ensure!(
        second.0.try_wait()?.is_none() && !next.ready.exists(),
        "unsafe standby"
    );
    first.0.kill()?;
    stopped(&mut first, Some(libc::SIGKILL))?;
    closed(&mut admin)?;
    closed(&mut reader)?;
    run.event(json!({"minority_unbound":true,"reaped":first.0.id(),"rotation_reply_lost":true}))?;
    root(&["user", "revoke-role", "controller", "broker"])?;
    let denied = lab
        .store
        .ctl("controller")
        .args(["put", "notify/stale", "bad"])
        .output()?;
    ensure!(
        !denied.status.success()
            && String::from_utf8_lossy(&denied.stderr).contains("permission denied"),
        "old write authority"
    );
    root(&["user", "grant-role", "alternate", "broker"])?;
    ensure!(
        promote(&lab, &mut first)? && !promote(&lab, &mut first)?,
        "promotion replay"
    );
    let (mut second, new) = Lab::ready(run, "standby", &next, second)?;
    // Isolate the epoch comparison by using valid credentials and the current head.
    let mut stale = Broker {
        config: config(alternate.path(), 1),
        head: head(2, 0),
        subscriber: None,
    };
    let err = stale
        .commit(head(2, 1), "delayed")
        .err()
        .context("old epoch wrote")?;
    ensure!(
        err.to_string() == "broker lost ownership",
        "wrong failure {err}"
    );
    lab.denied(new, "admin", Request::Rotate { generation: 1 })?;
    lab.denied(new, "writer1", publish(1, 2))?;
    lab.denied(new, "reader1", subscribe(1, 1))?;
    lab.push(new, 2, 1, "offline")?;
    let (mut resumed, _) = lab.open(new, 2, 0, 1, json!([1, 1]))?;
    lab.push(new, 2, 2, "queued")?;
    lab.denied(
        new,
        "reader2",
        Request::Ack {
            head: head(2, 2),
            session,
        },
    )?;
    delivered(&mut resumed, 2, 2)?;
    let mut revisions = vec![cut];
    for s in 1..=2 {
        revisions.push(lab.verify_audit(
            2,
            s,
            &format!("writer2-{:x}", Sha256::digest(format!("sample-2-{s}"))),
        )?);
    }
    ensure!(
        revisions.windows(2).all(|w| w[0] < w[1]) && next.head()? == head(2, 2),
        "audit order"
    );
    second.0.kill()?;
    stopped(&mut second, Some(libc::SIGKILL))?;
    Ok(
        json!({"scope":"local broker replacement","epochs":[1,2],"cut_and_events":revisions,
        "minority_unbound":true,"lost_rotation_reply":true,"gap":[1,1],"last":head(2,2),
        "denied":["unfenced promotion","old principal","promotion replay","old epoch","rotation replay","old writer","old reader","stale session"]}),
    )
}

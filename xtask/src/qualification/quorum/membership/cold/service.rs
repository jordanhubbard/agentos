//! One pair stays under its confined launcher across monitoring sessions.
//! The private quorum transports requests. It never transports QMP commands.
use super::*;
use std::os::unix::process::ExitStatusExt;

const MONITOR: &str = "installed-monitor";
const SUCCESSOR: &str = "replacement-monitor";
const REQUEST: &str = "enrollment/health";
const DRAIN: &str = "enrollment/drain";
pub(super) const STATUS: &str = "nodes/health";
const MAX_PROBES: u32 = 128;

fn challenge(owner: &str, seq: u32) -> String {
    format!("v1-{owner}-{seq}")
}
fn state(owner: &str, seq: u32, pair: &[String; 2]) -> String {
    format!("{}-{}-{}", challenge(owner, seq), pair[0], pair[1])
}

fn read(store: &Cluster, key: &str) -> Result<String> {
    let response = store
        .ctl("controller")
        .args(["get", key, "--print-value-only"])
        .output()?;
    ensure!(response.status.success(), "service read failed");
    // Remove only etcdctl's delimiter. Trimming a malformed challenge
    // would cause repeated probes followed by failed exact comparisons.
    let value = String::from_utf8(response.stdout)?;
    Ok(value.strip_suffix('\n').unwrap_or(&value).to_owned())
}

pub(super) fn serve(
    run: &Run,
    store: &mut Cluster,
    owner: &str,
    boards: &mut [Board],
) -> Result<()> {
    let pair = [boards[0].incarnation.clone(), boards[1].incarnation.clone()];
    let guards = [
        format!("value(\"{OWNER}\") = \"{owner}\""),
        format!("value(\"nodes/{PC}/state\") = \"{}\"", pair[0]),
        format!("value(\"nodes/{ARM}/state\") = \"{}\"", pair[1]),
    ]
    .join("\n");
    let mut seq = 0;
    let mut receipt = state(owner, seq, &pair);
    store.transition(
        run,
        Some(owner),
        Some("ready"),
        true,
        &guards,
        &format!("put {STATUS} {receipt}"),
    )?;
    run.event(json!({"service_ready":owner,"pair":pair}))?;
    let deadline = Instant::now() + Duration::from_secs(240);
    let mut rejected = 0;
    let mut previous = String::new();
    while Instant::now() < deadline {
        sleep(Duration::from_millis(250));
        // Read outage never authorizes a mutation. A failed mutation or
        // deadline leaves ownership in place for the normal fence path.
        let Ok(drain) = read(store, DRAIN) else {
            continue;
        };
        let stop = drain == receipt;
        let (key, value) = if stop {
            (DRAIN, drain)
        } else {
            let Ok(request) = read(store, REQUEST) else {
                continue;
            };
            if request.is_empty() || request == previous {
                continue;
            }
            previous = request.clone();
            if seq >= MAX_PROBES || request != challenge(owner, seq + 1) {
                if rejected < 16 {
                    rejected += 1;
                    run.event(json!({"rejected":rejected,"sequence":seq}))?;
                }
                continue;
            }
            (REQUEST, request)
        };
        for board in boards.iter_mut() {
            board.probe(run, store)?;
        }
        let next = if stop {
            format!("draining-{receipt}")
        } else {
            state(owner, seq + 1, &pair)
        };
        // Only locally reconstructed, exact values reach the txn grammar.
        let checks = vec![
            guards.clone(),
            format!("value(\"{STATUS}\") = \"{receipt}\""),
            format!("value(\"{key}\") = \"{value}\""),
        ];
        let action = Run {
            root: run.root.clone(),
            dir: run.dir.join(format!("check-{seq}-{stop}")),
            start: Instant::now(),
        };
        fs::create_dir_all(&action.dir)?;
        match txn(&action, store, &checks, &format!("put {STATUS} {next}"))?.as_str() {
            "reserved" => {}
            "refused" => {
                previous.clear();
                continue;
            }
            _ => bail!("service decision unconfirmed"),
        }
        receipt = next;
        if stop {
            return run.event(json!({"draining":owner,"sequence":seq}));
        }
        seq += 1;
        run.event(json!({"health":seq,"owner":owner,"pair":pair}))?;
    }
    bail!("service deadline without drain")
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Client {
    endpoint: String,
    secret: PathBuf,
    owner: String,
    seq: u32,
}

pub fn monitor() -> Result<()> {
    let c: Client = serde_json::from_reader(std::io::stdin().take(4096))?;
    ensure!(
        c.owner.len() == 32
            && c.owner.bytes().all(|b| b.is_ascii_hexdigit())
            && (1..=MAX_PROBES).contains(&c.seq),
        "bad challenge"
    );
    let dir = std::env::temp_dir();
    supervisor::launcher_jail(
        &c.secret,
        &dir.join("keys"),
        &dir.join("work"),
        &dir.join("work"),
    )?;
    let mut ctl = client(&c.endpoint, &dir.join("keys"), MONITOR);
    ensure!(
        output(ctl.args(["put", REQUEST, &challenge(&c.owner, c.seq)]))? == "OK",
        "probe submission failed"
    );
    // Fault injection after a real write, before any readback.
    File::create_new(dir.join("work/issued"))?;
    sleep(Duration::from_secs(30));
    bail!("missed monitoring client fault")
}

fn interrupt_client(run: &Run, store: &Cluster, req: &Request) -> Result<()> {
    let dir = private_dir().tempdir()?;
    fs::create_dir(dir.path().join("keys"))?;
    fs::create_dir(dir.path().join("work"))?;
    for file in [
        "member.crt".to_owned(),
        format!("{MONITOR}.crt"),
        format!("{MONITOR}.key"),
    ] {
        fs::copy(req.secret.join(&file), dir.path().join("keys").join(file))?;
    }
    let mut f = tempfile::tempfile()?;
    serde_json::to_writer(
        &mut f,
        &Client {
            endpoint: store.endpoints[0].clone(),
            secret: req.secret.clone(),
            owner: req.nonce.clone(),
            seq: 1,
        },
    )?;
    f.rewind()?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("PATH")?)
        .env("TMPDIR", dir.path())
        .arg("qualification-monitor");
    let mut child = run.launch_input(&mut cmd, "monitor", f.into(), true)?;
    let deadline = Instant::now() + Duration::from_secs(20);
    while !dir.path().join("work/issued").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "monitor failed before issuance"
        );
        sleep(Duration::from_millis(20));
    }
    child.0.kill()?;
    ensure!(
        child.0.wait()?.signal() == Some(libc::SIGKILL),
        "missed client kill"
    );
    run.event(json!({"monitor_killed":child.0.id(),"after_issue":1}))
}

fn authorize(run: &Run, store: &Cluster) -> Result<()> {
    let admin = |a: &[&str]| output(store.ctl("root").args(a));
    admin(&["role", "add", MONITOR])?;
    admin(&["user", "add", MONITOR, "--no-password"])?;
    admin(&["role", "grant-permission", MONITOR, "write", REQUEST])?;
    admin(&["role", "grant-permission", MONITOR, "read", STATUS])?;
    admin(&["user", "grant-role", MONITOR, MONITOR])?;
    for key in [DRAIN, STATUS, OWNER, GRANT] {
        roles::deny(run, store, MONITOR, &["put", key, "forced"])?;
    }
    for role in [PC, ARM, "controller"] {
        for key in [REQUEST, DRAIN] {
            roles::deny(run, store, role, &["put", key, "forced"])?;
        }
    }
    Ok(())
}

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read(dir.join("events.jsonl"))?
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
        .map(|line| Ok(serde_json::from_slice::<Value>(line)?["event"].clone()))
        .collect()
}
fn wait(child: &mut Process, secs: u64, mut ready: impl FnMut() -> Result<bool>) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !ready()? {
        ensure!(
            child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "service failed or timed out"
        );
        sleep(Duration::from_millis(100));
    }
    ensure!(child.0.try_wait()?.is_none(), "service exited");
    Ok(())
}

pub(in super::super::super::super) fn test(run: &Run) -> Result<Value> {
    let (input, disks) = inputs(run, None)?;
    let disks = disks.context("installed pair required")?;
    let mut store = bootstrap(run, &[MONITOR, SUCCESSOR])?;
    enrollment::provision(run, &store, &input)?;
    authorize(run, &store)?;
    let mut req = Request {
        endpoint: store.endpoints[0].clone(),
        input,
        secret: store.private.path().to_owned(),
        evidence: PathBuf::new(),
        nonce: String::new(),
        revisions: revisions(&store)?,
        retired: [None, None],
        cut: false,
    };
    issue(&store, &mut req, "controller", 180)?;
    let (mut child, _tmp, live) =
        start_launcher(run, &store, &req, "controller", "service", Mode::Service)?;
    let owner = &req.nonce;
    let receipt = |s: &Cluster| output(s.ctl(MONITOR).args(["get", STATUS, "--print-value-only"]));
    wait(&mut child, 150, || Ok(!receipt(&store)?.is_empty()))?;
    let pair = [
        get(&store, &format!("nodes/{PC}/state"))?,
        get(&store, &format!("nodes/{ARM}/state"))?,
    ];
    ensure!(
        get(&store, OWNER)? == *owner && receipt(&store)? == state(owner, 0, &pair),
        "unexpected initial pair"
    );
    attempt(run, &store, &req, "controller", "duplicate", "refused")?;
    interrupt_client(run, &store, &req)?;
    wait(&mut child, 20, || {
        Ok(receipt(&store)? == state(owner, 1, &pair))
    })?;
    run.event(json!({"recovered_receipt":1,"launcher":child.0.id(),"pair":pair}))?;
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    admin(&["user", "add", SUCCESSOR, "--no-password"])?;
    roles::deny(run, &store, SUCCESSOR, &["get", STATUS])?;
    admin(&["user", "revoke-role", MONITOR, MONITOR])?;
    admin(&["user", "grant-role", SUCCESSOR, MONITOR])?;
    enrollment::restart(run, &mut store)?;
    roles::deny(run, &store, MONITOR, &["get", STATUS])?;
    roles::deny(
        run,
        &store,
        MONITOR,
        &["put", REQUEST, &challenge(owner, 2)],
    )?;
    roles::deny(run, &store, SUCCESSOR, &["put", DRAIN, "forced"])?;
    let receipt =
        |s: &Cluster| output(s.ctl(SUCCESSOR).args(["get", STATUS, "--print-value-only"]));
    ensure!(
        receipt(&store)? == state(owner, 1, &pair) && get(&store, OWNER)? == *owner,
        "lost service state"
    );
    let submit = |body: &str| -> Result<()> {
        ensure!(
            output(store.ctl(SUCCESSOR).args(["put", REQUEST, body]))? == "OK",
            "monitor write failed"
        );
        Ok(())
    };
    for (i, bad) in [
        "malformed\"\nput nodes/cold-owner forced".to_owned(),
        challenge("stale", 2),
        challenge(owner, 1),
        challenge(owner, 3),
        format!(" {} ", challenge(owner, 2)),
    ]
    .iter()
    .enumerate()
    {
        submit(bad)?;
        wait(&mut child, 15, || {
            Ok(events(&live.evidence)?
                .iter()
                .any(|e| e["rejected"] == i + 1))
        })?;
        ensure!(
            receipt(&store)? == state(owner, 1, &pair) && get(&store, OWNER)? == *owner,
            "invalid request changed state"
        );
    }
    submit(&challenge(owner, 2))?;
    let last = state(owner, 2, &pair);
    wait(&mut child, 20, || Ok(receipt(&store)? == last))?;
    ensure!(
        output(store.ctl("root").args(["put", DRAIN, &last]))? == "OK",
        "drain failed"
    );
    child.finish(45)?;
    let rows = events(&live.evidence)?;
    let probes: Vec<_> = rows.iter().filter_map(|e| e["health"].as_u64()).collect();
    ensure!(
        probes == [1, 2]
            && rows.iter().filter(|e| e["boot"].is_string()).count() == 2
            && rows.last().is_some_and(|r| r["released"] == *owner)
            && get(&store, OWNER)?.is_empty()
            && receipt(&store)?.is_empty(),
        "incomplete service lifecycle"
    );
    for (name, token) in [PC, ARM].into_iter().zip(&pair) {
        ensure!(
            prior(&store, "controller", name)?.as_ref() == Some(token)
                && rows
                    .iter()
                    .filter(|e| e["running"] == name && e["member"] == *token)
                    .count()
                    == 5,
            "wrong probes or retirement"
        );
    }
    disks.check(run)?;
    Ok(
        json!({"installed":true,"physical":false,"owner":owner,"pair":pair,"probes":probes,
            "refused":5,"monitor_rotated":true,"voters_restarted":3,"launcher":child.0.id(),"drained":true}),
    )
}

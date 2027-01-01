// SPDX-License-Identifier: BSD-2-Clause
//! One-use starts for cooperating pool coordinators. All voters, clients
//! and job certificates are disposable. No operator endpoints are read.
use super::*;
mod ssh;
mod worker_race;

const JOB: &str = "8fc20638453b146b0dd7a4bbec285eb56c59070cdcba04a22d6f000000000001";
const FIRST: &str = "11111111111111111111111111111111";
const NEXT: &str = "22222222222222222222222222222222";
const LOST: &str = "33333333333333333333333333333333";
const STALE: &str = "44444444444444444444444444444444";

fn transfer_job(src: &Path, dst: &Path, flag: Option<&str>) -> Result<String> {
    use sha2::{Digest, Sha256};
    let confirm = flag.is_some();
    use std::{io::Write, os::unix::fs::MetadataExt, process::Stdio};
    let devices = [
        fs::metadata(src)?.dev(),
        fs::metadata(dst.parent().unwrap())?.dev(),
    ];
    ensure!(devices[0] != devices[1]);
    let tool = std::env::var("CM5_CHECKPOINT_TOOL")?;

    let out = Command::new(&tool)
        .args(flag)
        .args(["export", JOB])
        .arg(src)
        .output()?;
    ensure!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let pin = format!("{:x}", Sha256::digest(&out.stdout));
    ensure!(String::from_utf8(out.stderr)?.trim() == pin);
    let transport = match std::env::var("CM5_SSH_TRANSFER") {
        Err(std::env::VarError::NotPresent) => None,
        Ok(value) if value == "1" => Some(ssh::Receiver::new(&tool, dst, flag, &pin)?),
        _ => anyhow::bail!("invalid CM5_SSH_TRANSFER"),
    };
    let import = |data: &[u8], option: Option<&str>| -> Result<std::process::Output> {
        if let Some(receiver) = &transport {
            return receiver.send(data, option);
        }
        let mut child = Command::new(&tool)
            .args(option)
            .args(["import", JOB, &pin])
            .arg(dst)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let sent = child.stdin.take().unwrap().write_all(data);
        let result = child.wait_with_output()?;
        sent?;
        Ok(result)
    };
    let wrong = import(
        &out.stdout,
        if flag == Some("--v4") {
            None
        } else {
            Some("--v4")
        },
    )?;
    ensure!(
        wrong.status.code() == Some(1)
            && String::from_utf8(wrong.stderr)?.contains("invalid header")
            && !dst.try_exists()?
    );
    let cut = import(&out.stdout[..out.stdout.len() / 2], flag)?;
    ensure!(
        cut.status.code() == Some(1)
            && String::from_utf8(cut.stderr)?.contains("invalid stream length")
            && !dst.try_exists()?
    );
    let mut damaged = out.stdout.clone();
    *damaged.last_mut().context("empty export")? ^= 1;
    let changed = import(&damaged, flag)?;
    ensure!(
        changed.status.code() == Some(1)
            && String::from_utf8(changed.stderr)?.contains("digest mismatch")
            && !dst.try_exists()?
    );
    let ok = import(&out.stdout, flag)?;
    ensure!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    let again = import(&out.stdout, flag)?;
    ensure!(
        again.status.code() == Some(1) && String::from_utf8(again.stderr)?.contains("os error 17")
    );
    ensure!(fs::read_dir(dst.parent().unwrap())?.count() == 1);
    println!(
        "{}",
        json!({"devices":devices,"bytes":out.stdout.len(),"sha256":pin,"tamper_rejected":true,"truncated_rejected":true,"overwrite_rejected":true,"wrong_profile_rejected":true,"v4":confirm, "profile":flag})
    );
    Ok(pin)
}

fn grant() -> String {
    format!("cm5/{JOB}/grant")
}
fn started(epoch: &str) -> String {
    format!("cm5/{JOB}/start/{epoch}")
}

fn setup_workers(store: &Cluster, workers: &[String]) -> Result<()> {
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    for role in ["root", "alpha", "beta", "observer"] {
        admin(&["user", "add", role, "--no-password"])?;
        if role != "root" {
            admin(&["role", "add", role])?;
            admin(&["role", "grant-permission", role, "read", &grant()])?;
            let epochs: &[&str] = match role {
                "alpha" => &[FIRST],
                "beta" => &[FIRST, NEXT, LOST],
                _ => &[],
            };
            for epoch in epochs {
                admin(&[
                    "role",
                    "grant-permission",
                    role,
                    "readwrite",
                    &started(epoch),
                ])?;
            }
        }
        admin(&["user", "grant-role", role, role])?;
    }
    for (i, id) in workers.iter().enumerate() {
        let role = format!("worker-{i}");
        let base = format!("cm5/worker/{id}");
        admin(&["user", "add", &role, "--no-password"])?;
        admin(&["role", "add", &role])?;
        admin(&[
            "role",
            "grant-permission",
            &role,
            "read",
            &format!("{base}/grant"),
        ])?;
        for epoch in [FIRST, NEXT, LOST] {
            admin(&[
                "role",
                "grant-permission",
                &role,
                "readwrite",
                &format!("{base}/start/{epoch}"),
            ])?;
        }
        admin(&["user", "grant-role", &role, &role])?;
    }
    admin(&["auth", "enable"])?;
    Ok(())
}

fn profile(store: &Cluster, role: &str, epoch: &str, voter: usize) -> Result<tempfile::TempDir> {
    scoped_profile(store, role, epoch, voter, JOB)
}

fn scoped_profile(
    store: &Cluster,
    role: &str,
    epoch: &str,
    voter: usize,
    subject: &str,
) -> Result<tempfile::TempDir> {
    let dir = private_dir().tempdir()?;
    for (from, to) in [
        ("member.crt".to_owned(), "member.crt"),
        (format!("{role}.crt"), "client.crt"),
        (format!("{role}.key"), "client.key"),
    ] {
        fs::copy(store.private.path().join(from), dir.path().join(to))?;
    }
    std::os::unix::fs::symlink(
        fs::canonicalize(std::env::var("CM5_TEST_CTL")?)?,
        dir.path().join("etcdctl"),
    )?;
    let addr = store.endpoints[voter]
        .strip_prefix("https://")
        .context("mTLS endpoint")?;
    fs::write(
        dir.path().join("grant"),
        format!("{subject} {epoch} {addr}\n"),
    )?;
    Ok(dir)
}

fn node(role: &str, port: u16, sync: bool) -> Result<Command> {
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let mut cmd = command("./pool-net");
    cmd.env("VK_DRIVER_FILES", std::env::var("VK_DRIVER_FILES")?)
        .env("LP_NUM_THREADS", "1")
        .env("OMP_DYNAMIC", "FALSE")
        .env_remove("CM5_CRL_SYNC")
        .env("CM5_CRL", keys.join("current.der"))
        .args([
            if port == 0 { "coordinator" } else { "worker" },
            "127.0.0.1",
            &port.to_string(),
        ])
        .arg(keys.join(role))
        .args(["software", "affine.spv"]);
    if sync {
        cmd.env("CM5_CRL_SYNC", "1");
        if port == 0 {
            cmd.env("CM5_CRL", keys.join("fresh.der"));
        } else {
            cmd.env("CM5_CRL_STATE", keys.join(format!("policy-{role}")));
        }
    }
    Ok(cmd)
}

fn contender(
    run: &Run,
    name: &str,
    keys: &Path,
    job: &Path,
    state: &Path,
    resume: bool,
    sync: bool,
) -> Result<Process> {
    run.launch(
        node("coordinator", 0, sync)?
            .env("CM5_PERMIT_DIR", keys)
            .env("CM5_CHECKPOINT", job)
            .env("CM5_CRL_STATE", state)
            .env("CM5_CHECKPOINT_JOB", if resume { JOB } else { "new" }),
        name,
    )
}

fn log(run: &Run, name: &str) -> Result<String> {
    Ok(fs::read_to_string(run.dir.join(format!("{name}.log")))?)
}
fn rejected(run: &Run, name: &str, mut child: Process) -> Result<()> {
    ensure!(
        child.finish_status(12)?.code() == Some(2),
        "{name}: unexpected exit"
    );
    let text = log(run, name)?;
    ensure!(
        text.contains("checkpoint rejected unconfirmed quorum start")
            && !text.contains("\"port\"")
            && !text.contains("started_epoch"),
        "{name}: {text}"
    );
    Ok(())
}

fn exercise(
    run: &Run,
    name: &str,
    epoch: &str,
    mut owner: Process,
    permits: &[tempfile::TempDir],
) -> Result<()> {
    let sync = !permits.is_empty();
    ensure!(!sync || permits.len() == 6);
    let start = Instant::now();
    let port = loop {
        let text = log(run, name)?;
        if let Some(port) = text
            .lines()
            .find_map(|l| serde_json::from_str::<Value>(l).ok()?.get("port")?.as_u64())
        {
            ensure!(text.contains(&format!("\"started_epoch\":\"{epoch}\"")));
            break u16::try_from(port)?;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(10) && owner.0.try_wait()?.is_none(),
            "{name}: {text}"
        );
        sleep(Duration::from_millis(10));
    };
    let mut workers = Vec::new();
    for i in 0..6 {
        let mut cmd = node(&format!("worker-{i}"), port, sync)?;
        if let Some(p) = permits.get(i) {
            cmd.env("CM5_WORKER_PERMIT_DIR", p.path());
        }
        workers.push(run.launch(cmd.arg(i.to_string()), &format!("{name}-{i}"))?);
    }
    owner.finish(60)?;
    for mut worker in workers {
        worker.finish(10)?;
    }
    let text = log(run, name)?;
    ensure!(
        text.contains(&format!("\"checkpoint_job\":\"{JOB}\""))
            && text.matches("\"verified\":true").count() == 9
    );
    ensure!(text.matches("\"pending\":0").count() == if epoch == FIRST { 0 } else { 9 });
    if sync {
        let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
        let expected = if epoch == FIRST { 17 } else { 18 };
        ensure!(text.matches("CM5_POLICY ready ").count() == 9);
        for i in 0..6 {
            let worker = log(run, &format!("{name}-{i}"))?;
            ensure!(
                worker.lines().nth(1)
                    == Some(format!("{{\"started_epoch\":\"{epoch}\"}}").as_str())
            );
            ensure!(
                worker.lines().next()
                    == Some(format!("CM5_STATE restored local 17 received {expected}").as_str())
            );
            ensure!(worker.matches("CM5_POLICY applied ").count() == 9);
            for map in 1..=9 {
                ensure!(
                    worker
                        .lines()
                        .any(|s| s == format!("CM5_POLICY applied {map} 18 {i}"))
                        && text
                            .lines()
                            .any(|s| s == format!("CM5_POLICY ready {map} 18 6"))
                );
            }
            let state = keys.join(format!("policy-worker-{i}"));
            ensure!(!state.join("policy.pending").try_exists()?);
            for (file, list) in [("local.der", "current.der"), ("received.der", "fresh.der")] {
                ensure!(
                    fs::read(state.join(file))? == fs::read(keys.join(list))?,
                    "worker {i} changed {file}"
                );
            }
        }
        println!(
            "{}",
            json!({"phase":"worker-policies","name":name,"restored":expected,"received":18,"workers":6,"acknowledgements":54})
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-quorum"]
fn single_start() -> Result<()> {
    race(false)?;
    race(true)
}

fn worker_grants(store: &Cluster, ids: &[String], epoch: &str) -> Result<Vec<tempfile::TempDir>> {
    issue_workers(store, ids, epoch, &[])
}

fn issue_workers(
    store: &Cluster,
    ids: &[String],
    epoch: &str,
    pins: &[String],
) -> Result<Vec<tempfile::TempDir>> {
    issue_profiles(store, ids, epoch, pins, None)
}

fn native_workers(
    store: &Cluster,
    ids: &[String],
    epoch: &str,
    pins: &[String],
) -> Result<Vec<tempfile::TempDir>> {
    ensure!(ids.len() == pins.len());
    issue_profiles(store, ids, epoch, pins, Some(JOB))
}

fn issue_profiles(
    store: &Cluster,
    ids: &[String],
    epoch: &str,
    pins: &[String],
    job: Option<&str>,
) -> Result<Vec<tempfile::TempDir>> {
    ensure!(pins.is_empty() || pins.len() == ids.len());
    ids.iter()
        .enumerate()
        .map(|(i, id)| issue_worker(store, i, id, epoch, pins.get(i).map(String::as_str), job))
        .collect()
}

fn issue_worker(
    store: &Cluster,
    i: usize,
    id: &str,
    epoch: &str,
    pin: Option<&str>,
    job: Option<&str>,
) -> Result<tempfile::TempDir> {
    let grant = match (pin, job) {
        (Some(pin), Some(job)) => format!("worker-v3-{epoch}-{pin}-{job}"),
        (Some(pin), None) => format!("worker-v2-{epoch}-{pin}"),
        (None, None) => format!("worker-{epoch}"),
        _ => bail!("native grant requires coordinator"),
    };
    put_worker_grant(store, i, id, epoch, &grant)
}

fn put_worker_grant(
    store: &Cluster,
    i: usize,
    id: &str,
    epoch: &str,
    grant: &str,
) -> Result<tempfile::TempDir> {
    let p = scoped_profile(store, &format!("worker-{i}"), epoch, 0, id)?;
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &format!("cm5/worker/{id}/grant"), grant])
        )? == "OK"
    );
    Ok(p)
}

fn worker_starts(store: &Cluster, ids: &[String], epoch: &str) -> Result<Vec<String>> {
    ids.iter()
        .map(|id| {
            output(store.ctl("root").args([
                "get",
                &format!("cm5/worker/{id}/start/{epoch}"),
                "--print-value-only",
            ]))
        })
        .collect()
}

// Only stop the verified direct child of our test worker. Pin it across
// inspection and signalling so PID reuse cannot redirect the fault.
fn stop_client(worker: &Process) -> Result<()> {
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    let parent = worker.0.id();
    let children = format!("/proc/{parent}/task/{parent}/children");
    let exe = fs::canonicalize(std::env::var("CM5_TEST_CTL")?)?;
    let start = Instant::now();
    loop {
        ensure!(start.elapsed() < Duration::from_secs(3), "no etcdctl child");
        if let Ok(pid) = fs::read_to_string(&children)?.trim().parse::<i32>() {
            let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
            ensure!(raw >= 0);
            let fd = unsafe { OwnedFd::from_raw_fd(raw as i32) };
            if fs::read_link(format!("/proc/{pid}/exe")).ok().as_ref() == Some(&exe)
                && fs::read_to_string(&children)?.trim() == pid.to_string()
            {
                ensure!(
                    unsafe {
                        libc::syscall(
                            libc::SYS_pidfd_send_signal,
                            fd.as_raw_fd(),
                            libc::SIGSTOP,
                            0usize,
                            0,
                        )
                    } == 0
                );
                while start.elapsed() < Duration::from_secs(3) {
                    if fs::read_to_string(format!("/proc/{pid}/status"))?
                        .lines()
                        .any(|s| s.starts_with("State:\tT"))
                    {
                        println!("worker quorum client stopped");
                        return Ok(());
                    }
                    sleep(Duration::from_millis(5));
                }
                bail!("client did not stop");
            }
        }
        sleep(Duration::from_millis(5));
    }
}

fn worker_denied(run: &Run, name: &str, p: Option<&tempfile::TempDir>, reason: &str) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    listener.set_nonblocking(true)?;
    let mut cmd = node("worker-0", listener.local_addr()?.port(), true)?;
    if let Some(p) = p {
        cmd.env("CM5_WORKER_PERMIT_DIR", p.path());
    }
    let mut child = run.launch(cmd.arg("0"), name)?;
    if name == "worker-stopped" {
        stop_client(&child)?;
    }
    let status = child.finish_status(12)?;
    let text = log(run, name)?;
    ensure!(
        status.code() == Some(2)
            && text.contains(reason)
            && text.contains("worker start already consumed") == (name == "worker-replay")
            && !text.contains("started_epoch")
            && listener
                .accept()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
        "{name}: {text}"
    );
    Ok(())
}

fn race(sync: bool) -> Result<()> {
    let mut ids = Vec::new();
    let mut principals = vec!["root", "controller", "alpha", "beta", "observer"];
    let roles: Vec<_> = (0..6).map(|i| format!("worker-{i}")).collect();
    if sync {
        let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
        for i in 0..6 {
            let state = keys.join(format!("policy-worker-{i}"));
            fs::create_dir(&state)?;
            let der = command("openssl")
                .args(["x509", "-outform", "DER", "-in"])
                .arg(keys.join(&roles[i]).join("cert.pem"))
                .output()?;
            ensure!(der.status.success() && !der.stdout.is_empty());
            use sha2::Digest;
            let id = format!("{:x}", sha2::Sha256::digest(&der.stdout));
            use std::os::unix::fs::PermissionsExt;
            let marker = state.join("worker.quorum.v1");
            fs::write(&marker, format!("{id}\n"))?;
            fs::set_permissions(marker, fs::Permissions::from_mode(0o600))?;
            ids.push(id);
            principals.push(roles[i].as_str());
            for file in ["local.der", "received.der"] {
                fs::write(state.join(file), fs::read(keys.join("current.der"))?)?;
            }
        }
    }
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let dir = private_dir().tempdir_in(&root)?.keep();
    println!("evidence {}", dir.display());
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    if sync {
        // A coordinator environment must never be inherited silently by
        // a worker. Require the role check, not a later connection error.
        for key in ["CM5_CHECKPOINT", "CM5_CHECKPOINT_JOB", "CM5_PERMIT_DIR"] {
            let mut worker =
                run.launch(node("worker-0", 1, true)?.env(key, "invalid").arg("0"), key)?;
            ensure!(worker.finish_status(10)?.code() == Some(2));
            let output = log(&run, key)?;
            ensure!(
                output.starts_with("pool stopped at !getenv(\"CM5_CHECKPOINT\")")
                    && !output.contains("CM5_STATE"),
                "worker accepted {key}: {output}"
            );
        }
    }
    let mut store = Cluster::bootstrap(&run, "cm5-permit", false, &principals)?;
    setup_workers(&store, &ids)?;
    let permits = worker_grants(&store, &ids, FIRST)?;
    if sync {
        worker_denied(&run, "worker-omitted", None, "absent(state, marker)")?;
        let marker =
            PathBuf::from(std::env::var("CM5_KEYS")?).join("policy-worker-0/worker.quorum.v1");
        fs::write(&marker, format!("{}\n", ids[1]))?;
        worker_denied(
            &run,
            "worker-wrong-marker",
            Some(&permits[0]),
            "!memcmp(row, id, 64)",
        )?;
        fs::write(&marker, format!("{}\n", ids[0]))?;
        // Exercise enrollment failures before the real legacy start.
        // Never leave a v2 marker beside v1 in an operational directory.
        let bound = marker.with_file_name("worker.quorum.v2");
        let row = format!("{}\n{}\n", ids[0], ids[1]);
        fs::write(&bound, &row)?;
        fs::set_permissions(&bound, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        worker_denied(
            &run,
            "worker-dual",
            Some(&permits[0]),
            "absent(state, marker)",
        )?;
        fs::remove_file(&marker)?;
        worker_denied(&run, "worker-no-permit", None, "absent(state, bound)")?;
        worker_denied(
            &run,
            "worker-v2-legacy",
            Some(&permits[0]),
            "worker rejected unconfirmed quorum start",
        )?;
        fs::write(&bound, &row[..129])?;
        worker_denied(
            &run,
            "worker-short-pin",
            Some(&permits[0]),
            "private_record(fd",
        )?;
        fs::write(&bound, format!("{}\nz{}\n", ids[0], &ids[1][1..]))?;
        worker_denied(
            &run,
            "worker-invalid-pin",
            Some(&permits[0]),
            "strspn(coordinator",
        )?;
        fs::remove_file(&bound)?;
        fs::write(&marker, format!("{}\n", ids[0]))?;
        fs::set_permissions(&marker, std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        let future = scoped_profile(&store, "worker-0", NEXT, 0, &ids[0])?;
        // A worker cannot opt into the coordinator's policy selector.
        let selector = scoped_profile(&store, "worker-0", FIRST, 0, &ids[0])?;
        let grant_file = selector.path().join("grant");
        let line = fs::read_to_string(&grant_file)?;
        fs::write(
            &grant_file,
            format!(
                "{} crl\n",
                line.strip_suffix('\n').context("worker permit")?
            ),
        )?;
        worker_denied(
            &run,
            "worker-crl-selector",
            Some(&selector),
            "checkpoint rejected revision &&",
        )?;
        fs::write(
            &grant_file,
            format!(
                "{} lists\n",
                line.strip_suffix('\n').context("worker permit")?
            ),
        )?;
        worker_denied(
            &run,
            "worker-unscoped-lists",
            Some(&selector),
            "checkpoint rejected permit.worker_job &&",
        )?;
        worker_denied(
            &run,
            "worker-future",
            Some(&future),
            "worker rejected unconfirmed quorum start",
        )?;
        ensure!(worker_starts(&store, &ids, FIRST)?
            .iter()
            .all(String::is_empty));
        worker_denied(
            &run,
            "worker-substituted",
            Some(&permits[1]),
            "!strcmp(permit.job, id)",
        )?;
        roles::deny(
            &run,
            &store,
            "worker-0",
            &["put", &format!("cm5/worker/{}/grant", ids[0]), "forged"],
        )?;
        roles::deny(
            &run,
            &store,
            "worker-0",
            &[
                "put",
                &format!("cm5/worker/{}/start/{FIRST}", ids[1]),
                "forged",
            ],
        )?;
    }
    let issue = |epoch: &str, mode: &str| -> Result<()> {
        ensure!(
            output(
                store
                    .ctl("root")
                    .args(["put", &grant(), &format!("{mode}-{epoch}")])
            )? == "OK"
        );
        Ok(())
    };
    let read = |epoch: &str| {
        output(
            store
                .ctl("root")
                .args(["get", &started(epoch), "--print-value-only"]),
        )
    };
    let alpha = profile(&store, "alpha", FIRST, 0)?;
    let beta = profile(&store, "beta", FIRST, 1)?;
    let observer = profile(&store, "observer", FIRST, 2)?;
    let next = profile(&store, "beta", NEXT, 1)?;
    let lost = profile(&store, "beta", LOST, 0)?;
    let a = private_dir().tempdir()?;
    let b = private_dir().tempdir()?;
    let sa = private_dir().tempdir()?;
    let sb = private_dir().tempdir()?;
    let fresh = |name: &str, profile: &tempfile::TempDir| {
        contender(&run, name, profile.path(), a.path(), sa.path(), false, sync)
    };
    issue(FIRST, "new")?;
    roles::deny(&run, &store, "alpha", &["put", &grant(), "forged"])?;
    rejected(&run, "observer", fresh("observer", &observer)?)?;
    ensure!(log(&run, "observer")?.contains("permission denied"));
    ensure!(read(FIRST)?.is_empty());
    let left = fresh("left", &alpha)?;
    let right = contender(&run, "right", beta.path(), b.path(), sb.path(), false, sync)?;
    let start = Instant::now();
    let (job, state, winner) = loop {
        if log(&run, "left")?.contains("\"port\"") {
            rejected(&run, "right", right)?;
            exercise(&run, "left", FIRST, left, &permits)?;
            break (a, sa, "left");
        }
        if log(&run, "right")?.contains("\"port\"") {
            rejected(&run, "left", left)?;
            exercise(&run, "right", FIRST, right, &permits)?;
            break (b, sb, "right");
        }
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "both contenders failed"
        );
        sleep(Duration::from_millis(10));
    };
    let mut omitted = run.launch(
        node("coordinator", 0, sync)?
            .env_remove("CM5_PERMIT_DIR")
            .env("CM5_CHECKPOINT", job.path())
            .env("CM5_CRL_STATE", state.path())
            .env("CM5_CHECKPOINT_JOB", JOB),
        "omitted",
    )?;
    ensure!(omitted.finish_status(10)?.code() == Some(2));
    let denial = log(&run, "omitted")?;
    ensure!(denial.contains("absent(dir, formats[i])") && !denial.contains("\"port\""));
    let nonce = read(FIRST)?;
    ensure!(nonce.len() == 32);
    let resume = |name: &str, p: &tempfile::TempDir| {
        contender(&run, name, p.path(), job.path(), state.path(), true, sync)
    };
    rejected(&run, "wrong-mode", resume("wrong-mode", &beta)?)?;
    rejected(&run, "future", resume("future", &next)?)?;
    ensure!(read(NEXT)?.is_empty());
    // All original processes have exited and been reaped before regrant.
    let starts = worker_starts(&store, &ids, FIRST)?;
    if sync {
        worker_denied(
            &run,
            "worker-replay",
            Some(&permits[0]),
            "worker start already consumed",
        )?;
    }
    ensure!(starts.iter().all(|n| n.len() == 32));
    ensure!(worker_starts(&store, &ids, NEXT)?
        .iter()
        .all(String::is_empty));
    let renewed = worker_grants(&store, &ids, NEXT)?;
    issue(NEXT, "resume")?;
    if sync {
        let mut old = run.launch(
            node("coordinator", 0, true)?
                .env(
                    "CM5_CRL",
                    PathBuf::from(std::env::var("CM5_KEYS")?).join("current.der"),
                )
                .env("CM5_PERMIT_DIR", next.path())
                .env("CM5_CHECKPOINT", job.path())
                .env("CM5_CRL_STATE", state.path())
                .env("CM5_CHECKPOINT_JOB", JOB),
            "rollback",
        )?;
        ensure!(old.finish_status(10)?.code() == Some(2));
        let text = log(&run, "rollback")?;
        ensure!(
            text.contains("current->number >= saved.number")
                && !text.contains("\"port\"")
                && !text.contains("started_epoch")
                && read(NEXT)?.is_empty(),
            "rollback consumed grant: {text}"
        );
    }
    // Even with the right list and credentials, changing protocol at
    // restart must fail before taking a one-use epoch or listening.
    let mut changed = node("coordinator", 0, !sync)?;
    changed
        .env(
            "CM5_CRL",
            PathBuf::from(std::env::var("CM5_KEYS")?).join(if sync {
                "fresh.der"
            } else {
                "current.der"
            }),
        )
        .env("CM5_PERMIT_DIR", next.path())
        .env("CM5_CHECKPOINT", job.path())
        .env("CM5_CRL_STATE", state.path())
        .env("CM5_CHECKPOINT_JOB", JOB);
    let mut wrong = run.launch(&mut changed, "changed-wire")?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = wrong.0.try_wait()? {
            ensure!(status.code() == Some(2));
            break;
        }
        ensure!(
            !log(&run, "changed-wire")?.contains("\"port\""),
            "changed protocol reached listen"
        );
        ensure!(Instant::now() < deadline, "protocol refusal timeout");
        sleep(Duration::from_millis(10));
    }
    let denial = log(&run, "changed-wire")?;
    ensure!(
        denial.contains("absent(dir, formats[i])")
            && !denial.contains("\"port\"")
            && !denial.contains("started_epoch")
            && read(NEXT)?.is_empty(),
        "changed wire consumed grant: {denial}"
    );
    // Renaming the roster must not bypass the checksum domain.
    let old_name = job.path().join(if sync {
        "members.quorum.v3"
    } else {
        "members.quorum.v2"
    });
    let new_name = job.path().join(if sync {
        "members.quorum.v2"
    } else {
        "members.quorum.v3"
    });
    ensure!(!new_name.try_exists()?);
    fs::rename(&old_name, &new_name)?;
    let mut renamed = run.launch(&mut changed, "renamed-wire")?;
    ensure!(renamed.finish_status(10)?.code() == Some(2));
    let text = log(&run, "renamed-wire")?;
    ensure!(
        text.contains("!memcmp(actual, stored")
            && !text.contains("\"port\"")
            && !text.contains("started_epoch")
            && read(NEXT)?.is_empty(),
        "renamed protocol consumed grant: {text}"
    );
    fs::rename(new_name, old_name)?;
    rejected(&run, "stale", resume("stale", &alpha)?)?;
    exercise(&run, "resume", NEXT, resume("resume", &next)?, &renewed)?;
    if sync {
        ensure!(worker_starts(&store, &ids, FIRST)? == starts);
        let next_starts = worker_starts(&store, &ids, NEXT)?;
        ensure!(next_starts
            .iter()
            .zip(&starts)
            .all(|(a, b)| a.len() == 32 && a != b));
        println!(
            "{}",
            json!({"phase":"worker-starts","workers":ids.len(),"epochs":2,"prior_records_unchanged":true})
        );
    }
    rejected(&run, "reuse", resume("reuse", &next)?)?;
    ensure!(read(FIRST)? == nonce && read(NEXT)?.len() == 32 && read(NEXT)? != nonce);
    issue(LOST, "resume")?;
    let unavailable = worker_grants(&store, &ids, LOST)?;
    for i in [1, 2] {
        store.members[i].0.kill()?;
        store.members[i].0.wait()?;
    }
    rejected(&run, "minority", resume("minority", &lost)?)?;
    if sync {
        worker_denied(
            &run,
            "worker-minority",
            Some(&unavailable[0]),
            "worker rejected unconfirmed quorum start",
        )?;
        let text = log(&run, "worker-minority")?;
        ensure!(
            ["timed out", "deadline exceeded", "no leader"]
                .iter()
                .any(|s| text.contains(s)),
            "{text}"
        );
        worker_denied(
            &run,
            "worker-stopped",
            Some(&unavailable[0]),
            "quorum client timed out and reaped",
        )?;
    }
    let failure = log(&run, "minority")?;
    ensure!(
        ["timed out", "deadline exceeded", "no leader"]
            .iter()
            .any(|s| failure.contains(s)),
        "{failure}"
    );
    println!(
        "{}",
        json!({"winner":winner,"verified_maps":9,"restored_maps":9,"minority_denied":true,"synchronized":sync})
    );
    Ok(())
}

fn leaf_id(keys: &Path, name: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    let der = command("openssl")
        .args(["x509", "-outform", "DER", "-in"])
        .arg(keys.join(name).join("cert.pem"))
        .output()?;
    ensure!(der.status.success() && !der.stdout.is_empty());
    Ok(format!("{:x}", Sha256::digest(der.stdout)))
}

fn native_store(
    run: &Run,
    keys: &Path,
    name: &str,
    confirm: bool,
) -> Result<(Cluster, Vec<String>, Vec<String>)> {
    use std::os::unix::fs::PermissionsExt;
    let server = leaf_id(keys, "coordinator")?;
    let roles: Vec<_> = (0..6).map(|i| format!("worker-{i}")).collect();
    let mut principals = vec!["root", "controller", "alpha", "beta", "observer"];
    let mut ids = Vec::new();
    for role in &roles {
        principals.push(role);
        let id = leaf_id(keys, role)?;
        ensure!(id != server && !ids.contains(&id));
        let state = keys.join(format!("policy-{role}"));
        fs::create_dir(&state)?;
        fs::set_permissions(&state, fs::Permissions::from_mode(0o700))?;
        for file in ["local.der", "received.der"] {
            fs::copy(keys.join("live.der"), state.join(file))?;
            fs::set_permissions(state.join(file), fs::Permissions::from_mode(0o600))?;
        }
        let marker = state.join(if confirm {
            "worker.quorum.v4"
        } else {
            "worker.quorum.v3"
        });
        fs::write(&marker, format!("{id}\n{server}\n{JOB}\n"))?;
        fs::set_permissions(marker, fs::Permissions::from_mode(0o600))?;
        ids.push(id);
    }
    let store = Cluster::bootstrap(run, name, false, &principals)?;
    setup_workers(&store, &ids)?;
    Ok((store, ids, vec![server; 6]))
}

#[test]
fn native_policy_recovery_replay() -> Result<()> {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec28/cm5-native-bind");
    for (phase, epoch, maps) in [
        ("single-cut", FIRST, 1),
        ("single-resume", NEXT, 6),
        ("cross-cut", FIRST, 1),
        ("cross-recut", NEXT, 6),
        ("cross-resume", LOST, 6),
    ] {
        let work = private_dir().tempdir()?;
        let path = work.path();
        ensure!(command("tar")
            .arg("-xzf")
            .arg(evidence.join(format!("{phase}.tar.gz")))
            .arg("-C")
            .arg(path)
            .arg("root.log")
            .args((0..6).map(|slot| format!("worker-{slot}.log")))
            .status()?
            .success());
        check_native_policy(path, epoch, maps)?;
        if phase == "cross-resume" {
            ensure!(check_native_policy(path, NEXT, maps).is_err());
            let mut idle = 0;
            for slot in 0..6 {
                let log = path.join(format!("worker-{slot}.log"));
                let text = fs::read_to_string(&log)?;
                if !text.lines().any(|line| line.starts_with("completed ")) {
                    idle += 1;
                    let ack = format!("CM5_POLICY applied 6 1 {slot}\n");
                    fs::write(&log, text.replace(&ack, ""))?;
                    ensure!(check_native_policy(path, epoch, maps).is_err());
                    fs::write(log, text)?;
                }
            }
            ensure!(idle == 5);
            check_native_policy(path, epoch, maps)?;
        }
    }
    Ok(())
}

#[test]
fn native_barrier_policy_replay() -> Result<()> {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec28/cm5-barrier");
    let mut keys = std::collections::BTreeSet::new();
    for (phase, epoch, maps) in [("cut", FIRST, 5), ("resume", NEXT, 6)] {
        let work = private_dir().tempdir()?;
        let path = work.path();
        ensure!(command("tar")
            .arg("-xzf")
            .arg(evidence.join(format!("{phase}.tar.gz")))
            .arg("-C")
            .arg(path)
            .arg("root.log")
            .args((0..6).map(|slot| format!("worker-{slot}.log")))
            .args((0..6).map(|slot| format!("public-{slot}.bin")))
            .status()?
            .success());
        check_native_policy(path, epoch, maps)?;
        ensure!(fs::read_to_string(path.join("root.log"))?
            .starts_with(&format!("{{\"started_epoch\":\"{epoch}\"}}\n")));
        for slot in 0..6 {
            let bytes = fs::read(path.join(format!("public-{slot}.bin")))?;
            ensure!(bytes.len() == 64 && bytes.chunks_exact(32).all(|k| keys.insert(k.to_vec())));
        }
        let file = path.join("worker-2.log");
        let original = fs::read_to_string(&file)?;
        if phase == "cut" {
            ensure!(fs::read_to_string(path.join("root.log"))?
                .ends_with("policy distribution denied map 6 missing slot 2\n"));
            let denial = "rejected result 2 5 192 96\n";
            ensure!(original.ends_with(denial));
            let ack = "CM5_POLICY applied 5 1 2\n";
            fs::write(
                &file,
                original
                    .replace(denial, "")
                    .replace(ack, &format!("{denial}{ack}")),
            )?;
            ensure!(check_native_policy(path, epoch, maps).is_err());
            fs::write(&file, format!("{original}CM5_POLICY applied 6 1 2\n"))?;
        } else {
            fs::write(&file, original.replace("CM5_POLICY applied 6 1 2\n", ""))?;
        }
        ensure!(check_native_policy(path, epoch, maps).is_err());
    }
    Ok(())
}

fn check_native_policy(path: &Path, epoch: &str, maps: usize) -> Result<()> {
    check_native_revisions(path, epoch, maps, 1, 1)
}

fn check_native_revisions(
    path: &Path,
    epoch: &str,
    maps: usize,
    prior: u8,
    distributed: u8,
) -> Result<()> {
    let coordinator = fs::read_to_string(path.join("root.log"))?;
    ensure!(coordinator
        .lines()
        .filter(|s| s.starts_with("CM5_POLICY"))
        .eq((1..=maps).map(|m| format!("CM5_POLICY ready {m} {distributed} 6"))));
    for slot in 0..6 {
        let text = fs::read_to_string(path.join(format!("worker-{slot}.log")))?;
        let mut lines = text.lines();
        ensure!(
            lines.next() == Some(format!("CM5_STATE restored local 1 received {prior}").as_str())
                && lines.next() == Some(format!("{{\"started_epoch\":\"{epoch}\"}}").as_str())
        );
        let mut current = 0;
        for line in lines {
            ensure!(!line.contains("started_epoch") && !line.starts_with("CM5_STATE"));
            if line.starts_with("CM5_POLICY") {
                current += 1;
                ensure!(line == format!("CM5_POLICY applied {current} {distributed} {slot}"));
            } else if line.starts_with("rejected result ") {
                ensure!(
                    current > 0 && line.starts_with(&format!("rejected result {slot} {current} ")),
                    "rejected tile outside current policy at slot {slot}"
                );
            } else if line.starts_with("completed ") {
                ensure!(
                    current > 0 && line.starts_with(&format!("completed {slot} {current} ")),
                    "tile outside current policy at slot {slot}"
                );
            }
        }
        ensure!(current == maps, "missing policy at slot {slot}");
    }
    Ok(())
}

// A launcher mistake must not select the unbound diagnostic protocol.
fn required_launch(run: &Run, keys: &Path, worker: &Path, coordinator: &Path) -> Result<()> {
    use std::os::unix::net::UnixListener;
    let job = private_dir().tempdir_in(&run.root)?;
    let policy = private_dir().tempdir_in(&run.root)?;
    let mut count = 0;
    for server in [false, true] {
        let role = if server { "coordinator" } else { "worker" };
        let mut fields = vec![
            ("CM5_CRL", keys.join("live.der")),
            ("CM5_CRL_SYNC", "1".into()),
        ];
        if server {
            fields.extend([
                ("CM5_PERMIT_DIR", coordinator.to_owned()),
                ("CM5_CHECKPOINT", job.path().to_owned()),
                ("CM5_CHECKPOINT_JOB", "new".into()),
                ("CM5_CRL_STATE", policy.path().to_owned()),
            ]);
        } else {
            fields.extend([
                ("CM5_WORKER_PERMIT_DIR", worker.to_owned()),
                ("CM5_CRL_STATE", keys.join("policy-worker-0")),
            ]);
        }
        for field in std::iter::once("all").chain(fields.iter().map(|v| v.0)) {
            for empty in [false, true] {
                let name = format!("required-{role}-{field}-{empty}");
                let socket = keys.join(&name);
                let listener = UnixListener::bind(&socket)?;
                listener.set_nonblocking(true)?;
                let mut cmd = command("./gateway");
                cmd.args([role, "127.0.0.1", "0"])
                    .arg(keys.join(if server { "coordinator" } else { "worker-0" }))
                    .args(["software", "-"])
                    .env("CM5_BOARD", &socket)
                    .stdin(std::process::Stdio::null());
                if !server {
                    cmd.arg("0");
                }
                for (key, value) in &fields {
                    if field == "all" || field == *key {
                        if empty {
                            cmd.env(key, "");
                        } else {
                            cmd.env_remove(key);
                        }
                    } else {
                        cmd.env(key, value);
                    }
                }
                let status = run.launch(&mut cmd, &name)?.finish_status(5)?;
                let text = log(run, &name)?;
                ensure!(
                    listener
                        .accept()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
                    "{name} contacted board: {text}"
                );
                ensure!(
                    status.code() == Some(2)
                        && text.trim() == "native quorum launch configuration required",
                    "{name}: {text}"
                );
                count += 1;
            }
        }
    }
    ensure!(count == 24);
    println!("{}", json!({"incomplete_launches_denied":count}));
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-native-limits"]
fn native_limits() -> Result<()> {
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let run = Run {
        dir: private_dir().tempdir_in(&root)?.keep(),
        root,
        start: Instant::now(),
    };
    let (store, ids, pins) = native_store(&run, &keys, "cm5-native-limits", false)?;
    let workers = native_workers(&store, &ids, FIRST, &pins)?;
    let permit = profile(&store, "alpha", FIRST, 0)?;
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &grant(), &format!("new-{FIRST}")])
        )? == "OK"
    );
    let trial = Run {
        root: run.root.join("limits"),
        dir: run.dir.clone(),
        start: run.start,
    };
    fs::create_dir(&trial.root)?;
    trial
        .launch(
            command("../run")
                .arg(&keys)
                .arg(std::env::var("CM5_TEST_BOARD")?)
                .arg("normal")
                .arg(permit.path())
                .args(workers.iter().map(|p| p.path()))
                .env("CM5_CRL", keys.join("live.der")),
            "limits",
        )?
        .finish(250)?;
    let result: Value = serde_json::from_str(&log(&run, "limits")?)?;
    ensure!(result == json!({"boards":6,"rejections":6,"native_executions":0,"passed":true}));
    let nonce = output(
        store
            .ctl("root")
            .args(["get", &started(FIRST), "--print-value-only"]),
    )?;
    ensure!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
    worker_race::start_records(&store, &ids)?;
    check_native_policy(&trial.root, FIRST, 1)?;
    let job = trial.root.join("job");
    ensure!(job.join("members.quorum.v3").is_file() && fs::read_dir(job)?.count() == 1);
    println!("{result}");
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-native-quorum"]
fn native_start() -> Result<()> {
    use std::os::unix::net::UnixListener;
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let board = PathBuf::from(std::env::var("CM5_TEST_BOARD")?);
    let run = Run {
        dir: private_dir().tempdir_in(&root)?.keep(),
        root,
        start: Instant::now(),
    };
    let (mut store, ids, pins) = native_store(&run, &keys, "cm5-native", false)?;
    let workers = native_workers(&store, &ids, FIRST, &pins)?;
    let alpha = profile(&store, "alpha", FIRST, 0)?;
    let beta = profile(&store, "beta", FIRST, 1)?;
    let observer = profile(&store, "observer", FIRST, 2)?;
    let lost = profile(&store, "beta", NEXT, 0)?;
    required_launch(&run, &keys, workers[0].path(), alpha.path())?;
    let launch = |name: &str, permit: &tempfile::TempDir| -> Result<Process> {
        let root = run.root.join(name);
        fs::create_dir(&root)?;
        let trial = Run {
            root,
            dir: run.dir.clone(),
            start: run.start,
        };
        trial.launch(
            command("../run")
                .arg(&keys)
                .arg(&board)
                .arg("normal")
                .arg(permit.path())
                .args(workers.iter().map(|p| p.path()))
                .env("CM5_CRL", keys.join("live.der")),
            name,
        )
    };
    let denied = |name: &str, status: std::process::ExitStatus| -> Result<String> {
        let path = run.root.join(name);
        let text = fs::read_to_string(path.join("root.log"))?;
        ensure!(
            status.code() == Some(2)
                && text.contains("rejected unconfirmed quorum start")
                && !text.contains("started_epoch")
                && !text.contains("\"port\""),
            "{name} {status} {text}"
        );
        for entry in fs::read_dir(&path)? {
            ensure!(
                matches!(
                    entry?.file_name().to_str(),
                    Some("root.log" | "job" | "policy")
                ),
                "unexpected activity in {name}"
            );
        }
        for dir in ["job", "policy"] {
            ensure!(fs::read_dir(path.join(dir))?.next().is_none());
        }
        Ok(text)
    };
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &grant(), &format!("new-{FIRST}")])
        )? == "OK"
    );
    let read = || {
        output(
            store
                .ctl("root")
                .args(["get", &started(FIRST), "--print-value-only"]),
        )
    };
    let refusal = denied(
        "observer",
        launch("observer", &observer)?.finish_status(20)?,
    )?;
    ensure!(refusal.contains("permission denied"), "{refusal}");
    ensure!(read()?.is_empty());
    ensure!(worker_starts(&store, &ids, FIRST)?
        .iter()
        .all(String::is_empty));
    let mut a = launch("alpha", &alpha)?;
    let mut b = launch("beta", &beta)?;
    let sa = a.finish_status(245)?;
    let sb = b.finish_status(245)?;
    ensure!(sa.success() != sb.success(), "alpha {sa} beta {sb}");
    let winner = if sa.success() {
        denied("beta", sb)?;
        "alpha"
    } else {
        denied("alpha", sa)?;
        "beta"
    };
    let nonce = read()?;
    ensure!(nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()));
    let path = run.root.join(winner);
    let text = fs::read_to_string(path.join("root.log"))?;
    ensure!(
        text.starts_with(&format!("{{\"started_epoch\":\"{FIRST}\"}}\n{{\"port\":"))
            && text.contains(&format!("{{\"checkpoint_job\":\"{JOB}\"}}"))
            && path.join("job/members.quorum.v3").is_file()
            && path.join("policy/crl.v2").is_file()
    );
    let job = path.join("job");
    ensure!(fs::read_dir(&job)?.count() == 145);
    for map in 1..=6 {
        for offset in (0..2303).step_by(96) {
            let tile = job.join(format!("map-{map}-offset-{offset}.tile"));
            let info = tile.symlink_metadata()?;
            ensure!(info.is_file() && info.len() > 0, "invalid tile {tile:?}");
        }
    }
    let result: Value = serde_json::from_str(&log(&run, winner)?)?;
    ensure!(
        result["passed"] == true
            && result["boards"] == 6
            && result["tiles"] == 144
            && result["native_executions"] == 144
    );
    let records = worker_race::start_records(&store, &ids)?;
    check_native_policy(&path, FIRST, 6)?;
    let probe = |kind: &str, slot: usize, permit: &tempfile::TempDir, port: u16| -> Result<()> {
        let name = format!("{kind}-{slot}");
        let socket = keys.join(&name);
        let listener = UnixListener::bind(&socket)?;
        listener.set_nonblocking(true)?;
        let mut replay = run.launch(
            command("./gateway")
                .args(["worker", "127.0.0.1", &port.to_string()])
                .arg(keys.join(format!("worker-{slot}")))
                .args(["software", "-", &slot.to_string()])
                .env("CM5_CRL", keys.join("live.der"))
                .env("CM5_CRL_SYNC", "1")
                .env("CM5_CRL_STATE", keys.join(format!("policy-worker-{slot}")))
                .env("CM5_WORKER_PERMIT_DIR", permit.path())
                .env("CM5_BOARD", &socket),
            &name,
        )?;
        let timeout = if kind == "no-policy" { 45 } else { 15 };
        ensure!(replay.finish_status(timeout)?.code() == Some(2));
        let denial = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        ensure!(
            listener
                .accept()
                .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
            "{name} contacted board before authorization: {denial}"
        );
        if kind == "stale" || kind == "foreign" {
            let epoch = if kind == "stale" { STALE } else { LOST };
            ensure!(
                denial.contains(&format!("\"started_epoch\":\"{epoch}\""))
                    && denial.contains("pool stopped at transfer(s, &welcome")
                    && !denial.contains("CM5_POLICY"),
                "{denial}"
            );
        } else if kind == "enrollment" {
            ensure!(
                denial.contains("worker rejected unconfirmed quorum start")
                    && !denial.contains("started_epoch"),
                "{denial}"
            );
        } else if kind == "no-policy" {
            ensure!(
                denial.contains(&format!("\"started_epoch\":\"{LOST}\""))
                    && denial.contains("lost request stream after map 0")
                    && !denial.contains("CM5_POLICY"),
                "{denial}"
            );
        } else if kind == "mismatch" {
            ensure!(
                denial.contains("worker rejected coordinator grant mismatch")
                    && denial.contains(&format!("\"started_epoch\":\"{NEXT}\"")),
                "{denial}"
            );
        } else {
            ensure!(
                denial.contains("worker start already consumed")
                    && !denial.contains("started_epoch"),
                "{denial}"
            );
        }
        Ok(())
    };
    for (slot, permit) in workers.iter().enumerate() {
        probe("replay", slot, permit, 1)?;
    }
    denied("reuse", launch("reuse", &alpha)?.finish_status(20)?)?;
    ensure!(worker_race::start_records(&store, &ids)? == records);
    println!(
        "{}",
        json!({"gateway_starts":6,"policy_acks":36,"spent_denials_before_board":6,"records_unchanged":true})
    );
    ensure!(read()? == nonce);
    // A second valid server under the same CA has the same DNS role.
    // The TLS failure must spend the new grant without opening the board.
    ensure!(leaf_id(&keys, "alternate")? != pins[0]);
    let fresh = native_workers(&store, &ids, NEXT, &pins)?;
    let peer = |name: &str, role: &str, path: &Path| -> Result<(Process, u16)> {
        let mut cmd = command("./gateway");
        cmd.args(["coordinator", "127.0.0.1", "0"])
            .arg(keys.join(role))
            .args(["software", "-"])
            .env("CM5_CRL", keys.join("live.der"))
            .env("CM5_CRL_SYNC", "1");
        {
            let job = run.root.join(format!("{name}-job"));
            let state = run.root.join(format!("{name}-state"));
            for dir in [&job, &state] {
                use std::os::unix::fs::DirBuilderExt;
                fs::DirBuilder::new().mode(0o700).create(dir)?;
            }
            cmd.env("CM5_PERMIT_DIR", path)
                .env("CM5_CHECKPOINT", job)
                .env("CM5_CHECKPOINT_JOB", "new")
                .env("CM5_CRL_STATE", state);
        }
        let mut other = run.launch(&mut cmd, name)?;
        let start = Instant::now();
        let port = loop {
            let text = log(&run, name)?;
            if let Some(port) = text
                .lines()
                .find_map(|l| serde_json::from_str::<Value>(l).ok()?.get("port")?.as_u64())
            {
                break u16::try_from(port)?;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(5) && other.0.try_wait()?.is_none(),
                "{text}"
            );
            sleep(Duration::from_millis(10));
        };
        Ok((other, port))
    };
    // Authorize the alternate coordinator separately. NEXT remains unused
    // by coordinators until the minority test.
    output(store.ctl("root").args([
        "role",
        "grant-permission",
        "beta",
        "readwrite",
        &started(STALE),
    ]))?;
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &grant(), &format!("new-{STALE}")])
        )? == "OK"
    );
    let alternate = profile(&store, "beta", STALE, 0)?;
    let (mut other, port) = peer("alternate", "alternate", alternate.path())?;
    for (slot, permit) in fresh.iter().enumerate() {
        probe("mismatch", slot, permit, port)?;
    }
    let spent = worker_race::epoch_records(&store, &ids, NEXT)?;
    for (slot, permit) in fresh.iter().enumerate() {
        probe("retry", slot, permit, port)?;
    }
    ensure!(worker_race::epoch_records(&store, &ids, NEXT)? == spent);
    ensure!(worker_race::start_records(&store, &ids)? == records);
    other.0.kill()?;
    other.0.wait()?;
    ensure!(
        log(&run, "alternate")?
            .lines()
            .filter(|s| *s == "reject authentication")
            .count()
            == 6
    );
    // A valid TLS welcome alone cannot authorize a board. With only
    // one worker the real coordinator expires before sending policy.
    output(store.ctl("root").args([
        "role",
        "grant-permission",
        "worker-0",
        "readwrite",
        &format!("cm5/worker/{}/start/{STALE}", ids[0]),
    ]))?;
    let stale = native_workers(&store, &ids[..1], STALE, &pins[..1])?;
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &grant(), &format!("new-{LOST}")])
        )? == "OK"
    );
    let partial_grant = profile(&store, "beta", LOST, 0)?;
    let (mut partial, port) = peer("partial", "coordinator", partial_grant.path())?;
    probe("stale", 0, &stale[0], port)?;
    worker_race::epoch_records(&store, &ids[..1], STALE)?;
    let foreign = "a".repeat(64);
    let wrong = issue_profiles(&store, &ids[..1], LOST, &pins[..1], Some(&foreign))?;
    probe("enrollment", 0, &wrong[0], port)?;
    ensure!(worker_starts(&store, &ids[..1], LOST)?[0].is_empty());
    let marker = keys.join("policy-worker-0/worker.quorum.v3");
    fs::write(&marker, format!("{}\n{}\n{foreign}\n", ids[0], pins[0]))?;
    probe("foreign", 0, &wrong[0], port)?;
    worker_race::epoch_records(&store, &ids[..1], LOST)?;
    let lone = issue_worker(&store, 1, &ids[1], LOST, Some(&pins[1]), Some(JOB))?;
    probe("no-policy", 1, &lone, port)?;
    ensure!(partial.finish_status(5)?.code() == Some(2));
    let text = log(&run, "partial")?;
    ensure!(
        text.contains("joined 1 after map 0")
            && text.matches("reject profile").count() == 2
            && !text.contains("joined 0")
            && text.contains("initial admission denied live=1")
            && !text.contains("CM5_POLICY"),
        "{text}"
    );
    worker_race::epoch_records(&store, &ids[..2], LOST)?;
    println!(
        "{}",
        json!({"pin_denials_before_board":6,"consumed_retry_denials":6,"welcome_without_board_contact":true,
               "wrong_epoch_denied":true,"wrong_job_denied":true,"enrollment_mismatch_unspent":true})
    );
    ensure!(
        output(
            store
                .ctl("root")
                .args(["put", &grant(), &format!("new-{NEXT}")])
        )? == "OK"
    );
    for i in [1, 2] {
        store.members[i].0.kill()?;
        store.members[i].0.wait()?;
    }
    let failure = denied("minority", launch("minority", &lost)?.finish_status(20)?)?;
    ensure!(
        ["timed out", "deadline exceeded", "no leader"]
            .iter()
            .any(|s| failure.contains(s)),
        "{failure}"
    );
    println!(
        "{}",
        json!({"winner":winner,"result":result,"observer_denied":true,"reuse_denied":true,"minority_denied":true})
    );
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-native-restart"]
fn native_restart() -> Result<()> {
    native_recovery(false, false)
}

#[test]
#[ignore = "requires make qualification-cm5-quorum-confirm-replay"]
fn native_confirm_replay() -> Result<()> {
    replay_confirmations(false, false)
}

#[test]
#[ignore = "requires make qualification-cm5-retire-replay"]
fn native_retire_replay() -> Result<()> {
    replay_confirmations(true, false)
}

#[test]
#[ignore = "requires make qualification-cm5-native-transfer-replay"]
fn native_transfer_replay() -> Result<()> {
    replay_transfers(false)
}

#[test]
#[ignore = "requires make qualification-cm5-native-lists-replay"]
fn native_lists_replay() -> Result<()> {
    replay_transfers(true)
}

fn verify_native_lists(dir: &Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    let images = fs::read_to_string(dir.join("images.sha256"))?;
    let pin = |file: &str| -> Result<&str> {
        let mut rows = images
            .lines()
            .filter_map(|line| line.split_once("  "))
            .filter_map(|(digest, name)| (name == file).then_some(digest));
        let value = rows.next().context("missing image")?;
        ensure!(
            rows.next().is_none()
                && value.len() == 64
                && value
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        Ok(value)
    };
    let worker = pin("gateway-pinned")?;
    let pins = fs::read_to_string(dir.join("pinned-workers"))?;
    ensure!(
        worker != pin("coordinator-cut")?
            && pins == format!("{worker}\n").repeat(6)
            && pin("pinned-workers")? == format!("{:x}", Sha256::digest(pins.as_bytes())),
        "wrong worker pins"
    );
    let job = (0..64)
        .step_by(2)
        .map(|i| u8::from_str_radix(&JOB[i..i + 2], 16))
        .collect::<Result<Vec<_>, _>>()?;
    for (n, file) in [(1u64, "live.der"), (2, "2.der"), (3, "3.der"), (4, "4.der")] {
        let verify = command("openssl")
            .current_dir(dir)
            .args([
                "crl",
                "-inform",
                "DER",
                "-in",
                file,
                "-noout",
                "-verify",
                "-CAfile",
                "ca.pem",
                "-crlnumber",
            ])
            .output()?;
        ensure!(
            verify.status.success()
                && verify.stderr == b"verify OK\n"
                && verify.stdout == format!("crlNumber=0x{n:02X}\n").as_bytes(),
            "invalid signed revision {n}"
        );
        if n >= 3 {
            let floor = fs::read(dir.join(format!("floor-{n}")))?;
            ensure!(
                floor.len() == 72
                    && floor[32..40] == n.to_le_bytes()
                    && floor[40..] == Sha256::digest(fs::read(dir.join(file))?)[..]
                    && floor[..32]
                        == Sha256::new()
                            .chain_update(b"crl.v2\0")
                            .chain_update(&job)
                            .chain_update(&floor[32..])
                            .finalize()[..],
                "invalid floor {n}"
            );
        }
    }
    let raw = fs::read_to_string(dir.join("quorum.log"))?;
    let refusals = raw
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|r| r.get("gateway_denied").is_some() || r.get("coordinator_denied").is_some())
        .collect::<Vec<_>>();
    let mut expected = Vec::new();
    for (label, prior) in [
        ("old-operator", "1 received 3"),
        ("old-delivery", "2 received 2"),
        ("no-lists", "2 received 3"),
        ("old-protocol", ""),
    ] {
        let text = fs::read_to_string(dir.join(format!("{label}.log")))?;
        let reason = if label == "no-lists" {
            "pinned list selector required"
        } else {
            "worker rejected unconfirmed quorum start"
        };
        ensure!(
            text == if prior.is_empty() {
                "pinned v4 launch required\n".to_owned()
            } else {
                format!("CM5_STATE restored local {prior}\n{reason}\n")
            }
        );
        expected.push(json!({"gateway_denied":label,"board_contact":false}));
    }
    for label in ["old-coordinator", "no-selector"] {
        let text = fs::read_to_string(dir.join(format!("{label}.log")))?;
        ensure!(
            text == if label == "no-selector" {
                "pinned list selector required\n"
            } else {
                "checkpoint rejected unconfirmed quorum start\n"
            }
        );
        expected.push(json!({"coordinator_denied":label,"epoch_unspent":true}));
    }
    ensure!(refusals == expected);
    Ok(())
}

fn replay_transfers(lists: bool) -> Result<()> {
    use sha2::{Digest, Sha256};
    let lab = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    for trial in ["cached", "parked"] {
        let dir = lab.join(trial);
        if lists {
            verify_native_lists(&dir)?;
        }
        let records = fs::read_to_string(dir.join("quorum.log"))?
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|v| v.get("devices").is_some())
            .collect::<Vec<_>>();
        ensure!(records.len() == 2);
        let out = Command::new(std::env::var("CM5_CHECKPOINT_TOOL")?)
            .args(["--native-v4", "export", JOB])
            .arg(dir.join("cut/job"))
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let pin = format!("{:x}", Sha256::digest(&out.stdout));
        for record in &records {
            ensure!(
                record["profile"] == "--native-v4"
                    && record["sha256"] == pin
                    && record["bytes"] == out.stdout.len()
                    && record["v4"] == true
            );
            for key in [
                "tamper_rejected",
                "truncated_rejected",
                "overwrite_rejected",
                "wrong_profile_rejected",
            ] {
                ensure!(record[key] == true, "{trial} missing refusal {key}");
            }
        }
        let devices = records[0]["devices"].as_array().context("devices")?;
        ensure!(
            devices.len() == 2
                && devices.iter().all(Value::is_u64)
                && devices[0] != devices[1]
                && records[1]["devices"] == json!([devices[1], devices[0]])
        );
    }
    replay_confirmations(true, lists)
}

fn replay_confirmations(retire: bool, lists: bool) -> Result<()> {
    let lab = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let trials = if retire {
        vec![("parked", 6, 23, 63), ("cached", 6, 24, 63)]
    } else {
        vec![
            ("active", 1, 1, 63),
            ("parked", 6, 23, 1),
            ("cached", 6, 24, 0),
        ]
    };
    for (trial, map, count, confirmed) in trials {
        let dir = lab.join(trial);
        let log = fs::read_to_string(dir.join("quorum.log"))?;
        let summary = log
            .lines()
            .filter_map(|s| serde_json::from_str::<Value>(s).ok())
            .find(|v| v.get("cut").is_some())
            .context("missing cut summary")?;
        let saved = (map - 1) * 24 + count;
        ensure!(
            summary["map"] == map
                && summary["saved_count"] == saved
                && summary["result"]["native_executions"] == 144 - saved
                && summary["result"]["tiles"] == 144
                && summary["early_denied"] == true
                && summary["reuse_denied"] == true
        );
        let mask = summary["saved_mask"].as_str().context("missing mask")?;
        let mut keys = std::collections::BTreeSet::new();
        for (phase, epoch, maps, mode) in [
            ("cut", FIRST, map, "--saved"),
            ("resume", NEXT, 6, "--resumed"),
        ] {
            let path = dir.join(phase);
            if lists {
                let (prior, current) = if phase == "cut" { (1, 3) } else { (3, 4) };
                check_native_revisions(&path, epoch, maps, prior, current)?;
                ensure!(check_native_policy(&path, epoch, maps).is_err());
            } else {
                check_native_policy(&path, epoch, maps)?;
            }
            for i in 0..6 {
                let bytes = fs::read(path.join(format!("public-{i}.bin")))?;
                ensure!(
                    bytes.len() == 64
                        && bytes.chunks_exact(32).all(|key| keys.insert(key.to_vec()))
                );
            }
            let root = fs::read_to_string(path.join("root.log"))?;
            ensure!(root.starts_with(&format!("{{\"started_epoch\":\"{epoch}\"}}\n")));
            let replay = || {
                let mut cmd = command("../../run");
                if lists && phase == "resume" {
                    cmd.env("CM5_TEST_PINNED", "1");
                }
                cmd.current_dir(&path)
                    .env("CM5_RESTART_MAP", map.to_string())
                    .env("CM5_RESTART_AFTER", count.to_string())
                    .env("CM5_TEST_CONFIRM", "1")
                    .args([mode, mask])
                    .output()
            };
            let result = replay()?;
            ensure!(
                result.status.success(),
                "{trial} {phase} {}",
                String::from_utf8_lossy(&result.stderr)
            );
            if phase == "resume" {
                let receipt: Value =
                    serde_json::from_str(root.lines().last().context("missing finish")?)?;
                ensure!(
                    receipt["finish_confirmed"] == confirmed
                        && receipt["finish_unconfirmed"] == (63 ^ confirmed)
                );
                let other = 63 ^ confirmed;
                let damaged = root.replace(
                    &format!("\"finish_confirmed\":{confirmed},"),
                    &format!("\"finish_confirmed\":{other},"),
                );
                let file = path.join("root.log");
                fs::write(&file, damaged)?;
                let rejected = replay();
                fs::write(&file, root)?;
                let rejected = rejected?;
                ensure!(
                    rejected.status.code() == Some(1)
                        && String::from_utf8_lossy(&rejected.stderr)
                            .contains("matches(\"root.log\", report)")
                );
                if retire {
                    // Slot five is parked in both cuts. Corrupt the last
                    // signed response while leaving every console intact.
                    let file = path.join("link-5.pcap");
                    let mut packet = fs::read(&file)?;
                    let last = packet.len().checked_sub(1).context("empty link")?;
                    packet[last] ^= 1;
                    fs::write(&file, &packet)?;
                    let rejected = replay();
                    packet[last] ^= 1;
                    fs::write(&file, packet)?;
                    let rejected = rejected?;
                    ensure!(
                        rejected.status.code() == Some(1)
                            && String::from_utf8_lossy(&rejected.stderr)
                                .contains("link_valid(peers.board")
                    );
                    ensure!(replay()?.status.success());
                    println!("{trial} altered retirement rejected");
                }
            }
        }
        println!("{trial} signed recovery verified, altered confirmation rejected");
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-quorum-confirm"]
fn native_confirm() -> Result<()> {
    native_recovery(false, true)
}

#[test]
#[ignore = "requires make qualification-cm5-native-barrier"]
fn native_barrier() -> Result<()> {
    native_recovery(true, false)
}

fn select_policy(dir: &Path, selector: &str) -> Result<()> {
    let file = dir.join("grant");
    let row = fs::read_to_string(&file)?;
    fs::write(
        file,
        format!(
            "{} {selector}\n",
            row.strip_suffix('\n').context("grant format")?
        ),
    )?;
    Ok(())
}

// Each probe uses a separate copy of a valid signed history. A failed
// launch can still advance a local floor, so never roll back a live path.
fn probe_gateway_lists(run: &Run, keys: &Path, permit: &Path, plain: &Path) -> Result<()> {
    use std::os::unix::net::UnixListener;
    for (label, local, received, grant, restored) in [
        ("old-operator", "live.der", "3.der", permit, "1 received 3"),
        ("old-delivery", "2.der", "2.der", permit, "2 received 2"),
        ("no-lists", "2.der", "3.der", plain, "2 received 3"),
        ("old-protocol", "2.der", "3.der", permit, "2 received 3"),
    ] {
        let state = private_dir().tempdir_in(&run.root)?;
        fs::copy(
            keys.join("policy-worker-0/worker.quorum.v4"),
            state.path().join("worker.quorum.v4"),
        )?;
        fs::copy(keys.join(local), state.path().join("local.der"))?;
        fs::copy(keys.join(received), state.path().join("received.der"))?;
        let socket = keys.join(label);
        let listener = UnixListener::bind(&socket)?;
        listener.set_nonblocking(true)?;
        let mut cmd = command("./gateway-pinned");
        cmd.args(["worker", "127.0.0.1", "0"])
            .arg(keys.join("worker-0"))
            .args(["software", "-", "0"])
            .env("CM5_BOARD", &socket)
            .env("CM5_FINISH_ACK", "1")
            .env("CM5_CRL_SYNC", "1")
            .env("CM5_CRL", keys.join(local))
            .env("CM5_CRL_STATE", state.path())
            .env("CM5_WORKER_PERMIT_DIR", grant);
        if label == "old-protocol" {
            cmd.env_remove("CM5_FINISH_ACK");
        }
        let status = run.launch(&mut cmd, label)?.finish_status(15)?;
        let text = log(run, label)?;
        let expected = match label {
            "old-protocol" => "pinned v4 launch required\n".to_owned(),
            "no-lists" => {
                format!("CM5_STATE restored local {restored}\npinned list selector required\n")
            }
            _ => format!(
                "CM5_STATE restored local {restored}\nworker rejected unconfirmed quorum start\n"
            ),
        };
        ensure!(
            status.code() == Some(2)
                && text == expected
                && listener
                    .accept()
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
            "{label}: {status} {text}"
        );
        println!("{}", json!({"gateway_denied":label,"board_contact":false}));
    }
    Ok(())
}

fn native_recovery(barrier: bool, confirm: bool) -> Result<()> {
    use sha2::{Digest, Sha256};
    let lists = std::env::var("CM5_NATIVE_LISTS").as_deref() == Ok("1");
    let map = match std::env::var("CM5_RESTART_MAP") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "1".to_owned(),
        Err(e) => return Err(e.into()),
    };
    ensure!(
        matches!(map.as_bytes(), [b'1'..=b'6']),
        "invalid restart map"
    );
    let cut_map = map.parse::<usize>()?;
    let after = match std::env::var("CM5_RESTART_AFTER") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => "1".to_owned(),
        Err(e) => return Err(e.into()),
    };
    let count = after.parse::<usize>()?;
    let withdrawal = match std::env::var("CM5_RETIRE_WITHDRAW") {
        Ok(value) => value,
        Err(std::env::VarError::NotPresent) => String::new(),
        Err(e) => return Err(e.into()),
    };
    ensure!(matches!(withdrawal.as_str(), "" | "1" | "signed"));
    let revoke = !withdrawal.is_empty();
    ensure!(!revoke || (confirm && cut_map == 6 && count == 24));
    ensure!(
        (1..=24).contains(&count) && count.to_string() == after,
        "invalid saved tile count"
    );
    let mut final_map = cut_map;
    let again = match std::env::var("CM5_RESTART_AGAIN") {
        Ok(s) => {
            let value = if let Some((later, value)) = s.split_once('/') {
                ensure!(
                    matches!(later.as_bytes(), [b'1'..=b'6']),
                    "invalid second map"
                );
                final_map = later.parse()?;
                ensure!(final_map > cut_map, "second map must advance");
                value
            } else {
                &s
            };
            let n = value.parse::<usize>()?;
            ensure!(
                (1..=24).contains(&n)
                    && (final_map > cut_map || n > count)
                    && n.to_string() == value,
                "invalid second cut"
            );
            Some(n)
        }
        Err(std::env::VarError::NotPresent) => None,
        Err(e) => return Err(e.into()),
    };
    ensure!(!barrier || (cut_map == 5 && count == 24 && again.is_none()));
    ensure!(
        !lists
            || (confirm
                && !revoke
                && again.is_none()
                && std::env::var("CM5_NATIVE_TRANSFER").as_deref() == Ok("1"))
    );
    let saved_count = (cut_map - 1) * 24 + count;
    let second_arg = |n: usize| {
        if final_map == cut_map {
            n.to_string()
        } else {
            format!("{final_map}/{n}")
        }
    };
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let board = PathBuf::from(std::env::var("CM5_TEST_BOARD")?);
    let run = Run {
        dir: private_dir().tempdir_in(&root)?.keep(),
        root,
        start: Instant::now(),
    };
    let (store, ids, pins) = native_store(&run, &keys, "cm5-restart", confirm)?;
    let hash = |file: &str| -> Result<String> {
        Ok(format!("{:x}", Sha256::digest(fs::read(keys.join(file))?)))
    };
    if lists {
        for file in ["live.der", "2.der", "3.der", "4.der", "ca.pem"] {
            fs::copy(keys.join(file), run.root.join(file))?;
        }
    }
    let prepare_workers = |epoch: &str| -> Result<Vec<tempfile::TempDir>> {
        if !confirm {
            return native_workers(&store, &ids, epoch, &pins);
        }
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                let mut value = format!("worker-v4-{epoch}-{}-{JOB}", pins[i]);
                if lists {
                    let (local, received) = if epoch == FIRST {
                        ("live.der", "live.der")
                    } else {
                        ("2.der", "3.der")
                    };
                    value.push_str(&format!("-lists-{}-{}", hash(local)?, hash(received)?));
                }
                let p = put_worker_grant(&store, i, id, epoch, &value)?;
                if lists {
                    select_policy(p.path(), "lists")?;
                }
                Ok(p)
            })
            .collect()
    };
    let profile_suffix = if confirm { "-v4" } else { "" };
    let first = profile(&store, "alpha", FIRST, 0)?;
    let next = profile(&store, "beta", NEXT, 1)?;
    let last = profile(&store, "beta", LOST, 2)?;
    if lists {
        for p in [&first, &next] {
            select_policy(p.path(), "crl")?;
        }
    }
    let issue = |value: &str| -> Result<()> {
        let mut value = value.to_owned();
        if lists {
            let list = if value.starts_with("new-") {
                "3.der"
            } else {
                "4.der"
            };
            value.push_str(&format!("-crl-{}", hash(list)?));
        }
        ensure!(output(store.ctl("root").args(["put", &grant(), &value]))? == "OK");
        Ok(())
    };
    let nonce = |epoch: &str| {
        output(
            store
                .ctl("root")
                .args(["get", &started(epoch), "--print-value-only"]),
        )
    };
    // Move the same private directories only after wait has confirmed
    // teardown. Never infer fencing from a timeout or an epoch change.
    let launch = |name: &str,
                  previous: Option<(&str, u32)>,
                  permit: &Path,
                  workers: &[tempfile::TempDir]|
     -> Result<std::process::ExitStatus> {
        let root = run.root.join(name);
        fs::create_dir(&root)?;
        let mut cmd = command("../run");
        let from = if matches!(name, "spent" | "resume" | "reuse") {
            final_map
        } else {
            cut_map
        };
        cmd.env("CM5_RESTART_MAP", from.to_string());
        if confirm && name != "downgrade" {
            cmd.env("CM5_TEST_CONFIRM", "1");
        }
        if revoke && name == "resume" {
            cmd.env("CM5_TEST_RETIRE_WITHDRAW", &withdrawal);
            for (src, dst) in [
                ("live.der", "local.der"),
                ("live.der", "initial.der"),
                ("withdraw.der", "withdraw.der"),
                ("ca.pem", "ca.pem"),
                ("coordinator/cert.pem", "cert.pem"),
            ] {
                fs::copy(keys.join(src), root.join(dst))?;
            }
        }
        cmd.arg(&keys)
            .arg(&board)
            .env("CM5_CRL", keys.join("live.der"));
        if lists {
            let replacement = matches!(name, "resume" | "reuse" | "no-selector");
            if name != "downgrade" {
                cmd.env("CM5_TEST_PINNED", "1");
            }
            cmd.env(
                "CM5_CRL",
                keys.join(if replacement { "4.der" } else { "3.der" }),
            )
            .env(
                "CM5_TEST_OPERATOR_LIST",
                keys.join(if replacement { "2.der" } else { "live.der" }),
            );
        }
        if let Some((old, mask)) = previous {
            let transfer = name == "early" && std::env::var_os("CM5_NATIVE_TRANSFER").is_some();
            if transfer {
                ensure!(confirm);
                let remote = private_dir().tempdir_in("/dev/shm")?;
                let copy = remote.path().join("job");
                let pin =
                    transfer_job(&run.root.join(old).join("job"), &copy, Some("--native-v4"))?;
                ensure!(transfer_job(&copy, &root.join("job"), Some("--native-v4"))? == pin);
            }
            for dir in ["job", "policy"] {
                if transfer && dir == "job" {
                    continue;
                }
                fs::rename(run.root.join(old).join(dir), root.join(dir))?;
            }
            cmd.arg("resume")
                .arg(permit)
                .arg(JOB)
                .arg(format!("x{mask:06x}"))
                .env("CM5_RESTART_AFTER", mask.count_ones().to_string());
            if name == "recut" {
                cmd.arg(second_arg(again.context("missing second cut")?));
            }
        } else {
            cmd.arg(if barrier { "barrier" } else { "interrupt" })
                .arg(permit)
                .env("CM5_RESTART_AFTER", &after);
        }
        ensure!(workers.len() == 6);
        cmd.args(workers.iter().map(|p| p.path()));
        let trial = Run {
            root,
            dir: run.dir.clone(),
            start: run.start,
        };
        trial.launch(&mut cmd, name)?.finish_status(
            if matches!(name, "early" | "reuse" | "spent") {
                20
            } else {
                245
            },
        )
    };
    let snapshot = |name: &str| -> Result<std::collections::BTreeMap<PathBuf, Vec<u8>>> {
        let root = run.root.join(name);
        let mut files = std::collections::BTreeMap::new();
        for dir in ["job", "policy"] {
            for item in fs::read_dir(root.join(dir))? {
                let entry = item?;
                ensure!(entry.file_type()?.is_file());
                files.insert(
                    Path::new(dir).join(entry.file_name()),
                    fs::read(entry.path())?,
                );
            }
        }
        Ok(files)
    };
    let denied = |name: &str, status: std::process::ExitStatus| -> Result<()> {
        let root = run.root.join(name);
        let text = fs::read_to_string(root.join("root.log"))?;
        ensure!(
            status.code() == Some(2)
                && text
                    == if lists && name == "no-selector" {
                        "pinned list selector required\n"
                    } else {
                        "checkpoint rejected unconfirmed quorum start\n"
                    }
                && !text.contains("started_epoch")
                && !text.contains("\"port\"")
                && fs::read_dir(root)?.count() == 3,
            "{name}: {status} {text}"
        );
        Ok(())
    };
    let check_start = |name: &str, epoch: &str| -> Result<String> {
        let text = fs::read_to_string(run.root.join(name).join("root.log"))?;
        ensure!(
            text.starts_with(&format!("{{\"started_epoch\":\"{epoch}\"}}\n{{\"port\":"))
                && text.contains(&format!("{{\"checkpoint_job\":\"{JOB}\"}}"))
        );
        let token = nonce(epoch)?;
        ensure!(token.len() == 32 && token.bytes().all(|c| c.is_ascii_hexdigit()));
        Ok(token)
    };
    if confirm {
        use std::os::unix::net::UnixListener;
        // A stale marker and a stale etcd value must each stop a worker
        // before it spends the epoch or touches its board.
        let old = native_workers(&store, &ids, FIRST, &pins)?;
        for (name, v4) in [("old-wire", false), ("old-grant", true)] {
            let socket = keys.join(name);
            let listener = UnixListener::bind(&socket)?;
            listener.set_nonblocking(true)?;
            let mut cmd = command("./gateway");
            cmd.args(["worker", "127.0.0.1", "0"])
                .arg(keys.join("worker-0"))
                .args(["software", "-", "0"])
                .env("CM5_BOARD", &socket)
                .env("CM5_CRL", keys.join("live.der"))
                .env("CM5_CRL_SYNC", "1")
                .env("CM5_CRL_STATE", keys.join("policy-worker-0"))
                .env("CM5_WORKER_PERMIT_DIR", old[0].path());
            if v4 {
                cmd.env("CM5_FINISH_ACK", "1");
            }
            let status = run.launch(&mut cmd, name)?.finish_status(15)?;
            let text = log(&run, name)?;
            let expected = if v4 {
                "worker rejected unconfirmed quorum start"
            } else {
                "checkpoint rejected absent(state, confirm ? scoped : confirmed)"
            };
            ensure!(
                status.code() == Some(2)
                    && text == format!("CM5_STATE restored local 1 received 1\n{expected}\n")
                    && listener
                        .accept()
                        .is_err_and(|e| e.kind() == std::io::ErrorKind::WouldBlock),
                "{name} {status} {text}"
            );
            ensure!(worker_starts(&store, &ids, FIRST)?
                .iter()
                .all(String::is_empty));
            println!("{name} denied without worker start or board contact");
        }
    }
    let mut workers = prepare_workers(FIRST)?;
    required_launch(&run, &keys, workers[0].path(), first.path())?;
    let mut history = Vec::new();
    let check_gateways = |name: &str, epoch: &str, maps: usize| -> Result<Vec<String>> {
        if lists {
            let (prior, distributed, local, delivered) = if epoch == FIRST {
                (1, 3, "live.der", "3.der")
            } else {
                (3, 4, "2.der", "4.der")
            };
            check_native_revisions(&run.root.join(name), epoch, maps, prior, distributed)?;
            for slot in 0..6 {
                let state = keys.join(format!("policy-worker-{slot}"));
                ensure!(
                    fs::read(state.join("local.der"))? == fs::read(keys.join(local))?
                        && fs::read(state.join("received.der"))? == fs::read(keys.join(delivered))?
                );
            }
        } else {
            check_native_policy(&run.root.join(name), epoch, maps)?;
        }
        let tokens = worker_starts(&store, &ids, epoch)?;
        ensure!(tokens
            .iter()
            .all(|s| s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())));
        println!(
            "{}",
            json!({"phase":name,"gateway_starts":6,"policy_acks":6*maps})
        );
        Ok(tokens)
    };
    issue(&format!("new{profile_suffix}-{FIRST}"))?;
    if confirm {
        denied(
            "downgrade",
            launch("downgrade", None, first.path(), &workers)?,
        )?;
        ensure!(nonce(FIRST)?.is_empty() && snapshot("downgrade")?.is_empty());
        ensure!(worker_starts(&store, &ids, FIRST)?
            .iter()
            .all(String::is_empty));
        println!("v3 coordinator denied before v4 grant consumption");
    }
    ensure!(
        launch("cut", None, first.path(), &workers)?.success(),
        "cut launcher failed"
    );
    let cut: Value = serde_json::from_str(&log(&run, "cut")?)?;
    if barrier {
        ensure!(cut == json!({"policy_denied":6,"boards_reaped":6,"workers_reaped":6}));
    } else {
        ensure!(cut == json!({"coordinator_killed":true,"boards_reaped":6,"workers_reaped":6}));
    }
    let initial = check_start("cut", FIRST)?;
    history.push((FIRST, check_gateways("cut", FIRST, cut_map)?));
    let saved = snapshot("cut")?;
    let tile =
        |map: usize, slot: usize| PathBuf::from(format!("job/map-{map}-offset-{}.tile", 96 * slot));
    ensure!(
        saved.len() == saved_count + 2
            && saved.contains_key(Path::new(if confirm {
                "job/members.quorum.v4"
            } else {
                "job/members.quorum.v3"
            }))
            && saved.contains_key(Path::new("policy/crl.v2"))
    );
    for m in 1..cut_map {
        ensure!(
            (0..24).all(|n| saved.contains_key(&tile(m, n))),
            "incomplete map {m}"
        );
    }
    let mask = (0..24)
        .filter(|&s| saved.contains_key(&tile(cut_map, s)))
        .fold(0u32, |bits, s| bits | (1 << s));
    ensure!(mask.count_ones() as usize == count, "unexpected tile set");
    let replay =
        |name: &str, mode: &str, bits: u32, expected: usize| -> Result<std::process::ExitStatus> {
            let trial = Run {
                root: run.root.join(name),
                dir: run.dir.clone(),
                start: run.start,
            };
            let mut cmd = command("../run");
            let from = if mode == "--resumed" {
                final_map
            } else {
                cut_map
            };
            cmd.env("CM5_RESTART_MAP", from.to_string()).arg(mode);
            if lists && mode == "--resumed" {
                cmd.env("CM5_TEST_PINNED", "1");
            }
            if confirm {
                cmd.env("CM5_TEST_CONFIRM", "1");
            }
            if revoke && name == "resume" {
                cmd.env("CM5_TEST_RETIRE_WITHDRAW", &withdrawal);
            }
            if mode == "--continued" {
                cmd.env("CM5_RESTART_AFTER", &after)
                    .arg(format!("x{mask:06x}"))
                    .arg(second_arg(expected));
            } else {
                cmd.env("CM5_RESTART_AFTER", expected.to_string());
            }
            cmd.arg(format!("x{bits:06x}"));
            trial
                .launch(&mut cmd, &format!("{name}-{bits:06x}"))?
                .finish_status(15)
        };
    ensure!(
        replay(
            "cut",
            if barrier { "--barrier" } else { "--saved" },
            mask,
            count
        )?
        .success(),
        "missing signed result"
    );
    denied(
        "early",
        launch("early", Some(("cut", mask)), next.path(), &workers)?,
    )?;
    ensure!(nonce(NEXT)?.is_empty() && snapshot("early")? == saved);
    ensure!(worker_starts(&store, &ids, NEXT)?
        .iter()
        .all(String::is_empty));
    workers = prepare_workers(NEXT)?;
    issue(&format!("resume{profile_suffix}-{NEXT}"))?;
    let mut source = "early";
    if lists {
        let plain = scoped_profile(&store, "worker-0", NEXT, 0, &ids[0])?;
        probe_gateway_lists(&run, &keys, workers[0].path(), plain.path())?;
        let unbound = profile(&store, "beta", NEXT, 1)?;
        for (name, p) in [
            ("old-coordinator", next.path()),
            ("no-selector", unbound.path()),
        ] {
            denied(name, launch(name, Some((source, mask)), p, &workers)?)?;
            ensure!(
                nonce(NEXT)?.is_empty()
                    && worker_starts(&store, &ids, NEXT)?
                        .iter()
                        .all(String::is_empty)
            );
            if name == "old-coordinator" {
                ensure!(snapshot(name)? == saved);
            }
            println!(
                "{}",
                json!({"coordinator_denied":name,"epoch_unspent":true})
            );
            source = name;
        }
    }
    let mut starts = vec![(FIRST, initial)];
    let mut epochs = vec!["cut"];
    let mut second = None;
    let (old, permit, epoch, saved, mask) = if let Some(n) = again {
        ensure!(
            launch("recut", Some(("early", mask)), next.path(), &workers)?.success(),
            "second cut failed"
        );
        ensure!(serde_json::from_str::<Value>(&log(&run, "recut")?)? == cut);
        starts.push((NEXT, check_start("recut", NEXT)?));
        history.push((NEXT, check_gateways("recut", NEXT, final_map)?));
        epochs.push("recut");
        let updated = snapshot("recut")?;
        let added = (final_map - cut_map) * 24 + n - count;
        ensure!(
            updated.len() == saved.len() + added
                && saved.iter().all(|(k, v)| updated.get(k) == Some(v)),
            "prior checkpoint changed"
        );
        for m in cut_map..final_map {
            ensure!(
                (0..24).all(|s| updated.contains_key(&tile(m, s))),
                "missing intermediate map {m}"
            );
        }
        let bits = (0..24)
            .filter(|&s| updated.contains_key(&tile(final_map, s)))
            .fold(0u32, |b, s| b | (1 << s));
        ensure!(bits.count_ones() as usize == n && (final_map > cut_map || bits & mask == mask));
        ensure!(
            replay("recut", "--continued", bits, n)?.success(),
            "missing signed recovery results"
        );
        denied(
            "spent",
            launch("spent", Some(("recut", bits)), next.path(), &workers)?,
        )?;
        ensure!(nonce(LOST)?.is_empty() && snapshot("spent")? == updated);
        ensure!(worker_starts(&store, &ids, LOST)?
            .iter()
            .all(String::is_empty));
        workers = prepare_workers(LOST)?;
        issue(&format!("resume{profile_suffix}-{LOST}"))?;
        second = Some(
            json!({"first_mask":format!("x{mask:06x}"), "first_saved":saved_count,
            "first_map":cut_map,"added":added,"spent_denied":true,"cut":cut}),
        );
        ("spent", last.path(), LOST, updated, bits)
    } else {
        (source, next.path(), NEXT, saved, mask)
    };
    let count = again.unwrap_or(count);
    let saved_count = (final_map - 1) * 24 + count;
    ensure!(
        launch("resume", Some((old, mask)), permit, &workers)?.success(),
        "resume launcher failed"
    );
    starts.push((epoch, check_start("resume", epoch)?));
    history.push((epoch, check_gateways("resume", epoch, 6)?));
    epochs.push("resume");
    let result: Value = serde_json::from_str(&log(&run, "resume")?)?;
    if confirm {
        let text = fs::read_to_string(run.root.join("resume/root.log"))?;
        let report: Value = serde_json::from_str(text.lines().last().context("missing result")?)?;
        ensure!(
            report["status"] == 0
                && report["finish_confirmed"] == (63 ^ u32::from(revoke))
                && report["finish_unconfirmed"] == u32::from(revoke),
            "{report}"
        );
        println!("{report}");
    }
    ensure!(
        result["passed"] == true
            && result["boards"] == 6
            && result["tiles"] == 144
            && result["native_executions"] == 144 - saved_count
            && result["retries"] == 0
    );
    let mut public = std::collections::BTreeSet::new();
    for name in epochs {
        for i in 0..6 {
            let bytes = fs::read(run.root.join(name).join(format!("public-{i}.bin")))?;
            ensure!(
                bytes.len() == 64 && bytes.chunks_exact(32).all(|k| public.insert(k.to_vec())),
                "reused link key"
            );
        }
    }
    let complete = snapshot("resume")?;
    let mut prior = saved;
    if lists {
        let policy = Path::new("policy/crl.v2");
        for (snapshot, revision) in [(&prior, 3u64), (&complete, 4)] {
            let record = snapshot.get(policy).context("missing policy floor")?;
            ensure!(
                record.len() == 72
                    && record[32..40] == revision.to_le_bytes()
                    && record[40..]
                        == Sha256::digest(fs::read(keys.join(format!("{revision}.der")))?)[..]
            );
            fs::write(run.root.join(format!("floor-{revision}")), record)?;
        }
        prior.remove(policy);
    }
    ensure!(complete.len() == 146 && prior.iter().all(|(k, v)| complete.get(k) == Some(v)));
    for map in 1..=6 {
        for n in 0..24 {
            ensure!(complete
                .get(&tile(map, n))
                .is_some_and(|v| v.len() == 32 + 4 * if n == 23 { 95 } else { 96 }));
        }
    }
    ensure!(replay("resume", "--resumed", mask, count)?.success());
    let wrong = if count == 24 {
        mask ^ 1
    } else {
        mask ^ (1 << mask.trailing_zeros()) ^ (1 << mask.trailing_ones())
    };
    ensure!(replay("resume", "--resumed", wrong, count)?.code() == Some(1));
    denied(
        "reuse",
        launch("reuse", Some(("resume", mask)), permit, &workers)?,
    )?;
    ensure!(snapshot("reuse")? == complete);
    let mut tokens = std::collections::BTreeSet::new();
    for (id, saved) in history {
        ensure!(worker_starts(&store, &ids, id)? == saved);
        for value in saved {
            ensure!(tokens.insert(value));
        }
    }
    for (id, token) in starts {
        ensure!(nonce(id)? == token && tokens.insert(token));
    }
    let mut report = json!({"cut":cut,"map":final_map,"saved_count":saved_count,"saved_mask":format!("x{mask:06x}"),"early_denied":true,"reuse_denied":true,"fresh_public_keys":public.len(),"result":result});
    if let Some(value) = second {
        report["second"] = value;
    }
    println!("{report}");
    Ok(())
}

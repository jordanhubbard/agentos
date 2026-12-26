//! Interrupt a real Txn after the leader accepts the proposal but cannot
//! replicate it. The reopened voters, not these counters, decide its fate.
use super::*;

fn sample(data: &str) -> Result<(u64, u64, u64)> {
    let (started, handled) = rpc::counts(data, "Txn")?;
    let mut values = data
        .lines()
        .filter_map(|line| line.strip_prefix("etcd_server_proposals_pending "));
    let pending = values.next().context("missing pending gauge")?.parse()?;
    ensure!(
        values.next().is_none() && handled <= started,
        "ambiguous transaction sample"
    );
    Ok((started, handled, pending))
}

// Direct, unreaped voter children only. On every exit the launcher
// either kills and waits for the children or dies with PDEATHSIG set.
fn stop(member: &Process) -> Result<i32> {
    let pid = i32::try_from(member.0.id())?;
    ensure!(
        pid > 1 && unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
        "cannot stop follower"
    );
    let start = Instant::now();
    loop {
        let mut status = 0;
        let got = unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED | libc::WNOHANG) };
        if got == pid {
            ensure!(
                libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP,
                "follower exited"
            );
            return Ok(pid);
        }
        ensure!(
            got == 0 && start.elapsed() < Duration::from_secs(2),
            "unconfirmed follower stop"
        );
        sleep(Duration::from_millis(5));
    }
}

pub(super) fn interrupt(
    f: &mut Fault,
    run: &Run,
    store: &Cluster,
    guard: &str,
    commit: &str,
) -> Result<()> {
    f.before = store.status(run, "pre-release")?;
    let (leader, _, term) = leader_index(&f.before, &store.endpoints)?;
    let metrics = || -> Result<_> { sample(&rpc::metrics(store, leader)?) };
    let (base, done, pending) = metrics()?;
    ensure!(base == done && pending == 0, "leader already busy");
    let request = format!("{guard}\n\n{commit}\n\nget owner\n\n");
    fs::write(run.dir.join("attempt-release.in"), &request)?;
    let mut cmd = client(&store.endpoints[leader], store.private.path(), "controller");
    cmd.arg("txn")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(File::create_new(run.dir.join("attempt-release.stderr"))?)
        .process_group(0);
    crate::cmd_test::bind_to_launcher(&mut cmd);
    let mut txn = Process(cmd.spawn()?);
    let pid = i32::try_from(txn.0.id())?;
    f.children.push(pid);
    f.persist()?;
    let followers = store
        .members
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != leader)
        .map(|(_, member)| stop(member))
        .collect::<Result<Vec<_>>>()?;
    ensure!(followers.len() == 2, "expected two stopped followers");
    txn.0
        .stdin
        .take()
        .context("transaction pipe")?
        .write_all(request.as_bytes())?;
    let start = Instant::now();
    loop {
        let (started, handled, pending) = metrics()?;
        ensure!(
            txn.0.try_wait()?.is_none() && handled == base && started <= base + 1 && pending <= 1,
            "lost pending Txn window"
        );
        if started == base + 1 && pending == 1 {
            run.event(json!({"outstanding_release":f.id,"leader":leader,"term":term,"followers_stopped":followers,"client":pid,"baseline":base,"started":started,"handled":handled,"pending":pending,"sample_us":start.elapsed().as_micros()}))?;
            return Fault::kill();
        }
        ensure!(
            start.elapsed() < Duration::from_secs(2),
            "no pending release proposal"
        );
        sleep(Duration::from_millis(5));
    }
}

#[test]
fn require_unambiguous_txn_sample() {
    let data = r#"grpc_server_started_total{grpc_method="Txn",grpc_service="etcdserverpb.KV"} 6
grpc_server_handled_total{grpc_method="Txn",grpc_service="etcdserverpb.KV",grpc_code="OK"} 4
grpc_server_handled_total{grpc_method="Txn",grpc_service="etcdserverpb.KV",grpc_code="Unavailable"} 1
grpc_server_started_total{grpc_method="Range",grpc_service="etcdserverpb.KV"} 9
etcd_server_proposals_pending 1"#;
    assert_eq!(sample(data).unwrap(), (6, 5, 1));
    assert!(sample(&format!("{data}\netcd_server_proposals_pending 0")).is_err());
    assert!(sample(&data.replace("Txn", "Put")).is_err());
    assert!(sample(&data.replace("} 6", "} 3")).is_err());
}

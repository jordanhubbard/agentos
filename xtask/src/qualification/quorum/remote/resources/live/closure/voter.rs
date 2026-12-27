// SPDX-License-Identifier: BSD-2-Clause
//! Suspend only the SSH child forwarding voter reads. Echo, data
//! connections, administrative SSH and the actual quorum remain live.
use super::*;

pub(in super::super::super) fn voter_loss(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&Machine; 2],
    beta: &Machine,
    i: usize,
    tunnel: &mut Process,
) -> Result<()> {
    let node = nodes[i];
    let peer = nodes[1 - i];
    let role = &node.role;
    let (rev, both) = snapshot(run, links, store, "both")?;
    for service in nodes {
        rpc_via(
            run,
            service,
            service.ssh(),
            "early-prepare",
            "prepare-settlement",
            "refused",
        )?;
        rpc_via(
            run,
            service,
            service.ssh(),
            "early-settle",
            "settle",
            "refused",
        )?;
    }
    ensure!(both == [Grant::Live; 2] && status(run, node, "before-pause")?[0] == 2);
    rpc_via(run, node, node.ssh(), "before-voter", "8", "watching")?;
    ensure!(tunnel.0.try_wait()?.is_none());
    let pid = tunnel.0.id() as i32;
    ensure!(pid > 1 && unsafe { libc::kill(pid, libc::SIGSTOP) } == 0);
    let deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let mut status = 0;
        let rc = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG | libc::WUNTRACED) };
        if rc == pid {
            ensure!(libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP);
            break;
        }
        ensure!(
            rc == 0 && Instant::now() < deadline,
            "voter SSH did not stop"
        );
        sleep(Duration::from_millis(10));
    }
    run.event(json!({"phase":"voter-paused","role":role,"pid":pid}))?;
    rpc(run, peer, "peer-retire", "5", "applied")?;
    sleep(Duration::from_millis(2300));
    rpc_via(
        run,
        node,
        node.ssh(),
        "expired",
        "quorum-status",
        "quorum-expired-echo-fresh",
    )?;
    let (partial, grants) = snapshot(run, links, store, "expired")?;
    ensure!(partial > rev && grants[i] == Grant::Live && grants[1 - i] == Grant::Retired);
    let denied = |point: &str| -> Result<()> {
        ensure!(!links.dir.join("granted").try_exists()? && status(run, node, point)?[0] == 0);
        rpc(
            run,
            beta,
            point,
            &format!("probe-denied {} 2", links.id),
            "queries write read frame fetch refused",
        )?;
        let mut conn = TcpStream::connect_timeout(
            &([127, 0, 0, 1], links.service).into(),
            Duration::from_secs(2),
        )?;
        conn.set_read_timeout(Some(Duration::from_secs(2)))?;
        ensure!(conn.read(&mut [0])? == 0, "unexpected publication");
        run.event(json!({"phase":"voter-denied","role":role,"point":point,"publication":false}))
    };
    denied("paused")?;
    ensure!(tunnel.0.try_wait()?.is_none() && unsafe { libc::kill(pid, libc::SIGCONT) } == 0);
    run.event(json!({"phase":"voter-resumed","role":role,"pid":pid}))?;
    let exit = tunnel.finish_status(10)?;
    let diag = fs::read_to_string(run.dir.join(format!("{role}-quorum.stderr")))?;
    ensure!(
        exit.code() == Some(1) && diag.lines().any(|s| s == "aos-custody: watch expired"),
        "missing rejected late read: {exit}: {diag}"
    );
    run.event(json!({"phase":"late-read-refused","role":role}))?;
    denied("restored")?;
    ensure!(snapshot(run, links, store, "restored")? == (partial, grants));
    rpc(run, node, "inhibit", "6", "isolated-2")?;
    rpc(run, node, "reconcile", "5", "applied")?;
    let (end, closed) = snapshot(run, links, store, "closed")?;
    ensure!(end > partial && closed == [Grant::Retired; 2]);
    for service in nodes {
        rpc(run, service, "repeat-retire", "5", "refused")?;
    }
    ensure!(snapshot(run, links, store, "replayed")? == (end, closed));
    check_sealed(run, links, nodes, beta)
}

#[cfg(test)]
mod check;

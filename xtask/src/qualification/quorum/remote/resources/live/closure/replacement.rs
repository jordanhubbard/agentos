// SPDX-License-Identifier: BSD-2-Clause
//! Process death or management VM reset. Never recreate an owner.
use super::*;
mod reboot;

fn refuse_start(run: &Run, node: &Machine, label: &str, args: &str, error: &str) -> Result<()> {
    let name = format!("{}-{label}", node.role);
    // The dead voter may generate OpenSSH forwarding diagnostics.
    // Preserve them separately so remote stderr is still exact.
    let mut child = run.launch_query(
        node.tunnel()
            .arg("-E")
            .arg(run.dir.join(format!("{name}.ssh")))
            .arg(format!("/bin/aos-custody {args}")),
        &name,
    )?;
    ensure!(
        child.finish_status(12)?.code() == Some(1)
            && fs::metadata(run.dir.join(format!("{name}.log")))?.len() == 0
            && fs::read_to_string(run.dir.join(format!("{name}.stderr")))?.trim()
                == format!("aos-custody: {error}"),
        "missing {name} refusal"
    );
    run.event(json!({"role":node.role,"action":label,"response":error}))
}

fn denied(
    run: &Run,
    links: &Links,
    nodes: [&Machine; 2],
    clients: [&Machine; 2],
    stage: &str,
) -> Result<()> {
    for (n, client) in clients.into_iter().enumerate() {
        let epoch = n + 1;
        rpc_via(
            run,
            client,
            client.ssh(),
            stage,
            &format!("probe-denied {} {epoch}", links.id),
            "queries write read frame fetch refused",
        )?;
        rpc_via(
            run,
            client,
            client.ssh(),
            &format!("{stage}-update"),
            &format!("denied {} {epoch}", links.id),
            "inactive refused",
        )?;
    }
    for node in nodes {
        let [epoch, _, old, new, _] = status(run, node, stage)?;
        ensure!(epoch == 0 && old > 0 && new > 0, "exposed resource");
        let counts = guest::sample(run, links, &node.role, node.admin, stage)?;
        ensure!(
            counts[1] == 0
                && counts[2] >= 2
                && counts[3] >= 2
                && (node.role != "storage" || (counts[4] > 0 && counts[5] > 0)),
            "guest operation admitted"
        );
    }
    let mut client = TcpStream::connect_timeout(
        &([127, 0, 0, 1], links.service).into(),
        Duration::from_secs(2),
    )?;
    client.set_read_timeout(Some(Duration::from_secs(2)))?;
    ensure!(client.read(&mut [0])? == 0 && !links.dir.join("granted").try_exists()?);
    run.event(json!({"phase":"replacement-denied","stage":stage,"publication":false}))
}

pub(in super::super::super) fn replace(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&mut Machine; 2],
    alpha: &mut Machine,
    beta: &Machine,
    role: &str,
    reset: bool,
) -> Result<()> {
    let i = nodes
        .iter()
        .position(|n| n.role == role)
        .context("unknown replacement role")?;
    let [storage, network] = nodes;
    let (node, peer) = if i == 0 {
        (storage, network)
    } else {
        (network, storage)
    };
    let identity = format!("{role} {} {}", links.id, links.service);
    let command = format!("recover-{identity}");
    let (begin, pair) = snapshot(run, links, store, "before-death")?;
    ensure!(pair == [Grant::Live; 2] && status(run, node, "before-death")?[0] == 2);
    let counts = guest::sample(run, links, role, node.admin, "before-death")?;
    ensure!(
        counts[0] > 0 && counts[1] == 0,
        "missing original guest history"
    );
    refuse_start(run, node, "concurrent", &command, "custody unavailable")?;
    if reset {
        reboot::cycle(run, links, node, "death", || {
            rpc(run, peer, "peer-retire", "5", "applied")
        })?;
    } else {
        rpc_via(run, node, node.ssh(), "death", "crash", "daemon exited")?;
        rpc(run, peer, "peer-retire", "5", "applied")?;
    }
    let (partial, pair) = snapshot(run, links, store, "after-death")?;
    ensure!(partial > begin && pair[i] == Grant::Live && pair[1 - i] == Grant::Retired);
    refuse_start(run, node, "fresh", &identity, "custody unavailable")?;
    let wrong = format!("recover-{role} {} {}", links.id, links.service ^ 1);
    refuse_start(run, node, "mismatch", &wrong, "wrong custody identity")?;
    let restart = |node: &Machine, stage: &str| -> Result<()> {
        run.step(
            &format!("{role}-{stage}-start"),
            node.tunnel().arg(format!("/bin/aos-custody {command}")),
            12,
        )?;
        ensure!(status(run, node, stage)?[0] == 0);
        for step in ["0", "1", "2"] {
            rpc(
                run,
                node,
                &format!("{stage}-reject-{step}"),
                step,
                "refused",
            )?;
        }
        Ok(())
    };
    restart(node, "first-replacement")?;
    // Restore only the old lab client's management path for explicit
    // traffic probes. Its original data identity is unchanged.
    alpha
        .monitor
        .call("set_link", json!({"name":"management","up":true}))?;
    denied(run, links, [node, peer], [alpha, beta], "before-retire")?;
    rpc(run, node, "recover-retire", "5", "applied")?;
    let (end, pair) = snapshot(run, links, store, "after-retire")?;
    ensure!(end > partial && pair == [Grant::Retired; 2]);
    if reset {
        reboot::cycle(run, links, node, "second-death", || Ok(()))?;
    } else {
        rpc_via(
            run,
            node,
            node.ssh(),
            "second-death",
            "crash",
            "daemon exited",
        )?;
    }
    restart(node, "second-replacement")?;
    for n in [&*node, &*peer] {
        rpc(run, n, "repeat-retire", "5", "refused")?;
    }
    denied(run, links, [node, peer], [alpha, beta], "after-replay")?;
    ensure!(
        snapshot(run, links, store, "after-replay")? == (end, pair),
        "closure replay changed history"
    );
    Ok(())
}

#[cfg(test)]
mod check;

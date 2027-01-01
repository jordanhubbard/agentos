// SPDX-License-Identifier: BSD-2-Clause
//! Joint readiness before either service can leave the voter watch.
use super::*;

fn contact(run: &Run, nodes: [&Machine; 2]) -> Result<Vec<Process>> {
    let (a, b) = std::io::pipe()?;
    let (c, d) = std::io::pipe()?;
    let mut clients = Vec::new();
    for (node, (input, output)) in nodes.into_iter().zip([(a, d), (c, b)]) {
        let mut cmd = node.ssh();
        cmd.arg("/bin/aos-custody peer-watch")
            .process_group(0)
            .stdin(input)
            .stdout(output)
            .stderr(File::create(
                run.dir.join(format!("{}-peer.stderr", node.role)),
            )?);
        crate::cmd_test::bind_to_launcher(&mut cmd);
        clients.push(Process(cmd.spawn()?));
    }
    Ok(clients)
}

pub(super) fn prepare(
    run: &Run,
    nodes: [&Machine; 2],
    first: &str,
    fault: &str,
) -> Result<Vec<Process>> {
    let [disk, net] = nodes;
    let order = if first == "storage" {
        nodes
    } else {
        [net, disk]
    };
    for (i, node) in order.into_iter().enumerate() {
        rpc(
            run,
            node,
            "prepare-settlement",
            "prepare-settlement",
            "prepared",
        )?;
        rpc(
            run,
            node,
            "prepare-duplicate",
            "prepare-settlement",
            "refused",
        )?;
        if i == 0 {
            for service in nodes {
                rpc(run, service, "settle-partial", "settle", "refused")?;
            }
            if fault == "settle" {
                return Ok(Vec::new());
            }
        }
    }
    let mut clients = contact(run, nodes)?;
    for node in order {
        rpc(run, node, "settle", "settle", "settled")?;
        rpc(run, node, "settle-again", "settle", "refused")?;
        if fault == "confirm" {
            for client in &mut clients {
                ensure!(client.0.try_wait()?.is_none());
            }
            return Ok(clients);
        }
    }
    for node in nodes {
        rpc_via(run, node, node.ssh(), "paired", "wait-pair", "paired")?;
    }
    Ok(clients)
}

pub(super) fn snapshot(
    run: &Run,
    links: &Links,
    store: &Cluster,
    first: &str,
    both: bool,
) -> Result<()> {
    use openssl::base64::encode_block;
    let raw = output(store.ctl("root").args([
        "get",
        "settle/",
        "--prefix",
        "--consistency=l",
        "-w",
        "json",
    ]))?;
    fs::write(run.dir.join("settlement.json"), &raw)?;
    let row: Value = serde_json::from_str(&raw)?;
    let keys = if both {
        vec!["network", "storage"]
    } else {
        vec![first]
    };
    let entries = row["kvs"].as_array().context("missing preparations")?;
    ensure!(row["count"] == keys.len() && entries.len() == keys.len());
    for (entry, role) in entries.iter().zip(keys) {
        ensure!(
            entry["version"] == 1
                && entry["key"] == encode_block(format!("settle/{role}/2").as_bytes())
                && entry["value"]
                    == encode_block(format!("{}-2-{}", links.id, links.service).as_bytes())
        );
    }
    let phase = if both {
        "both-prepared"
    } else {
        "single-preparation"
    };
    run.event(json!({"phase":phase,"role":first,"revision":row["header"]["revision"]}))
}

pub(super) fn quarantine(
    run: &Run,
    links: &Links,
    nodes: [&Machine; 2],
    beta: &Machine,
) -> Result<()> {
    let mut before = [0; 2];
    for (node, next) in nodes.into_iter().zip(&mut before) {
        rpc_via(
            run,
            node,
            node.ssh(),
            "expired",
            "quorum-status",
            "quorum-expired-echo-fresh",
        )?;
        let state = status(run, node, "expired-state")?;
        ensure!(state[0] == 0);
        *next = state[1];
        rpc_via(run, node, node.ssh(), "late-settle", "settle", "refused")?;
        rpc_via(
            run,
            node,
            node.ssh(),
            "late-prepare",
            "prepare-settlement",
            "refused",
        )?;
    }
    rpc(
        run,
        beta,
        "expired-beta",
        &format!("probe-denied {} 2", links.id),
        "queries write read frame fetch refused",
    )?;
    for (node, next) in nodes.into_iter().zip(before) {
        let state = status(run, node, "still-expired")?;
        ensure!(state[0] == 0 && state[1] == next);
    }
    Ok(())
}

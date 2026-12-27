// SPDX-License-Identifier: BSD-2-Clause
//! Joint readiness before either service can leave the voter watch.
use super::*;

pub(super) fn prepare(run: &Run, nodes: [&Machine; 2], first: &str, partial: bool) -> Result<()> {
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
            if partial {
                return Ok(());
            }
        }
    }
    for node in nodes {
        rpc(run, node, "settle", "settle", "settled")?;
        rpc(run, node, "settle-again", "settle", "refused")?;
    }
    Ok(())
}

pub(super) fn snapshot(run: &Run, links: &Links, store: &Cluster, first: &str) -> Result<()> {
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
    let entry = &row["kvs"][0];
    ensure!(
        row["count"] == 1
            && entry["version"] == 1
            && entry["key"] == encode_block(format!("settle/{first}/2").as_bytes())
            && entry["value"]
                == encode_block(format!("{}-2-{}", links.id, links.service).as_bytes())
    );
    run.event(
        json!({"phase":"single-preparation","role":first,"revision":row["header"]["revision"]}),
    )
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

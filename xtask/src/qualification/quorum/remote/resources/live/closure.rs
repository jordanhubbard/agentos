// SPDX-License-Identifier: BSD-2-Clause
//! Reconcile lost closure responses without ever reissuing a grant.
use super::*;
mod replacement;
mod voter;
pub(in super::super) use replacement::replace;
pub(in super::super) use voter::voter_loss;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Grant {
    Live,
    Retired,
    Cancelled,
}

fn grants(reply: &Value, id: &str) -> Result<(u64, [Grant; 2])> {
    use openssl::base64::encode_block;
    let rev = reply["header"]["revision"]
        .as_u64()
        .context("no closure revision")?;
    ensure!(
        rev > 0
            && reply["succeeded"] == true
            && reply["responses"].as_array().is_some_and(|r| r.len() == 2),
        "unconfirmed closure snapshot"
    );
    let grant = |index: usize, role: &str| -> Result<Grant> {
        let row = &reply["responses"][index]["Response"]["response_range"];
        let kv = &row["kvs"][0];
        let created = kv["create_revision"]
            .as_u64()
            .context("missing grant creation")?;
        let changed = kv["mod_revision"]
            .as_u64()
            .context("missing grant revision")?;
        ensure!(
            row["header"]["revision"] == rev
                && row["count"] == 1
                && row["kvs"].as_array().is_some_and(|a| a.len() == 1)
                && kv["key"] == encode_block(format!("grant/{role}/2").as_bytes())
                && kv.get("lease").is_none_or(|v| v == 0)
                && created > 0
                && created <= changed
                && changed <= rev,
            "invalid {role} grant snapshot"
        );
        for (state, suffix, version) in [
            (Grant::Live, "", 1),
            (Grant::Retired, "-retired", 2),
            (Grant::Cancelled, "-cancelled", 1),
        ] {
            if kv["value"] == encode_block(format!("{id}{suffix}").as_bytes())
                && kv["version"] == version
                && (created == changed) == (version == 1)
            {
                return Ok(state);
            }
        }
        bail!("unknown {role} grant history")
    };
    Ok((rev, [grant(0, "storage")?, grant(1, "network")?]))
}

// A single read-only transaction binds both grant keys to the same
// ownership, validation and start. The services still enforce their CAS.
fn snapshot(run: &Run, links: &Links, store: &Cluster, label: &str) -> Result<(u64, [Grant; 2])> {
    ensure!(
        !links.dir.join("granted").try_exists()?,
        "closure after release"
    );
    let id = &links.id;
    let mut input = tempfile::tempfile()?;
    writeln!(input, "value(\"owner\") = \"{id}-2\"")?;
    writeln!(input, "value(\"start/2\") = \"{id}-2\"")?;
    writeln!(input, "version(\"start/2\") = \"1\"")?;
    writeln!(input, "version(\"release/2\") = \"1\"")?;
    writeln!(
        input,
        "value(\"release/2\") = \"{id}-2-{}-ready\"",
        links.service
    )?;
    writeln!(input, "version(\"validation/2\") = \"1\"")?;
    writeln!(
        input,
        "value(\"validation/2\") = \"{id}-2-{}-ready\"\n",
        links.service
    )?;
    writeln!(
        input,
        "get grant/storage/2\nget grant/network/2\n\nget owner\n"
    )?;
    input.rewind()?;
    let name = format!("closure-{label}");
    run.launch_input(
        store.ctl("root").args(["txn", "-w", "json"]),
        &name,
        input.into(),
        true,
    )?
    .finish(10)?;
    let reply = serde_json::from_reader(File::open(run.dir.join(format!("{name}.log")))?)?;
    let (rev, pair) = grants(&reply, id)?;
    run.event(
        json!({"phase":"closure-snapshot","point":label,"instance":id,"revision":rev,
        "storage":format!("{:?}",pair[0]),"network":format!("{:?}",pair[1])}),
    )?;
    Ok((rev, pair))
}

fn needs_close(grant: Grant, active: u32) -> Result<bool> {
    match (grant, active) {
        (Grant::Live, 2) => Ok(true),
        (Grant::Retired | Grant::Cancelled, 0) => Ok(false),
        _ => bail!("service and closure record disagree"),
    }
}

pub(super) fn close_pair(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&mut Machine; 2],
    beta: &Machine,
    fault: &str,
    close: impl Fn(&Machine, &str, &str) -> Result<()> + Sync,
) -> Result<()> {
    let persistent = fault.strip_prefix("isolate-");
    let isolated = persistent
        .or_else(|| fault.strip_prefix("partition-"))
        .map(|role| {
            nodes
                .iter()
                .position(|n| n.role == role)
                .context("bad partition role")
        })
        .transpose()?;
    let drop_packets = std::env::var_os("AOS_MANAGEMENT_DROP").is_some();
    let link = |node: &mut Machine, up: bool| -> Result<()> {
        if drop_packets {
            if up {
                node.monitor
                    .call("object-del", json!({"id":"admin-drop"}))?;
            } else {
                rpc_via(run, node, node.ssh(), "before-drop", "8", "watching")?;
                node.monitor.call(
                    "chardev-add",
                    json!({"id":"sink","backend":{"type":"null","data":{}}}),
                )?;
                node.monitor.call(
                    "object-add",
                    json!({"qom-type":"filter-redirector",
                    "id":"admin-drop","netdev":"admin","queue":"all","outdev":"sink"}),
                )?;
            }
            return run.event(json!({"phase":"closure-filter","role":node.role,"enabled":!up}));
        }
        node.monitor
            .call("set_link", json!({"name":"management","up":up}))?;
        run.event(json!({"phase":"closure-link","role":node.role,"up":up}))
    };
    if let Some(i) = isolated {
        link(nodes[i], false)?;
    }
    // Each SSH session has its own guest and voter listeners. Do not
    // keep publication open for the duration of a storage SSH timeout.
    let results = std::thread::scope(|scope| {
        let storage = &*nodes[0];
        match std::thread::Builder::new()
            .spawn_scoped(scope, || close(storage, "retire", "applied"))
        {
            Ok(job) => {
                let network = close(nodes[1], "retire", "applied");
                let disk = job
                    .join()
                    .unwrap_or_else(|_| Err(anyhow::anyhow!("storage closure panicked")));
                [disk, network]
            }
            // Still attempt both closures under host thread pressure.
            Err(_) => [
                close(nodes[0], "retire", "applied"),
                close(nodes[1], "retire", "applied"),
            ],
        }
    });
    if isolated.is_none() && results.iter().all(Result::is_ok) {
        return Ok(());
    }
    for (node, result) in nodes.iter().zip(&results) {
        if let Err(err) = result {
            eprintln!("{} retirement unconfirmed: {err:#}", node.role);
            run.event(json!({"phase":"closure-unconfirmed","role":node.role}))?;
        }
    }
    let (rev, states) = snapshot(run, links, store, "before")?;
    if let Some(i) = isolated {
        let name = format!("{}-retire", nodes[i].role);
        let error = fs::read_to_string(run.dir.join(format!("{name}.stderr")))?;
        ensure!(
            results[i].is_err()
                && results[1 - i].is_ok()
                && fs::metadata(run.dir.join(format!("{name}.log")))?.len() == 0
                && ["timed out", "Connection closed", "Connection reset"]
                    .iter()
                    .any(|s| error.contains(s))
                && states[i] == Grant::Live
                && states[1 - i] == Grant::Retired,
            "partition did not isolate one closure"
        );
        let probe = |label: &str| -> Result<()> {
            ensure!(!links.dir.join("granted").try_exists()?);
            rpc(
                run,
                beta,
                label,
                &format!("probe-denied {} 2", links.id),
                "queries write read frame fetch refused",
            )?;
            let mut client = TcpStream::connect_timeout(
                &([127, 0, 0, 1], links.service).into(),
                Duration::from_secs(2),
            )?;
            client.set_read_timeout(Some(Duration::from_secs(2)))?;
            ensure!(client.read(&mut [0])? == 0, "publication during isolation");
            run.event(json!({"phase":"closure-denied","point":label,"publication":false}))
        };
        probe("offline")?;
        if persistent.is_some() {
            let name = format!("{}-offline-status", nodes[i].role);
            ensure!(
                status(run, nodes[i], "offline-status").is_err()
                    && fs::metadata(run.dir.join(format!("{name}.log")))?.len() == 0
                    && fs::read_to_string(run.dir.join(format!("{name}.stderr")))?
                        .contains("timed out"),
                "missing persistent management timeout"
            );
            ensure!(status(run, nodes[1 - i], "closure-status")?[0] == 0);
            probe("still-offline")?;
            let (end, finals) = snapshot(run, links, store, "after")?;
            ensure!(end >= rev && finals == states);
            return run.event(json!({"phase":"closure-unresolved","role":nodes[i].role}));
        }
        link(nodes[i], true)?;
        probe("reconnected")?;
        if drop_packets {
            rpc_via(
                run,
                nodes[i],
                nodes[i].ssh(),
                "watch-expired",
                "9",
                "expired-carrier-up",
            )?;
        }
    }
    // Check both services even if one remains unreachable. No caller
    // may treat partial success as permission to run the guest.
    let reconcile = |i: usize| -> Result<()> {
        let node = &*nodes[i];
        let active = status(run, node, "closure-status")?[0];
        if isolated == Some(i) {
            ensure!(active == 0, "carrier restoration reopened grant");
        }
        let recorded = if states[i] == Grant::Live && active == 0 && results[i].is_err() {
            rpc(run, node, "inhibit", "6", "isolated-2")?;
            2
        } else {
            active
        };
        if needs_close(states[i], recorded)? {
            ensure!(results[i].is_err(), "acknowledged closure still active");
            close(node, "reconcile", "applied")?;
        }
        Ok(())
    };
    let disk = reconcile(0);
    let net = reconcile(1);
    disk?;
    net?;
    let (end, finals) = snapshot(run, links, store, "after")?;
    ensure!(end >= rev, "closure snapshot regressed");
    for (before, after) in states.into_iter().zip(finals) {
        ensure!(
            match before {
                Grant::Live => after == Grant::Retired && end > rev,
                _ => before == after,
            },
            "closure not established"
        );
    }
    Ok(())
}

#[test]
fn only_live_matching_grants_can_retry() {
    for grant in [Grant::Live, Grant::Retired, Grant::Cancelled] {
        for epoch in [0, 1, 2, 3] {
            match (grant, epoch) {
                (Grant::Live, 2) => assert!(needs_close(grant, epoch).unwrap()),
                (Grant::Retired | Grant::Cancelled, 0) => {
                    assert!(!needs_close(grant, epoch).unwrap())
                }
                _ => assert!(needs_close(grant, epoch).is_err()),
            }
        }
    }
}

#[test]
fn verify_real_closure_snapshots() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec26/closure-partition");
    for mode in ["serial", ""] {
        for trial in ["storage", "network", "silent"] {
            let dir = root.join(mode).join(trial);
            let entries = fs::read_to_string(dir.join("events.jsonl"))?
                .lines()
                .map(serde_json::from_str)
                .collect::<serde_json::Result<Vec<Value>>>()?;
            let mut prior = 0;
            for point in ["before", "after"] {
                let row = entries
                    .iter()
                    .map(|r| &r["event"])
                    .find(|v| v["phase"] == "closure-snapshot" && v["point"] == point)
                    .context("no closure snapshot")?;
                let id = row["instance"].as_str().context("missing resource id")?;
                let raw: Value =
                    serde_json::from_reader(File::open(dir.join(format!("closure-{point}.log")))?)?;
                let (revision, pair) = grants(&raw, id)?;
                ensure!(revision >= prior && row["revision"] == revision);
                prior = revision;
                for (role, state) in ["storage", "network"].into_iter().zip(pair) {
                    let expected = if point == "before" && trial == role {
                        Grant::Live
                    } else {
                        Grant::Retired
                    };
                    assert_eq!(expected, state);
                    assert_eq!(row[role], format!("{expected:?}"));
                }
                assert!(grants(&raw, "wrong-instance").is_err());
                for (field, value) in [
                    ("/succeeded", json!(false)),
                    (
                        "/responses/1/Response/response_range/header/revision",
                        json!(0),
                    ),
                    (
                        "/responses/0/Response/response_range/kvs/0/key",
                        json!("bad"),
                    ),
                    (
                        "/responses/0/Response/response_range/kvs/0/version",
                        json!(3),
                    ),
                    (
                        "/responses/1/Response/response_range/kvs/0/mod_revision",
                        json!(u64::MAX),
                    ),
                ] {
                    let mut bad = raw.clone();
                    *bad.pointer_mut(field).context("missing mutation field")? = value;
                    assert!(grants(&bad, id).is_err(), "{field}");
                }
            }
        }
    }
    Ok(())
}

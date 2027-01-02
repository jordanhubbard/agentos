// SPDX-License-Identifier: BSD-2-Clause
//! Exercise the issuer against the same disposable quorum as all seven roles.
use super::*;
use crate::cm5_reservation::{Action, Handoff, Reservation, Slot, StartSnapshot};
use std::io::{Seek, Write};

fn launch(
    run: &Run,
    store: &Cluster,
    r: &Reservation,
    action: Action,
    name: &str,
) -> Result<Process> {
    launch_txn(run, store, &r.transaction(action)?, name)
}
fn launch_txn(run: &Run, store: &Cluster, txn: &str, name: &str) -> Result<Process> {
    launch_as(run, store, txn, name, "issuer")
}
fn launch_as(run: &Run, store: &Cluster, txn: &str, name: &str, role: &str) -> Result<Process> {
    launch_client(run, txn, name, &mut store.ctl(role))
}

fn launch_client(run: &Run, txn: &str, name: &str, cmd: &mut Command) -> Result<Process> {
    let mut input = tempfile::tempfile()?;
    fs::write(run.dir.join(format!("{name}.txn")), &txn)?;
    input.write_all(txn.as_bytes())?;
    input.rewind()?;
    run.launch_input(cmd.arg("txn"), name, input.into(), true)
}

fn verdict(run: &Run, name: &str, mut process: Process) -> Result<bool> {
    process.finish(12)?;
    let reply = log(run, name)?;
    match reply.lines().next() {
        Some("SUCCESS") => Ok(true),
        Some("FAILURE") => Ok(false),
        _ => bail!("no transaction verdict for {name}: {reply}"),
    }
}

fn check(
    run: &Run,
    store: &Cluster,
    r: &Reservation,
    action: Action,
    name: &str,
    expected: bool,
) -> Result<()> {
    ensure!(
        verdict(run, name, launch(run, store, r, action, name)?)? == expected,
        "unexpected transaction verdict {name}"
    );
    Ok(())
}

fn put(store: &Cluster, key: &str, value: &str) -> Result<()> {
    ensure!(output(store.ctl("root").args(["put", key, value]))? == "OK");
    Ok(())
}

fn state(store: &Cluster) -> Result<String> {
    output(store.ctl("root").args(["get", "cm5/", "--prefix"]))
}

// Deliberately never read the write verdict. Retain stdout independently
// for audit. etcdctl exits zero even on a failed comparison.
fn inspect(
    run: &Run,
    store: &Cluster,
    txn: &str,
    name: &str,
    expected: Option<&str>,
) -> Result<()> {
    observe(run, store, txn, name, JOB, "active", expected)
}

fn observe(
    run: &Run,
    store: &Cluster,
    txn: &str,
    name: &str,
    job: &str,
    prefix: &str,
    expected: Option<&str>,
) -> Result<()> {
    let before = state(store)?;
    launch_txn(run, store, txn, name)?.finish(12)?;
    let reply = log(run, name)?;
    if let Some(id) = expected {
        ensure!(
            reply == format!("SUCCESS\n\ncm5/pool/job/{job}\n{prefix}-{id}\n"),
            "unexpected {name}: {reply}"
        );
    } else {
        ensure!(
            reply.lines().next() == Some("FAILURE"),
            "unexpected {name}: {reply}"
        );
    }
    ensure!(state(store)? == before, "inspection changed state: {name}");
    println!(
        "{}",
        if prefix == "active" {
            json!({"inspection":name,"unstarted":expected.is_some()})
        } else {
            json!({"inspection":name,(prefix):expected.is_some()})
        }
    );
    Ok(())
}

// One read-only transaction. Independent prefix reads check for writes in
// this quiescent fixture and never contribute to the observed mask.
fn snapshot(
    run: &Run,
    store: &Cluster,
    txn: &str,
    name: &str,
    decode: impl FnOnce(&[u8]) -> Result<StartSnapshot>,
) -> Result<StartSnapshot> {
    let before = state(store)?;
    launch_txn(run, store, txn, name)?.finish(12)?;
    let result = decode(&fs::read(run.dir.join(format!("{name}.log")))?)?;
    ensure!(state(store)? == before, "snapshot changed state");
    println!("{}", json!({"snapshot":name,"starts":result}));
    Ok(result)
}

fn resumed_snapshot(run: &Run, store: &Cluster, h: &Handoff, name: &str) -> Result<StartSnapshot> {
    snapshot(run, store, &h.inspect_starts()?, name, |bytes| {
        h.check_starts(bytes)
    })
}

pub(super) fn issue(
    run: &Run,
    store: &Cluster,
    ids: &[String],
    coordinator: &str,
    crl: &str,
) -> Result<Reservation> {
    ensure!(ids.len() == 6);
    let r = Reservation {
        tenant: "b".repeat(64),
        job: JOB.into(),
        epoch: FIRST.into(),
        coordinator: coordinator.into(),
        crl: crl.into(),
        slots: std::array::from_fn(|i| Slot {
            board: format!("{:064x}", i + 1),
            leaf: ids[i].clone(),
        }),
    };
    fs::write(
        run.dir.join("reservation.json"),
        serde_json::to_vec_pretty(&r)?,
    )?;
    configure_roles(store, ids)?;
    let quota = format!("cm5/pool/quota/{}", r.tenant);
    for slot in &r.slots[..5] {
        put(
            store,
            &format!("cm5/pool/inventory/{}", slot.board),
            &slot.leaf,
        )?;
    }
    put(store, &quota, "six-v4")?;
    let incomplete = state(store)?;
    check(run, store, &r, Action::Reserve, "missing-board", false)?;
    ensure!(state(store)? == incomplete);
    let last = &r.slots[5];
    put(
        store,
        &format!("cm5/pool/inventory/{}", last.board),
        &last.leaf,
    )?;
    let mut left = r.clone();
    left.job = "1".repeat(64);
    left.epoch = NEXT.into();
    let mut right = left.clone();
    right.job = "2".repeat(64);
    right.epoch = LOST.into();
    right.tenant = "c".repeat(64);
    let before = state(store)?;
    check(run, store, &right, Action::Reserve, "no-quota", false)?;
    ensure!(state(store)? == before);
    put(store, &format!("cm5/pool/quota/{}", right.tenant), "six-v4")?;
    let a = launch(run, store, &left, Action::Reserve, "left")?;
    let b = launch(run, store, &right, Action::Reserve, "right")?;
    let won = verdict(run, "left", a)?;
    ensure!(won != verdict(run, "right", b)?);
    let (winner, loser) = if won {
        (&left, &right)
    } else {
        (&right, &left)
    };
    let held = state(store)?;
    ensure!(
        !held.contains(&loser.job)
            && held.matches("/grant\n").count() == 7
            && held.matches("cm5/pool/board/").count() == 6
    );
    check(run, store, loser, Action::Cancel, "wrong-cancel", false)?;
    // Disjoint inventory and leaves, same tenant. Only its quota conflicts.
    let mut disjoint = loser.clone();
    disjoint.tenant = winner.tenant.clone();
    for (i, slot) in disjoint.slots.iter_mut().enumerate() {
        slot.board = format!("{:064x}", i + 10);
        slot.leaf = format!("{:064x}", i + 20);
        put(
            store,
            &format!("cm5/pool/inventory/{}", slot.board),
            &slot.leaf,
        )?;
    }
    let unchanged = state(store)?;
    check(run, store, &disjoint, Action::Reserve, "quota-full", false)?;
    ensure!(state(store)? == unchanged);
    // A replacement certificate cannot free a board held by another tenant.
    disjoint.tenant = loser.tenant.clone();
    disjoint.slots[5].board = r.slots[5].board.clone();
    let inventory = format!("cm5/pool/inventory/{}", r.slots[5].board);
    put(store, &inventory, &disjoint.slots[5].leaf)?;
    let rotated = state(store)?;
    check(run, store, &disjoint, Action::Reserve, "board-held", false)?;
    ensure!(state(store)? == rotated);
    put(store, &inventory, &r.slots[5].leaf)?;
    let cancelled_id = winner.id()?;
    let query = winner.inspect_cancelled()?;
    fs::write(run.dir.join("cancelled.json"), serde_json::to_vec(winner)?)?;
    let cancelled = |name: &str, expected| {
        observe(run, store, &query, name, &winner.job, "cancelled", expected)
    };
    cancelled("cancel-active", None)?;
    launch(run, store, winner, Action::Cancel, "cancel")?.finish(12)?;
    cancelled("inspect-cancelled", Some(&cancelled_id))?;
    // Challenge one predicate at a time in the disposable fixture.
    for (kind, key) in [
        (
            "start",
            format!("cm5/worker/{}/start/{}", winner.slots[5].leaf, winner.epoch),
        ),
        ("fence", format!("cm5/pool/fence/{}", winner.job)),
        ("tenant", format!("cm5/pool/tenant/{}", winner.tenant)),
        ("grant", format!("cm5/{}/grant", winner.job)),
    ] {
        put(store, &key, "conflict")?;
        cancelled(&format!("cancel-{kind}"), None)?;
        ensure!(output(store.ctl("root").args(["del", &key]))? == "1");
    }
    cancelled("cancel-restored", Some(&cancelled_id))?;
    check(run, store, winner, Action::Reserve, "cancel-replay", false)?;
    let released = state(store)?;
    ensure!(
        !released.contains("/grant\n")
            && !released.contains("cm5/pool/board/")
            && !released.contains("cm5/pool/tenant/")
    );
    let query = r.transaction(Action::Inspect)?;
    inspect(run, store, &query, "before-reserve", None)?;
    launch(run, store, &r, Action::Reserve, "reserve")?.finish(12)?;
    inspect(run, store, &query, "inspect", Some(&r.id()?))?;
    cancelled("cancel-reused", None)?;
    let starts = r.transaction(Action::InspectStarts)?;
    let observed = snapshot(run, store, &starts, "snapshot-empty", |bytes| {
        r.check_starts(bytes)
    })?;
    ensure!(!observed.started_coordinator && observed.started_workers == 0);
    put(store, &quota, "paused")?;
    inspect(run, store, &query, "inspect-paused", None)?;
    inspect(run, store, &starts, "snapshot-paused", None)?;
    ensure!(r
        .check_starts(log(run, "snapshot-paused")?.as_bytes())
        .is_err());
    put(store, &quota, "six-v4")?;
    inspect(run, store, &query, "inspect-restored", Some(&r.id()?))?;
    check(run, store, &r, Action::Reserve, "duplicate", false)?;
    ensure!(state(store)?.contains(&format!("active-{}", r.id()?)));
    println!(
        "{}",
        json!({"reservation":r.id()?,"race_winners":1,"boards":6,"grants":7,"cancelled":winner.job,"quota_denied":true})
    );
    Ok(r)
}

pub(super) fn retire(
    run: &Run,
    store: &mut Cluster,
    r: &Reservation,
    ids: &[String],
) -> Result<()> {
    // Only after all guest processes and the coordinator have exited.
    let full = snapshot(
        run,
        store,
        &r.transaction(Action::InspectStarts)?,
        "snapshot-full",
        |bytes| r.check_starts(bytes),
    )?;
    ensure!(full.started_coordinator && full.started_workers == 63);
    let starts = worker_starts(store, ids, FIRST)?;
    inspect(
        run,
        store,
        &r.transaction(Action::Inspect)?,
        "inspect-started",
        None,
    )?;
    ensure!(starts.len() == 6 && starts.iter().all(|v| v.len() == 32));
    let before = state(store)?;
    ensure!(before.matches("/start/").count() == 7);
    // Reap all three local voters. Recover only from the original data
    // directories and compare every pool key before allowing release.
    let voters = voter_status(store)?;
    let (leader, _, _) = leader_index(&voters, &store.endpoints)?;
    for i in 0..3 {
        crash_member(store, (leader + i) % 3)?;
    }
    recover_members(run, store, &voters)?;
    ensure!(
        state(store)? == before,
        "allocation changed across voter recovery"
    );
    println!(
        "{}",
        json!({"recovered_allocation":r.id()?,"all_keys_equal":true})
    );
    check(run, store, r, Action::Cancel, "cancel-started", false)?;
    check(run, store, r, Action::Retire, "unfenced", false)?;
    ensure!(state(store)? == before);
    let fence = format!("cm5/pool/fence/{JOB}");
    put(store, &fence, &"0".repeat(64))?;
    check(run, store, r, Action::Retire, "wrong-fence", false)?;
    initial_fence(run, store, r)?;
    check(run, store, r, Action::Retire, "retire", true)?;
    observe(
        run,
        store,
        &r.transaction(Action::InspectRetired)?,
        "inspect-retired",
        JOB,
        "retired",
        Some(&r.id()?),
    )?;
    check(run, store, r, Action::Retire, "repeat-retire", false)?;
    let after = state(store)?;
    ensure!(
        after.contains(&format!("retired-{}", r.id()?))
            && !after.contains("/grant\n")
            && !after.contains("cm5/pool/board/")
            && !after.contains("cm5/pool/tenant/")
            && after.matches("/start/").count() == 7
            && worker_starts(store, ids, FIRST)? == starts
    );
    println!(
        "{}",
        json!({"retired":r.id()?,"starts_retained":7,"active_boards":0,"active_grants":0})
    );
    Ok(())
}

fn configure_roles(store: &Cluster, ids: &[String]) -> Result<()> {
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    for role in ["issuer", "fencer"] {
        admin(&["user", "add", role, "--no-password"])?;
        admin(&["role", "add", role])?;
        admin(&["user", "grant-role", role, role])?;
    }
    let fence = format!("cm5/pool/fence/{JOB}");
    admin(&["role", "grant-permission", "fencer", "readwrite", &fence])?;
    admin(&[
        "role",
        "grant-permission",
        "fencer",
        "read",
        &format!("cm5/pool/job/{JOB}"),
    ])?;
    admin(&[
        "role",
        "grant-permission",
        "issuer",
        "read",
        "cm5/",
        "--prefix",
    ])?;
    for scope in ["board", "tenant", "job"] {
        admin(&[
            "role",
            "grant-permission",
            "issuer",
            "write",
            &format!("cm5/pool/{scope}/"),
            "--prefix",
        ])?;
    }
    for job in [JOB.to_string(), "1".repeat(64), "2".repeat(64)] {
        admin(&[
            "role",
            "grant-permission",
            "issuer",
            "write",
            &format!("cm5/{job}/grant"),
        ])?;
    }
    for leaf in ids
        .iter()
        .cloned()
        .chain((20..26).map(|i| format!("{i:064x}")))
    {
        admin(&[
            "role",
            "grant-permission",
            "issuer",
            "write",
            &format!("cm5/worker/{leaf}/grant"),
        ])?;
    }
    for (role, key) in [
        ("issuer", fence),
        ("issuer", started(FIRST)),
        ("fencer", grant()),
        ("fencer", format!("cm5/pool/job/{JOB}")),
        ("fencer", format!("cm5/pool/fence/{}", "1".repeat(64))),
        ("alpha", grant()),
        ("worker-0", format!("cm5/pool/board/{:064x}", 1)),
    ] {
        let reply = store
            .ctl(role)
            .args(["put", &key, "unauthorized"])
            .output()?;
        ensure!(
            !reply.status.success()
                && String::from_utf8(reply.stderr)?.lines().last()
                    == Some("Error: etcdserver: permission denied"),
            "missing denial for {role} {key}"
        );
        println!("{}", json!({"denied_write":key,"role":role}));
    }
    Ok(())
}

fn inspect_fence(
    run: &Run,
    store: &Cluster,
    txn: &str,
    name: &str,
    expected: Option<&str>,
) -> Result<()> {
    let before = state(store)?;
    launch_as(run, store, txn, name, "fencer")?.finish(12)?;
    let reply = log(run, name)?;
    if let Some(id) = expected {
        ensure!(
            reply == format!("SUCCESS\n\ncm5/pool/fence/{JOB}\n{id}\n"),
            "unexpected {name}: {reply}"
        );
    } else {
        ensure!(
            reply.starts_with("FAILURE\n\n"),
            "unexpected {name}: {reply}"
        );
    }
    ensure!(
        state(store)? == before,
        "fence inspection changed state: {name}"
    );
    println!(
        "{}",
        json!({"fence_inspection":name,"observed":expected.is_some()})
    );
    Ok(())
}

fn record_fence(run: &Run, store: &Cluster, txn: &str, name: &str, accepted: bool) -> Result<()> {
    let before = state(store)?;
    launch_as(run, store, txn, name, "fencer")?.finish(12)?;
    let reply = log(run, name)?;
    if accepted {
        ensure!(reply == "SUCCESS\n\nOK\n", "unexpected {name}: {reply}");
    } else {
        ensure!(
            reply.starts_with("FAILURE\n\n"),
            "unexpected {name}: {reply}"
        );
        ensure!(
            state(store)? == before,
            "rejected fence changed state: {name}"
        );
    }
    println!("{}", json!({"fence_transaction":name,"accepted":accepted}));
    Ok(())
}

// Inject a conflicting assertion only in this disposable quorum. The
// operator transaction must not repair or overwrite an unexpected fence.
fn initial_fence(run: &Run, store: &Cluster, r: &Reservation) -> Result<()> {
    let txn = r.record_fence()?;
    record_fence(run, store, &txn, "fence-conflict", false)?;
    let query = r.inspect_fence()?;
    inspect_fence(run, store, &query, "read-conflicting-fence", None)?;
    let key = format!("cm5/pool/fence/{JOB}");
    ensure!(output(store.ctl("root").args(["del", &key]))? == "1");
    let mut stale = r.clone();
    stale.crl = if stale.crl == "0".repeat(64) {
        "1"
    } else {
        "0"
    }
    .repeat(64);
    record_fence(
        run,
        store,
        &stale.record_fence()?,
        "fence-other-allocation",
        false,
    )?;
    inspect_fence(run, store, &query, "read-absent-fence", None)?;
    // Archive stdout but discard the verdict. Recover from a fresh query.
    publish_fence(run, store, &txn, "fence-original", &r.id()?)?;
    inspect_fence(run, store, &query, "read-original-fence", Some(&r.id()?))?;
    record_fence(run, store, &txn, "fence-repeat", false)
}

fn submit(run: &Run, store: &Cluster, txn: &str, name: &str, expected: bool) -> Result<()> {
    let before = state(store)?;
    ensure!(
        verdict(run, name, launch_txn(run, store, txn, name)?)? == expected,
        "unexpected verdict {name}"
    );
    if !expected {
        ensure!(state(store)? == before, "state changed after {name}");
    }
    println!("{}", json!({"operation":name,"accepted":expected}));
    Ok(())
}

pub(super) fn handoff(
    run: &Run,
    store: &Cluster,
    source: &Reservation,
    checkpoint: String,
    crl: String,
    unstarted: usize,
) -> Result<Handoff> {
    let h = Handoff {
        previous: Vec::new(),
        source: source.clone(),
        epoch: if unstarted != 0 { LOST } else { NEXT }.into(),
        checkpoint,
        crl,
    };
    fs::write(run.dir.join("handoff.json"), serde_json::to_vec_pretty(&h)?)?;
    let txn = h.resume()?;
    let fence = format!("cm5/pool/fence/{JOB}");
    submit(run, store, &txn, "missing-fence", false)?;
    put(store, &fence, &"0".repeat(64))?;
    submit(run, store, &txn, "wrong-fence", false)?;
    initial_fence(run, store, source)?;
    let quota = format!("cm5/pool/quota/{}", source.tenant);
    put(store, &quota, "paused")?;
    submit(run, store, &txn, "paused", false)?;
    put(store, &quota, "six-v4")?;
    let inventory = format!("cm5/pool/inventory/{}", source.slots[5].board);
    put(store, &inventory, "rotated")?;
    submit(run, store, &txn, "rotated", false)?;
    put(store, &inventory, &source.slots[5].leaf)?;
    let query = h.inspect()?;
    inspect(run, store, &query, "before-resume", None)?;
    launch_txn(run, store, &txn, "resume-job")?.finish(12)?;
    inspect(run, store, &query, "inspect-resumed", Some(&h.id()?))?;
    let mut wrong = h.clone();
    wrong.checkpoint = "0".repeat(64);
    inspect(
        run,
        store,
        &wrong.inspect()?,
        "inspect-wrong-snapshot",
        None,
    )?;
    put(store, &inventory, "rotated")?;
    inspect(run, store, &query, "inspect-rotated", None)?;
    put(store, &inventory, &source.slots[5].leaf)?;
    inspect(run, store, &query, "inspect-recovered", Some(&h.id()?))?;
    let held = state(store)?;
    ensure!(
        held.matches("/start/").count() == 7
            && held.matches("/grant\n").count() == 7
            && held.matches(&h.id()?).count() == 8
    );
    submit(run, store, &txn, "repeated", false)?;
    submit(
        run,
        store,
        &source.transaction(Action::Retire)?,
        "old-release",
        false,
    )?;
    submit(run, store, &h.retire()?, "early-release", false)?;
    println!(
        "{}",
        json!({"handoff":h.id()?,"checkpoint":h.checkpoint,"boards":6})
    );
    let mut current = h;
    for i in 0..unstarted {
        let epoch = if i + 1 == unstarted {
            NEXT.into()
        } else {
            format!("{:032x}", i + 4)
        };
        current = replace_unstarted(run, store, &current, epoch)?;
    }
    if unstarted == 7 {
        let error = current
            .retry_unstarted("a".repeat(32))
            .err()
            .context("accepted ninth handoff")?;
        ensure!(error.to_string() == "handoff limit reached");
        println!("{}", json!({"refused":9,"reason":error.to_string()}));
    }
    Ok(current)
}

// The first replacement was committed and inspected, but no launch
// credentials were used. It must still be excluded by the fencer.
fn replace_unstarted(
    run: &Run,
    store: &Cluster,
    prior: &Handoff,
    epoch: String,
) -> Result<Handoff> {
    let next = prior.retry_unstarted(epoch)?;
    let index = prior.previous.len();
    let label = |name: &str| {
        if index == 0 {
            name.to_owned()
        } else {
            format!("{name}-{}", index + 2)
        }
    };
    fs::write(
        run.dir.join(&label("unstarted.json")),
        serde_json::to_vec_pretty(&next)?,
    )?;
    let observed = resumed_snapshot(run, store, prior, &label("snapshot-unstarted"))?;
    ensure!(!observed.started_coordinator && observed.started_workers == 0);
    let txn = next.resume()?;
    submit(run, store, &txn, &label("stale-unstarted-fence"), false)?;
    record_fence(
        run,
        store,
        &prior.record_fence()?,
        &label("fence-unstarted"),
        true,
    )?;
    let mut wrong = next.clone();
    wrong.previous[index].started_coordinator = true;
    ensure!(wrong.id()? != next.id()?);
    submit(
        run,
        store,
        &wrong.resume()?,
        &label("invented-coordinator"),
        false,
    )?;
    wrong.previous[index].started_workers = 63;
    submit(
        run,
        store,
        &wrong.resume()?,
        &label("invented-fleet"),
        false,
    )?;
    wrong = next.clone();
    wrong.checkpoint = "0".repeat(64);
    ensure!(wrong.resume().is_err());
    for old in &mut wrong.previous {
        old.checkpoint = wrong.checkpoint.clone();
    }
    submit(
        run,
        store,
        &wrong.resume()?,
        &label("substituted-input"),
        false,
    )?;
    submit(run, store, &txn, &label("replace-unstarted"), true)?;
    submit(run, store, &txn, &label("unstarted-replay"), false)?;
    submit(
        run,
        store,
        &prior.retire()?,
        &label("unstarted-retire"),
        false,
    )?;
    inspect(
        run,
        store,
        &next.inspect()?,
        &label("inspect-replacement"),
        Some(&next.id()?),
    )?;
    let held = state(store)?;
    ensure!(
        held.matches("/start/").count() == 7
            && held.matches("/grant\n").count() == 7
            && held.matches(&next.id()?).count() == 8
    );
    println!(
        "{}",
        json!({"unstarted":prior.id()?,"successor":next.id()?,"saved":next.checkpoint,"starts":7})
    );
    Ok(next)
}

pub(super) fn finish_handoff(run: &Run, store: &Cluster, h: &Handoff) -> Result<()> {
    let full = resumed_snapshot(run, store, h, "snapshot-final")?;
    ensure!(full.started_coordinator && full.started_workers == 63);
    let txn = h.retire()?;
    let starts = 14
        + h.previous
            .iter()
            .map(|s| usize::from(s.started_coordinator) + s.started_workers.count_ones() as usize)
            .sum::<usize>();
    inspect(run, store, &h.inspect()?, "inspect-resumed-started", None)?;
    submit(run, store, &txn, "stale-fence", false)?;
    let fence_query = h.inspect_fence()?;
    inspect_fence(run, store, &fence_query, "read-predecessor-fence", None)?;
    inspect_fence(
        run,
        store,
        &h.source.inspect_fence()?,
        "read-inactive-original",
        None,
    )?;
    publish_fence(run, store, &h.record_fence()?, "fence-resumed", &h.id()?)?;
    inspect_fence(
        run,
        store,
        &fence_query,
        "read-resumed-fence",
        Some(&h.id()?),
    )?;
    record_fence(
        run,
        store,
        &h.source.record_fence()?,
        "fence-stale-original",
        false,
    )?;
    record_fence(
        run,
        store,
        &h.record_fence()?,
        "fence-repeat-resumed",
        false,
    )?;
    let query = h.inspect_retired()?;
    let id = h.id()?;
    let terminal =
        |name: &str, expected| observe(run, store, &query, name, JOB, "retired", expected);
    terminal("inspect-before-retirement", None)?;
    // Retain stdout for audit only. Reconcile via a fresh issuer transaction.
    launch_txn(run, store, &txn, "retire-resumed")?.finish(12)?;
    terminal("inspect-retired", Some(&id))?;
    record_fence(run, store, &h.record_fence()?, "fence-after-retire", false)?;
    inspect_fence(run, store, &fence_query, "read-retired-fence", None)?;
    submit(run, store, &txn, "retire-replay", false)?;
    let after = state(store)?;
    ensure!(
        after.contains(&format!("retired-{}", h.id()?))
            && !after.contains("/grant\n")
            && !after.contains("cm5/pool/board/")
            && !after.contains("cm5/pool/tenant/")
            && after.matches("/start/").count() == starts
    );
    // Disposable quorum only. Inject reuse after checking all keys were free.
    for (kind, key) in [
        (
            "board",
            format!("cm5/pool/board/{}", h.source.slots[0].board),
        ),
        ("tenant", format!("cm5/pool/tenant/{}", h.source.tenant)),
        ("grant", format!("cm5/{JOB}/grant")),
    ] {
        put(store, &key, "other-allocation")?;
        terminal(&format!("inspect-reused-{kind}"), None)?;
        ensure!(output(store.ctl("root").args(["del", &key]))? == "1");
    }
    ensure!(state(store)? == after);
    terminal("inspect-restored-retirement", Some(&id))?;
    println!("{}", json!({"retired":h.id()?,"starts":starts,"holds":0}));
    Ok(())
}

pub(super) fn repeat_handoff(
    run: &Run,
    store: &Cluster,
    prior: &Handoff,
    checkpoint: String,
    partial: bool,
) -> Result<Handoff> {
    use crate::cm5_reservation::Step;
    let observed = resumed_snapshot(run, store, prior, "snapshot-recovery")?;
    ensure!(
        observed.started_coordinator && observed.started_workers == if partial { 7 } else { 63 }
    );
    let mut next = prior.clone();
    next.previous.push(Step {
        started_coordinator: observed.started_coordinator,
        started_workers: observed.started_workers,
        epoch: prior.epoch.clone(),
        crl: prior.crl.clone(),
        checkpoint: prior.checkpoint.clone(),
    });
    next.epoch = LOST.into();
    next.checkpoint = checkpoint;
    fs::write(
        run.dir.join("repeat.json"),
        serde_json::to_vec_pretty(&next)?,
    )?;
    let txn = next.resume()?;
    submit(run, store, &txn, "stale-source-fence", false)?;
    record_fence(run, store, &prior.record_fence()?, "fence-prior", true)?;
    if partial {
        let mut hidden = next.clone();
        hidden.previous[0].started_coordinator = false;
        hidden.previous[0].started_workers = 0;
        submit(run, store, &hidden.resume()?, "hidden-starts", false)?;
        for (mask, label) in [
            (63, "all-started"),
            (3, "missing-start"),
            (11, "wrong-slots"),
        ] {
            let mut wrong = next.clone();
            wrong.previous[0].started_workers = mask;
            submit(run, store, &wrong.resume()?, label, false)?;
        }
    }
    let mut forged = next.clone();
    forged.previous[0].checkpoint = "0".repeat(64);
    if partial {
        forged.checkpoint = forged.previous[0].checkpoint.clone();
    }
    submit(run, store, &forged.resume()?, "wrong-parent", false)?;
    submit(run, store, &txn, "second-transfer", true)?;
    submit(run, store, &txn, "second-replay", false)?;
    submit(run, store, &prior.retire()?, "obsolete-release", false)?;
    inspect(
        run,
        store,
        &next.inspect()?,
        "inspect-second",
        Some(&next.id()?),
    )?;
    let held = state(store)?;
    ensure!(
        held.matches("/start/").count() == if partial { 11 } else { 14 }
            && held.matches("/grant\n").count() == 7
            && held.matches(&next.id()?).count() == 8
    );
    println!(
        "{}",
        json!({"second_handoff":next.id()?,"checkpoint":next.checkpoint,"boards":6})
    );
    Ok(next)
}

#[path = "fence_cut.rs"]
mod fence_cut;

fn publish_fence(run: &Run, store: &Cluster, txn: &str, name: &str, id: &str) -> Result<()> {
    match std::env::var("CM5_FENCE_CUT") {
        Err(std::env::VarError::NotPresent) => {
            launch_as(run, store, txn, name, "fencer")?.finish(12)
        }
        Ok(value) if value == "1" => fence_cut::submit(run, store, txn, name, id),
        _ => bail!("invalid CM5_FENCE_CUT"),
    }
}

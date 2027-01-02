// SPDX-License-Identifier: BSD-2-Clause
//! Fenced Linux restart after a durable, uncredited tile.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::process::ExitStatusExt;

const LABELS: [&str; 6] = ["arm0", "x86-1", "arm2", "x86-3", "arm4", "x86-5"];

#[test]
#[ignore = "requires the mixed guest lab, three voters and software Vulkan"]
fn restart_cpu() -> Result<()> {
    restart(1, Recovery::Local)
}

#[test]
#[ignore = "requires the mixed guest lab, three voters and software Vulkan"]
fn restart_vulkan() -> Result<()> {
    restart(2, Recovery::Local)
}

#[test]
#[ignore = "requires the mixed guest lab with a disposable checkpoint"]
fn restart_damage() -> Result<()> {
    restart(2, Recovery::Damage)
}

#[test]
#[ignore = "requires the mixed guest lab and separate tmpfs"]
fn restart_transfer() -> Result<()> {
    restart(2, Recovery::Transfer)
}

#[test]
#[ignore = "requires the mixed guest lab and a signed policy rotation"]
fn restart_policy() -> Result<()> {
    restart(2, Recovery::Pinned)
}

#[test]
#[ignore = "requires mixed guests, independent worker lists and a three-voter quorum"]
fn restart_lists() -> Result<()> {
    restart(2, Recovery::Lists)
}

#[test]
#[ignore = "requires mixed guests and confirmed v4 checkpoint transfer"]
fn restart_confirm() -> Result<()> {
    restart(2, Recovery::Confirm)
}

#[test]
#[ignore = "requires confirmed v4 transfer after the last durable tile"]
fn restart_complete() -> Result<()> {
    restart(2, Recovery::Complete)
}

#[test]
#[ignore = "requires confirmed v4 transfer and a guest power cut before finish"]
fn restart_unconfirmed() -> Result<()> {
    restart(2, Recovery::Unconfirmed)
}

#[test]
#[ignore = "requires three mixed Linux fleets and two v4 transfers"]
fn restart_repeat() -> Result<()> {
    restart(2, Recovery::Repeat)
}

#[test]
#[ignore = "requires a partial mixed Linux fleet and two confirmed handoffs"]
fn restart_partial() -> Result<()> {
    restart(2, Recovery::Partial)
}

#[test]
#[ignore = "requires a mixed Linux fleet and an unstarted replacement"]
fn restart_unstarted() -> Result<()> {
    restart(2, Recovery::Unstarted)
}

#[test]
#[ignore = "requires a mixed Linux fleet and eight fenced transfers"]
fn restart_eight() -> Result<()> {
    restart(2, Recovery::Eight)
}

#[derive(PartialEq)]
enum Recovery {
    Eight,
    Unstarted,
    Local,
    Damage,
    Transfer,
    Pinned,
    Lists,
    Confirm,
    Repeat,
    Partial,
    Complete,
    Unconfirmed,
}

fn denied_worker(
    phase: &Run,
    store: &Cluster,
    kernel: &Path,
    root: &Path,
    slot: usize,
    label: &str,
    scenario: Scenario,
    spent: bool,
) -> Result<String> {
    let (mut guest, voter, job) = launch_vm(phase, kernel, root, scenario, slot, label)?;
    relay(
        accept(&voter, &mut guest)?,
        TcpStream::connect(
            store.endpoints[0]
                .strip_prefix("https://")
                .context("voter")?,
        )?,
    )?;
    // guestfwd establishes a host socket at boot, even without a guest
    // connection. Verify that no TLS byte travelled over that socket.
    let contact = accept(&job, &mut guest)?;
    guest.finish(20)?;
    contact.set_read_timeout(Some(Duration::from_secs(2)))?;
    ensure!(contact.peek(&mut [0; 1])? == 0);
    let text = log(phase, label)?;
    let boot = denial_boot(&text, label, slot, spent)?;
    println!(
        "{}",
        json!({"denied_worker":label,"spent":spent,"slot":slot,"job_bytes":0})
    );
    Ok(boot)
}

fn denial_boot(text: &str, label: &str, slot: usize, spent: bool) -> Result<String> {
    let local = if label == "old-local" { 16 } else { 17 };
    let received = if label == "old-received" { 17 } else { 18 };
    let arch = if slot % 2 == 0 { "aarch64" } else { "x86_64" };
    ensure!(
        text.lines()
            .filter(|l| l.starts_with("CM5_STATE"))
            .eq([format!(
                "CM5_STATE restored local {local} received {received}"
            )])
            && text
                .lines()
                .filter(|l| l.starts_with("CM5_ARCH"))
                .eq([format!("CM5_ARCH {arch}")])
    );
    let reason = if spent {
        "worker start already consumed"
    } else {
        "worker rejected unconfirmed quorum start"
    };
    ensure!(
        text.lines().any(|l| l == reason)
            && text
                .lines()
                .filter(|l| l.starts_with("CM5_EXIT"))
                .eq(["CM5_EXIT 2"])
            && ![
                "started_epoch",
                "CM5_PROBE",
                "CM5_SHADER_READY",
                "CM5_DISPATCH"
            ]
            .iter()
            .any(|s| text.contains(s)),
        "{label}: {text}"
    );
    let boot = text
        .lines()
        .find_map(|l| l.strip_prefix("CM5_BOOT "))
        .context("denial boot")?;
    ensure!(boot.len() == 36);
    Ok(boot.to_owned())
}

fn starts(store: &Cluster, ids: &[String], epoch: &str, workers: usize) -> Result<Vec<Value>> {
    let mut rows = epoch_records(store, &ids[..workers], epoch)?;
    for id in &ids[workers..] {
        let reply: Value = serde_json::from_str(&output(store.ctl("root").args([
            "get",
            &format!("cm5/worker/{id}/start/{epoch}"),
            "-w",
            "json",
        ]))?)?;
        ensure!(
            reply["header"]["revision"].as_u64().is_some_and(|n| n > 0)
                && reply["kvs"].is_null()
                && (reply["count"].is_null() || reply["count"] == 0)
        );
        rows.push(Value::Null);
    }
    let owner: Value = serde_json::from_str(&output(store.ctl("root").args([
        "get",
        &started(epoch),
        "-w",
        "json",
    ]))?)?;
    let row = &owner["kvs"][0];
    ensure!(
        row["version"] == 1
            && row["create_revision"].as_u64().is_some_and(|v| v > 0)
            && row["mod_revision"] == row["create_revision"]
    );
    rows.push(row.clone());
    ensure!(
        rows.iter()
            .filter_map(|r| r["value"].as_str())
            .collect::<BTreeSet<_>>()
            .len()
            == workers + 1
    );
    Ok(rows)
}

fn snapshot(dir: &Path, roster: &str) -> Result<BTreeMap<String, [u8; 32]>> {
    let mut saved = BTreeMap::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        ensure!(entry.file_type()?.is_file());
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| anyhow::anyhow!("invalid checkpoint name"))?;
        let data = fs::read(entry.path())?;
        if name != roster {
            ensure!(data.len() == 32768 + 32);
        }
        saved.insert(name, Sha256::digest(&data).into());
    }
    ensure!(saved.contains_key(roster));
    Ok(saved)
}

fn coordinator(
    keys: &Path,
    dir: &Path,
    checkpoint: &Path,
    permit: &Path,
    pins: &Path,
    resume: bool,
) -> Command {
    let mut cmd = participant(keys, None, 0, "field.spv", "./restart-coordinator");
    cmd.env("CM5_PERMIT_DIR", permit)
        .env("CM5_CRL_STATE", dir.join("policy"))
        .env("CM5_CHECKPOINT", checkpoint)
        .env("CM5_CHECKPOINT_JOB", if resume { JOB } else { "new" })
        .env("CM5_WORKER_DIGESTS", pins);
    cmd
}

fn restart(map: usize, recovery: Recovery) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let damage = recovery == Recovery::Damage;
    let loss = recovery == Recovery::Unconfirmed;
    let partial = recovery == Recovery::Partial;
    let repeat = partial || recovery == Recovery::Repeat;
    let atomic = repeat
        || matches!(
            recovery,
            Recovery::Confirm | Recovery::Unstarted | Recovery::Eight
        );
    let confirm = repeat
        || loss
        || matches!(
            recovery,
            Recovery::Confirm | Recovery::Complete | Recovery::Unstarted | Recovery::Eight
        );
    let cut = if loss || recovery == Recovery::Complete {
        24
    } else {
        12
    };
    let version = if confirm { 4 } else { 3 };
    let roster = format!("members.quorum.v{version}");
    let lists = confirm || recovery == Recovery::Lists;
    let pinned = lists || recovery == Recovery::Pinned;
    let transfer = pinned || recovery == Recovery::Transfer;
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let kernel = fs::canonicalize(std::env::var("CM5_RACE_KERNEL")?)?;
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let dir = root.join("restart");
    for path in [&dir, &dir.join("checkpoint"), &dir.join("policy")] {
        fs::DirBuilder::new().mode(0o700).create(path)?;
    }
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    let roles: Vec<_> = (0..6).map(|i| format!("worker-{i}")).collect();
    let mut principals = vec!["root", "controller", "alpha", "beta", "observer"];
    if atomic {
        principals.extend(["issuer", "fencer"]);
    }
    let mut ids = Vec::new();
    for role in &roles {
        principals.push(role);
        ids.push(leaf_id(&keys, role)?);
    }
    let store = Cluster::bootstrap(&run, "cm5-restart", false, &principals)?;
    setup_workers(&store, &ids)?;
    let pin = leaf_id(&keys, "coordinator")?;
    let reservation = if atomic {
        Some(atomic::issue(
            &run,
            &store,
            &ids,
            &pin,
            &format!("{:x}", Sha256::digest(fs::read(keys.join("current.der"))?)),
        )?)
    } else {
        None
    };
    let mut resumed = None;
    let mut checkpoint = run.dir.join("checkpoint");
    let remote = transfer
        .then(|| private_dir().tempdir_in("/dev/shm"))
        .transpose()?;
    let mut boots = BTreeSet::new();
    let mut saved = BTreeMap::new();
    let mut prior_starts: Vec<(&str, Vec<Value>)> = Vec::new();
    let mut preserved = Vec::new();
    let mut recovered = BTreeSet::new();
    let mut dispatched = [0usize; 6];
    let mut fenced: Option<Instant> = None;
    let mut damaged = String::new();
    let width = |epoch: &str| if partial && epoch == NEXT { 3 } else { 6 };
    for turn in 0..if repeat { 3 } else { 2 } {
        let resume = turn != 0;
        let second = turn == 2;
        let crash = !resume || (repeat && !second);
        let interrupted = partial && turn == 1;
        let map = if !partial && repeat && !resume {
            1
        } else {
            map
        };
        let (name, epoch, mode, role, mut scenario) = if second {
            ("second-resume", LOST, "resume", "beta", Scenario::Resume)
        } else if resume {
            ("resume", NEXT, "resume", "beta", Scenario::Resume)
        } else {
            ("initial", FIRST, "new", "alpha", Scenario::Vulkan)
        };
        let phase = Run {
            root: run.root.clone(),
            dir: run.dir.join(name),
            start: Instant::now(),
        };
        fs::create_dir(&phase.dir)?;
        let private = private_dir().tempdir_in(&keys)?;
        let pins = private.path().join("pins");
        let delivered = if resume { "fresh.der" } else { "current.der" };
        if lists {
            scenario = Scenario::Lists {
                epoch,
                local: "current.der",
                received: delivered,
                bind: true,
                confirm,
            };
        }
        let mut challenges = BTreeSet::new();
        let mut binaries = String::new();
        for (i, id) in ids.iter().enumerate() {
            let p = if reservation.is_some() {
                scoped_profile(&store, &format!("worker-{i}"), epoch, 0, id)?
            } else if lists {
                let local = Sha256::digest(fs::read(keys.join("current.der"))?);
                let received = Sha256::digest(fs::read(keys.join(delivered))?);
                let value =
                    format!("worker-v{version}-{epoch}-{pin}-{JOB}-lists-{local:x}-{received:x}");
                put_worker_grant(&store, i, id, epoch, &value)?
            } else {
                issue_worker(&store, i, id, epoch, Some(&pin), Some(JOB))?
            };
            if lists && resume && i < 5 {
                let (label, local, received, bind) = match i {
                    0 => ("old-local", "old.der", "fresh.der", true),
                    1 => ("old-received", "current.der", "current.der", true),
                    2 => ("conflict-received", "current.der", "other18.der", true),
                    3 => ("no-selector", "current.der", "fresh.der", false),
                    _ => ("conflict-local", "conflict.der", "fresh.der", true),
                };
                let probe = Scenario::Lists {
                    epoch,
                    local,
                    received,
                    bind,
                    confirm,
                };
                let temp = private_dir().tempdir_in(&keys)?;
                image(
                    &phase,
                    &keys,
                    p.path(),
                    id,
                    Some(&pin),
                    &temp.path().join(i.to_string()),
                    i,
                    probe,
                )?;
                let record = |suffix: &str| -> Result<Value> {
                    let key = format!("cm5/worker/{id}/{suffix}");
                    let reply: Value = serde_json::from_str(&output(
                        store.ctl("root").args(["get", &key, "-w", "json"]),
                    )?)?;
                    ensure!(reply["header"]["revision"].as_u64().is_some_and(|r| r > 0));
                    Ok(reply["kvs"].clone())
                };
                let issued = record("grant")?;
                ensure!(issued[0]["mod_revision"].as_u64().is_some_and(|v| v > 0));
                ensure!(challenges.insert(denied_worker(
                    &phase,
                    &store,
                    &kernel,
                    temp.path(),
                    i,
                    label,
                    probe,
                    false
                )?));
                ensure!(record("grant")? == issued && record(&format!("start/{epoch}"))?.is_null());
            }
            image(
                &phase,
                &keys,
                p.path(),
                id,
                Some(&pin),
                &private.path().join(i.to_string()),
                i,
                scenario,
            )?;
            let bin = if scenario.arm(i) {
                "race-pool-arm"
            } else {
                "race-pool"
            };
            binaries.push_str(&format!(
                "{:x}\n",
                Sha256::digest(fs::read(run.root.join(bin))?)
            ));
        }
        fs::write(&pins, binaries)?;
        let profile = profile(&store, role, epoch, 0)?;
        let rotating = pinned && resume;
        let revision = if rotating { 18 } else { 17 };
        let list = keys.join(if rotating { "fresh.der" } else { "current.der" });
        let suffix = if confirm { "-v4" } else { "" };
        let mut authorization = format!("{mode}{suffix}-{epoch}");
        if pinned {
            authorization.push_str(&format!("-crl-{:x}", Sha256::digest(fs::read(&list)?)));
        }
        if reservation.is_some() {
            ensure!(
                output(
                    store
                        .ctl("root")
                        .args(["get", &grant(), "--print-value-only"])
                )? == authorization
            );
        } else {
            ensure!(output(store.ctl("root").args(["put", &grant(), &authorization]))? == "OK");
        }
        let active = if rotating {
            remote.as_ref().context("transfer")?.path()
        } else {
            run.dir.as_path()
        };
        let launch = || {
            let mut cmd = coordinator(&keys, active, &checkpoint, profile.path(), &pins, resume);
            cmd.env("CM5_CRL", &list);
            if confirm {
                cmd.env("CM5_FINISH_ACK", "1");
            }
            cmd
        };
        if pinned {
            let permit = profile.path().join("grant");
            let original = fs::read_to_string(&permit)?;
            let prefix = original.strip_suffix('\n').context("permit line")?;
            let bound = format!("{prefix} crl\n");
            let lookup = |key: &str| -> Result<Value> {
                Ok(serde_json::from_str(&output(
                    store.ctl("root").args(["get", key, "-w", "json"]),
                )?)?)
            };
            let issued = lookup(&grant())?["kvs"][0].clone();
            ensure!(issued["mod_revision"].as_u64().is_some_and(|n| n > 0));
            ensure!(
                output(
                    store
                        .ctl("root")
                        .args(["get", &grant(), "--print-value-only"])
                )? == authorization
            );
            let unchanged = || -> Result<()> {
                let start = lookup(&started(epoch))?;
                ensure!(
                    start["header"]["revision"].as_u64().is_some_and(|n| n > 0)
                        && start["kvs"].is_null()
                        && (start["count"].is_null() || start["count"] == 0)
                );
                ensure!(lookup(&grant())?["kvs"][0] == issued);
                Ok(())
            };
            unchanged()?;
            println!(
                "{}",
                json!({"grant":authorization,"grant_revision":issued["mod_revision"],"policy_revision":revision})
            );
            let deny = |label: &str, mut cmd: Command, reason: &str| -> Result<()> {
                let status = phase.launch(&mut cmd, label)?.finish_status(12)?;
                let text = log(&phase, label)?;
                ensure!(
                    status.code() == Some(2)
                        && text.starts_with("checkpoint rejected ")
                        && text.contains(reason)
                        && !text.contains("started_epoch")
                        && !text.contains("\"port\""),
                    "{label}: {text}"
                );
                unchanged()?;
                println!("{}", json!({"epoch":epoch,"denied":label,"unspent":true}));
                Ok(())
            };
            let state = active.join("policy");
            if resume && !second {
                fs::DirBuilder::new().mode(0o700).create(&state)?;
                fs::write(&permit, &bound)?;
                deny("missing", launch(), "private_record")?;
                if confirm {
                    let mut downgraded = launch();
                    downgraded.env_remove("CM5_FINISH_ACK");
                    deny("wire-downgrade", downgraded, "absent(dir, formats[i])")?;
                }
                ensure!(fs::read_dir(&state)?.next().is_none());
                // Supply an independent, valid but old floor, like a restored
                // policy volume. Use a disposable copy for the conflicting CRL.
                let old = run.dir.join("policy/crl.v2");
                fs::copy(&old, state.join("crl.v2"))?;
                let alternate = private_dir().tempdir_in(active)?;
                fs::copy(&old, alternate.path().join("crl.v2"))?;
                let mut conflict = launch();
                conflict
                    .env("CM5_CRL_STATE", alternate.path())
                    .env("CM5_CRL", keys.join("other18.der"));
                deny("conflict", conflict, "unconfirmed quorum start")?;
                check_revision(
                    &fs::read(alternate.path().join("crl.v2"))?,
                    &fs::read(keys.join("other18.der"))?,
                    18,
                )?;
                let mut stale = launch();
                stale.env("CM5_CRL", keys.join("current.der"));
                deny("stale", stale, "unconfirmed quorum start")?;
                ensure!(
                    fs::read(state.join("crl.v2"))? == fs::read(&old)?
                        && snapshot(&checkpoint, &roster)? == saved
                );
            }
            fs::write(&permit, format!("{prefix} crlX\n"))?;
            deny("malformed", launch(), "revision &&")?;
            fs::write(&permit, &original)?;
            let mut downgrade = launch();
            // Never use an unsuccessful contender to advance the winning volume.
            let isolated = private_dir().tempdir_in(active)?;
            if resume {
                fs::copy(state.join("crl.v2"), isolated.path().join("crl.v2"))?;
            }
            downgrade.env("CM5_CRL_STATE", isolated.path());
            deny("downgrade", downgrade, "unconfirmed quorum start")?;
            fs::write(&permit, &bound)?;
            if second {
                check_revision(&fs::read(state.join("crl.v2"))?, &fs::read(&list)?, 18)?;
            } else if resume {
                check_revision(
                    &fs::read(state.join("crl.v2"))?,
                    &fs::read(keys.join("current.der"))?,
                    17,
                )?;
            }
        }
        let mut cmd = launch();
        if crash && !interrupted {
            cmd.env("CM5_KILL_AFTER_SAVE", format!("{map}/{cut}"));
        } else if loss {
            cmd.env("CM5_STOP_BEFORE_FINISH", "1");
        }
        let mut owner = phase.launch(&mut cmd, "coordinator")?;
        let addr = port(&phase)?;
        let mut nodes = Vec::new();
        for (slot, label) in LABELS.iter().take(width(epoch)).enumerate() {
            nodes.push(launch_vm(
                &phase,
                &kernel,
                private.path(),
                scenario,
                slot,
                label,
            )?);
        }
        for (vm, voter, _) in &mut nodes {
            relay(
                accept(voter, vm)?,
                TcpStream::connect(
                    store.endpoints[0]
                        .strip_prefix("https://")
                        .context("voter")?,
                )?,
            )?;
        }
        let mut contacts = Vec::new();
        for (vm, _, job) in &mut nodes {
            contacts.push(worker_relay(accept(job, vm)?, addr)?);
        }
        for contact in contacts {
            ensure!(contact
                .join()
                .map_err(|_| anyhow::anyhow!("relay panic"))??);
        }
        if interrupted {
            // Stop only after real TLS joins, before the coordinator can
            // observe the missing half of the cohort or begin either map.
            for _ in 0..500 {
                let text = log(&phase, "coordinator")?;
                if (0..3).all(|slot| text.contains(&format!("joined {slot} after map 0"))) {
                    owner.0.kill()?;
                    break;
                }
                ensure!(owner.0.try_wait()?.is_none(), "early coordinator exit");
                sleep(Duration::from_millis(10));
            }
        }
        if resume && loss {
            let pid = wait_stopped(&mut owner)?;
            let output = log(&phase, "coordinator")?;
            ensure!(
                output.lines().last() == Some("CM5_BEFORE_FINISH")
                    && output.matches("\"verified\":true").count() == 2
            );
            let victim = &mut nodes[2].0;
            victim.0.kill()?;
            ensure!(victim.finish_status(5)?.signal() == Some(libc::SIGKILL));
            println!("{}", json!({"killed_slot":2,"after_verified_maps":2}));
            // SAFETY: wait_stopped checked our direct coordinator child.
            ensure!(unsafe { libc::kill(pid, libc::SIGCONT) } == 0);
        }
        let status = owner.finish_status(70)?;
        if !crash {
            println!(
                "{}",
                json!({"observed_crash_to_coordinator_exit_ms":fenced.context("missing crash")?.elapsed().as_millis(),"exit":status.code()})
            );
            ensure!(
                status.code()
                    == Some(if damage {
                        2
                    } else if loss {
                        3
                    } else {
                        0
                    }),
                "unexpected resume status: {status}"
            );
            for (slot, (guest, _, _)) in nodes.iter_mut().enumerate() {
                if !loss || slot != 2 {
                    guest.finish(20)?;
                }
            }
        } else {
            ensure!(
                status.signal() == Some(libc::SIGKILL),
                "missing injected crash: {status}"
            );
            fenced = Some(Instant::now());
            // Reap every original VM before issuing any replacement grant.
            for (guest, _, _) in &mut nodes {
                if guest.0.try_wait()?.is_none() {
                    guest.0.kill()?;
                }
                guest.finish_status(10)?;
            }
        }
        let text = log(&phase, "coordinator")?;
        ensure!(
            text.starts_with(&format!("{{\"started_epoch\":\"{epoch}\"}}\n"))
                && if interrupted {
                    text.matches("joined ").count() == 3
                        && !text.contains("checkpoint_job")
                        && !text.contains("CM5_POLICY ready")
                } else {
                    text.contains(&format!("\"checkpoint_job\":\"{JOB}\""))
                }
        );
        for (slot, label) in LABELS.iter().take(width(epoch)).enumerate() {
            let guest = log(&phase, label)?;
            let boot = guest
                .lines()
                .find_map(|l| l.strip_prefix("CM5_BOOT "))
                .context("boot")?;
            ensure!(boot.len() == 36 && boots.insert(boot.to_owned()));
            if lists {
                ensure!(guest.contains(&format!("CM5_STATE restored local 17 received {revision}")));
            }
            ensure!(
                guest.contains(&format!("\"started_epoch\":\"{epoch}\""))
                    && if interrupted {
                        !guest.contains("CM5_DISPATCH") && !guest.contains("CM5_POLICY applied")
                    } else {
                        guest.contains(&format!("CM5_POLICY applied 1 {revision} {slot}"))
                    }
            );
            if !crash {
                if loss && slot == 2 {
                    ensure!(
                        guest.contains("CM5_POLICY applied 2 18 2")
                            && !guest.contains("CM5_EXIT")
                            && !guest.contains("CM5_DISPATCH")
                    );
                    continue;
                }
                ensure!(
                    guest
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq([if damage { "CM5_EXIT 2" } else { "CM5_EXIT 0" }])
                        && guest.contains(&format!("CM5_POLICY applied 2 {revision} {slot}"))
                );
                for line in guest.lines().filter(|l| l.starts_with("CM5_DISPATCH")) {
                    let offset = line
                        .strip_prefix("CM5_DISPATCH 2 ")
                        .and_then(|s| s.strip_suffix(" 8192 0"))
                        .context("invalid dispatch")?
                        .parse::<usize>()?;
                    ensure!(offset % 8192 == 0 && offset < 196608 && recovered.insert(offset));
                    dispatched[slot] += 1;
                }
            }
        }
        check_revision(
            &fs::read(active.join("policy/crl.v2"))?,
            &fs::read(&list)?,
            revision,
        )?;
        if rotating {
            check_revision(
                &fs::read(run.dir.join("policy/crl.v2"))?,
                &fs::read(keys.join("current.der"))?,
                17,
            )?;
        }
        let after = snapshot(&checkpoint, &roster)?;
        let records = starts(&store, &ids, epoch, width(epoch))?;
        if lists && resume {
            ensure!(challenges.insert(denied_worker(
                &phase,
                &store,
                &kernel,
                private.path(),
                1,
                "spent-worker",
                scenario,
                true
            )?));
            ensure!(
                challenges.len() == 6
                    && challenges.is_disjoint(&boots)
                    && starts(&store, &ids, epoch, width(epoch))? == records
            );
        }
        let hashes = after
            .iter()
            .map(|(name, digest)| {
                (
                    name,
                    digest
                        .iter()
                        .map(|b| format!("{b:02x}"))
                        .collect::<String>(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        fs::write(
            phase.dir.join("checkpoint.json"),
            serde_json::to_vec_pretty(&json!({
                "files":hashes,"epoch":epoch,
                "start_revisions":records.iter().map(|r|&r["create_revision"]).collect::<Vec<_>>()
            }))?,
        )?;
        for (past, expected) in &prior_starts {
            ensure!(
                starts(&store, &ids, past, width(past))? == *expected,
                "previous starts changed"
            );
            ensure!(
                expected
                    .iter()
                    .zip(&records)
                    .all(|(a, b)| a["value"] != b["value"]),
                "participant reused a start value"
            );
        }
        prior_starts.push((epoch, records.clone()));
        if interrupted {
            ensure!(saved == after);
            println!(
                "{}",
                json!({"partial_start":3,"saved":saved.len()-1,"reaped":3})
            );
        } else if crash {
            if resume {
                ensure!(saved.iter().all(|(k, v)| after.get(k) == Some(v)));
                verify_partial_resume(&text)?;
            }
            ensure!(
                after.len() == 1 + 24 * (map - 1) + cut
                    && text.matches("\"verified\":true").count() == map - 1
                    && !text.contains("\"maps\":")
            );
            saved = after;
            println!(
                "{}",
                json!({"crashed_map":map,"saved":saved.len()-1,"reaped":6})
            );
        } else {
            if damage {
                ensure!(
                    text.lines().last()
                        == Some(format!("checkpoint rejected digest {damaged}").as_str())
                        && text.contains("\"resume\":1,\"restored\":24,\"pending\":0")
                        && text.matches("\"verified\":true").count() == 1
                        && !text.contains("\"map\":2")
                        && !text.contains("\"maps\":")
                        && after == saved
                        && recovered.is_empty(),
                    "{text}"
                );
            } else {
                ensure!(after.len() == 49 && saved.iter().all(|(k, v)| after.get(k) == Some(v)));
                verify_resume(&text, map, &saved, &after, &recovered, dispatched, loss)?;
            }
            println!(
                "{}",
                json!({"boots":boots.len(),"gpu_offsets":recovered,"epoch":epoch,"dispatches":dispatched})
            );
        }
        let mut replay = launch();
        replay.env("CM5_CHECKPOINT_JOB", JOB);
        rejected(&phase, "spent", phase.launch(&mut replay, "spent")?)?;
        ensure!(starts(&store, &ids, epoch, width(epoch))? == records);
        if let Some(remote) = &remote {
            if crash {
                let dst = if resume {
                    let destination = run.dir.join("return");
                    fs::DirBuilder::new().mode(0o700).create(&destination)?;
                    destination.join("restored")
                } else {
                    remote.path().join("restored")
                };
                let digest = transfer_job(&checkpoint, &dst, confirm.then_some("--v4"))?;
                ensure!(snapshot(&dst, &roster)? == saved);
                if let Some(r) = &reservation {
                    resumed = Some(if resume {
                        atomic::repeat_handoff(
                            &run,
                            &store,
                            resumed.as_ref().context("missing prior handoff")?,
                            digest,
                            partial,
                        )?
                    } else {
                        atomic::handoff(
                            &run,
                            &store,
                            r,
                            digest,
                            format!("{:x}", Sha256::digest(fs::read(keys.join("fresh.der"))?)),
                            match recovery {
                                Recovery::Unstarted => 1,
                                Recovery::Eight => 7,
                                _ => 0,
                            },
                        )?
                    });
                }
                if interrupted {
                    let late = denied_worker(
                        &phase,
                        &store,
                        &kernel,
                        private.path(),
                        4,
                        "late-unspent",
                        scenario,
                        false,
                    )?;
                    ensure!(
                        !boots.contains(&late)
                            && !challenges.contains(&late)
                            && starts(&store, &ids, epoch, 3)? == records
                    );
                }
                preserved.push((checkpoint, saved.clone()));
                checkpoint = dst;
            }
            for (source, hashes) in &preserved {
                ensure!(snapshot(source, &roster)? == *hashes);
            }
        }
        if !resume && damage {
            damaged = saved
                .keys()
                .find(|name| name.starts_with("map-2-"))
                .context("missing saved Vulkan tile")?
                .clone();
            let path = checkpoint.join(&damaged);
            let mut bytes = fs::read(&path)?;
            bytes[32] ^= 1;
            fs::write(path, &bytes)?;
            saved.insert(damaged.clone(), Sha256::digest(bytes).into());
            println!("{}", json!({"corrupted":damaged}));
        }
    }
    ensure!(
        boots.len()
            == if partial {
                15
            } else if repeat {
                18
            } else {
                12
            }
    );
    if let Some(h) = resumed {
        atomic::finish_handoff(&run, &store, &h)?;
    }
    Ok(())
}

fn verify_partial_resume(text: &str) -> Result<()> {
    let rows = text
        .lines()
        .filter(|line| line.starts_with('{'))
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let mut reports = rows.iter().filter(|r| r.get("resume").is_some());
    ensure!(
        reports.next() == Some(&json!({"resume":1,"restored":12,"pending":12}))
            && reports.next() == Some(&json!({"resume":2,"restored":0,"pending":24}))
            && reports.next().is_none()
    );
    let mut maps = rows.iter().filter(|r| r.get("map").is_some());
    let cpu = maps.next().context("missing CPU result")?;
    let credits = cpu["completed"].as_array().context("missing CPU credits")?;
    ensure!(
        maps.next().is_none()
            && cpu["map"] == 1
            && cpu["retries"] == 0
            && cpu["tiles"] == 24
            && credits.len() == 6
            && credits.iter().map(Value::as_u64).sum::<Option<u64>>() == Some(12)
    );
    ensure!(
        rows.contains(&json!({"field":"mandelbrot","stage":"cpu","pixels":196608,
        "capped":44979,"errors":0,"verified":true}))
            && !text.contains("\"maps\":")
    );
    Ok(())
}

fn verify_resume(
    text: &str,
    map: usize,
    saved: &BTreeMap<String, [u8; 32]>,
    after: &BTreeMap<String, [u8; 32]>,
    gpu: &BTreeSet<usize>,
    dispatched: [usize; 6],
    loss: bool,
) -> Result<()> {
    let rows = text
        .lines()
        .filter(|l| l.starts_with('{'))
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let mut expected = BTreeSet::new();
    for stage in 1..=2 {
        let restored = match stage.cmp(&map) {
            std::cmp::Ordering::Less => 24,
            std::cmp::Ordering::Equal if saved.len() == 49 => 24,
            std::cmp::Ordering::Equal => 12,
            std::cmp::Ordering::Greater => 0,
        };
        let mut count = 0;
        for offset in (0..196608).step_by(8192) {
            let name = format!("map-{stage}-offset-{offset}.tile");
            ensure!(after.contains_key(&name));
            if saved.contains_key(&name) {
                count += 1;
            } else if stage == 2 {
                expected.insert(offset);
            }
        }
        ensure!(
            count == restored
                && rows
                    .contains(&json!({"resume":stage,"restored":restored,"pending":24-restored}))
        );
        let result = rows
            .iter()
            .find(|r| r["map"] == stage)
            .context("missing map")?;
        let counts = result["completed"].as_array().context("completed")?;
        if stage == 2 {
            ensure!(
                result["completed"] == json!(dispatched),
                "per-worker GPU credits disagree"
            );
        }
        ensure!(
            counts.len() == 6
                && counts.iter().map(Value::as_u64).sum::<Option<u64>>() == Some(24 - restored)
                && result["retries"] == 0
                && result["tiles"] == 24
        );
        ensure!(rows.contains(&json!({"field":"mandelbrot","stage":if stage==1 {"cpu"} else {"compute"},"pixels":196608,"capped":44979,"errors":0,"verified":true})));
    }
    let mut report = json!({"backend":"software","maps":2,"status":0});
    if saved.contains_key("members.quorum.v4") {
        let missing = if loss { 4 } else { 0 };
        report["finish_confirmed"] = json!(63 ^ missing);
        report["finish_unconfirmed"] = json!(missing);
    }
    ensure!(
        gpu == &expected
            && rows.last() == Some(&report)
            && rows.iter().filter(|row| row.get("maps").is_some()).count() == 1
    );
    Ok(())
}

// Verify the archived dispatch evidence without needing KVM or private keys.
// This checks receipt consistency only. Authentication is a live test.
#[test]
fn archived_fleet_restart() -> Result<()> {
    for (name, map) in [
        ("cm5-fleet-restart/vulkan", 2),
        ("cm5-fleet-restart/cpu", 1),
        ("cm5-checkpoint-stream/transfer", 2),
        ("cm5-start-policy/policy", 2),
        ("cm5-worker-lists/lists", 2),
        ("cm5-confirm-transfer/confirm", 2),
        ("cm5-confirm-transfer/complete", 2),
        ("cm5-confirm-transfer/unconfirmed", 2),
    ] {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec29")
            .join(name);
        let mut starts = BTreeSet::new();
        let mut boots = BTreeSet::new();
        let mut saved = BTreeMap::new();
        let mut gpu = BTreeSet::new();
        let mut counts = [0usize; 6];
        for (phase, epoch) in [("initial", FIRST), ("resume", NEXT)] {
            let path = dir.join(phase);
            let confirm = name.starts_with("cm5-confirm-transfer/");
            let loss = name.ends_with("/unconfirmed");
            let complete = loss || name.ends_with("/complete");
            let lists = confirm || name == "cm5-worker-lists/lists";
            let pinned = lists || name == "cm5-start-policy/policy";
            let policy = if pinned && epoch == NEXT { 18 } else { 17 };
            if lists && epoch == NEXT {
                for (label, slot) in [
                    ("old-local", 0),
                    ("old-received", 1),
                    ("conflict-received", 2),
                    ("no-selector", 3),
                    ("conflict-local", 4),
                    ("spent-worker", 1),
                ] {
                    let log = fs::read_to_string(path.join(format!("{label}.txt")))?;
                    let spent = label == "spent-worker";
                    ensure!(boots.insert(denial_boot(&log, label, slot, spent)?));
                    ensure!(denial_boot(&log, label, slot, !spent).is_err());
                    ensure!(
                        denial_boot(&format!("{log}\nCM5_PROBE begin\n"), label, slot, spent)
                            .is_err()
                    );
                }
            }
            if pinned {
                let mut refusals = vec!["downgrade"];
                if epoch == NEXT {
                    if confirm {
                        ensure!(fs::read_to_string(path.join("wire-downgrade.txt"))?
                            .contains("absent(dir, formats[i])"));
                    }
                    refusals.extend(["conflict", "stale"]);
                    ensure!(fs::read_to_string(path.join("missing.txt"))?
                        .starts_with("checkpoint rejected private_record"));
                }
                ensure!(fs::read_to_string(path.join("malformed.txt"))?
                    .starts_with("checkpoint rejected revision &&"));
                for label in refusals {
                    ensure!(
                        fs::read_to_string(path.join(format!("{label}.txt")))?.trim()
                            == "checkpoint rejected unconfirmed quorum start"
                    );
                }
                let coordinator = fs::read_to_string(path.join("coordinator.txt"))?;
                ensure!(coordinator
                    .lines()
                    .filter(|line| line.starts_with("CM5_POLICY ready"))
                    .eq([1, 2].map(|stage| format!("CM5_POLICY ready {stage} {policy} 6"))));
            }
            let hashes = archived_manifest(&path, epoch, 6, &mut starts)?;
            ensure!(
                hashes.contains_key("members.quorum.v3") == !confirm
                    && hashes.contains_key("members.quorum.v4") == confirm
            );
            ensure!(
                fs::read_to_string(path.join("spent.txt"))?.trim()
                    == "checkpoint rejected unconfirmed quorum start"
            );
            for (slot, label) in LABELS.iter().enumerate() {
                let log = fs::read_to_string(path.join(format!("{label}.txt")))?;
                if lists {
                    ensure!(log
                        .lines()
                        .filter(|line| line.starts_with("CM5_STATE"))
                        .eq([format!("CM5_STATE restored local 17 received {policy}")]));
                }
                if pinned {
                    ensure!(log
                        .lines()
                        .filter(|line| line.starts_with("CM5_POLICY applied"))
                        .eq([1, 2]
                            .map(|stage| format!("CM5_POLICY applied {stage} {policy} {slot}"))));
                }
                let boot = log
                    .lines()
                    .find_map(|l| l.strip_prefix("CM5_BOOT "))
                    .context("missing boot")?;
                ensure!(
                    boots.insert(boot.to_owned())
                        && log.contains(&format!("\"started_epoch\":\"{epoch}\""))
                );
                if epoch == NEXT {
                    if loss && slot == 2 {
                        ensure!(!log.contains("CM5_EXIT") && !log.contains("CM5_DISPATCH"));
                        continue;
                    }
                    ensure!(log
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq(["CM5_EXIT 0"]));
                    for line in log.lines().filter(|l| l.starts_with("CM5_DISPATCH")) {
                        let offset = line
                            .strip_prefix("CM5_DISPATCH 2 ")
                            .and_then(|s| s.strip_suffix(" 8192 0"))
                            .context("dispatch")?
                            .parse::<usize>()?;
                        ensure!(gpu.insert(offset));
                        counts[slot] += 1;
                    }
                }
            }
            if epoch == FIRST {
                ensure!(hashes.len() == 1 + 24 * (map - 1) + if complete { 24 } else { 12 });
                saved = hashes;
            } else {
                ensure!(
                    hashes.len() == 49 && saved.iter().all(|(file, h)| hashes.get(file) == Some(h))
                );
                let log = fs::read_to_string(path.join("coordinator.txt"))?;
                verify_resume(&log, map, &saved, &hashes, &gpu, counts, loss)?;
                if confirm {
                    ensure!(
                        verify_resume(&log, map, &saved, &hashes, &gpu, counts, !loss).is_err()
                    );
                    ensure!(log.contains("CM5_BEFORE_FINISH") == loss);
                }
                let mut wrong = gpu.clone();
                if wrong.pop_first().is_none() {
                    wrong.insert(0);
                }
                ensure!(verify_resume(&log, map, &saved, &hashes, &wrong, counts, loss).is_err());
                counts[0] += 1;
                ensure!(verify_resume(&log, map, &saved, &hashes, &gpu, counts, loss).is_err());
            }
        }
    }
    Ok(())
}
fn archived_manifest(
    path: &Path,
    epoch: &str,
    workers: usize,
    starts: &mut BTreeSet<u64>,
) -> Result<BTreeMap<String, [u8; 32]>> {
    let manifest: Value = serde_json::from_slice(&fs::read(path.join("checkpoint.json"))?)?;
    ensure!(manifest["epoch"] == epoch);
    let revisions = manifest["start_revisions"]
        .as_array()
        .context("start revisions")?;
    ensure!(
        revisions.len() == 7
            && revisions
                .iter()
                .enumerate()
                .all(|(i, v)| if i >= workers && i < 6 {
                    v.is_null()
                } else {
                    v.as_u64().is_some_and(|n| n > 0 && starts.insert(n))
                })
    );
    let mut hashes = BTreeMap::new();
    for (file, hash) in manifest["files"].as_object().context("checkpoint files")? {
        let hex = hash.as_str().context("digest")?;
        ensure!(hex.len() == 64 && hex.is_ascii());
        let mut bytes = [0u8; 32];
        for (i, b) in bytes.iter_mut().enumerate() {
            *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16)?;
        }
        hashes.insert(file.clone(), bytes);
    }
    Ok(hashes)
}

// Verify retained manifests and guest observations independently of the live
// quorum. The manifests cannot prove authentication, process death or fencing.
#[test]
fn archived_repeated_handoff() -> Result<()> {
    replay_restart(false)
}

#[test]
fn archived_partial_start() -> Result<()> {
    replay_restart(true)
}

fn replay_restart(partial: bool) -> Result<()> {
    use std::io::Read;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31")
        .join(if partial { "cm5-partial" } else { "cm5-repeat" })
        .join("final");
    let mut starts = BTreeSet::new();
    let mut boots = BTreeSet::new();
    let mut saved = BTreeMap::new();
    for (phase, epoch, tiles) in [
        ("initial", FIRST, if partial { 36 } else { 12 }),
        ("resume", NEXT, 36),
        ("second-resume", LOST, 48),
    ] {
        let path = root.join(phase);
        let interrupted = partial && epoch == NEXT;
        let workers = if interrupted { 3 } else { 6 };
        let hashes = archived_manifest(&path, epoch, workers, &mut starts)?;
        ensure!(
            hashes.len() == tiles + 1
                && hashes.contains_key("members.quorum.v4")
                && saved.iter().all(|(k, v)| hashes.get(k) == Some(v))
        );
        for stage in [1, 2] {
            let n = (0..196608)
                .step_by(8192)
                .filter(|offset| hashes.contains_key(&format!("map-{stage}-offset-{offset}.tile")))
                .count();
            ensure!(
                n == if stage == 1 {
                    tiles.min(24)
                } else {
                    tiles.saturating_sub(24)
                }
            );
        }
        let read = |label: &str| -> Result<String> {
            let bytes = fs::read(path.join(format!("{label}.gz")))?;
            let mut input = bytes.as_slice();
            let mut text = String::new();
            flate2::bufread::GzDecoder::new(&mut input)
                .take(65537)
                .read_to_string(&mut text)?;
            ensure!(input.is_empty() && text.len() <= 65536);
            Ok(text)
        };
        let owner = read("coordinator")?;
        let marker = format!("\"started_epoch\":\"{epoch}\"");
        ensure!(owner.contains(&marker) && (interrupted || owner.contains(JOB)));
        ensure!(read("spent")?.trim() == "checkpoint rejected unconfirmed quorum start");
        let mut gpu = BTreeSet::new();
        let mut counts = [0; 6];
        let revision = if epoch == FIRST { 17 } else { 18 };
        for (slot, label) in LABELS.iter().take(workers).enumerate() {
            let guest = read(label)?;
            let boot = guest
                .lines()
                .find_map(|l| l.strip_prefix("CM5_BOOT "))
                .context("boot")?;
            ensure!(
                boot.len() == 36
                    && boots.insert(boot.to_owned())
                    && guest.contains(&marker)
                    && if interrupted {
                        !guest.contains("CM5_POLICY applied") && !guest.contains("CM5_DISPATCH")
                    } else {
                        guest.contains(&format!("CM5_POLICY applied 1 {revision} {slot}"))
                    }
            );
            if epoch == LOST {
                ensure!(guest
                    .lines()
                    .filter(|l| l.starts_with("CM5_EXIT"))
                    .eq(["CM5_EXIT 0"]));
                for line in guest.lines().filter(|l| l.starts_with("CM5_DISPATCH")) {
                    let offset = line
                        .strip_prefix("CM5_DISPATCH 2 ")
                        .and_then(|s| s.strip_suffix(" 8192 0"))
                        .context("dispatch")?
                        .parse::<usize>()?;
                    ensure!(gpu.insert(offset));
                    counts[slot] += 1;
                }
            }
        }
        if epoch == FIRST && partial {
            ensure!(
                owner.matches("\"verified\":true").count() == 1 && !owner.contains("\"maps\":")
            );
        } else if interrupted {
            ensure!(
                hashes == saved
                    && !owner.contains("checkpoint_job")
                    && !owner.contains("CM5_POLICY ready")
                    && owner.matches("joined ").count() == 3
                    && (0..3).all(|n| owner.contains(&format!("joined {n} after map 0")))
            );
            denial_boot(&read("late-unspent")?, "late-unspent", 4, false)?;
        } else if epoch == FIRST {
            ensure!(!owner.contains("\"verified\":") && !owner.contains("\"maps\":"));
        } else if epoch == NEXT {
            verify_partial_resume(&owner)?;
            ensure!(
                verify_partial_resume(&owner.replace("\"pending\":12", "\"pending\":11")).is_err()
            );
        } else {
            verify_resume(&owner, 2, &saved, &hashes, &gpu, counts, false)?;
            ensure!(gpu.len() == 12 && counts.iter().all(|n| *n > 0));
            let stale = (0..196608)
                .step_by(8192)
                .find(|n| !gpu.contains(n))
                .context("saved tile")?;
            gpu.pop_first();
            gpu.insert(stale);
            ensure!(verify_resume(&owner, 2, &saved, &hashes, &gpu, counts, false).is_err());
        }
        saved = hashes;
    }
    ensure!((starts.len(), boots.len()) == if partial { (18, 15) } else { (21, 18) });
    Ok(())
}

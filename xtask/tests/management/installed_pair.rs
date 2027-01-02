// SPDX-License-Identifier: BSD-2-Clause
//! Two freshly installed diagnostic targets with independent SSH managers.
use super::*;
use anyhow::Context;

#[test]
#[ignore = "requires private KVM management VMs, both EFI toolchains and compact media"]
fn concurrent() -> Result<()> {
    report("INSTALLED_PAIR_RESULT", qualify)
}

pub(super) fn reject_peer(local: &Client, peer: &Client) -> Result<()> {
    local.deny(&peer.key, "Permission denied")?;
    // Bind the peer's actual host key to the local port. A missing entry
    // would exercise an unknown host instead of a substituted host.
    let pin = local.pin.with_file_name("peer.pin");
    fs::write(
        &pin,
        format!(
            "[127.0.0.1]:{} {}",
            local.port,
            fs::read_to_string(peer.pin.with_file_name("host.pub"))?
        ),
    )?;
    Client {
        address: local.address,
        port: local.port,
        key: local.key.clone(),
        pin,
    }
    .deny(&local.key, "HOST IDENTIFICATION HAS CHANGED")
}

fn stopped(pid: u32) -> Result<bool> {
    let status = fs::read_to_string(format!("/proc/{pid}/status"))?;
    Ok(status.lines().any(|s| s == "State:\tT (stopped)"))
}

// This brackets an SSH command, including client and helper setup.
// Missing Linux scheduler accounting does not imply zero wait.
pub(super) fn arm_cpu(pid: u32) -> Option<serde_json::Value> {
    let mut sample = None;
    for entry in fs::read_dir(format!("/proc/{pid}/task")).ok()? {
        let path = entry.ok()?.path();
        let name = fs::read_to_string(path.join("comm")).ok()?;
        if matches!(name.trim(), "CPU 0/TCG" | "ALL CPUs/TCG") {
            if sample.is_some() {
                return None;
            }
            let tid = path.file_name()?.to_str()?.parse::<u32>().ok()?;
            let raw = fs::read_to_string(path.join("schedstat")).ok()?;
            let mut counters = raw.split_whitespace().map(|v| v.parse::<u64>().ok());
            let cpu = counters.next()??;
            let wait = counters.next()??;
            let slices = counters.next()??;
            sample = Some(
                json!({"thread":name.trim(),"tid":tid,"cpu_ns":cpu,"wait_ns":wait,"slices":slices}),
            );
        }
    }
    sample
}

// Preserve the original outcome. A short run permits one read-only
// lookup by its own manager and request, never another submission.
pub(super) fn submit_arm(
    out: &Path,
    arm_boot: &str,
    arm_pid: u32,
    submit: impl FnOnce() -> Result<Output>,
    inspect: impl FnOnce(&str) -> Result<Output>,
) -> Result<Output> {
    let start = Instant::now();
    let before = arm_cpu(arm_pid);
    let job = submit()?;
    let after = arm_cpu(arm_pid);
    fs::write(
        out.join("arm-submission.json"),
        serde_json::to_vec_pretty(&json!({
            "boot":arm_boot,"arm_pid":arm_pid,"before":before,"after":after,
            "elapsed_ns":start.elapsed().as_nanos(),"status":job.status.code(),
            "stdout_bytes":job.stdout.len(),"diagnostic":String::from_utf8_lossy(&job.stderr)
        }))?,
    )?;
    if !job.status.success() {
        // The only follow-up is a read. Preserve the original refusal.
        let text = String::from_utf8_lossy(&job.stderr);
        let prefix = format!("Arm submission MGMT_MANAGER={arm_boot} MGMT_REQUEST=");
        if let Some(id) = text.lines().next().and_then(|l| l.strip_prefix(&prefix)) {
            if id.len() == 32
                && id.bytes().all(|c| c.is_ascii_hexdigit())
                && text.contains("(short before=")
            {
                let probe = inspect(id)?;
                fs::write(
                    out.join("arm-refusal.json"),
                    serde_json::to_vec_pretty(&json!({
                        "boot":arm_boot,"request":id,"status":probe.status.code(),
                        "stdout_bytes":probe.stdout.len(),"diagnostic":String::from_utf8_lossy(&probe.stderr)
                    }))?,
                )?;
            }
        }
    }
    Ok(job)
}

#[test]
fn unrelated_submission_never_triggers_inspection() -> Result<()> {
    use std::os::unix::process::ExitStatusExt;
    let id = "0123456789abcdef0123456789abcdef";
    for (status, manager, request, reason) in [
        (0, "current", id, "(short before=10 after=12)"),
        (1, "previous", id, "(short before=10 after=12)"),
        (1, "current", &id[1..], "(short before=10 after=12)"),
        (
            1,
            "current",
            "0123456789abcdef0123456789abcdeg",
            "(short before=10 after=12)",
        ),
        (1, "current", id, "admission unavailable"),
    ] {
        let tmp = tempfile::tempdir()?;
        let original = Output {
            status: std::process::ExitStatus::from_raw(status << 8),
            stdout: vec![],
            stderr: format!(
                "Arm submission MGMT_MANAGER={manager} MGMT_REQUEST={request}\n{reason}\n"
            )
            .into_bytes(),
        };
        let result = submit_arm(
            tmp.path(),
            "current",
            std::process::id(),
            || Ok(original.clone()),
            |_| anyhow::bail!("unexpected inspection"),
        )?;
        ensure!(result == original && tmp.path().join("arm-submission.json").is_file());
        ensure!(!tmp.path().join("arm-refusal.json").try_exists()?);
    }
    Ok(())
}

#[test]
fn saved_arm_refusal_stays_unconfirmed() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/saved-arm-submission/boot-5");
    let read = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
    };
    let submission = read("arm-submission.json")?;
    let lookup = read("arm-refusal.json")?;
    let pc = read("reconciled.json")?;
    let inventory = read("inventory.json")?;
    let id = "1168a6f60d95a06353a07eac0ee57ad8";
    let manager = lookup["boot"].as_str().context("missing boot")?;
    let reason = "(short before=459 after=3168) interval_ns=500168347";
    for record in [&submission, &lookup] {
        ensure!(record["boot"] == manager && record["status"] == 1 && record["stdout_bytes"] == 0);
        ensure!(record["diagnostic"]
            .as_str()
            .context("missing refusal")?
            .contains(reason));
    }
    ensure!(
        lookup["request"] == id
            && submission["diagnostic"]
                .as_str()
                .unwrap()
                .starts_with(&format!(
                    "Arm submission MGMT_MANAGER={manager} MGMT_REQUEST={id}\n"
                ))
    );
    let rows = inventory.as_array().context("missing journal")?;
    let intent = json!({"version":1, "job":"arm-progress","manager":manager,"request":id});
    ensure!(rows.len() == 14 && rows.contains(&json!({"intent":intent,"unconfirmed":true})));
    ensure!(
        rows.iter()
            .filter(|row| row["intent"]["request"] == id)
            .count()
            == 1
    );
    ensure!(rows.iter().any(|row| row["historical"] == true
        && row["intent"]["job"] == "pc99-survivor"
        && row["intent"]["manager"] == pc["manager"]
        && row["receipt"] == pc["receipt"]));
    ensure!(read("result.json")? == json!({"passed":false,"error":"incomplete"}));
    Ok(())
}

pub(super) fn placement(
    out: &Path,
    pc: &Client,
    arm: &Client,
    boot: &str,
    arm_boot: &str,
    arm_pid: u32,
    discard: bool,
    journal: bool,
    prior: Option<&Path>,
    addressed: Option<&addressed::Pair>,
) -> Result<[u64; 4]> {
    let member = |client: &Client, id: &str| addressed::member(addressed, client, id);
    let x = member(pc, boot);
    let a = member(arm, arm_boot);
    let run = |inventory: serde_json::Value| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .env_remove("MGMT_JOURNAL")
            .arg("arm-progress")
            .env_remove("MGMT_REQUEST")
            .env("MGMT_POOL", inventory.to_string())
            .output()?)
    };
    let refuse = |pool, reason: &str| -> Result<()> {
        let reply = run(pool)?;
        ensure!(
            reply.status.code() == Some(1)
                && reply.stdout.is_empty()
                && String::from_utf8_lossy(&reply.stderr).contains(reason),
            "expected {reason}: {reply:?}"
        );
        println!("placement refused: {reason}");
        Ok(())
    };
    refuse(json!([x]), "no eligible Arm runtime")?;
    let stale = member(pc, "00000000-0000-0000-0000-000000000000");
    refuse(json!([a, stale]), "stale manager boot")?;
    let mut wrong = a.clone();
    wrong["identity"] = x["identity"].clone();
    refuse(json!([x, wrong]), "Permission denied")?;
    let mut wrong = a.clone();
    wrong["known_hosts"] = json!(arm.pin.with_file_name(if addressed.is_some() {
        "address-peer.pin"
    } else {
        "peer.pin"
    }));
    refuse(json!([x, wrong]), "HOST IDENTIFICATION HAS CHANGED")?;
    let pool = json!([x, a]);
    let inspect = |members: &serde_json::Value, manager: &str, id: &str| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .env_remove("MGMT_JOURNAL")
            .arg("arm-reconcile")
            .env("MGMT_POOL", members.to_string())
            .env("MGMT_MANAGER", manager)
            .env("MGMT_REQUEST", id)
            .output()?)
    };
    let reject = |reply: Output, why: &str| -> Result<()> {
        ensure!(
            reply.status.code() == Some(1)
                && reply.stdout.is_empty()
                && String::from_utf8_lossy(&reply.stderr).contains(why),
            "expected {why}: {reply:?}"
        );
        println!("Arm inspection refused: {why}");
        Ok(())
    };
    let id = "139451ae37076e6225743166e90128b5";
    reject(inspect(&pool, arm_boot, id)?, "Arm claim unconfirmed")?;
    reject(inspect(&pool, boot, id)?, "wrong manager role")?;
    let retired_boot = "00000000-0000-0000-0000-000000000000";
    reject(
        inspect(&json!([member(arm, retired_boot)]), retired_boot, id)?,
        "stale manager boot",
    )?;
    let raw = if journal {
        history::submit(out, &pool, "arm-progress", arm_boot, id)?;
        ok(inspect(&pool, arm_boot, id)?)?
    } else if discard {
        let command = format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{arm_boot}' && test "$(cat /etc/stage)" = arm-runtime && export AOS_PROGRESS_TIMING=1 && exec /bin/aos-node progress {id} >/dev/null"#
        );
        let start = Instant::now();
        let before = arm_cpu(arm_pid);
        let lost = arm.ssh(&arm.key, &command)?;
        let after = arm_cpu(arm_pid);
        let elapsed = start.elapsed().as_nanos();
        let diagnostic = String::from_utf8_lossy(&lost.stderr);
        fs::write(
            out.join("arm-interval.json"),
            serde_json::to_vec_pretty(&json!({
                "before":before,"after":after,"elapsed_ns":elapsed,"arm_pid":arm_pid,
                "boot":arm_boot,"request":id,"status":lost.status.code(),"stdout_bytes":lost.stdout.len(),
                "diagnostic":diagnostic
            }))?,
        )?;
        ensure!(
            lost.status.success() && lost.stdout.is_empty(),
            "Arm discard failed: {lost:?}"
        );
        let ns = diagnostic
            .strip_prefix("interval_ns=")
            .and_then(|s| s.strip_suffix('\n'))
            .context("missing manager interval")?
            .parse::<u64>()?;
        ensure!(ns >= 500_000_000, "short manager sleep");
        println!("Arm manager interval {ns} ns, host SSH bracket {elapsed} ns");
        ok(inspect(&pool, arm_boot, id)?)?
    } else {
        let job = submit_arm(
            out,
            arm_boot,
            arm_pid,
            || match prior {
                Some(root) => Ok(restart::place(root, &pool, "arm-progress").output()?),
                None => run(pool.clone()),
            },
            |id| inspect(&pool, arm_boot, id),
        )?;
        ok(job)?
    };
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    ensure!(
        v["manager"] == arm_boot
            && v["job"]
                == (if discard {
                    "arm-reconcile"
                } else {
                    "arm-progress"
                })
            && v["members"] == 2
    );
    let r = &v["receipt"];
    let stopped: [u64; 4] = serde_json::from_value(r["stopped"].clone())?;
    let before = r["before"].as_u64().unwrap();
    let after = r["after"].as_u64().unwrap();
    ensure!(
        r["retired"] == 1
            && r["epoch"] == 2
            && r["seq"] == 6
            && after > before
            && after >= 4096
            && stopped[0] >= after
            && stopped[1] == 0
            && stopped[3] == 0
    );
    fs::write(out.join("placement.json"), raw)?;
    let token = r["request"].as_str().context("missing Arm request ID")?;
    ensure!(token.len() == 32 && (!discard || token == id));
    let wrong = if token.starts_with('0') { "1" } else { "0" }.to_owned() + &token[1..];
    reject(inspect(&pool, arm_boot, &wrong)?, "Arm claim unconfirmed")?;
    let mut unrelated = pool.clone();
    unrelated[0]["boot"] = json!(retired_boot);
    let recovered: serde_json::Value =
        serde_json::from_str(&ok(inspect(&unrelated, arm_boot, token)?)?)?;
    ensure!(recovered == json!({"manager":arm_boot,"job":"arm-reconcile","members":2,"receipt":r}));
    let repeat: serde_json::Value = serde_json::from_str(&ok(inspect(&pool, arm_boot, token)?)?)?;
    ensure!(repeat == recovered);
    fs::write(
        out.join("arm-reconciled.json"),
        serde_json::to_vec_pretty(&recovered)?,
    )?;
    if discard {
        arm.command(": > /run/progress.claim")?;
        reject(inspect(&pool, arm_boot, token)?, "Arm claim unconfirmed")?;
    }
    refuse(pool, "progress admission unavailable")?;
    Ok(stopped)
}

fn peers(repo: &Path, out: &Path, dir: &Path, pc: &Client, target: &mut Vm) -> Result<()> {
    let boot = management_boot(pc)?;
    let status = capture_status(pc)?;
    let first = console_snapshot(pc, &status)?;
    let text = std::str::from_utf8(&first)?;
    ensure!(
        text.contains("PC99 survivor calls=32 page intact")
            && text.contains("[rt] parking on fault_ep")
    );
    let pid = target.0.id();
    let mut events = File::create_new(out.join("overlap.jsonl"))?;
    let start = Instant::now();
    run_with_ready(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
        |arm, other| {
            let arm_boot = management_boot(arm)?;
            ensure!(boot != arm_boot && pc.port != arm.port && pid != other.0.id());
            reject_peer(pc, arm)?;
            reject_peer(arm, pc)?;
            ensure!(management_boot(pc)? == boot && management_boot(arm)? == arm_boot);
            ensure!(target.0.try_wait()?.is_none() && other.0.try_wait()?.is_none());
            writeln!(
                events,
                "{}",
                json!({"phase":"both_ready","pc_pid":pid,"arm_pid":other.0.id(),"pc_manager":boot,"arm_manager":arm_boot,"cross_key_denials":2,"cross_host_denials":2,"elapsed_us":start.elapsed().as_micros()})
            )?;
            // SAFETY: only our own unreaped QEMU child. Vm kills and waits on
            // early return, including errors while the child is stopped.
            ensure!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) } == 0);
            let deadline = Instant::now() + Duration::from_secs(5);
            while !stopped(pid)? {
                ensure!(Instant::now() < deadline, "PC target failed to stop");
                sleep(Duration::from_millis(10));
            }
            ensure!(management_boot(pc)? == boot && console_snapshot(pc, &status)? == first);
            writeln!(
                events,
                "{}",
                json!({"phase":"pc_stopped","console_bytes":first.len(),"elapsed_us":start.elapsed().as_micros()})
            )?;
            Ok(Some(placement(
                out,
                pc,
                arm,
                &boot,
                &arm_boot,
                other.0.id(),
                false,
                false,
                None,
                None,
            )?))
        },
    )?;
    // Arm worker control and its full reboot test ran inside run_with_ready.
    ensure!(stopped(pid)? && target.0.try_wait()?.is_none());
    ensure!(management_boot(pc)? == boot && console_snapshot(pc, &status)? == first);
    writeln!(
        events,
        "{}",
        json!({"phase":"arm_finished_pc_stopped","console_bytes":first.len(),"elapsed_us":start.elapsed().as_micros()})
    )?;
    // SAFETY: same owned child, still stopped.
    ensure!(unsafe { libc::kill(pid as libc::pid_t, libc::SIGCONT) } == 0);
    let deadline = Instant::now() + Duration::from_secs(5);
    while stopped(pid)? {
        ensure!(Instant::now() < deadline, "PC target failed to continue");
        sleep(Duration::from_millis(10));
    }
    ensure!(target.0.try_wait()?.is_none());
    writeln!(
        events,
        "{}",
        json!({"phase":"pc_continued","elapsed_us":start.elapsed().as_micros()})
    )?;
    Ok(())
}

fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("aos-dual-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let selected = profile(Some(std::ffi::OsStr::new("compact")))?;
    let (arm, arm_pin, arm_writer) = installed_arm::install(repo, out, dir)?;
    stage_writer(dir, Path::new(&env::var("MGMT_WRITER")?), &selected)?;
    let disk = dir.join("installed.raw");
    let mut pc = File::create_new(&disk)?;
    pc.set_len(8_000_000_000)?;
    write!(pc, "agentOS blank v1 pc99 {}", selected.pc99)?;
    pc.sync_all()?;
    run_stage(repo, out, dir, "installer", "runtime", Media::Standard)?;
    installed_arm::verify(&pc, &disk, selected.pc99)?;
    fs::remove_file(dir.join("writer.img"))?;
    installed_arm::verify(&arm, &dir.join("port.raw"), arm_pin)?;
    run_with_ready(
        repo,
        out,
        dir,
        "runtime",
        "installer",
        Media::Standard,
        |client, target| peers(repo, out, dir, client, target).map(|_| None),
    )?;
    installed_arm::verify(&pc, &disk, selected.pc99)?;
    installed_arm::verify(&arm, &dir.join("port.raw"), arm_pin)?;
    drop((pc, arm));
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"pc99_sha256":selected.pc99,"arm_virt_sha256":arm_pin,
            "pc_writer_sha256":selected.writer,"arm_writer_sha256":arm_writer,
            "same_inodes":true,"scratch_removed":true,"physical_boot_tested":false,
            "placement":"arm-progress","distributed_scheduler_tested":false
        }))?,
    )?;
    Ok(())
}

fn records(path: &Path) -> Result<Vec<serde_json::Value>> {
    fs::read_to_string(path)?
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

// Cross-check the live overlap receipt against the independently captured
// restart sessions. This cannot establish process state from offline files.
fn correlate(
    rows: &[serde_json::Value],
    pc: &serde_json::Value,
    arm: &serde_json::Value,
) -> Result<()> {
    ensure!(rows.len() == 4);
    let mut last = 0;
    for (row, phase) in rows.iter().zip([
        "both_ready",
        "pc_stopped",
        "arm_finished_pc_stopped",
        "pc_continued",
    ]) {
        ensure!(row["phase"] == phase);
        let now = row["elapsed_us"]
            .as_u64()
            .ok_or_else(|| anyhow::anyhow!("missing time"))?;
        ensure!(now > last);
        last = now;
    }
    let ready = &rows[0];
    ensure!(ready["cross_key_denials"] == 2 && ready["cross_host_denials"] == 2);
    for (role, receipt) in [("pc", pc), ("arm", arm)] {
        ensure!(
            receipt["prior_pid"].as_u64().is_some_and(|v| v > 1)
                && receipt["prior_pid"] == ready[format!("{role}_pid")]
        );
        ensure!(
            receipt["boot_id"].as_str().is_some_and(|id| id.len() == 36)
                && receipt["boot_id"] == ready[format!("{role}_manager")]
        );
    }
    ensure!(arm["prior_pid"] != pc["prior_pid"] && arm["boot_id"] != pc["boot_id"]);
    ensure!(
        pc["prefix"].as_u64().is_some_and(|v| v > 0)
            && rows[1]["console_bytes"] == pc["prefix"]
            && rows[2]["console_bytes"] == pc["prefix"]
    );
    Ok(())
}

#[test]
fn replay() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/installed-pair");
    reboot::replay_profiles(&root, &["runtime-restart", "arm-runtime-restart"])?;
    let rows = records(&root.join("overlap.jsonl"))?;
    let pc = &records(&root.join("runtime-restart/events.jsonl"))?[0];
    let arm = &records(&root.join("arm-runtime-restart/events.jsonl"))?[0];
    correlate(&rows, pc, arm)?;
    ensure!(correlate(&rows, arm, pc).is_err());
    ensure!(correlate(&rows[..3], pc, arm).is_err());
    for (i, key, bad) in [
        (0, "arm_manager", pc["boot_id"].clone()),
        (0, "pc_pid", arm["prior_pid"].clone()),
        (0, "cross_key_denials", json!(1)),
        (0, "cross_host_denials", json!(1)),
        (1, "phase", json!("pc_continued")),
        (2, "elapsed_us", rows[1]["elapsed_us"].clone()),
        (2, "console_bytes", json!(0)),
    ] {
        let mut changed = rows.clone();
        changed[i][key] = bad;
        ensure!(correlate(&changed, pc, arm).is_err());
    }
    Ok(())
}

// Bind the placed job to the observed Arm manager and the subsequent
// independent UART status. The controller's archive is trusted input.
#[test]
fn placement_replay() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/arm-placement");
    let mut seen = std::collections::BTreeSet::new();
    for run in ["first", "final", "legacy"] {
        let dir = if run == "legacy" {
            root.with_file_name("arm-reconcile").join(run)
        } else {
            root.join(run)
        };
        reboot::replay_profiles(&dir, &["runtime-restart", "arm-runtime-restart"])?;
        let rows = records(&dir.join("overlap.jsonl"))?;
        let pc = records(&dir.join("runtime-restart/events.jsonl"))?;
        let arm = records(&dir.join("arm-runtime-restart/events.jsonl"))?;
        correlate(&rows, &pc[0], &arm[0])?;
        let node = records(&dir.join("node.jsonl"))?;
        let job: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("placement.json"))?)?;
        ensure!(seen.insert(arm[0]["boot_id"].as_str().unwrap().to_owned()));
        let observed = (run == "legacy")
            .then(|| -> Result<serde_json::Value> {
                Ok(serde_json::from_slice(&fs::read(
                    dir.join("arm-reconciled.json"),
                )?)?)
            })
            .transpose()?;
        let check = |job: &serde_json::Value| -> Result<()> {
            ensure!(
                job["manager"] == arm[0]["boot_id"]
                    && job["job"] == "arm-progress"
                    && job["members"] == 2
            );
            let r = &job["receipt"];
            if let Some(recovery) = &observed {
                let id = r["request"].as_str().context("missing request ID")?;
                ensure!(
                    id.len() == 32
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                );
                ensure!(
                    *recovery
                        == json!({"job":"arm-reconcile","manager":job["manager"],"members":2,"receipt":r})
                );
            }
            let before = serde_json::from_value::<u64>(r["before"].clone())?;
            let after = serde_json::from_value::<u64>(r["after"].clone())?;
            let stopped = serde_json::from_value::<[u64; 4]>(r["stopped"].clone())?;
            ensure!(
                before < after
                    && after >= 4096
                    && stopped[0] >= after
                    && stopped[1] == 0
                    && stopped[3] == 0
            );
            ensure!(r["epoch"] == 2 && r["retired"] == 1 && r["seq"] == 6);
            ensure!(
                node[4]["request"] == "6 start 2 2"
                    && node[4]["reply"]["result"] == 129
                    && node[4]["reply"]["counters"] == json!([0, 0, 0, 0])
            );
            ensure!(
                node[5]
                    == json!({"request":"7 status","reply":{"seq":7,"active":0,"epoch":2,"retired":1,"result":4,"counters":stopped}})
            );
            Ok(())
        };
        ensure!(node.len() >= 6);
        check(&job)?;
        let mut swapped = job.clone();
        swapped["manager"] = pc[0]["boot_id"].clone();
        ensure!(check(&swapped).is_err());
        let mut changed = job.clone();
        changed["receipt"]["stopped"][2] =
            json!(job["receipt"]["stopped"][2].as_u64().unwrap() ^ 1);
        ensure!(check(&changed).is_err());
    }
    Ok(())
}

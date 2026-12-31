// SPDX-License-Identifier: BSD-2-Clause
//! Two freshly installed diagnostic targets with independent SSH managers.
use super::*;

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

pub(super) fn placement(
    out: &Path,
    pc: &Client,
    arm: &Client,
    boot: &str,
    arm_boot: &str,
) -> Result<[u64; 4]> {
    let member = |client: &Client, id: &str| json!({"boot":id,"port":client.port,"identity":client.key,"known_hosts":client.pin});
    let x = member(pc, boot);
    let a = member(arm, arm_boot);
    let run = |inventory: serde_json::Value| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg("arm-progress")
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
    wrong["known_hosts"] = json!(arm.pin.with_file_name("peer.pin"));
    refuse(json!([x, wrong]), "HOST IDENTIFICATION HAS CHANGED")?;
    let pool = json!([x, a]);
    let raw = ok(run(pool.clone())?)?;
    let v: serde_json::Value = serde_json::from_str(&raw)?;
    ensure!(v["manager"] == arm_boot && v["job"] == "arm-progress" && v["members"] == 2);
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
            Ok(Some(placement(out, pc, arm, &boot, &arm_boot)?))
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
    for run in ["first", "final"] {
        let dir = root.join(run);
        reboot::replay_profiles(&dir, &["runtime-restart", "arm-runtime-restart"])?;
        let rows = records(&dir.join("overlap.jsonl"))?;
        let pc = records(&dir.join("runtime-restart/events.jsonl"))?;
        let arm = records(&dir.join("arm-runtime-restart/events.jsonl"))?;
        correlate(&rows, &pc[0], &arm[0])?;
        let node = records(&dir.join("node.jsonl"))?;
        let job: serde_json::Value =
            serde_json::from_slice(&fs::read(dir.join("placement.json"))?)?;
        ensure!(seen.insert(arm[0]["boot_id"].as_str().unwrap().to_owned()));
        let check = |job: &serde_json::Value| -> Result<()> {
            ensure!(
                job["manager"] == arm[0]["boot_id"]
                    && job["job"] == "arm-progress"
                    && job["members"] == 2
            );
            let r = &job["receipt"];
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

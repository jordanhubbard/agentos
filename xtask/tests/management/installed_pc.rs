// SPDX-License-Identifier: BSD-2-Clause
//! EFI-installed PC99 and Arm virt with bidirectional management.
use super::*;
use anyhow::Context;

pub(super) const DISK: &str = "37d7313c184fbb7ac673c4223cc3b1c00ab8ac74bf63f19f3e854b1144ba0a27";

#[test]
#[ignore = "needs pinned PC admission disk, Arm installation tools and KVM"]
fn both() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, Scenario::Both))
}

#[test]
#[ignore = "discard the PC reply and reconcile the installed targets over SSH"]
fn discarded() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, Scenario::Discard))
}

#[test]
#[ignore = "installed pair with operator journal and abrupt manager loss"]
fn manager_loss() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, Scenario::Journal))
}

#[test]
#[ignore = "time out a pinned SSH client after PC completion and inspect on a fresh connection"]
fn timeout() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, Scenario::Timeout))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scenario {
    Single,
    Both,
    Discard,
    HostBoth,
    HostHeld,
    HostDiscard,
    Journal,
    InspectFirstBoot,
    Timeout,
}

#[test]
#[ignore = "single-thread TCG on both installed targets, with discarded receipt checks"]
fn single_tcg() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, Scenario::Single))
}

impl Scenario {
    fn pc(self) -> (&'static str, &'static str) {
        match self {
            Self::HostBoth | Self::HostDiscard | Self::HostHeld => ("kvm", "host"),
            _ => (self.tcg().accel(), "EPYC-Milan-v2"),
        }
    }

    fn tcg(self) -> Tcg {
        if self == Self::Single {
            Tcg::Single
        } else {
            Tcg::Default
        }
    }
}

fn qualify(out: &Path, scenario: Scenario) -> Result<()> {
    let journal = matches!(scenario, Scenario::Journal | Scenario::InspectFirstBoot);
    if journal {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new()
            .mode(0o700)
            .create(out.join("journal"))?;
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("aos-pc-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let disk = dir.join("pc.raw");
    copy_input(
        Path::new(&env::var("PC99_ADMIT_DISK")?),
        &disk,
        installed_arm::PC_BYTES,
    )?;
    check(&disk, DISK)?;
    let (arm, pin, writer) = installed_arm::install(repo, out, dir)?;
    let pc_writer = installed_arm::writer(repo, dir, &disk, DISK, true)?;
    let disk = dir.join("installed.raw");
    let mut held = File::create_new(&disk)?;
    held.set_len(installed_arm::PC_BYTES)?;
    write!(held, "agentOS blank v1 pc99 {DISK}")?;
    held.sync_all()?;
    run_stage(repo, out, dir, "installer", "runtime", Media::Standard)?;
    installed_arm::verify(&held, &disk, DISK)?;
    check(&dir.join("writer.img"), &pc_writer)?;
    fs::remove_file(dir.join("writer.img"))?;
    run_with_tcg(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
        scenario.tcg(),
        reboot::LateStatus::Resume,
        |client, target| {
            Ok(Some(run_pc(
                repo, out, dir, client, target, scenario, None, None,
            )?))
        },
    )?;
    installed_arm::verify(&held, &disk, DISK)?;
    installed_arm::verify(&arm, &dir.join("port.raw"), pin)?;
    drop((held, arm));
    scratch.close()?;
    if journal {
        history::offline(out)?;
    }
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"pc99_sha256":DISK,"arm_virt_sha256":pin,
            "arm_writer_sha256":writer,"pc_efi_installed":true,"pc_writer_sha256":pc_writer,
            "same_inodes":true,"scratch_removed":true,"physical_boot_tested":false
        }))?,
    )?;
    Ok(())
}

pub(super) fn run_pc(
    repo: &Path,
    out: &Path,
    dir: &Path,
    arm: &Client,
    arm_target: &mut Vm,
    scenario: Scenario,
    usb_operator: Option<&Path>,
    prior: Option<&restart::Prior<'_>>,
) -> Result<[u64; 4]> {
    let discard = !matches!(
        scenario,
        Scenario::Both | Scenario::HostBoth | Scenario::HostHeld
    );
    let (accel, model) = scenario.pc();
    let journal = matches!(scenario, Scenario::Journal | Scenario::InspectFirstBoot);
    let image = dir.join("pc-runtime");
    ok(Command::new("make")
        .current_dir(repo)
        .arg("management-image")
        .env("MGMT_STAGE", "pc-runtime")
        .env("MGMT_OUT", &image)
        .env("MGMT_PUB", dir.join("runtime.key.pub"))
        .output()?)?;
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let pc = Client {
        address: "127.0.0.1",
        key: dir.join("runtime.key"),
        pin: image.join("pin"),
        port,
    };
    fs::write(
        &pc.pin,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(image.join("host.pub"))?
        ),
    )?;
    let mut manager = vm(
        Command::new(env!("CARGO_BIN_EXE_agentos-management"))
            .env("MGMT_OUT", &image)
            .env("MGMT_PORT", port.to_string()),
        &out.join("pc.admin"),
    )?;
    let until = Instant::now() + Duration::from_secs(30);
    let boot = loop {
        if let Ok(b) = management_boot(&pc) {
            break b;
        }
        ensure!(
            Instant::now() < until && manager.0.try_wait()?.is_none(),
            "lost manager"
        );
        sleep(Duration::from_millis(150));
    };
    if let Some(key) = usb_operator {
        pc.deny(key, "Permission denied")?;
        arm.deny(key, "Permission denied")?;
        println!("USB installer identity refused by both runtime managers");
    }
    let other = management_boot(arm)?;
    ensure!(other != boot);
    installed_pair::reject_peer(&pc, arm)?;
    installed_pair::reject_peer(arm, &pc)?;
    let status = capture_status(&pc)?;
    ensure!(console_snapshot(&pc, &status)?.is_empty());
    let mut addressed = addressed::Pair::start(&pc, arm, out)?;
    let member = |c: &Client, id: &str| addressed::member(addressed.as_ref(), c, id);
    let ar = member(arm, &other);
    let pool = json!([ar, member(&pc, &boot)]);
    if let Some(previous) = prior {
        previous.challenge(&pool, &pc, arm)?;
    }
    let launch = |members: &serde_json::Value| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .env_remove("MGMT_JOURNAL")
            .arg("pc99-survivor")
            .env_remove("MGMT_REQUEST")
            .env("MGMT_POOL", members.to_string())
            .output()?)
    };
    let deny = |members: &serde_json::Value, reason: &str| -> Result<()> {
        let r = launch(members)?;
        ensure!(
            r.status.code() == Some(1)
                && r.stdout.is_empty()
                && String::from_utf8_lossy(&r.stderr).contains(reason),
            "expected {reason} {r:?}"
        );
        println!("PC placement refused: {reason}");
        Ok(())
    };
    deny(&json!([ar]), "no eligible PC runtime")?;
    if addressed.is_some() {
        let mut absent = pool.clone();
        absent[0]["address"] = json!("10.77.0.13");
        absent.as_array_mut().unwrap().swap(0, 1);
        deny(&absent, "management SSH failed")?;
        if let Some(previous) = prior {
            let restart::Previous::InProcess { keys } = previous.source else {
                anyhow::bail!("saved pair requires loopback")
            };
            for (index, stage) in [(0, "arm-runtime"), (1, "pc-runtime")] {
                let mut stale = pool.clone();
                stale[index]["known_hosts"] = json!(keys.join(stage).join("address.pin"));
                deny(&stale, "HOST IDENTIFICATION HAS CHANGED")?;
                println!("refused prior {stage} host pin on reused address");
            }
        }
    }
    let inspect = |members: &serde_json::Value, manager: &str, request: &str| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .env_remove("MGMT_JOURNAL")
            .arg("pc99-reconcile")
            .env("MGMT_POOL", members.to_string())
            .env("MGMT_MANAGER", manager)
            .env("MGMT_REQUEST", request)
            .output()?)
    };
    let refused = |reply: Output, reason: &str| -> Result<()> {
        ensure!(
            reply.status.code() == Some(1)
                && reply.stdout.is_empty()
                && String::from_utf8_lossy(&reply.stderr).contains(reason),
            "expected {reason}: {reply:?}"
        );
        println!("PC reconciliation refused: {reason}");
        Ok(())
    };
    let request = "fccdffde9447719937e79fec8864b6af";
    refused(inspect(&pool, &boot, request)?, "PC claim unconfirmed")?;
    refused(inspect(&pool, &other, request)?, "wrong manager role")?;
    let stale = "00000000-0000-0000-0000-000000000000";
    refused(
        inspect(&json!([member(&pc, stale)]), stale, request)?,
        "stale manager boot",
    )?;
    // A failed submission can fence both VMs before the normal window.
    // Keep PC target power off until inspection ends. Its admission clock
    // starts at boot. Watch the PC manager and the already running Arm target.
    let (saved_root, runtime) = if let Some(restart::Prior {
        root,
        source: restart::Previous::Saved { runtime, .. },
    }) = prior
    {
        (Some(*root), *runtime)
    } else {
        (None, None)
    };
    let phase = if saved_root.is_some() {
        saved::debug_phase()?
    } else {
        saved::Phase::AfterJobs
    };
    let before = if scenario == Scenario::InspectFirstBoot {
        Some(out)
    } else {
        saved_root.filter(|_| phase == saved::Phase::Before)
    };
    if let Some(root) = before {
        saved::window(root, out, arm, &pc, &mut manager, arm_target, None)?;
        ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    }
    let mut target = vm(
        Command::new("qemu-system-x86_64")
            .current_dir(dir)
            .args([
                "-machine",
                "q35",
                "-accel",
                accel,
                "-cpu",
                model,
                "-m",
                "1024",
                "-display",
                "none",
                "-nic",
                "none",
                "-monitor",
                "none",
                "-no-reboot",
                "-serial",
                "unix:pc-runtime/channel",
                "-drive",
                "if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd",
                "-drive",
                "if=pflash,format=raw,snapshot=on,file=OVMF_VARS_4M.fd",
                "-drive",
                "if=ide,format=raw,snapshot=on,file=installed.raw",
            ])
            .args((scenario == Scenario::HostHeld).then_some("-S")),
        &out.join("pc.qemu"),
    )?;
    let start = Instant::now();
    // Inspect a named claim without touching the submit FIFO. Each
    // observation covers separate SSH sessions, not an atomic snapshot.
    let observe = |index: usize, timeout_us: u128, request: &str| -> Result<(Output, Vec<u8>)> {
        let begin = start.elapsed().as_micros();
        let state = pc.command(&format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = pc-runtime && if test -s /run/pc.claim; then echo nonempty; elif test -f /run/pc.claim; then echo empty; else echo absent; fi"#
        ))?;
        let bytes = console_snapshot(&pc, &status)?;
        fs::write(out.join(format!("timeout-{index}.serial")), &bytes)?;
        let probe = inspect(&pool, &boot, request)?;
        let observation = json!({
            "boot":boot, "request":request, "timeout_us":timeout_us,
            "start_us":begin, "end_us":start.elapsed().as_micros(),
            "claim":state.trim(), "code":probe.status.code(),
            "stdout":String::from_utf8_lossy(&probe.stdout),
            "stderr":String::from_utf8_lossy(&probe.stderr)
        });
        fs::write(
            out.join(format!("timeout-{index}.json")),
            serde_json::to_vec_pretty(&observation)?,
        )?;
        Ok((probe, bytes))
    };
    let reply = if journal {
        history::submit(out, &pool, "pc99-survivor", &boot, request, |run| run())?;
        inspect(&pool, &boot, request)?
    } else if scenario == Scenario::Timeout {
        // Hold the actual successful reply in the remote shell until the
        // local timeout kills ssh. The marker contains no challenge.
        let command = format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = pc-runtime && reply=$(/bin/aos-pc submit {request}) && test -n "$reply" && echo held >&2 && sleep 12 && echo "$reply""#
        );
        let lost = pc.ssh(&pc.key, &command)?;
        let timeout_us = start.elapsed().as_micros();
        let event = json!({
            "boot": boot, "request":request, "status":lost.status.code(),
            "timeout_us":timeout_us, "stdout_bytes":lost.stdout.len(),
            "stderr":String::from_utf8_lossy(&lost.stderr)
        });
        fs::write(
            out.join("disconnect.json"),
            serde_json::to_vec_pretty(&event)?,
        )?;
        ensure!(
            lost.status.code() == Some(124)
                && timeout_us >= 8_000_000
                && lost.stdout.is_empty()
                && lost.stderr == b"held\n",
            "expected timeout after withholding a completed reply: {lost:?}"
        );
        let (first, bytes) = observe(0, timeout_us, request)?;
        sleep(Duration::from_secs(5));
        let (second, later) = observe(1, timeout_us, request)?;
        ensure!(
            first.status.success()
                && second.status.success()
                && first.stdout == second.stdout
                && bytes == later
                && bytes == console_snapshot(&pc, &status)?
        );
        first
    } else if discard {
        // Execute the real helper but discard its entire submission receipt
        // inside the SSH manager. Never give its challenge to the reader.
        let command = format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = pc-runtime && exec /bin/aos-pc submit {request} >/dev/null"#
        );
        let lost = pc.ssh(&pc.key, &command)?;
        let lost_us = start.elapsed().as_micros();
        let status = fs::read_to_string("/proc/self/status")?;
        let allowed = status
            .lines()
            .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
            .context("affinity")?
            .trim();
        fs::write(
            out.join("targets.json"),
            serde_json::to_vec_pretty(&json!({
                "accel":accel,"affinity":allowed,"pc":cmdline(target.0.id())?,
                "arm":cmdline(arm_target.0.id())?, "pc_pid":target.0.id(),"arm_pid":arm_target.0.id(),
                "submit_us":lost_us,"status":lost.status.code(),"stdout_bytes":lost.stdout.len()
            }))?,
        )?;
        if lost.status.code() == Some(124) {
            let timeout_us = lost_us;
            observe(0, timeout_us, request)?;
            sleep(Duration::from_secs(5));
            observe(1, timeout_us, request)?;
        }
        ensure!(
            lost.status.success() && lost.stdout.is_empty(),
            "discard failed: {lost:?}"
        );
        inspect(&pool, &boot, request)?
    } else {
        if let Some(previous) = prior {
            restart::place(previous.root, &pool, "pc99-survivor").output()?
        } else {
            launch(&pool)?
        }
    };
    let elapsed = start.elapsed().as_micros();
    let snapshot = console_snapshot(&pc, &status).and_then(|bytes| {
        fs::write(out.join("pc.serial"), &bytes)?;
        Ok(bytes)
    });
    if accel == "kvm" {
        let launch = host_launch(out, &mut target, arm_target, elapsed);
        if !discard && !reply.status.success() {
            // An unavailable diagnostic must not mask the submission ID or
            // the original refusal. A successful placement still needs both.
            if let Err(error) = &snapshot {
                eprintln!("PC serial unavailable: {error}");
            }
            if let Err(error) = &launch {
                eprintln!("PC launch record unavailable: {error}");
            }
            // The CLI generates a fresh ID, distinct from our negative probes.
            // Never submit again or turn a later observation into a pass.
            if let Some(id) = failed_submission(&boot, &reply.stderr) {
                for i in 0..2 {
                    if i > 0 {
                        sleep(Duration::from_secs(1));
                    }
                    if let Err(error) = observe(i, elapsed, id) {
                        eprintln!("PC observation {i} unavailable: {error}");
                        break;
                    }
                }
            }
        } else {
            launch?;
        }
    }
    let result: serde_json::Value = serde_json::from_str(&ok(reply)?)?;
    let snapshot = snapshot?;
    ensure!(
        result["job"]
            == (if discard {
                "pc99-reconcile"
            } else {
                "pc99-survivor"
            })
            && result["manager"] == boot
            && result["members"] == 2
    );
    check_admission_console(&snapshot, &result)?;
    deny(&pool, "PC admission unavailable")?;
    let id = result["receipt"]["request"]
        .as_str()
        .context("missing request")?;
    ensure!(id.len() == 32 && (!discard || id == request));
    let wrong = if id.starts_with('a') { "b" } else { "a" }.to_owned() + &id[1..];
    refused(inspect(&pool, &boot, &wrong)?, "PC claim unconfirmed")?;
    let mut unavailable = pool.clone();
    unavailable[0]["boot"] = json!(stale);
    let reconciled: serde_json::Value =
        serde_json::from_str(&ok(inspect(&unavailable, &boot, id)?)?)?;
    ensure!(
        reconciled
            == json!({"job":"pc99-reconcile","manager":boot,"members":2,"receipt":result["receipt"]})
    );
    let repeated: serde_json::Value = serde_json::from_str(&ok(inspect(&pool, &boot, id)?)?)?;
    ensure!(repeated == reconciled && console_snapshot(&pc, &status)? == snapshot);
    fs::write(
        out.join("reconciled.json"),
        serde_json::to_vec_pretty(&reconciled)?,
    )?;
    if discard {
        pc.command(": > /run/pc.claim")?;
        refused(inspect(&pool, &boot, id)?, "PC claim unconfirmed")?;
        deny(&pool, "PC admission unavailable")?;
    }
    ensure!(arm_target.0.try_wait()?.is_none() && target.0.try_wait()?.is_none());
    // Keep operator traffic outside both timed submissions. A short Arm
    // receipt below still fences the pair without waiting for inspection.
    if let Some(root) = saved_root.filter(|_| phase == saved::Phase::AfterPc) {
        saved::window(root, out, arm, &pc, &mut target, arm_target, None)?;
        ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    }
    let placement = installed_pair::placement(
        out,
        &pc,
        arm,
        &boot,
        &other,
        arm_target.0.id(),
        discard,
        journal,
        prior.map(|p| p.root),
        addressed.as_ref(),
    );
    let counters = match placement {
        Err(err)
            if (journal && out.join("arm-refusal.json").try_exists()?)
                || (matches!(
                    prior,
                    Some(restart::Prior {
                        source: restart::Previous::Saved { .. },
                        ..
                    })
                ) && saved::progress::present(out)?) =>
        {
            ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
            saved::progress::capture(dir, out, &boot, &other, arm_target.0.id(), target.0.id())?;
            pc.command("rm /root/.ssh/authorized_keys")?;
            pc.deny(&pc.key, "Permission denied")?;
            history::kill_manager(&mut target, out, "pc-target")?;
            history::kill_manager(&mut manager, out, "pc-runtime")?;
            return Err(err.context(if journal {
                saved::progress::Short::Initial
            } else {
                saved::progress::Short::Saved
            }));
        }
        other => other?,
    };
    ensure!(target.0.try_wait()?.is_none() && arm_target.0.try_wait()?.is_none());
    ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    if let Some(root) = saved_root.filter(|_| phase == saved::Phase::AfterJobs) {
        saved::window(root, out, arm, &pc, &mut target, arm_target, runtime)?;
        ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    }
    if let Some(pair) = addressed.as_mut() {
        pair.capture(&pc, arm, &boot, &other, out)?;
    }
    pc.command("rm /root/.ssh/authorized_keys")?;
    pc.deny(&pc.key, "Permission denied")?;
    let saved_pair = matches!(
        prior,
        Some(restart::Prior {
            source: restart::Previous::Saved { .. },
            ..
        })
    );
    if saved_pair {
        history::kill_manager(&mut target, out, "pc-target")?;
    }
    if journal || saved_pair {
        history::kill_manager(&mut manager, out, "pc-runtime")?;
    }
    fs::write(
        out.join("pc.json"),
        serde_json::to_vec_pretty(&json!({"placement":result,
        "arm_manager":other,"pc_pid":target.0.id(),"arm_pid":arm_target.0.id(),
        "reply_discarded":discard,"launch_to_reply_us":elapsed,"revoked":true,"duplicate_refused":true}))?,
    )?;
    Ok(counters)
}

#[test]
fn replacement_is_not_an_install() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let disk = dir.path().join("installed.raw");
    let held = File::create_new(&disk)?;
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    installed_arm::verify(&held, &disk, empty)?;
    assert!(installed_arm::verify(&held, &disk, DISK).is_err());
    fs::rename(&disk, dir.path().join("original"))?;
    File::create_new(&disk)?;
    assert!(installed_arm::verify(&held, &disk, empty).is_err());
    Ok(())
}

// Trusted offline receipts. This cannot reestablish a live SSH session.
#[test]
fn paired_admission_replay() -> Result<()> {
    replay_pairs(false)
}

#[test]
#[ignore = "requires all four archived single-thread pairs to pass"]
fn single_screen() -> Result<()> {
    replay_pairs(true)
}

fn replay_pairs(screen: bool) -> Result<()> {
    use serde_json::Value;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    history::replay_unconfirmed(&root.join("manager-history/full"))?;
    let missed = root.join("pc-timeout/repeat");
    let failed: Value = serde_json::from_slice(&fs::read(missed.join("result.json"))?)?;
    ensure!(
        failed["passed"] == false
            && failed["error"]
                .as_str()
                .context("deadline error")?
                .contains("unix_wait_status(31744)")
    );
    replay_recovery(&missed)?;
    for name in ["single16", "reconcile16", "single28", "reconcile24"] {
        let dir = root.join("paired-tcg").join(name);
        let last = match name {
            "single16" => replay_recovery(&dir)?,
            "reconcile24" => replay_pending(&dir)?,
            _ => replay_snapshots(&dir, true)?,
        };
        let launch: Value = serde_json::from_slice(&fs::read(dir.join("targets.json"))?)?;
        ensure!(launch["submit_us"] == last.timeout);
    }
    let missed = root.join("arm-late/single24");
    let result: Value = serde_json::from_slice(&fs::read(missed.join("result.json"))?)?;
    let target: Value = serde_json::from_slice(&fs::read(missed.join("targets.json"))?)?;
    ensure!(
        result["passed"] == false
            && target["status"] == 124
            && target["submit_us"] == replay_snapshots(&missed, true)?.timeout
    );
    let delayed = root.join("arm-interval/slow");
    let outcome: Value = serde_json::from_slice(&fs::read(delayed.join("result.json"))?)?;
    ensure!(
        outcome["passed"] == false
            && outcome["error"]
                .as_str()
                .context("PC timeout")?
                .contains("unix_wait_status(31744)")
    );
    replay_snapshots(&delayed, true)?;
    ensure!(replay_recovery(&delayed).is_err());
    // A full interval still failed the independent target event floor.
    let short = root.join("arm-interval/named16");
    let failed: Value = serde_json::from_slice(&fs::read(short.join("result.json"))?)?;
    let measurement: Value = serde_json::from_slice(&fs::read(short.join("arm-interval.json"))?)?;
    let reason = "short before=134 after=3970) interval_ns=500067293";
    ensure!(
        failed["passed"] == false
            && failed["error"]
                .as_str()
                .context("progress")?
                .contains(reason)
            && measurement["status"] == 1
            && measurement["stdout_bytes"] == 0
            && measurement["diagnostic"]
                .as_str()
                .context("interval")?
                .contains(reason)
            && measurement["before"]["tid"].as_u64().is_some()
            && measurement["before"]["tid"] == measurement["after"]["tid"]
    );
    // The PC completed but the Arm helper fenced a short run. An
    // individual receipt cannot turn the combined test into a pass.
    let partial = root.join("pc-timeout/control");
    let failure: Value = serde_json::from_slice(&fs::read(partial.join("result.json"))?)?;
    let recovered: Value = serde_json::from_slice(&fs::read(partial.join("reconciled.json"))?)?;
    ensure!(
        failure["passed"] == false
            && failure["error"].as_str().context("Arm error")?.contains(
                "aos-node: invalid progress evidence, fence target (short before=140 after=1644)"
            )
            && recovered["job"] == "pc99-reconcile"
            && recovered["receipt"]["retired"] == true
            && recovered["receipt"]["calls"] == 32
    );
    let failed = root.join("arm-reconcile/ordinary");
    let result: Value = serde_json::from_slice(&fs::read(failed.join("result.json"))?)?;
    ensure!(result["passed"] == false);
    let failed = failed.join("arm-runtime-restart");
    ensure!(fs::read(failed.join("late.bin"))?.is_empty());
    ensure!(reboot::replay_late(&failed).is_err());
    let crossed = tcg::crossover(&root)?;
    let singles = crossed
        .iter()
        .filter(|(_, name)| name.starts_with("single"))
        .count();
    let mut identities = std::collections::BTreeSet::new();
    let mut challenges = std::collections::BTreeSet::new();
    for (suite, run) in [
        ("pc-admission", "efi"),
        ("pc-admission", "installed"),
        ("pc-admission", "combined"),
        ("pc-reconcile", "discard"),
        ("pc-reconcile", "ordinary"),
        ("arm-reconcile", "discard"),
        ("arm-reconcile", "normal"),
        ("arm-reconcile", "read-discard"),
        ("arm-reconcile", "read-ordinary"),
        ("manager-history", "repeat"),
        ("manager-history", "recovery"),
        ("manager-history", "baseline"),
        ("manager-inventory", "recovery"),
        ("manager-publication", "recovery"),
        ("pc-timeout", "cut"),
        ("pc-timeout", "double"),
        ("pc-timeout", "observe"),
        ("arm-interval", "installed"),
        ("arm-interval", "ordinary"),
        ("arm-interval", "named"),
        ("arm-interval", "named0"),
        ("arm-late", "ordinary"),
        ("arm-late", "single"),
    ]
    .into_iter()
    .chain(crossed)
    {
        let fresh = suite != "pc-admission";
        let dir = root.join(suite).join(run);
        let inventory = matches!(suite, "manager-inventory" | "manager-publication");
        let history = inventory || suite == "manager-history";
        let arm_inspection = history
            || matches!(
                suite,
                "arm-reconcile" | "pc-timeout" | "arm-interval" | "paired-tcg" | "arm-late"
            );
        let journaled = history && matches!(run, "repeat" | "recovery");
        let discarded = run.ends_with("discard")
            || matches!(suite, "pc-timeout" | "paired-tcg")
            || (matches!(suite, "arm-interval" | "arm-late") && run != "ordinary")
            || journaled;
        if journaled {
            history::replay(&dir, inventory)?;
        }
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let data = read("result.json")?;
        ensure!(
            data["passed"] == true
                && data["pc_efi_installed"] == true
                && data["physical_boot_tested"] == false
                && data["same_inodes"] == true
                && data["scratch_removed"] == true
                && data["pc99_sha256"] == DISK
                && data["arm_virt_sha256"]
                    == "0dfd270ec15293ca1a2e65cc8a67cad64c17e9f449438d54f4b9b03cd0b55fc7"
                && data["pc_writer_sha256"]
                    == "fa7423bcd8e260a2aa6d0751bebbd4e4a91993f950d17e789a243665a1444f17"
                && data["arm_writer_sha256"]
                    == "66d723ce555b35a983cab3f9af29d927313c5252628c71d3a264007aa254499f"
        );
        for role in ["installer", "arm-installer", "arm-runtime"] {
            let receipt = read(&format!("{role}.json"))?;
            ensure!(
                receipt["role"] == role
                    && [
                        "wrong_host_denied",
                        "wrong_key_denied",
                        "revoked",
                        "replay_denied",
                        "reverse_forward_denied"
                    ]
                    .iter()
                    .all(|k| receipt[*k] == true)
            );
        }
        reboot::replay_profiles(&dir, &["arm-runtime-restart"])?;
        if arm_inspection {
            reboot::replay_late(&dir.join("arm-runtime-restart"))?;
            if suite == "arm-late" {
                let restart = dir.join("arm-runtime-restart");
                reboot::verify_read(&restart, 0, &fs::read(restart.join("late.bin"))?)?;
            }
        }
        let arm = read("placement.json")?;
        let pc = read("pc.json")?;
        let recovered = fresh.then(|| read("reconciled.json")).transpose()?;
        let arm_recovered = arm_inspection
            .then(|| read("arm-reconciled.json"))
            .transpose()?;
        let records = |name: &str| -> Result<Vec<Value>> {
            Ok(fs::read_to_string(dir.join(name))?
                .lines()
                .map(serde_json::from_str)
                .collect::<Result<_, _>>()?)
        };
        let restart = records("arm-runtime-restart/events.jsonl")?;
        let rows = records("node.jsonl")?;
        ensure!(rows.len() >= 6);
        let serial = read_gzip_64k(&dir, "pc.serial.gz")?;
        let text = String::from_utf8_lossy(&serial).replace('\r', "");
        for manager in [&pc["placement"]["manager"], &arm["manager"]] {
            let id = manager.as_str().context("manager id")?;
            ensure!(id.len() == 36 && identities.insert(id.to_owned()));
        }
        let check = |p: &Value, a: &Value, t: &str| -> Result<()> {
            ensure!(
                p["arm_manager"] == a["manager"]
                    && p["arm_pid"] == restart[0]["prior_pid"]
                    && a["manager"] == restart[0]["boot_id"]
                    && p["pc_pid"].as_u64().is_some_and(|v| v > 1)
                    && p["pc_pid"] != p["arm_pid"]
                    && p["revoked"] == true
                    && p["duplicate_refused"] == true
            );
            let job = &p["placement"];
            let tick = job["receipt"]["challenge"].as_u64().context("challenge")?;
            let mut expected = json!({"calls":32,"retired":true,"challenge":tick});
            let mut action = "pc99-survivor";
            if let Some(observed) = &recovered {
                if discarded {
                    action = "pc99-reconcile";
                }
                let request = job["receipt"]["request"].as_str().context("request")?;
                ensure!(
                    request.len() == 32
                        && request
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        && (!discarded || request == "fccdffde9447719937e79fec8864b6af")
                        && p["reply_discarded"] == discarded
                );
                expected["request"] = json!(request);
                ensure!(
                    *observed
                        == json!({"job":"pc99-reconcile","manager":job["manager"],
                    "members":2,"receipt":expected})
                );
            }
            ensure!(
                tick != 0
                    && job["manager"] != a["manager"]
                    && job["members"] == 2
                    && job["job"] == action
                    && job["receipt"] == expected
            );
            let (before, after) = t
                .split_once(&format!("[rt] PC99 admission challenge=0x{tick:016x}\n"))
                .context("missing prompt")?;
            ensure!(
                t.matches("PC99 admission challenge=").count() == 1
                    && t.matches("PC99 admission granted").count() == 1
                    && !t.contains("admission refused")
                    && before.matches("[rt] pd started ok").count() == 5
                    && after.starts_with("[rt] PC99 admission granted\n")
                    && after.matches("[rt] pd started ok").count() == 2
                    && after.contains(
                        "PC99 survivor calls=32 page intact suspended slots removed unmapped"
                    )
                    && after.ends_with("[rt] parking on fault_ep\n")
            );
            let r = &a["receipt"];
            let mut arm_job = "arm-progress";
            if let Some(observed) = &arm_recovered {
                let id = r["request"].as_str().context("Arm request ID")?;
                if discarded {
                    ensure!(id == "139451ae37076e6225743166e90128b5");
                    arm_job = "arm-reconcile";
                }
                ensure!(
                    id.len() == 32
                        && id
                            .bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                );
                ensure!(r["request"] != job["receipt"]["request"]);
                ensure!(
                    *observed
                        == json!({"job":"arm-reconcile","manager":a["manager"],
                    "members":2,"receipt":r})
                );
            }
            let stopped: [u64; 4] = serde_json::from_value(r["stopped"].clone())?;
            let start = r["before"].as_u64().context("before")?;
            let end = r["after"].as_u64().context("after")?;
            ensure!(
                a["members"] == 2
                    && a["job"] == arm_job
                    && xtask::arm_progress::completed(start, end, stopped)
                    && r["retired"] == 1
                    && r["seq"] == 6
                    && r["epoch"] == 2
                    && rows[5]
                        == json!({"request":"7 status","reply":{"seq":7,"active":0,"epoch":2,"retired":1,"result":4,"counters":stopped}})
            );
            Ok(())
        };
        check(&pc, &arm, &text)?;
        if matches!(suite, "arm-interval" | "paired-tcg" | "arm-late") && discarded {
            let sample = read("arm-interval.json")?;
            let validate = |s: &Value| -> Result<()> {
                let interval = s["diagnostic"]
                    .as_str()
                    .and_then(|raw| raw.strip_prefix("interval_ns="))
                    .and_then(|raw| raw.strip_suffix('\n'))
                    .context("manager timing")?
                    .parse::<u64>()?;
                ensure!(
                    interval >= 500_000_000
                        && s["status"] == 0
                        && s["stdout_bytes"] == 0
                        && s["boot"] == arm["manager"]
                        && s["arm_pid"] == pc["arm_pid"]
                        && s["request"] == arm["receipt"]["request"]
                        && s["elapsed_ns"].as_u64().context("host elapsed")? > 0
                );
                if run == "installed" {
                    ensure!(s["before"].is_null() && s["after"].is_null());
                    return Ok(());
                }
                let before = &s["before"];
                let after = &s["after"];
                ensure!(
                    before["tid"].as_u64().context("task")? > 1 && before["tid"] == after["tid"]
                );
                for name in ["cpu_ns", "wait_ns", "slices"] {
                    ensure!(
                        before[name].as_u64().context("before")?
                            <= after[name].as_u64().context("after")?
                    );
                }
                Ok(())
            };
            validate(&sample)?;
            for (key, invalid) in [
                ("diagnostic", json!("interval_ns=499999999\n")),
                ("diagnostic", json!("interval_ns=500000000\nextra\n")),
                ("status", json!(124)),
                ("stdout_bytes", json!(1)),
                ("boot", pc["placement"]["manager"].clone()),
                ("request", pc["placement"]["receipt"]["request"].clone()),
                ("arm_pid", pc["pc_pid"].clone()),
            ] {
                let mut changed = sample.clone();
                changed[key] = invalid;
                ensure!(validate(&changed).is_err());
            }
            if run != "installed" {
                let mut stale = sample.clone();
                stale["after"]["tid"] = json!(0);
                ensure!(validate(&stale).is_err());
            }
        }
        if suite == "pc-timeout" && matches!(run, "cut" | "double") {
            let event = read("disconnect.json")?;
            let validate = |event: &Value| -> Result<()> {
                let elapsed = event["timeout_us"].as_u64().context("timeout time")?;
                ensure!(
                    event["status"] == 124
                        && event["stdout_bytes"] == 0
                        && event["stderr"] == "held\n"
                        && event["boot"] == pc["placement"]["manager"]
                        && event["request"] == pc["placement"]["receipt"]["request"]
                        && elapsed >= 8_000_000
                        && elapsed < pc["launch_to_reply_us"].as_u64().context("reply time")?
                );
                Ok(())
            };
            validate(&event)?;
            if run == "double" {
                let pair = replay_recovery(&dir)?;
                ensure!(
                    event["timeout_us"] == pair.timeout
                        && pc["placement"] == pair.placement
                        && serial == pair.serial
                        && pair.end < pc["launch_to_reply_us"].as_u64().unwrap()
                );
            }
            for (field, invalid) in [
                ("status", json!(0)),
                ("stdout_bytes", json!(1)),
                ("stderr", json!("")),
                ("boot", arm["manager"].clone()),
                ("request", arm["receipt"]["request"].clone()),
                ("timeout_us", json!(7_999_999)),
                ("timeout_us", pc["launch_to_reply_us"].clone()),
            ] {
                let mut changed = event.clone();
                changed[field] = invalid;
                ensure!(validate(&changed).is_err(), "accepted altered {field}");
            }
        }
        ensure!(challenges.insert(pc["placement"]["receipt"]["challenge"].as_u64().unwrap()));
        if fresh {
            let mut unrelated = pc.clone();
            unrelated["placement"]["receipt"]["request"] =
                json!("ffffffffffffffffffffffffffffffff");
            ensure!(check(&unrelated, &arm, &text).is_err());
            let mut mislabeled = pc.clone();
            mislabeled["reply_discarded"] = json!(!discarded);
            ensure!(check(&mislabeled, &arm, &text).is_err());
        }
        let mut changed = pc.clone();
        changed["placement"]["manager"] = arm["manager"].clone();
        ensure!(check(&changed, &arm, &text).is_err());
        ensure!(check(
            &pc,
            &arm,
            &text.replace("admission granted", "admission refused")
        )
        .is_err());
        if arm_recovered.is_some() {
            let mut wrong = arm.clone();
            wrong["receipt"]["request"] = pc["placement"]["receipt"]["request"].clone();
            ensure!(check(&pc, &wrong, &text).is_err());
            let mut other = arm.clone();
            other["job"] = json!(if discarded {
                "arm-progress"
            } else {
                "arm-reconcile"
            });
            ensure!(check(&pc, &other, &text).is_err());
        }
        let mut stale = arm.clone();
        stale["receipt"]["stopped"][2] = json!(u64::MAX);
        ensure!(check(&pc, &stale, &text).is_err());
        println!("{suite}/{run}: paired receipts verified, swapped manager, refused grant and stale counters rejected");
    }
    println!("single-thread TCG pairs passed {singles}/4");
    ensure!(
        !screen || singles == 4,
        "single-thread TCG screen failed: {singles}/4 pairs passed"
    );
    Ok(())
}

// A prompt never arrives. No target is connected, so this test makes
// no assertion about a disconnected PC's state.
#[test]
#[ignore = "real management VM without a target"]
fn absent() -> Result<()> {
    report("PC_PAIR_RESULT", |out| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let scratch = tempfile::Builder::new()
            .prefix("aos-absent-")
            .tempdir_in("/var/tmp")?;
        let dir = scratch.path();
        prepare_manager_inputs(dir)?;
        for suffix in ["key", "key.pub"] {
            fs::rename(
                dir.join(format!("runtime.{suffix}")),
                dir.join(format!("pc-runtime.{suffix}")),
            )?;
        }
        let (admin, pc, _, _) = start_manager(repo, out, dir, "pc-runtime", "installer")?;
        let boot = management_boot(&pc)?;
        let status = capture_status(&pc)?;
        let request = "fccdffde9447719937e79fec8864b6af";
        let start = Instant::now();
        let lost = pc.ssh(&pc.key,&format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = pc-runtime && echo $$ >&2 && exec /bin/aos-pc submit {request}"#
        ))?;
        let timeout_us = start.elapsed().as_micros();
        ensure!(
            lost.status.code() == Some(124) && timeout_us >= 8_000_000 && lost.stdout.is_empty(),
            "expected timeout: {lost:?}"
        );
        let pid: u32 = std::str::from_utf8(&lost.stderr)?.trim().parse()?;
        ensure!(pid > 1);
        let empty = "test -f /run/pc.claim && test ! -s /run/pc.claim";
        pc.command(empty)?;
        sleep(Duration::from_secs(6));
        pc.command(&format!("{empty} && test ! -d /proc/{pid}"))?;
        let pool = json!([{"boot":boot,"port":pc.port,"identity":pc.key,"known_hosts":pc.pin}]);
        for (job, id, reason) in [
            ("pc99-reconcile", request, "PC claim unconfirmed"),
            ("pc99-survivor", request, "PC admission unavailable"),
            (
                "pc99-survivor",
                "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                "PC admission unavailable",
            ),
        ] {
            let o = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
                .env_remove("MGMT_JOURNAL")
                .arg(job)
                .env("MGMT_POOL", pool.to_string())
                .env("MGMT_MANAGER", &boot)
                .env("MGMT_REQUEST", id)
                .output()?;
            ensure!(
                o.status.code() == Some(1)
                    && o.stdout.is_empty()
                    && String::from_utf8_lossy(&o.stderr).contains(reason),
                "expected {reason}: {o:?}"
            );
            println!("{job} {id}: {reason}");
        }
        pc.command(empty)?;
        ensure!(management_boot(&pc)? == boot && console_snapshot(&pc, &status)?.is_empty());
        drop(admin);
        scratch.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "passed":true,"boot":boot,"request":request,"helper_pid":pid,"helper_gone":true,
                "timeout_us":timeout_us,"status":lost.status.code(),"claim_bytes":0,"refused":3,
                "target_attached":false,"scratch_removed":true
            }))?,
        )?;
        Ok(())
    })
}
struct Recovery {
    placement: serde_json::Value,
    serial: Vec<u8>,
    timeout: u64,
    end: u64,
}

// Two independent reads of the original manager and the same job.
fn replay_recovery(dir: &Path) -> Result<Recovery> {
    replay_snapshots(dir, false)
}

// The console is sampled before inspection on another SSH session.
fn read_snapshot(dir: &Path, n: usize, growing: bool) -> Result<(Recovery, u64)> {
    let data = fs::read(dir.join(format!("timeout-{n}.json")))?;
    let probe: serde_json::Value = serde_json::from_slice(&data)?;
    let placement: serde_json::Value =
        serde_json::from_str(probe["stdout"].as_str().context("probe")?)?;
    let start = probe["start_us"].as_u64().context("begin")?;
    let end = probe["end_us"].as_u64().context("end")?;
    let timeout = probe["timeout_us"].as_u64().context("deadline")?;
    ensure!(
        timeout >= 8_000_000
            && start >= timeout
            && end > start
            && probe["boot"].as_str().is_some_and(|s| s.len() == 36)
            && placement["manager"] == probe["boot"]
            && placement["receipt"]["request"] == probe["request"]
            && probe["request"] == "fccdffde9447719937e79fec8864b6af"
            && probe["claim"] == "nonempty"
            && probe["code"] == 0
            && probe["stderr"] == ""
            && placement["job"] == "pc99-reconcile"
            && placement["members"] == 2
            && placement["receipt"]["calls"] == 32
            && placement["receipt"]["retired"] == true
    );
    let tick = placement["receipt"]["challenge"]
        .as_u64()
        .context("challenge")?;
    let serial = read_gzip_64k(dir, &format!("timeout-{n}.serial.gz"))?;
    let text = String::from_utf8_lossy(&serial).replace('\r', "");
    let marker =
        format!("[rt] PC99 admission challenge=0x{tick:016x}\n[rt] PC99 admission granted\n");
    let (_, after) = text.split_once(&marker).context("grant")?;
    ensure!(
        tick != 0
            && text.matches("PC99 admission challenge=").count() == 1
            && text.matches("PC99 admission granted").count() == 1
    );
    if growing && n == 0 {
        ensure!(
            after.contains("PC99 deleted slot retry reported InvalidCapability")
                && !after.contains("PC99 survivor calls=")
        );
    } else {
        ensure!(
            after.contains("PC99 survivor calls=32 page intact suspended slots removed unmapped")
                && after.ends_with("[rt] parking on fault_ep\n")
        );
    }
    Ok((
        Recovery {
            placement,
            serial,
            timeout,
            end,
        },
        start,
    ))
}

fn replay_snapshots(dir: &Path, growing: bool) -> Result<Recovery> {
    let (first, _) = read_snapshot(dir, 0, growing)?;
    let (last, start) = read_snapshot(dir, 1, growing)?;
    ensure!(
        last.serial.starts_with(&first.serial)
            && (growing == (first.serial.len() < last.serial.len()))
            && first.placement == last.placement
            && first.timeout == last.timeout
            && start
                .checked_sub(first.end)
                .is_some_and(|gap| gap >= 5_000_000)
    );
    Ok(last)
}

// This retained failure has one refused inspection followed by a
// positive one. Do not use the terminal receipt for the earlier read.
fn replay_pending(dir: &Path) -> Result<Recovery> {
    let (last, start) = read_snapshot(dir, 1, false)?;
    let probe: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("timeout-0.json"))?)?;
    let begin = probe["start_us"].as_u64().context("first start")?;
    let end = probe["end_us"].as_u64().context("first end")?;
    ensure!(
        probe["boot"] == last.placement["manager"]
            && probe["request"] == last.placement["receipt"]["request"]
            && probe["claim"] == "nonempty"
            && probe["timeout_us"] == last.timeout
            && begin >= last.timeout
            && end > begin
            && start.checked_sub(end).is_some_and(|gap| gap >= 5_000_000)
            && probe["code"] == 1
            && probe["stdout"] == ""
            && probe["stderr"]
                .as_str()
                .is_some_and(|s| s.starts_with("aos-pc: invalid PC completion\n"))
    );
    let prefix = read_gzip_64k(dir, "timeout-0.serial.gz")?;
    let text = String::from_utf8_lossy(&prefix);
    ensure!(
        prefix.len() < last.serial.len()
            && last.serial.starts_with(&prefix)
            && text.contains("PC99 deleted slot retry reported InvalidCapability")
            && !text.contains("PC99 survivor calls=")
    );
    ensure!(replay_snapshots(dir, true).is_err());
    Ok(last)
}

#[test]
fn installed_pair_refusals() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/installed-usb-pair/timeout");
    let outcome: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
    let targets: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("targets.json"))?)?;
    let late = replay_snapshots(&dir, true)?;
    ensure!(
        outcome["passed"] == false
            && targets["status"] == 124
            && targets["stdout_bytes"] == 0
            && targets["submit_us"] == late.timeout
    );
    ensure!(replay_recovery(&dir).is_err());
    let short = dir.with_file_name("short");
    let submission: serde_json::Value =
        serde_json::from_slice(&fs::read(short.join("arm-submission.json"))?)?;
    let failure: serde_json::Value = serde_json::from_slice(&fs::read(short.join("result.json"))?)?;
    let diagnostic = submission["diagnostic"].as_str().context("diagnostic")?;
    ensure!(
        submission["status"] == 1
            && submission["stdout_bytes"] == 0
            && diagnostic.contains("short before=97 after=2671) interval_ns=500147162")
            && diagnostic.contains("placement unconfirmed")
            && failure["passed"] == false
            && failure["error"]
                .as_str()
                .context("short run")?
                .ends_with(diagnostic)
    );
    Ok(())
}

pub(super) fn cmdline(pid: u32) -> Result<Vec<String>> {
    Ok(fs::read_to_string(format!("/proc/{pid}/cmdline"))?
        .split_terminator('\0')
        .map(str::to_owned)
        .collect())
}

// Observe the owned PC process after timing the operation. The manager
// also uses KVM, so a host-wide KVM check would not identify this VM.
fn host_launch(out: &Path, pc: &mut Vm, arm: &mut Vm, elapsed: u128) -> Result<()> {
    ensure!(pc.0.try_wait()?.is_none() && arm.0.try_wait()?.is_none());
    let pid = pc.0.id();
    let mut kvm = Vec::new();
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))? {
        let link = match fs::read_link(entry?.path()) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            other => other?,
        };
        let s = link.to_string_lossy();
        if s == "anon_inode:kvm-vm" || s.starts_with("anon_inode:kvm-vcpu:") {
            kvm.push(s.into_owned());
        }
    }
    kvm.sort();
    let status = fs::read_to_string(format!("/proc/{pid}/status"))?;
    let affinity = status
        .lines()
        .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
        .context("PC affinity")?
        .trim();
    let row = json!({"pc_pid":pid,"arm_pid":arm.0.id(),"affinity":affinity,
        "pc":cmdline(pid)?,"arm":cmdline(arm.0.id())?,"kvm":kvm,"launch_to_reply_us":elapsed});
    fs::write(out.join("host.json"), serde_json::to_vec_pretty(&row)?)?;
    ensure!(pc.0.try_wait()?.is_none() && arm.0.try_wait()?.is_none());
    ensure!(
        kvm == ["anon_inode:kvm-vcpu:0", "anon_inode:kvm-vm"],
        "missing single KVM vCPU"
    );
    Ok(())
}
#[test]
fn pc_cpu_contract() {
    use Scenario::*;
    for scenario in [Both, Discard, Journal, Timeout] {
        assert_eq!(scenario.pc(), ("tcg", "EPYC-Milan-v2"));
    }
    assert_eq!(Single.pc(), ("tcg,thread=single", "EPYC-Milan-v2"));
    for scenario in [HostBoth, HostDiscard] {
        assert_eq!(scenario.pc(), ("kvm", "host"));
    }
}

// Only the first complete CLI record may supply the ID. A later SSH
// diagnostic must never choose which claim to inspect.
pub(super) fn failed_submission<'a>(boot: &str, stderr: &'a [u8]) -> Option<&'a str> {
    let (line, rest) = std::str::from_utf8(stderr).ok()?.split_once('\n')?;
    let id = line.strip_prefix(&format!("PC submission MGMT_MANAGER={boot} MGMT_REQUEST="))?;
    (id.len() == 32
        && id
            .bytes()
            .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f'))
        && !rest.lines().any(|s| s.starts_with("PC submission ")))
    .then_some(id)
}

#[test]
fn failed_submission_identity() {
    let boot = "90b3fb77-f081-4b85-9f61-0c2d4a161a8f";
    let id = "cb3c62592e4c685a55b14fa6d9f718de";
    let old: serde_json::Value = serde_json::from_str(include_str!(
        "../../../docs/qualification/jan01/pc-pressure/retained/result.json"
    ))
    .unwrap();
    let msg = old["error"]
        .as_str()
        .unwrap()
        .strip_prefix("exit status: 1 ")
        .unwrap();
    assert_eq!(failed_submission(boot, msg.as_bytes()), Some(id));
    assert_eq!(failed_submission("stale", msg.as_bytes()), None);
    for bad in [
        msg.repeat(2),
        format!("warning\n{msg}"),
        msg.replace("PC submission", "Arm submission"),
        msg.replace(id, "a"),
        msg.replace(id, &"g".repeat(32)),
        msg.replace(id, &id.to_uppercase()),
        msg.lines().next().unwrap().to_string(),
    ] {
        assert_eq!(failed_submission(boot, bad.as_bytes()), None);
    }
}

#[test]
fn completed_inspection() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/pc-failed-inspection");
    let dir = root.join("timeout");
    let read = |name: &str| -> Result<serde_json::Value> {
        Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
    };
    let lost = read("disconnect.json")?;
    let recovered = replay_recovery(&dir)?;
    let result = read("result.json")?;
    ensure!(
        fs::read_to_string(root.join("timeout.rc"))? == "0\n"
            && result["passed"] == true
            && result["physical_boot_tested"] == false
            && result["same_inodes"] == true
            && result["pc99_sha256"] == DISK
            && lost["timeout_us"] == recovered.timeout
            && lost["status"] == 124
            && lost["stdout_bytes"] == 0
            && lost["stderr"] == "held\n"
            && lost["boot"] == recovered.placement["manager"]
            && lost["request"] == recovered.placement["receipt"]["request"]
            && recovered.serial == read_gzip_64k(&dir, "pc.serial.gz")?
    );
    Ok(())
}
pub(super) fn check_admission_console(snapshot: &[u8], result: &serde_json::Value) -> Result<()> {
    let tick = result["receipt"]["challenge"]
        .as_u64()
        .context("missing PC challenge")?;
    let text = String::from_utf8_lossy(snapshot).replace('\r', "");
    let prompt = format!("[rt] PC99 admission challenge=0x{tick:016x}\n");
    let (prefix, tail) = text.split_once(&prompt).context("PC challenge mismatch")?;
    ensure!(
        prefix.matches("[rt] pd started ok").count() == 5
            && tail.matches("[rt] pd started ok").count() == 2
            && tail.starts_with("[rt] PC99 admission granted\n")
            && tail.contains("PC99 survivor calls=32 page intact suspended slots removed unmapped")
            && tail.contains("[rt] parking on fault_ep")
            && !text.contains("admission refused")
    );
    Ok(())
}

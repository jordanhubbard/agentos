// SPDX-License-Identifier: BSD-2-Clause
//! EFI-installed PC99 and Arm virt with bidirectional management.
use super::*;
use anyhow::Context;

const DISK: &str = "37d7313c184fbb7ac673c4223cc3b1c00ab8ac74bf63f19f3e854b1144ba0a27";

#[test]
#[ignore = "needs pinned PC admission disk, Arm installation tools and KVM"]
fn both() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, false, false))
}

#[test]
#[ignore = "discard the PC reply and reconcile the installed targets over SSH"]
fn discarded() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, true, false))
}

#[test]
#[ignore = "installed pair with operator journal and abrupt manager loss"]
fn manager_loss() -> Result<()> {
    report("PC_PAIR_RESULT", |out| qualify(out, true, true))
}

fn qualify(out: &Path, discard: bool, journal: bool) -> Result<()> {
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
    run_with_ready(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
        |client, target| {
            Ok(Some(run_pc(
                repo, out, dir, client, target, discard, journal,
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

fn run_pc(
    repo: &Path,
    out: &Path,
    dir: &Path,
    arm: &Client,
    arm_target: &mut Vm,
    discard: bool,
    journal: bool,
) -> Result<[u64; 4]> {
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
    let other = management_boot(arm)?;
    ensure!(other != boot);
    installed_pair::reject_peer(&pc, arm)?;
    installed_pair::reject_peer(arm, &pc)?;
    let status = capture_status(&pc)?;
    ensure!(console_snapshot(&pc, &status)?.is_empty());
    let member = |c: &Client, id: &str| json!({"boot":id,"port":c.port,"identity":c.key,"known_hosts":c.pin});
    let ar = member(arm, &other);
    let pool = json!([ar, member(&pc, &boot)]);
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
    let mut target = vm(
        Command::new("qemu-system-x86_64").current_dir(dir).args([
            "-machine",
            "q35,accel=tcg",
            "-cpu",
            "EPYC-Milan-v2",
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
        ]),
        &out.join("pc.qemu"),
    )?;
    let start = Instant::now();
    let reply = if journal {
        history::submit(out, &pool, "pc99-survivor", &boot, request)?;
        inspect(&pool, &boot, request)?
    } else if discard {
        // Execute the real helper but discard its entire submission receipt
        // inside the SSH manager. Never give its challenge to the reader.
        let command = format!(
            r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = pc-runtime && exec /bin/aos-pc submit {request} >/dev/null"#
        );
        let lost = pc.ssh(&pc.key, &command)?;
        ensure!(
            lost.status.success() && lost.stdout.is_empty(),
            "discard failed: {lost:?}"
        );
        inspect(&pool, &boot, request)?
    } else {
        launch(&pool)?
    };
    let elapsed = start.elapsed().as_micros();
    let snapshot = console_snapshot(&pc, &status)?;
    fs::write(out.join("pc.serial"), &snapshot)?;
    let result: serde_json::Value = serde_json::from_str(&ok(reply)?)?;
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
    let tick = result["receipt"]["challenge"]
        .as_u64()
        .context("missing PC challenge")?;
    let text = String::from_utf8_lossy(&snapshot).replace('\r', "");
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
    let counters = installed_pair::placement(out, &pc, arm, &boot, &other, discard, journal)?;
    ensure!(target.0.try_wait()?.is_none() && arm_target.0.try_wait()?.is_none());
    ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    pc.command("rm /root/.ssh/authorized_keys")?;
    pc.deny(&pc.key, "Permission denied")?;
    if journal {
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
    use serde_json::Value;
    use std::io::Read;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    history::replay_unconfirmed(&root.join("manager-history/full"))?;
    let failed = root.join("arm-reconcile/ordinary");
    let result: Value = serde_json::from_slice(&fs::read(failed.join("result.json"))?)?;
    ensure!(result["passed"] == false);
    let failed = failed.join("arm-runtime-restart");
    ensure!(fs::read(failed.join("late.bin"))?.is_empty());
    ensure!(reboot::replay_late(&failed).is_err());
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
    ] {
        let fresh = suite != "pc-admission";
        let dir = root.join(suite).join(run);
        let journaled = matches!(suite, "manager-history" | "manager-inventory")
            && matches!(run, "repeat" | "recovery");
        let discarded = run.ends_with("discard") || journaled;
        if journaled {
            history::replay(&dir, suite == "manager-inventory")?;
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
        if matches!(
            suite,
            "arm-reconcile" | "manager-history" | "manager-inventory"
        ) {
            reboot::replay_late(&dir.join("arm-runtime-restart"))?;
        }
        let arm = read("placement.json")?;
        let pc = read("pc.json")?;
        let recovered = fresh.then(|| read("reconciled.json")).transpose()?;
        let arm_recovered = (matches!(
            suite,
            "arm-reconcile" | "manager-history" | "manager-inventory"
        ))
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
        let raw = fs::read(dir.join("pc.serial.gz"))?;
        let mut serial = Vec::new();
        let mut stream = flate2::bufread::GzDecoder::new(&raw[..]);
        (&mut stream).take(65537).read_to_end(&mut serial)?;
        ensure!(stream.get_ref().is_empty() && serial.len() <= 65536);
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
                    && start < end
                    && end >= 4096
                    && stopped[0] >= end
                    && stopped[1] == 0
                    && stopped[3] == 0
                    && r["retired"] == 1
                    && r["seq"] == 6
                    && r["epoch"] == 2
                    && rows[5]
                        == json!({"request":"7 status","reply":{"seq":7,"active":0,"epoch":2,"retired":1,"result":4,"counters":stopped}})
            );
            Ok(())
        };
        check(&pc, &arm, &text)?;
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
    Ok(())
}

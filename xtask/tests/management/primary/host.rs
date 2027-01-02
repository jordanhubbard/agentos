// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use serde_json::Value;
// Keep the complete launch contract of the prior installed pair except
// for the PC accelerator and CPU. The Arm PTY profile is distinct from
// the dual UARTs in the earlier TCG comparison.
fn host_profile(launch: &serde_json::Value, affinity: &str) -> Result<()> {
    use std::io::Read;
    let baseline = include_bytes!(
        "../../../../docs/qualification/jan01/installed-usb-pair/live/second/targets.json.gz"
    );
    let mut previous: serde_json::Value =
        serde_json::from_reader(flate2::read::GzDecoder::new(&baseline[..]).take(65537))?;
    ensure!(
        previous["pc"][3] == "-accel"
            && previous["pc"][4] == "tcg"
            && previous["pc"][5] == "-cpu"
            && previous["pc"][6] == "EPYC-Milan-v2"
    );
    previous["pc"][4] = json!("kvm");
    previous["pc"][6] = json!("host");
    ensure!(
        launch["pc"] == previous["pc"]
            && launch["arm"] == previous["arm"]
            && launch["kvm"] == json!(["anon_inode:kvm-vcpu:0", "anon_inode:kvm-vm"])
            && launch["affinity"] == affinity
            && launch["pc_pid"].as_u64().is_some_and(|p| p > 1)
            && launch["arm_pid"].as_u64().is_some_and(|p| p > 1)
            && launch["pc_pid"] != launch["arm_pid"]
            && launch["launch_to_reply_us"].as_u64().is_some_and(|t| t > 0)
    );
    Ok(())
}

fn read(dir: &Path, file: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?)
}

fn check_boot(dir: &Path, affinity: &str) -> Result<Value> {
    let launch = read(dir, "host.json")?;
    host_profile(&launch, affinity)?;
    let receipt = read(dir, "reconciled.json")?;
    ensure!(receipt["job"] == "pc99-reconcile" && receipt["members"] == 2);
    pc_receipt(&receipt, &unpack(dir, "pc.serial.gz")?)?;
    for (field, replacement) in [
        ("kvm", json!([])),
        ("arm_pid", launch["pc_pid"].clone()),
        ("affinity", json!("")),
    ] {
        let mut changed = launch.clone();
        changed[field] = replacement;
        ensure!(host_profile(&changed, affinity).is_err());
    }
    let mut changed = launch.clone();
    changed["pc"][4] = json!("tcg");
    ensure!(host_profile(&changed, affinity).is_err());
    Ok(launch)
}

fn passed(dir: &Path, affinity: Option<&str>, disk: &str) -> Result<()> {
    let boots = replay_pair(dir)?;
    let result = read(dir, "result.json")?;
    ensure!(
        result["passed"] == true
            && result["physical"] == false
            && result["same_disks"] == true
            && result["withheld_reconciled"] == true
            && result["managers"] == json!(boots)
            && result["pc"] == disk
            && result["arm"] == pin("qemu_virt_aarch64.raw")
    );
    let targets: Value = serde_json::from_slice(&unpack(&dir.join("second"), "targets.json.gz")?)?;
    if let Some(mask) = affinity {
        for stage in ["runtime", "second"] {
            let run = dir.join(stage);
            let launch = check_boot(&run, mask)?;
            let pc = read(&run, "pc.json")?;
            for field in ["arm_pid", "pc_pid", "launch_to_reply_us"] {
                ensure!(pc[field] == launch[field]);
            }
            if stage == "second" {
                ensure!(targets["accel"] == "kvm");
                for field in ["pc", "arm", "affinity", "pc_pid", "arm_pid"] {
                    ensure!(targets[field] == launch[field]);
                }
            }
        }
    } else {
        ensure!(targets["accel"] == "tcg" && targets["pc"][6] == "EPYC-Milan-v2");
    }
    Ok(())
}

#[test]
fn replay() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/primary-host-cpu");
    let group = "16,18,20,22";
    let mut accepted = 0;
    for (name, mask) in [
        ("control", None),
        ("pilot", Some(group)),
        ("fast", Some("0,2,4,6")),
        ("repeat", Some(group)),
    ] {
        let dir = root.join(name);
        let result = read(&dir, "result.json")?;
        let rc = fs::read_to_string(root.join(format!("{name}.rc")))?;
        let keyboard = read(&dir, "keyboard.json")?;
        ensure!(
            keyboard["passed"] == true
                && keyboard["physical"] == false
                && keyboard["installer"]
                    == read(&root.join("control"), "result.json")?["installer"]
                && keyboard["targets"][0]["sha256"] == installed_pc::DISK
                && keyboard["targets"][1]["sha256"] == pin("qemu_virt_aarch64.raw")
        );
        if matches!(name, "repeat" | "control") {
            passed(&dir, mask, installed_pc::DISK)?;
            ensure!(rc == "0\n");
            accepted += usize::from(mask.is_some());
            continue;
        }
        ensure!(result["passed"] == false && rc == "2\n");
        let run = dir.join("runtime");
        let error = result["error"].as_str().unwrap();
        ensure!(error.contains("placement unconfirmed"));
        if name == "pilot" {
            let launch = check_boot(&run, group)?;
            let submit: Value = serde_json::from_slice(&unpack(&run, "arm-submission.json.gz")?)?;
            let refusal = read(&run, "arm-refusal.json")?;
            let reason = "short before=106 after=2154) interval_ns=500067034";
            ensure!(
                submit["arm_pid"] == launch["arm_pid"]
                    && submit["boot"] == refusal["boot"]
                    && error.contains(reason)
                    && error.contains(submit["boot"].as_str().unwrap())
                    && error.contains(refusal["request"].as_str().unwrap())
            );
            for event in [submit, refusal] {
                ensure!(
                    event["status"] == 1
                        && event["stdout_bytes"] == 0
                        && event["diagnostic"]
                            .as_str()
                            .is_some_and(|d| d.contains(reason))
                );
            }
        } else {
            host_profile(&read(&run, "host.json")?, mask.unwrap())?;
            let text = String::from_utf8(unpack(&run, "pc.serial.gz")?)?.replace('\r', "");
            ensure!(error.contains("PC admission failed")
                && text.contains("[rt] PC99 admission granted\n")
                && text.contains("[rt] PC99 pressure first_us=0x0000000000000370\n")
                && text.ends_with("[rt] PC99 pressure remaining_us=0x0000000000000014\n[rt] PC99 service report rejected: survivor\n")
                && !text.contains("PC99 survivor calls="));
        }
    }
    println!("Host PC paired trials passed {accepted}/3");
    if env::var_os("PRIMARY_HOST_SCREEN").is_some() {
        ensure!(accepted == 3, "incomplete host PC acceptance");
    }
    Ok(())
}

// The diagnostic samples the client SC twice. A successful report needs
// both samples positive and their sum strictly above one budget.
fn pressure_samples(bytes: &[u8]) -> Result<(u64, u64)> {
    use anyhow::Context;
    let text = String::from_utf8_lossy(bytes);
    let mut rows = text
        .lines()
        .filter_map(|line| line.strip_prefix("[rt] PC99 pressure "));
    let mut next = |prefix: &str| -> Result<u64> {
        let digits = rows
            .next()
            .and_then(|s| s.strip_prefix(prefix))
            .context("pressure field")?;
        ensure!(digits.len() == 16 && digits.bytes().all(|b| b.is_ascii_hexdigit()));
        Ok(u64::from_str_radix(digits, 16)?)
    };
    let first = next("first_us=0x")?;
    let remaining = next("remaining_us=0x")?;
    ensure!(
        rows.next().is_none()
            && first > 0
            && remaining > 0
            && first.checked_add(remaining).is_some_and(|sum| sum > 1000)
    );
    Ok((first, remaining))
}

#[test]
fn pressure_boundaries() -> Result<()> {
    let rows = |a: u64, b: u64| {
        format!("[rt] PC99 pressure first_us=0x{a:016x}\r\n[rt] PC99 pressure remaining_us=0x{b:016x}\r\n")
    };
    for (a, b) in [(880, 20), (880, 120), (0, 1200), (1200, 0), (u64::MAX, 1)] {
        ensure!(pressure_samples(rows(a, b).as_bytes()).is_err());
    }
    let valid = rows(880, 121);
    ensure!(pressure_samples(valid.as_bytes())? == (880, 121));
    ensure!(pressure_samples(valid.repeat(2).as_bytes()).is_err());
    ensure!(pressure_samples(valid.replace("first_us", "remaining_us").as_bytes()).is_err());
    Ok(())
}

fn pressure_installer() -> &'static str {
    include_str!("../../../../docs/qualification/jan01/pc-pressure/SHA256SUMS")
        .lines()
        .next()
        .unwrap()
        .strip_suffix("  installer.raw")
        .unwrap()
}

#[test]
fn pressure_replay() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/pc-pressure");
    let installer = pressure_installer();
    let disk = pressure_pin();
    ensure!(disk != installed_pc::DISK);
    let control = root.join("control");
    passed(&control, None, installed_pc::DISK)?;
    let original = read(&control, "keyboard.json")?;
    ensure!(
        fs::read_to_string(root.join("control.rc"))? == "0\n"
            && original["passed"] == true
            && original["physical"] == false
            && original["installer"] != installer
            && original["installer"] == read(&control, "result.json")?["installer"]
            && original["targets"][0]["sha256"] == installed_pc::DISK
            && original["targets"][1]["sha256"] == pin("qemu_virt_aarch64.raw")
    );
    for profile in ["primary", "pressure"] {
        let log = String::from_utf8(unpack(&root, &format!("bad-{profile}.gz"))?)?;
        ensure!(
            fs::read_to_string(root.join(format!("bad-{profile}.rc")))? == "2\n"
                && log
                    .lines()
                    .any(|line| line == "Invalid pc99 admission disk")
                && log.contains(&format!("installer-usb-{profile}-local] Error 2"))
        );
    }
    for (name, pin) in [
        ("baseline", installed_pc::DISK),
        ("candidate", disk),
        ("restored", installed_pc::DISK),
        ("clean", disk),
    ] {
        let report = read(&root.join(name), "result.json")?;
        ensure!(
            fs::read_to_string(root.join(format!("{name}.rc")))? == "0\n"
                && report["suite"] == "pc99-admit"
                && report["passed"] == true
                && report["evidence"]["disk_sha256"] == pin
                && report["evidence"]["physical_boot"] == false
                && report["evidence"]["trials"] == 5
        );
    }
    ensure!(pressure_samples(&unpack(
        &root.join("../primary-host-cpu/fast/runtime"),
        "pc.serial.gz"
    )?)
    .is_err());
    let mut managers = std::collections::BTreeSet::new();
    for (name, mask) in [
        ("first", "0,2,4,6"),
        ("second", "8,10,12,14"),
        ("third", "16,18,20,22"),
        ("retained", "0,2,4,6"),
        ("repeat", "0,2,4,6"),
    ] {
        let dir = root.join(name);
        let keyboard = read(&dir, "keyboard.json")?;
        let result = read(&dir, "result.json")?;
        let rc = fs::read_to_string(root.join(format!("{name}.rc")))?;
        ensure!(
            keyboard["passed"] == true
                && keyboard["physical"] == false
                && keyboard["installer"] == installer
        );
        for (i, board, hash) in [
            (0, "pc99", disk),
            (1, "arm-virt", pin("qemu_virt_aarch64.raw")),
        ] {
            let t = &keyboard["targets"][i];
            ensure!(t["board"] == board && t["cancel_wr_bytes"] == 0 && t["sha256"] == hash);
        }
        if name == "retained" {
            use sha2::{Digest, Sha256};
            let run = dir.join("runtime");
            let launch = read(&run, "host.json")?;
            host_profile(&launch, mask)?;
            let serial = unpack(&run, "pc.serial.gz")?;
            ensure!(
                rc == "2\n"
                    && result["passed"] == false
                    && result["error"]
                        .as_str()
                        .is_some_and(|s| s.contains("PC submission")
                            && s.contains("placement unconfirmed")
                            && s.ends_with("management SSH failed\n"))
                    && launch["launch_to_reply_us"] == 13427526
                    && format!("{:x}", Sha256::digest(&serial))
                        == "1acd66a644d663303629807538ff9693276b651c3d63dc85b0ae6eba33ee768c"
                    && !String::from_utf8_lossy(&serial).contains("PC99 admission")
                    && !run.join("reconciled.json").try_exists()?
                    && !dir.join("second").try_exists()?
            );
            continue;
        }
        ensure!(
            rc == "0\n"
                && result["installer"] == installer
                && result["pc_boot"] == true
                && result["arm_replies"] == 14
        );
        passed(&dir, Some(mask), disk)?;
        for manager in result["managers"].as_array().unwrap() {
            ensure!(managers.insert(manager.as_str().unwrap().to_owned()));
        }
        for stage in ["runtime", "second"] {
            let (a, b) = pressure_samples(&unpack(&dir.join(stage), "pc.serial.gz")?)?;
            println!("{name}/{stage}: {a} + {b} = {} us", a + b);
        }
    }
    ensure!(managers.len() == 16);
    Ok(())
}

fn held_refusal(out: &Path, error: &str) -> Result<()> {
    use anyhow::Context;
    let run = out.join("runtime");
    let mut launch = read(&run, "host.json")?;
    ensure!(launch["pc"].as_array_mut().context("PC command")?.pop() == Some(json!("-S")));
    host_profile(&launch, "0,2,4,6")?;
    let us = launch["launch_to_reply_us"].as_u64().context("elapsed")?;
    ensure!(us >= 13_000_000 && fs::read(run.join("pc.serial"))?.is_empty());
    let msg = error
        .strip_prefix("exit status: 1 ")
        .context("placement status")?;
    ensure!(
        msg.contains("placement unconfirmed, fence and reconcile before reuse")
            && msg.ends_with("management SSH failed\n")
    );
    let first = read(&run, "timeout-0.json")?;
    let boot = first["boot"].as_str().context("manager")?;
    ensure!(boot.len() == 36 && boot.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'));
    let id =
        installed_pc::failed_submission(boot, msg.as_bytes()).context("submission identity")?;
    let mut earliest = us;
    for i in 0..2 {
        let row = read(&run, &format!("timeout-{i}.json"))?;
        let begin = row["start_us"].as_u64().context("start")?;
        let end = row["end_us"].as_u64().context("end")?;
        ensure!(
            begin >= earliest
                && end > begin
                && row["timeout_us"] == us
                && row["boot"] == boot
                && row["request"] == id
                && row["claim"] == "empty"
                && row["code"] == 1
                && row["stdout"] == ""
                && row["stderr"] == "aos-pc: PC claim unconfirmed\nError: placement unconfirmed, fence and reconcile before reuse\n\nCaused by:\n    management SSH failed\n"
                && fs::read(run.join(format!("timeout-{i}.serial")))?.is_empty()
        );
        earliest = end.checked_add(1_000_000).context("observation time")?;
    }
    for name in [
        "runtime/reconciled.json",
        "runtime/pc.json",
        "runtime/placement.json",
        "second",
    ] {
        ensure!(!out.join(name).try_exists()?);
    }
    let keyboard = read(&out.join("keyboard"), "result.json")?;
    ensure!(
        keyboard["passed"] == true
            && keyboard["physical"] == false
            && keyboard["installer"] == pressure_installer()
            && keyboard["targets"][0]["sha256"] == pressure_pin()
            && keyboard["targets"][1]["sha256"] == pin("qemu_virt_aarch64.raw")
    );
    Ok(())
}

#[test]
#[ignore = "fresh keyboard media, KVM host held before firmware on 0,2,4,6"]
fn held() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let err = install(out, Install::PressureHeld)
            .expect_err("held PC must not place")
            .to_string();
        fs::write(out.join("placement-error.txt"), &err)?;
        held_refusal(out, &err)?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "passed":true,"placement_confirmed":false,"physical":false,"held":true,"observations":2
            }))?,
        )?;
        Ok(())
    })
}

#[test]
fn inspection_replay() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/pc-failed-inspection");
    for prefix in ["", "final-"] {
        for case in ["held", "normal"] {
            let name = format!("{prefix}{case}");
            let dir = root.join(&name);
            ensure!(fs::read_to_string(root.join(format!("{name}.rc")))? == "0\n");
            if case == "normal" {
                passed(&dir, Some("8,10,12,14"), pressure_pin())?;
                for stage in ["runtime", "second"] {
                    let run = dir.join(stage);
                    pressure_samples(&unpack(&run, "pc.serial.gz")?)?;
                    ensure!(!run.join("timeout-0.json").try_exists()?);
                }
            } else {
                let result = read(&dir, "result.json")?;
                ensure!(
                    result
                        == json!({"passed":true,"placement_confirmed":false,"physical":false,"held":true,"observations":2})
                );
                let error = fs::read_to_string(dir.join("placement-error.txt"))?;
                held_refusal(&dir, &error)?;
                ensure!(
                    held_refusal(&dir, &error.replace("PC submission", "Arm submission")).is_err()
                );
            }
        }
    }
    // A delayed success, different request, or unrelated second observation
    // must not be counted as a second refusal.
    let src = root.join("held");
    let tmp = tempfile::tempdir()?;
    for part in ["runtime", "keyboard"] {
        let target = tmp.path().join(part);
        fs::create_dir(&target)?;
        for file in fs::read_dir(src.join(part))? {
            let file = file?;
            fs::copy(file.path(), target.join(file.file_name()))?;
        }
    }
    let error = fs::read_to_string(src.join("placement-error.txt"))?;
    held_refusal(tmp.path(), &error)?;
    let original = read(&src.join("runtime"), "timeout-1.json")?;
    for (key, value) in [
        ("boot", json!("stale")),
        ("request", json!("another")),
        ("start_us", json!(0)),
        ("claim", json!("nonempty")),
        ("code", json!(0)),
        ("stdout", json!("{}")),
        ("stderr", json!("connection lost")),
    ] {
        let mut row = original.clone();
        row[key] = value;
        fs::write(
            tmp.path().join("runtime/timeout-1.json"),
            serde_json::to_vec(&row)?,
        )?;
        ensure!(held_refusal(tmp.path(), &error).is_err(), "{key}");
    }
    Ok(())
}

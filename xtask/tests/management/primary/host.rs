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

fn passed(dir: &Path, affinity: Option<&str>) -> Result<()> {
    let boots = replay_pair(dir)?;
    let result = read(dir, "result.json")?;
    ensure!(
        result["passed"] == true
            && result["physical"] == false
            && result["same_disks"] == true
            && result["withheld_reconciled"] == true
            && result["managers"] == json!(boots)
            && result["pc"] == installed_pc::DISK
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
            passed(&dir, mask)?;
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

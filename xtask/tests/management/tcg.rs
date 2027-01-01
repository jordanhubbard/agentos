// SPDX-License-Identifier: BSD-2-Clause
//! Trusted, local comparison of the two single-vCPU launcher settings.
//! Successful trials must also pass the full installed-pair reader.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::collections::BTreeSet;

fn launches(record: &Value, start: u32, single: bool) -> Result<()> {
    let accel = if single { "tcg,thread=single" } else { "tcg" };
    ensure!(
        record["affinity"] == format!("{start}-{}", start + 3)
            && record["accel"] == accel
            && record["pc_pid"].as_u64().is_some_and(|p| p > 1)
            && record["arm_pid"].as_u64().is_some_and(|p| p > 1)
            && record["pc_pid"] != record["arm_pid"]
            && record["stdout_bytes"] == 0
    );
    ensure!(
        record["pc"]
            == json!([
                "qemu-system-x86_64",
                "-machine",
                "q35",
                "-accel",
                accel,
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
                "if=ide,format=raw,snapshot=on,file=installed.raw"
            ])
    );
    ensure!(
        record["arm"]
            == json!([
                "qemu-system-aarch64",
                "-machine",
                "virt,virtualization=on,secure=off,highmem=off",
                "-name",
                "debug-threads=on",
                "-cpu",
                "cortex-a57",
                "-accel",
                accel,
                "-m",
                "2G",
                "-smp",
                "1",
                "-nodefaults",
                "-display",
                "none",
                "-monitor",
                "none",
                "-serial",
                "unix:arm-runtime/channel",
                "-serial",
                "unix:arm-runtime/control",
                "-bios",
                "port-boot.bin",
                "-drive",
                "if=none,id=media,format=raw,readonly=on,file=port.raw",
                "-device",
                "virtio-blk-pci,drive=media"
            ])
    );
    Ok(())
}

fn sample(record: &Value, v: &Value, single: bool) -> Result<Value> {
    let name = if single { "ALL CPUs/TCG" } else { "CPU 0/TCG" };
    let a = &v["before"];
    let b = &v["after"];
    ensure!(
        record["arm_pid"] == v["arm_pid"]
            && a["thread"] == name
            && b["thread"] == name
            && a["tid"].as_u64().is_some_and(|p| p > 1)
            && a["tid"] == b["tid"]
            && v["stdout_bytes"] == 0
            && v["elapsed_ns"].as_u64().is_some_and(|v| v > 0)
    );
    let delta = |key: &str| -> Result<u64> {
        b[key]
            .as_u64()
            .context("end value")?
            .checked_sub(a[key].as_u64().context("start value")?)
            .context("counter went backwards")
    };
    Ok(
        json!({"vcpu_ns":delta("cpu_ns")?,"wait_ns":delta("wait_ns")?,"slices":delta("slices")?,
        "ssh_ns":v["elapsed_ns"],"timing":v["diagnostic"]}),
    )
}

fn check_launch(record: &Value, start: u32, single: bool) -> Result<()> {
    launches(record, start, single)?;
    ensure!(
        launches(record, start + 4, single).is_err() && launches(record, start, !single).is_err()
    );
    for (field, index) in [("pc", 4), ("arm", 8)] {
        let mut mixed = record.clone();
        mixed[field][index] = json!(if single { "tcg" } else { "tcg,thread=single" });
        ensure!(launches(&mixed, start, single).is_err());
    }
    let mut smp = record.clone();
    smp["arm"][12] = json!("2");
    ensure!(launches(&smp, start, single).is_err());
    Ok(())
}

// The caller sends every successful record through the existing admission,
// role, Arm restart, memory/counter and disk checks as well.
pub(super) fn crossover(root: &Path) -> Result<Vec<(&'static str, &'static str)>> {
    let dir = root.join("paired-tcg");
    let order = fs::read_to_string(dir.join("order"))?;
    let mut rows = order.lines();
    let mut seen = BTreeSet::new();
    let mut passes = Vec::new();
    for (index, name) in [
        "single16",
        "reconcile20",
        "single24",
        "reconcile28",
        "reconcile16",
        "single20",
        "reconcile24",
        "single28",
    ]
    .into_iter()
    .enumerate()
    {
        let start = 16 + 4 * (index as u32 % 4);
        let round = index / 4 + 1;
        let single = name.starts_with("single");
        ensure!(rows
            .next()
            .context("missing run")?
            .starts_with(&format!("{round} {start} {name} ")));
        let run = dir.join(name);
        let read = |file: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(run.join(file))?)?)
        };
        let rc = fs::read_to_string(dir.join(format!("{name}.rc")))?;
        let result = read("result.json")?;
        ensure!(
            result["passed"] == matches!(name, "reconcile20" | "reconcile28"),
            "verdict drift: {name}"
        );
        let launch = read("targets.json")?;
        check_launch(&launch, start, single).with_context(|| format!("{name} launch"))?;
        for pid in ["arm_pid", "pc_pid"] {
            ensure!(seen.insert(launch[pid].as_u64().unwrap()));
        }
        let submit = launch["submit_us"].as_u64().context("submit duration")?;
        let mut summary = json!({"name":name,"submit_us":submit,"passed":result["passed"]});
        let expired = matches!(
            name,
            "single16" | "single28" | "reconcile16" | "reconcile24"
        );
        ensure!(
            launch["status"] == if expired { 124 } else { 0 },
            "PC outcome drift: {name}"
        );
        if launch["status"] == 0 {
            let timing = read("arm-interval.json")?;
            summary["arm"] = sample(&launch, &timing, single)?;
            let mut swapped = timing.clone();
            swapped["after"]["thread"] = json!("qemu-system-aar");
            ensure!(sample(&launch, &swapped, single).is_err());
            if result["passed"] == true {
                let pc = read("pc.json")?;
                let arm = read("placement.json")?;
                ensure!(
                    rc == "0\n"
                        && pc["pc_pid"] == launch["pc_pid"]
                        && pc["arm_pid"] == launch["arm_pid"]
                        && submit > 0
                        && submit
                            < pc["launch_to_reply_us"]
                                .as_u64()
                                .context("inspection duration")?
                );
                summary["launch_to_reply_us"] = pc["launch_to_reply_us"].clone();
                summary["arm"]["first"] = arm["receipt"]["before"].clone();
                summary["arm"]["second"] = arm["receipt"]["after"].clone();
                passes.push(("paired-tcg", name));
            } else {
                ensure!(rc == "2\n" && result["passed"] == false);
                if name == "single20" {
                    let reason = "short before=189 after=2000) interval_ns=500229539";
                    ensure!(
                        timing["status"] == 1
                            && timing["diagnostic"]
                                .as_str()
                                .context("helper failure")?
                                .contains(reason)
                            && result["error"]
                                .as_str()
                                .context("failed placement")?
                                .contains(reason)
                            && read("reconciled.json")?["receipt"]["retired"] == true
                    );
                }
                if name == "single24" {
                    // Both jobs were observed before the restart failure.
                    // Do not infer that late status was absent from the wire.
                    let guard = read("arm-runtime-restart/control-loss.json")?;
                    ensure!(
                        guard
                            == json!({"retry":1,"timeout":142,"stdout":"",
                        "stderr":"aos-node: previous exchange uncertain, fence target before recovery\n"})
                            && result["error"] == "Resource temporarily unavailable (os error 11)"
                            && !run.join("arm-runtime-restart/late.bin").try_exists()?
                    );
                    let pc = read("pc.json")?;
                    let arm = read("placement.json")?;
                    ensure!(
                        pc["placement"] == read("reconciled.json")?
                            && pc["pc_pid"] == launch["pc_pid"]
                            && pc["arm_pid"] == launch["arm_pid"]
                            && arm == read("arm-reconciled.json")?
                            && arm["manager"] == timing["boot"]
                            && timing["status"] == 0
                            && arm["receipt"]["request"] == timing["request"]
                    );
                    summary["launch_to_reply_us"] = pc["launch_to_reply_us"].clone();
                    summary["arm"]["first"] = arm["receipt"]["before"].clone();
                    summary["arm"]["second"] = arm["receipt"]["after"].clone();
                }
                summary["error"] = result["error"].clone();
            }
        } else {
            ensure!(
                rc == "2\n"
                    && result["passed"] == false
                    && launch["status"] == 124
                    && submit >= 8_000_000
                    && result["error"]
                        .as_str()
                        .context("timeout")?
                        .contains("unix_wait_status(31744)")
            );
            summary["error"] = result["error"].clone();
        }
        println!("CROSSOVER {summary}");
    }
    ensure!(rows.next().is_none());
    Ok(passes)
}

// SPDX-License-Identifier: BSD-2-Clause
//! Diagnostic CPU portability runs. Never issue a single-board series receipt.
use super::{
    batch_costs, check_child_spawn, notification_costs, sha256_file, spawn_qemu_with_guest,
    trace_image, ChildGuard, TestArgs,
};
use crate::TracePairOrder;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{fs, path::Path, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArmTcg {
    Standard,
    Fast,
    TraceA76,
}

impl ArmTcg {
    pub(super) fn cpu(self) -> &'static str {
        match self {
            Self::Standard | Self::Fast => "cortex-a57",
            Self::TraceA76 => "cortex-a76",
        }
    }
}

pub(super) fn validate(args: &TestArgs, mode: Option<&str>) -> Result<()> {
    ensure!(
        args.assert_child_spawn
            && args.board == "qemu_virt_aarch64"
            && args.guest_os == "none"
            && !args.no_build
            && !args.keep_running
            && !args.child_late_write
            && args.peer_pressure.is_none()
            && args.scenario.is_none()
            && mode == Some("2")
            && args.timeout_secs != 0,
        "CPU comparison requires a fresh paired Arm child image without guest media"
    );
    Ok(())
}

fn boot(stage: &Path, log: &Path, cpu: ArmTcg, timeout: Duration) -> Result<Value> {
    let socket = stage.join("cc.sock");
    let mut board = ChildGuard::new(spawn_qemu_with_guest(
        "qemu_virt_aarch64",
        stage,
        log,
        &socket,
        None,
        None,
        0,
        false,
        false,
        false,
        cpu,
        None,
        false,
        None,
        false,
        false,
    )?);
    let (_, direct) = check_child_spawn(log, &mut board, timeout, false, false)?;
    drop(board);
    let serial = fs::read_to_string(log)?;
    let batch = batch_costs(&serial)?;
    let combined =
        notification_costs(&serial, true, false, false)?.context("missing combined cost")?;
    let costs_pass = [&direct, &batch, &combined]
        .iter()
        .all(|m| m["within_cost_target"] == true);
    Ok(json!({"direct":direct,"batch":batch,"combined":combined,"costs_pass":costs_pass}))
}

fn models(order: TracePairOrder) -> [ArmTcg; 2] {
    match order {
        TracePairOrder::A57First => [ArmTcg::Standard, ArmTcg::TraceA76],
        TracePairOrder::A76First => [ArmTcg::TraceA76, ArmTcg::Standard],
    }
}

pub(super) fn compare(root: &Path, order: TracePairOrder, timeout: Duration) -> Result<()> {
    let profile = std::env::var("SEL4_PROFILE").unwrap_or_else(|_| "release".into());
    ensure!(
        profile == "release",
        "CPU comparison requires the single-core release SDK"
    );
    let evidence = root.join("_build/evidence");
    fs::create_dir_all(&evidence)?;
    let dir = tempfile::Builder::new()
        .prefix("trace-cpu-")
        .tempdir_in(evidence)?
        .keep();
    println!("[xtask:test] CPU comparison evidence {}", dir.display());
    let (stage, identity) = trace_image::stage(root)?;
    let mut runs = Vec::new();
    for model in models(order) {
        let cpu = model.cpu();
        let log = dir.join(format!("{cpu}.log"));
        println!("[xtask:test] diagnostic Arm virt CPU {cpu}");
        let result = boot(stage.path(), &log, model, timeout);
        let stable = identity.unchanged(stage.path()).unwrap_or(false);
        let mut row = json!({"cpu":cpu,"stable":stable,"protocol_pass":result.is_ok(),
                             "serial_sha256":sha256_file(&log).ok()});
        match result {
            Ok(costs) => row["timing"] = costs,
            Err(e) => row["error"] = format!("{e:#}").into(),
        }
        runs.push(row);
        let passed = runs.len() == 2
            && runs.iter().all(|r| {
                r["stable"] == true && r["protocol_pass"] == true && r["serial_sha256"].is_string()
            });
        let report = json!({"board":"qemu_virt_aarch64","vcpus":1,"memory":"2G","images":identity,
            "runs":runs,"protocol_pass":passed,"costs_pass":passed &&
                runs.iter().all(|r| r["timing"]["costs_pass"] == true)});
        fs::write(dir.join("report.json"), serde_json::to_vec_pretty(&report)?)?;
        ensure!(stable, "staged inputs changed during {cpu} run");
        if runs.len() == 2 {
            println!(
                "[xtask:test] CPU comparison protocol={passed} costs={}",
                report["costs_pass"]
            );
            ensure!(passed, "CPU comparison failed, see {}", dir.display());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    #[derive(Parser)]
    struct Cli {
        #[command(flatten)]
        args: TestArgs,
    }

    #[test]
    fn cpu_order_and_qualification_boundaries() -> Result<()> {
        let args = |flags: &[&str]| {
            Cli::try_parse_from(
                [
                    "test",
                    "--assert-child-spawn",
                    "--guest-os",
                    "none",
                    "--trace-cpu-pair",
                ]
                .into_iter()
                .chain(flags.iter().copied()),
            )
            .map(|cli| cli.args)
        };
        let first = args(&["a57-first"])?;
        let second = args(&["a76-first"])?;
        validate(&first, Some("2"))?;
        validate(&second, Some("2"))?;
        assert_eq!(
            models(first.trace_cpu_pair.unwrap()).map(ArmTcg::cpu),
            ["cortex-a57", "cortex-a76"]
        );
        assert_eq!(
            models(second.trace_cpu_pair.unwrap()).map(ArmTcg::cpu),
            ["cortex-a76", "cortex-a57"]
        );
        assert_eq!(ArmTcg::Fast.cpu(), "cortex-a57");
        for mode in [None, Some("1"), Some("3"), Some("5"), Some("8")] {
            assert!(validate(&first, mode).is_err());
        }
        for flag in [
            "--peer-pressure",
            "--no-build",
            "--keep-running",
            "--child-late-write",
        ] {
            assert!(args(&["a57-first", flag]).is_err());
        }
        assert!(args(&["max"]).is_err());
        let mut other = first;
        other.board = "x86_64_generic".into();
        assert!(validate(&other, Some("2")).is_err());
        other.board = "qemu_virt_aarch64".into();
        other.guest_os = "buildroot".into();
        assert!(validate(&other, Some("2")).is_err());
        Ok(())
    }
}

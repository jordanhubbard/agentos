// SPDX-License-Identifier: BSD-2-Clause
//! Diagnostic CPU portability runs. Never issue a single-board series receipt.
use super::{
    batch_costs, check_child_spawn, live_peer_costs, notification_costs, sha256_file,
    spawn_qemu_with_guest, trace_image, ChildGuard, TestArgs,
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
    TraceSingle,
}

impl ArmTcg {
    pub(super) fn cpu(self) -> &'static str {
        match self {
            Self::Standard | Self::Fast | Self::TraceSingle => "cortex-a57",
            Self::TraceA76 => "cortex-a76",
        }
    }

    pub(super) fn accelerator(self) -> Option<&'static str> {
        match self {
            Self::TraceSingle => Some("tcg,thread=single"),
            Self::Fast => Some("tcg,thread=multi"),
            Self::Standard | Self::TraceA76 => None,
        }
    }

    fn capture(self) -> &'static str {
        match self {
            Self::TraceSingle => "cortex-a57-single",
            Self::Fast => "cortex-a57-multi",
            _ => self.cpu(),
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
    let mut pump = super::trace_capture::Pump::default();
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
        super::SerialMode::ChildProbe(&mut pump),
        cpu,
        None,
        false,
        None,
        false,
        false,
    )?);
    let result = check_child_spawn(log, &mut board, &pump, timeout, false, false);
    let result = result.and_then(|value| pump.ensure_live().map(|()| value));
    drop(board);
    pump.finish()?;
    let evidence = result?;
    let serial = super::trace_capture::read(log)?;
    super::check_final_child_capture(&evidence.serial, &serial)?;
    final_timing(&serial, evidence.costs)
}

fn final_timing(serial: &str, direct: Value) -> Result<Value> {
    // A final write can land between the live marker check and QEMU exit.
    // Never combine a live direct result with a conflicting saved capture.
    ensure!(
        !serial.contains("[child-spawn-parent] FAIL") && live_peer_costs(serial, true)? == direct,
        "final serial capture contradicts the live child result"
    );
    let batch = batch_costs(serial)?;
    let combined =
        notification_costs(serial, true, false, false)?.context("missing combined cost")?;
    let costs_pass = [&direct, &batch, &combined]
        .iter()
        .all(|m| m["within_cost_target"] == true);
    Ok(json!({"direct":direct,"batch":batch,"combined":combined,"costs_pass":costs_pass}))
}

fn models(order: TracePairOrder) -> [ArmTcg; 2] {
    match order {
        TracePairOrder::A57First => [ArmTcg::Standard, ArmTcg::TraceA76],
        TracePairOrder::A76First => [ArmTcg::TraceA76, ArmTcg::Standard],
        TracePairOrder::SingleFirst => [ArmTcg::TraceSingle, ArmTcg::Fast],
        TracePairOrder::MultiFirst => [ArmTcg::Fast, ArmTcg::TraceSingle],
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
        let capture = model.capture();
        let log = dir.join(format!("{capture}.log"));
        println!("[xtask:test] diagnostic Arm virt CPU {capture}");
        let result = boot(stage.path(), &log, model, timeout);
        let stable = identity.unchanged(stage.path()).unwrap_or(false);
        let mut row = json!({"cpu":cpu,"accelerator":model.accelerator(),"capture":capture,
                             "stable":stable,"protocol_pass":result.is_ok(),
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

    #[test]
    fn final_capture_must_agree_with_live_result() -> Result<()> {
        use flate2::read::GzDecoder;
        use std::io::Read;
        let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec25/trace-prefix/full-1");
        let mut serial = String::new();
        GzDecoder::new(fs::File::open(archive.join("cortex-a57.log.gz"))?)
            .take(1024 * 1024)
            .read_to_string(&mut serial)?;
        let mut direct = live_peer_costs(&serial, true)?;
        assert_eq!(final_timing(&serial, direct.clone())?["costs_pass"], true);
        let late = format!("{serial}\n[child-spawn-parent] FAIL late fault\n");
        assert!(final_timing(&late, direct.clone()).is_err());
        direct["traced_p99"] = json!(1);
        assert!(final_timing(&serial, direct).is_err());
        Ok(())
    }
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
        for (order, expected) in [
            ("single-first", ["tcg,thread=single", "tcg,thread=multi"]),
            ("multi-first", ["tcg,thread=multi", "tcg,thread=single"]),
        ] {
            let pair = models(args(&[order])?.trace_cpu_pair.unwrap());
            assert_eq!(pair.map(ArmTcg::cpu), ["cortex-a57"; 2]);
            assert_eq!(pair.map(ArmTcg::accelerator), expected.map(Some));
            assert_ne!(pair[0].capture(), pair[1].capture());
        }
        assert_eq!(
            models(TracePairOrder::A57First).map(ArmTcg::accelerator),
            [None; 2]
        );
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

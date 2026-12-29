// SPDX-License-Identifier: BSD-2-Clause
//! RX injection changes the workload. Keep these out of the ordinary series.
use super::*;
use crate::cmd_test::{
    check_child_authority, check_fixed_pressure, check_rx_checkpoints, verify_idle_slot,
};

#[path = "trace_rx_space.rs"]
mod space;

const LOADER: &str = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
const ORDINARY: &str = "adbe8c2b584f1f15a45e8fee53c4314f44109e5388e5e0ca3c6896fbacf84e6a";
const BURST: &str = "b0b8233383fb477321964c8f88074f90a83a77b6951b62deeb62785620812411";
const ADJACENT: &str = "19c58c5e81fea9fdb265008f0b680b7210f109239776c70c33d21b2eb52fe426";
const BURST_ADJACENT: &str = "bb192ebad51f707766237dc7d10711480afd25fa17f333a047b1772b539c6d3e";

// Move a valid receipt across a batch boundary without changing the list
// of IRQ phases. Separate phase and timing checks used to miss this.
fn check_mutations(raw: &str, adjacent: bool, pressure: bool) -> Result<()> {
    let receipt = "[child-spawn-parent] lab overflow IRQ payload OK\n";
    let serial = rx_serial(raw)?;
    let moved = raw.replacen(receipt, "", 1).replacen(
        "[child-spawn-parent] lab recovery IRQ payload OK",
        &format!("{receipt}[child-spawn-parent] lab recovery IRQ payload OK"),
        1,
    );
    ensure!(check_rx_checkpoints(rx_serial(&moved)?, pressure).is_err());
    let batch = crate::cmd_test::batch_record(13);
    let altered = raw.replacen(&batch, &batch.replacen('D', "A", 1), 1);
    let err = check(&altered, adjacent, pressure).expect_err("substitution accepted");
    ensure!(format!("{err:#}").contains("batch trace 13 decision 4 expected D got A"));
    if adjacent {
        let window = serial
            .lines()
            .find(|l| l.starts_with("window-ticks 40 "))
            .context("missing window")?;
        ensure!(check(&raw.replacen(window, "", 1), true, pressure).is_err());
    }
    if pressure {
        let tx = "[child-spawn-parent] lab TX probe 3\n";
        let swapped = serial.replace(&format!("{tx}{receipt}"), &format!("{receipt}{tx}"));
        ensure!(check_rx_checkpoints(&swapped, true).is_err());
    }
    Ok(())
}

fn check(raw: &str, adjacent: bool, pressure: bool) -> Result<(Value, TimingKey)> {
    let serial = rx_serial(raw)?;
    verify_rx_writes(raw, pressure)?;
    check_rx_checkpoints(serial, pressure)?;
    check_child_authority(serial, false)?;
    check_fixed_pressure(serial, false)?;
    verify_idle_slot(serial, false)?;
    verify_status_receipt(serial)?;
    live_trace_schedule(serial)?;
    verify_trace_refills(serial)?;
    let profile = if adjacent {
        Profile::Adjacent
    } else {
        Profile::Paired
    };
    ensure!(
        measurements(raw, profile).is_err(),
        "RX admitted as a campaign boot"
    );
    let (row, key) = segment_costs(serial, profile)?;
    ensure!(
        summaries_match(raw, &row),
        "launcher disagrees with RX samples"
    );
    Ok((row, key))
}

// Decompose the actual longest interval. Moving the control outside it
// changes scheduling, so subtracting that segment cannot predict a new run.
fn longest(raw: &str, key: &TimingKey, adjacent: bool) -> Result<Value> {
    let drains = crate::cmd_test::drain_ticks(rx_serial(raw)?, true)?;
    let (i, &total) = drains
        .iter()
        .enumerate()
        .max_by_key(|(_, d)| *d)
        .context("empty drains")?;
    let [(single, traced), (plain, charged)] = key;
    let control = if adjacent {
        0
    } else if i % 2 == 0 {
        single[i]
    } else {
        plain[i]
    };
    let residual = total
        .checked_sub(traced[i] + charged[i] + control)
        .context("overlapping intervals")?;
    Ok(json!({
        "generation": i+1, "total": total, "direct": traced[i],
        "intervening": control, "batch_with_drain": charged[i], "other": residual,
        "remaining": 62_500_000 - total,
    }))
}

fn check_expired_controls(dir: &Path) -> Result<()> {
    let previous = dir.join("../cm5-tile-reply");
    for (name, capture, generation, ticks) in [
        ("gate", "serial-expired", 80, 65_671_095),
        ("sologate", "solo-expired", 84, 68_864_982),
    ] {
        let gate = read_transcript(&previous.join(format!("{name}.gz")))?;
        ensure!(fs::read_to_string(previous.join(format!("{name}.rc")))? == "2\n");
        let start = gate
            .rfind("[xtask:test] Launching QEMU for board=qemu_virt_aarch64...\n")
            .context("missing terminal Arm boot")?;
        let raw = &gate[start..];
        ensure!(trace_image::parse(raw)
            .context("control image")?
            .matches_pilot(LOADER, ORDINARY));
        let (serial, _) = boot_sections(raw)?;
        let wire = read_transcript(&previous.join(format!("{capture}.gz")))?;
        ensure!(
            serial.trim_end_matches('\n') == wire.trim_end_matches('\n'),
            "control serial mismatch"
        );
        let (_, _, Some(report)) = drain_failure(raw).context("missing expiration")? else {
            anyhow::bail!("missing cutoff");
        };
        ensure!(
            report["generation"] == generation
                && report["finished"] == ticks
                && report["yields"] == 0
                && report["signal_start"]
                    .as_u64()
                    .is_some_and(|t| t >= 62_500_000)
        );
        ensure!(check(raw, false, false).is_err());
        println!("{}", json!({"boot":name,"expired":report}));
    }
    Ok(())
}

#[test]
#[ignore = "requires real RX and pressure boots on both core types"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    check_expired_controls(&dir)?;
    let mut keys = Vec::new();
    for (suffix, adjacent, pressure, image) in [
        ("adj", true, false, ADJACENT),
        ("pressure-adj", true, true, BURST_ADJACENT),
        ("plain", false, false, ORDINARY),
        ("pressure", false, true, BURST),
    ] {
        for cpu in ["core", "atom"] {
            let name = format!("{cpu}-{suffix}");
            let raw = read_boot_log(&dir, &name, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("missing RX image")?
                .matches_pilot(LOADER, image));
            let (row, key) = check(&raw, adjacent, pressure).with_context(|| name.clone())?;
            ensure!(!keys.contains(&key), "duplicated observations for {name}");
            let peak = longest(&raw, &key, adjacent)?;
            keys.push(key);
            check_mutations(&raw, adjacent, pressure)?;
            ensure!(check(&raw, !adjacent, pressure).is_err());
            ensure!(check(&raw, adjacent, !pressure).is_err());
            println!("{}", json!({"boot":name,"costs":row,"longest_ticks":peak}));
        }
    }
    Ok(())
}

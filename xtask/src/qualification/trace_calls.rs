// SPDX-License-Identifier: BSD-2-Clause
//! Replay only. Counter reads change scheduling in these private builds.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

const LONG: u32 = 62_500_000 / 40; // half of the 50 ms service period

#[derive(Debug, Default, serde::Serialize)]
struct Stats {
    total: u64,
    inside: u64,
    long_ticks: u64,
    long_calls: u32,
    denied_long: u32,
    peak: u32,
    generation: usize,
    slot: usize,
}

fn replay(serial: &str, first: usize, plain: &[u32], traced: &[u32]) -> Result<[Stats; 2]> {
    ensure!(plain.len() == traced.len() && !plain.is_empty());
    let mut rows = serial.lines().filter(|s| s.starts_with("lab-calls "));
    let mut stats = [Stats::default(), Stats::default()];
    for (offset, (&base, &trace)) in plain.iter().zip(traced).enumerate() {
        let generation = first + offset;
        for (mode, budget) in [base, trace].into_iter().enumerate() {
            let s = &mut stats[mode];
            let start = s.inside;
            for index in (0..64).step_by(16) {
                let prefix = format!("lab-calls {generation} {mode} {index} ");
                let hex = rows
                    .next()
                    .and_then(|l| l.strip_prefix(&prefix))
                    .context("missing or out of order call group")?;
                ensure!(hex.len() == 128 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
                for i in 0..16 {
                    let ticks = u32::from_str_radix(&hex[i * 8..i * 8 + 8], 16)?;
                    ensure!(ticks != 0);
                    let slot = index + i;
                    if ticks > s.peak {
                        s.peak = ticks;
                        s.generation = generation;
                        s.slot = slot;
                    }
                    if ticks >= LONG {
                        s.long_calls += 1;
                        s.long_ticks += u64::from(ticks);
                        s.denied_long += u32::from((generation + slot) % 16 == 0);
                    }
                    s.inside += u64::from(ticks);
                }
            }
            ensure!(
                s.inside - start <= u64::from(budget),
                "calls exceed enclosing batch"
            );
            s.total += u64::from(budget);
        }
    }
    ensure!(rows.next().is_none());
    Ok(stats)
}

fn archive() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-calls")
}

fn read(name: &str, status: u32) -> Result<String> {
    let dir = archive();
    ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == format!("{status}\n"));
    let mut raw = String::new();
    GzDecoder::new(fs::File::open(dir.join(format!("{name}.log.gz")))?)
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut raw)?;
    ensure!(raw.len() <= 8 * 1024 * 1024);
    let image = trace_image::parse(&raw).context("launch receipt")?.marker();
    let hash = image.split_whitespace().last().context("image")?;
    ensure!(
        fs::read_to_string(dir.join(format!("{name}.sha256")))?
            == format!("{hash}  _build/qemu_virt_aarch64/agentos.img\n")
    );
    ensure!(measurements(&raw, Profile::Paired).is_err());
    Ok(raw)
}

#[test]
fn call_groups() -> Result<()> {
    let failed = read("timed-1", 2)?;
    let (last, detail) = drain_timeout(&failed).context("deadline")?;
    assert_eq!(last, 14);
    assert!(detail.contains("generation=14, direct=3317, plain_batch=40435191"));
    assert!(
        detail.contains("batch_with_drain=25016932, total_ticks=65455882, before_signal=24988626")
    );
    let serial = failed
        .split_once("=== Serial output ===\n")
        .unwrap()
        .1
        .split_once("\n=====================\n")
        .unwrap()
        .0;
    let stats = replay(serial, 14, &[40435191], &[24988626])?;
    let mut results = vec![stats];
    assert!(replay(serial, 14, &[1], &[24988626]).is_err());
    assert!(replay(
        &serial.replacen("14 0 16 ", "14 0 32 ", 1),
        14,
        &[40435191],
        &[24988626]
    )
    .is_err());
    for name in ["timed-2", "timed-3"] {
        let raw = read(name, 0)?;
        let serial = verified_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        ensure!(serial.contains("[child-spawn-parent] lab call counter pairs"));
        ensure!(measurements(
            &raw.replace("[child-spawn-parent] lab call counter pairs\n", ""),
            Profile::Paired
        )
        .is_err());
        let (_, [_, (plain, traced)]) = tests::replay_diagnostic(&raw, serial)?;
        results.push(replay(serial, 1, &plain, &traced)?);
    }
    let expected: Value = serde_json::from_slice(&fs::read(archive().join("observations.json"))?)?;
    assert_eq!(json!(results), expected);
    Ok(())
}

#[test]
fn sporadic_service() -> Result<()> {
    let timings = fs::read_to_string(archive().join("pilots.jsonl"))?;
    let mut saved = timings.lines();
    let mut seen = BTreeSet::new();
    let mut profiles = BTreeSet::new();
    for role in ["serial", "endpoints"] {
        let mut images = Vec::new();
        for n in 1..=3 {
            let name = format!("{role}-{n}");
            let raw = read(&name, 0)?;
            images.push(trace_image::parse(&raw));
            let serial = verified_serial(&raw)?;
            super::super::super::live_trace_schedule(serial)?;
            let marker = format!("[rt] lab {role} sporadic");
            ensure!(!serial.contains("lab-calls "));
            ensure!(serial
                .lines()
                .filter(|l| l.starts_with("[rt] lab ")
                    || l.starts_with("[child-spawn-parent] lab ")
                    || l.starts_with("[serial_pd] lab "))
                .eq([marker.as_str()]));
            let (mut row, key) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(seen.insert(key));
            for metric in ["publication", "batch", "combined"] {
                row[metric]["run"] = json!(name);
                let archived: Value = serde_json::from_str(saved.next().context("pilot timing")?)?;
                assert_eq!(row[metric], archived);
            }
        }
        ensure!(trace_image::homogeneous(&images, 3));
        ensure!(profiles.insert(images[0].as_ref().context("missing receipt")?.marker()));
    }
    ensure!(saved.next().is_none());
    Ok(())
}

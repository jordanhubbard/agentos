// SPDX-License-Identifier: BSD-2-Clause
//! Final accepted requester budget and queue positions during direct STATUS.
use super::*;
#[path = "trace_release.rs"]
mod release;

#[derive(Default, serde::Serialize)]
struct Band {
    calls: u32,
    retried: u32,
    queued: [u32; 3],
    long_return: u32,
    long_return_queued_after_transfer: u32,
}

fn admission(csv: &str, direct: &Pair, ipc: &Pair, limit: u32) -> Result<Value> {
    ensure!(csv.ends_with('\n') && csv.lines().count() == 200);
    let mut bands = std::collections::BTreeMap::<_, Band>::new();
    let mut base = String::new();
    for line in csv.lines() {
        let v = line
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<u32>, _>>()?;
        ensure!(v.len() == 25, "wrong admission row width");
        let (head, used) = (v[20], v[21]);
        let left = head.checked_sub(used).context("accepted overrun")?;
        ensure!(head <= limit && left >= 1250, "invalid admitted head");
        ensure!(
            v[3] != 1 || (head, used) == (v[1], v[2]),
            "inconsistent single attempt"
        );
        let positions = &v[22..25];
        ensure!(
            positions.iter().copied().map(u64::from).sum::<u64>() == u64::from(v[4]),
            "requester queue mismatch"
        );
        let name = match left {
            1250..=2499 => "20_to_40_us",
            2500..=4999 => "40_to_80_us",
            _ => "at_least_80_us",
        };
        let band = bands.entry(name).or_default();
        band.calls += 1;
        band.retried += u32::from(v[3] > 1);
        for (n, &count) in band.queued.iter_mut().zip(positions) {
            *n += u32::from(count > 0);
        }
        if v[13] >= LONG {
            band.long_return += 1;
            band.long_return_queued_after_transfer += u32::from(v[24] > 0);
        }
        base.push_str(line.rsplitn(6, ',').last().context("missing base")?);
        base.push('\n');
    }
    let intervals = summarize_for(&base, direct, ipc, limit)?;
    Ok(json!({"bands":bands, "intervals":intervals}))
}

#[test]
fn accepted_head_and_queue_positions() -> Result<()> {
    let ticks = (vec![12; 100], vec![12; 100]);
    let ipc = (vec![10; 100], vec![10; 100]);
    let csv = (1..=200)
        .map(|i| {
            format!("{i},500000,498750,1,1,0,2000,2,1,0,0,2,3,5,2,0,0,0,0,0,500000,498750,0,0,1\n")
        })
        .collect::<String>();
    let report = admission(&csv, &ticks, &ipc, 500000)?;
    assert_eq!(report["bands"]["20_to_40_us"]["queued"], json!([0, 0, 200]));
    assert!(admission(&csv, &ticks, &ipc, 125000).is_err());
    for tail in [
        "500000,498751,0,0,1",
        "500000,500001,0,0,1",
        "500000,498749,0,0,1",
        "500000,498750,0,1,1",
        "500000,498750,4294967295,1,1",
        "500000,498750,0,1",
    ] {
        let bad = csv.replacen("500000,498750,0,0,1", tail, 1);
        assert_ne!(bad, csv);
        assert!(admission(&bad, &ticks, &ipc, 500000).is_err());
    }
    Ok(())
}

fn checked_schedule(serial: &str, profile: &str) -> Result<()> {
    const REFILLS: &str = "[rt] trace refills 56/56/56 flags 0/0/0";
    if profile == "normal" {
        verify_schedule(serial, false)?;
        return verify_trace_refills(serial);
    }
    let service = match profile {
        "wide" | "scaled" => "2000/50000",
        "sp25" => "1000/25000",
        "sp12" => "500/12500",
        _ => anyhow::bail!("unknown schedule"),
    };
    let expected = TRACE_BOUND.replace(
        "collector 2000/50000",
        &format!("collector 8000/200000 {service} 2000/50000"),
    );
    let refills = if profile != "wide" {
        REFILLS.replace("56/56/56", "248/56/56")
    } else {
        REFILLS.to_owned()
    };
    ensure!(serial
        .lines()
        .filter(|l| l.contains("trace refills") || l.starts_with("[rt] trace SC"))
        .eq([refills.as_str(), expected.as_str()]));
    ensure!(live_trace_schedule(serial).is_err());
    let normalized = serial
        .replace(&expected, TRACE_BOUND)
        .replace(&refills, REFILLS);
    verify_schedule(&normalized, false)?;
    verify_trace_refills(&normalized)
}

#[test]
#[ignore = "requires scaled requester pilots and direct budget captures"]
fn replay_admission() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_profiles(&dir, &["normal", "wide", "scaled"], false)?;
    simulator_pilots(&dir.join("wcet"))
}

#[test]
#[ignore = "requires service period pilots and batch slice captures"]
fn replay_periods() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_profiles(&dir, &["scaled", "sp25", "sp12"], true)
}

fn replay_profiles(root: &Path, profiles: &[&str], periods: bool) -> Result<()> {
    use crate::cmd_test::trace_slices;
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    for observed in [false, true] {
        let slices = periods && observed;
        let dir = if slices {
            root.join("slices")
        } else {
            root.to_owned()
        };
        for &profile in profiles {
            let mut images = Vec::new();
            for n in 1..=3 {
                let prefix = if observed && !slices { "observe-" } else { "" };
                let id = format!("{prefix}{profile}-{n}");
                let raw = read_receipt(&dir, &id, 0)?;
                let serial = framed_serial(&raw)?;
                checked_schedule(serial, profile)?;
                verify_idle_slot(serial, true)?;
                verify_status_receipt(serial)?;
                let marker = if slices {
                    "[child-spawn-parent] lab batch slices v2"
                } else {
                    "[child-spawn-parent] lab residency observer"
                };
                ensure!(serial
                    .lines()
                    .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                    .eq(observed.then_some(marker)));
                let (row, key) = if observed {
                    tests::replay_diagnostic(&raw, serial)?
                } else {
                    let (row, key) = measurements(&raw, Profile::Paired)?;
                    tests::reported_metrics(&raw, row, key)?
                };
                if slices {
                    let split =
                        trace_slices::check(serial, true)?.context("missing timing rows")?;
                    let mut reports = raw
                        .lines()
                        .filter_map(|s| s.strip_prefix("[xtask:test] diagnostic batch slices "));
                    ensure!(
                        serde_json::from_str::<Value>(reports.next().context("missing report")?)?
                            == split
                            && reports.next().is_none()
                    );
                    let tail = &split[1]["tail"];
                    let ticks = tail["total_ticks"]
                        .as_array()
                        .context("tail")?
                        .iter()
                        .map(|v| v.as_u64().unwrap())
                        .sum::<u64>();
                    ensure!(split[1]["total_ticks"][4] == ticks);
                    println!("TAIL {id} {tail}");
                } else if observed {
                    let ipc = timing_rows(serial, "peer-ipc ")?;
                    let csv = fs::read_to_string(dir.join(format!("{id}.csv")))?;
                    let limit = if profile == "normal" { 125000 } else { 500000 };
                    let report = admission(&csv, &key[0], &ipc, limit)?;
                    println!("ADMISSION {id} {report}");
                } else {
                    println!("PILOT {id} {row}");
                }
                ensure!(seen.insert(key));
                images.push(trace_image::parse(&raw));
            }
            ensure!(trace_image::homogeneous(&images, 3));
            ensure!(unique.insert(images[0].as_ref().unwrap().marker()));
        }
    }
    Ok(())
}

// These images have different kernel text. Never use the pinned-PC
// register observer or accept their costs for the ordinary launch gate.
fn simulator_pilots(dir: &Path) -> Result<()> {
    let embedded = fs::read_to_string(dir.join("embedded.txt"))?;
    let mut rows = embedded.lines();
    let mut configs = BTreeSet::new();
    let mut kernels = BTreeSet::new();
    let mut boards = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for scale in ["1", "2", "4"] {
        let mut config: Value =
            serde_json::from_slice(&fs::read(dir.join(format!("{scale}.json")))?)?;
        ensure!(config["KERNEL_WCET_SCALE"] == scale);
        config
            .as_object_mut()
            .context("kernel options")?
            .remove("KERNEL_WCET_SCALE");
        configs.insert(config.to_string());
        let record = rows.next().context("missing kernel comparison")?;
        let fields = record.split_whitespace().collect::<Vec<_>>();
        ensure!(
            fields.len() == 5
                && fields[0] == scale
                && fields[1].parse::<u32>()? >= 64
                && fields[2].parse::<u32>()? > 0
        );
        let hashes = fs::read_to_string(dir.join(format!("{scale}.sha256")))?;
        ensure!(
            hashes.lines().next()
                == Some(
                    format!(
                        "{}  board/qemu_virt_aarch64/release/elf/sel4.elf",
                        fields[4]
                    )
                    .as_str()
                )
        );
        ensure!(kernels.insert(fields[4]) && boards.insert(fields[3]));
        let mut images = Vec::new();
        for n in 1..=3 {
            let id = format!("{scale}-{n}");
            let raw = read_receipt(dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            for (source, log) in [("[rt]", serial), ("[xtask:test]", raw.as_str())] {
                let prefix = format!("{source} lab ");
                ensure!(log
                    .lines()
                    .filter(|s| s.contains(&prefix))
                    .eq([format!("{prefix}kernel wcet scale {scale}")]));
            }
            // This simulator-only image must fail ordinary admission. Check
            // the underlying reservations separately after binding the exact
            // lab override to both the kernel config and launcher above.
            ensure!(verify_trace_refills(serial).is_err());
            let marker = format!("[rt] lab kernel wcet scale {scale}\n");
            ensure!(serial.contains(&format!("{marker}[rt] trace refills ")));
            checked_schedule(&serial.replacen(&marker, "", 1), "normal")?;
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(seen.insert(key));
            let image = trace_image::parse(&raw).context("WCET launch")?;
            ensure!(image.marker().split_whitespace().last() == Some(fields[3]));
            images.push(Some(image));
            println!("WCET {id} {row}");
        }
        ensure!(trace_image::homogeneous(&images, 3));
    }
    ensure!(configs.len() == 1 && rows.next().is_none());
    Ok(())
}

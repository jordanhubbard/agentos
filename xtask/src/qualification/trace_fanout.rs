// SPDX-License-Identifier: BSD-2-Clause
//! Replay the fan-out diagnostic separately from release cost evidence.
use super::*;

fn attempts(mut width: u64, mut remaining: u64) -> u64 {
    // Spend all complete groups, then count the failed probe at each
    // width down to and including one. A failed retype consumes no slots.
    let mut calls = 0;
    while width != 0 {
        calls += remaining / width + 1;
        remaining %= width;
        width /= 2;
    }
    calls
}

fn allocation(serial: &str, width: u64) -> Result<Value> {
    let label = format!("[child-spawn-parent] lab fanout {width}");
    ensure!(serial
        .lines()
        .filter(|l| l.starts_with("[child-spawn-parent] lab "))
        .eq([label]));
    let mut ticks = Vec::new();
    const CHUNKS: u64 = 60;
    let calls = attempts(width, CHUNKS);
    for line in serial
        .lines()
        .filter_map(|l| l.strip_prefix("retype-ticks "))
    {
        let row = line
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(row.len() == 4 && row[0] == ticks.len() as u64 + 1);
        ensure!(row[1] == CHUNKS && row[2] == calls);
        ensure!(row[3] > 0 && row[3] <= u64::MAX / 100);
        ticks.push(row[3]);
    }
    ensure!(ticks.len() == 100);
    ticks.sort_unstable();
    Ok(
        json!({"chunks":CHUNKS,"calls":calls,"total_ticks":ticks.iter().sum::<u64>(),
        "median_ticks":(ticks[49]+ticks[50]) as f64/2.0,"p99_ticks":ticks[98],"max_ticks":ticks[99]}),
    )
}

#[test]
fn retype_fanout_evidence() -> Result<()> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-fanout");
    let mut seen = BTreeSet::new();
    let mut distinct = BTreeSet::new();
    for width in [1, 8, 32] {
        let mut stamps = BTreeSet::new();
        for rotation in 1..=3 {
            let stem = path.join(format!("{rotation}-{width}"));
            let raw = fs::read_to_string(stem.with_extension("log"))?;
            ensure!(fs::read_to_string(stem.with_extension("rc"))?.trim() == "0");
            let stamp = fs::read_to_string(stem.with_extension("sha256"))?;
            let image = stamp.lines().nth(1).context("image stamp")?;
            ensure!(image.ends_with("  _build/qemu_virt_aarch64/agentos.img"));
            distinct.insert(image.to_owned());
            stamps.insert(stamp);
            let serial = verified_serial(&raw)?;
            super::super::super::trace_schedule(serial)?;
            super::super::super::check_child_authority(serial, false)?;
            let (costs, key) = segment_costs(serial, Profile::Paired)?;
            ensure!(seen.insert(key));
            let work = allocation(serial, width)?;
            let label = format!("[child-spawn-parent] lab fanout {width}");
            assert!(measurements(&raw, Profile::Paired).is_err());
            assert!(measurements(&raw.replace(&label, ""), Profile::Paired).is_err());
            let first = serial
                .lines()
                .find(|s| s.starts_with("retype-ticks 1 "))
                .context("row one")?;
            for bad in [
                "",
                "retype-ticks 1 60 0 1",
                "retype-ticks 1 59 61 1",
                "retype-ticks 1 60 61 0",
            ] {
                assert!(allocation(&serial.replace(first, bad), width).is_err());
            }
            println!(
                "{}",
                json!({"rotation":rotation,"width":width,"work":work,"costs":costs,
                "log_sha256":format!("{:x}",Sha256::digest(raw.as_bytes()))})
            );
        }
        assert_eq!(stamps.len(), 1);
    }
    assert_eq!(distinct.len(), 3);
    Ok(())
}

#[test]
fn fixed_footprint_receipt() -> Result<()> {
    use super::super::super::FIXED_PRESSURE;
    let raw = include_str!("../../../docs/qualification/dec24/trace-fanout/n60.log");
    let dir = private_dir().tempdir()?;
    fs::write(dir.path().join("1.rc"), "0\n")?;
    let verified = |s: &str| -> Result<bool> {
        fs::write(dir.path().join("1.log"), s)?;
        let row = read_boot(dir.path(), 1, &mut BTreeSet::new(), Profile::Paired)?;
        ensure!(row["authority_verified"] == true);
        Ok(row["pressure_verified"] == true)
    };
    assert!(verified(raw)?);
    let stripped = raw.replacen(FIXED_PRESSURE, "", 1);
    assert!(!verified(&format!("{FIXED_PRESSURE}\n{stripped}"))?);
    for extra in [
        FIXED_PRESSURE.to_owned(),
        FIXED_PRESSURE.replace("60 chunks", "59 chunks"),
    ] {
        assert!(!verified(&raw.replacen(
            FIXED_PRESSURE,
            &format!("{FIXED_PRESSURE}\n{extra}"),
            1
        ))?);
    }
    Ok(())
}

#[test]
fn adjacent_pressure_requires_ordered_receipt() -> Result<()> {
    use super::super::super::{ADJACENT_WINDOWS, FIXED_PRESSURE, PAIR_SIGNALS};
    use flate2::read::GzDecoder;
    use std::io::Read;
    let archive =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-contiguous");
    let capture = |name: &str| -> Result<String> {
        assert_eq!(
            fs::read_to_string(archive.join(format!("{name}.rc")))?.trim(),
            "0"
        );
        let mut log = String::new();
        GzDecoder::new(File::open(archive.join(format!("{name}.log.gz")))?)
            .take(8 * 1024 * 1024 + 1)
            .read_to_string(&mut log)?;
        Ok(log)
    };
    let dir = private_dir().tempdir()?;
    fs::write(dir.path().join("1.rc"), "0\n")?;
    let verified = |s: &str| -> Result<bool> {
        fs::write(dir.path().join("1.log"), s)?;
        let row = read_boot(dir.path(), 1, &mut BTreeSet::new(), Profile::Adjacent)?;
        assert_eq!(row["authority_verified"], true);
        assert_eq!(row["schedule_verified"], true);
        assert_eq!(row["combined"]["window"]["pairs"], 100);
        Ok(row["pressure_verified"] == true)
    };
    // Older captures remain measurable but cannot establish the new bound.
    assert!(!verified(&capture("before-1")?)?);
    let current = capture("standard-1")?;
    assert!(verified(&current)?);
    let historical = current.replacen(FIXED_PRESSURE, "", 1);
    assert!(!verified(&historical)?);
    let insert = |proof: &str| {
        historical.replacen(ADJACENT_WINDOWS, &format!("{proof}\n{ADJACENT_WINDOWS}"), 1)
    };
    assert!(!verified(&insert(
        &FIXED_PRESSURE.replace("60 chunks", "59 chunks")
    ))?);
    assert!(!verified(&insert(&format!(
        "{FIXED_PRESSURE}\n{FIXED_PRESSURE}"
    )))?);
    for marker in [PAIR_SIGNALS, ADJACENT_WINDOWS] {
        let wrong = if marker == PAIR_SIGNALS {
            format!("{FIXED_PRESSURE}\n{marker}")
        } else {
            format!("{marker}\n{FIXED_PRESSURE}")
        };
        assert!(!verified(&historical.replacen(marker, &wrong, 1))?);
    }
    assert!(!verified(&format!("{FIXED_PRESSURE}\n{historical}"))?);
    Ok(())
}

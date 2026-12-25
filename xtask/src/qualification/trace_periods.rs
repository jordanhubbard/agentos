// SPDX-License-Identifier: BSD-2-Clause
//! Matched active serial period trials. Keep each image and boot distinct.
use super::super::super::super::{
    check_child_authority, check_fixed_pressure, live_trace_schedule,
};
use super::*;

fn period_receipt(serial: &str, ms: u32, registers: bool) -> Result<()> {
    let mut markers = serial.lines().filter(|line| {
        line.starts_with("[rt] lab ")
            || line.starts_with("[serial_pd] lab ")
            || line.starts_with("[child-spawn-parent] lab ")
    });
    if registers {
        ensure!(markers.next() == Some("[child-spawn-parent] lab full frame parity"));
        ensure!(markers.next() == Some("[child-spawn-parent] lab full register reply"));
    }
    if ms == 50 {
        ensure!(markers.next().is_none());
        return live_trace_schedule(serial);
    }
    ensure!(matches!(ms, 49 | 51));
    ensure!(live_trace_schedule(serial).is_err());
    let bound = format!(
        concat!(
            "[rt] trace SC bound parent collector 2000/50000 serial {}/{} us ",
            "extra refills priorities 150/225/235"
        ),
        ms * 40,
        ms * 1000
    );
    let marker = format!("[rt] lab serial period {ms}ms");
    ensure!(markers.eq([marker.as_str()]));
    check_period_binding(serial, &bound, Some(&marker))
}

fn check_period_binding(serial: &str, bound: &str, marker: Option<&str>) -> Result<()> {
    const DONE: &str = "[child-spawn-parent] OK: 100 ordered batches of 64 status outcomes";
    const INSTALLED: &str = "[rt] child-spawn: root installed child fault handler";
    ensure!(serial
        .lines()
        .filter(|l| *l == DONE
            || *l == INSTALLED
            || l.starts_with("[rt] trace SC")
            || l.starts_with("[rt] lab ")
            || l.starts_with("[rt] paired ")
            || l.starts_with("[rt] short serial SC")
            || l.starts_with("[rt] serial 5000/"))
        .eq([DONE, bound].into_iter().chain(marker).chain([INSTALLED])));
    Ok(())
}

#[test]
fn unequal_periods() -> Result<()> {
    let dir = archive().join("../trace-periods");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    let mut metrics = Vec::new();
    let mut report = std::collections::BTreeMap::new();
    let initial = [50, 49, 51, 49, 51, 50, 51, 50, 49]
        .into_iter()
        .enumerate()
        .map(|(i, ms)| (ms, false, i / 3 + 1));
    let followup = [49, 50, 50, 49, 49, 50]
        .into_iter()
        .enumerate()
        .map(|(i, ms)| (ms, true, i / 2 + 1));
    for (pos, (ms, registers, round)) in initial.chain(followup).enumerate() {
        let name = format!("{}{ms}-{round}", if registers { "reg" } else { "" });
        let raw = read_receipt(&dir, &name, 0)?;
        let image = trace_image::parse(&raw).context("no launch")?;
        if let Some(old) = images.insert((ms, registers), image.clone()) {
            assert_eq!(old, image);
        } else {
            ensure!(images
                .iter()
                .all(|(period, prior)| *period == (ms, registers) || *prior != image));
        }
        let serial = verified_serial(&raw)?;
        period_receipt(serial, ms, registers)?;
        assert!(period_receipt(serial, ms, !registers).is_err());
        check_fixed_pressure(serial, true)?;
        check_child_authority(serial, false)?;
        for other in [49, 50, 51] {
            if ms != other {
                assert!(period_receipt(serial, other, registers).is_err());
            }
        }
        let (mut row, key) = if ms == 50 && !registers {
            let (row, key) = measurements(&raw, Profile::Paired)?;
            tests::reported_metrics(&raw, row, key)?
        } else {
            tests::replay_diagnostic(&raw, serial)?
        };
        let range = bounds::estimate(&row["publication"], &key[0].1)?.context("missing phase")?;
        let mut counts = [[0usize; 4]; 2];
        for (phase, (control, traced)) in key.iter().enumerate() {
            for (&c, &t) in control.iter().zip(traced) {
                let bin = usize::from(c >= 1_562_500) + 2 * usize::from(t >= 1_562_500);
                counts[phase][bin] += 1;
            }
        }
        ensure!(seen.insert(key));
        report.insert(
            name.clone(),
            json!({"ipc":range,"position":pos+1,"long_pairs":counts}),
        );
        for metric in ["publication", "batch", "combined"] {
            row[metric]["run"] = json!(name);
            metrics.push(row[metric].take());
        }
    }
    assert_eq!(
        metrics,
        format!(
            "{}{}",
            fs::read_to_string(dir.join("data.jsonl"))?,
            fs::read_to_string(dir.join("registers.jsonl"))?
        )
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?
    );
    let expected: Value = serde_json::from_slice(&fs::read(dir.join("summary.json"))?)?;
    assert_eq!(json!(report), expected);
    Ok(())
}

#[test]
fn reject_conflicting_periods() -> Result<()> {
    let dir = archive().join("../trace-periods");
    let raw = read_receipt(&dir, "49-1", 0)?;
    let serial = verified_serial(&raw)?;
    period_receipt(serial, 49, false)?;
    const MARKER: &str = "[rt] lab serial period 49ms";
    for changed in [
        serial.replace(MARKER, ""),
        serial.replace(MARKER, &format!("{MARKER}\n{MARKER}")),
        serial.replace(MARKER, "[rt] lab serial period 51ms"),
        serial.replace("1960/49000", "2000/50000"),
        serial.replace("150/225/235", "150/100/235"),
        format!("{serial}\n[rt] trace SC unverified"),
    ] {
        for ms in [49, 50, 51] {
            assert!(period_receipt(&changed, ms, false).is_err());
        }
    }
    Ok(())
}

// A batch median can cross the gap between two clusters of samples.
// Count both execution orders and retain total elapsed ticks for comparison.
#[test]
fn limited_endpoint_refills() -> Result<()> {
    let dir = archive().join("../trace-limited");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    let mut metrics = Vec::new();
    let mut distribution = Vec::new();
    for name in ["0-1", "4-1", "4-2", "0-2", "0-3", "4-3"] {
        let limit = name.split_once('-').unwrap().0;
        let raw = read_receipt(&dir, name, 0)?;
        let image = trace_image::parse(&raw).context("launch")?;
        if let Some(prior) = images.insert(limit, image.clone()) {
            assert_eq!(prior, image);
        }
        let serial = verified_serial(&raw)?;
        let bound = format!("[rt] trace SC bound parent serial collector 2000/50000 us extra refills {limit}/{limit}/56 priorities 150/225/235");
        const DONE: &str = "[child-spawn-parent] OK: 100 ordered batches of 64 status outcomes";
        const INSTALLED: &str = "[rt] child-spawn: root installed child fault handler";
        ensure!(serial
            .lines()
            .filter(|l| *l == DONE
                || *l == INSTALLED
                || l.starts_with("[rt] trace SC")
                || l.starts_with("[rt] paired ")
                || l.starts_with("[rt] short serial SC")
                || l.starts_with("[rt] serial 5000/"))
            .eq([DONE, &bound, INSTALLED]));
        assert!(live_trace_schedule(serial).is_err());
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        let (row, key) = measurements(&raw, Profile::Paired)?;
        ensure!(summaries_match(&raw, &row));
        let (mut row, key) = tests::reported_metrics(&raw, row, key)?;
        for (mode, ticks) in [&key[1].0, &key[1].1].into_iter().enumerate() {
            let mut long = [0usize; 2];
            for (i, &t) in ticks.iter().enumerate() {
                // Odd generations run traced first. Even run plain first.
                let position = (i + 1 + mode) % 2;
                long[position] += usize::from(t >= LONG);
            }
            distribution.push(json!([
                name,
                mode,
                long[0],
                long[1],
                ticks.iter().copied().map(u64::from).sum::<u64>()
            ]));
        }
        ensure!(seen.insert(key));
        for metric in ["publication", "batch", "combined"] {
            row[metric]["run"] = json!(name);
            metrics.push(row[metric].take());
        }
    }
    assert_ne!(images["0"], images["4"]);
    for (file, rows) in [
        ("data.jsonl", metrics),
        ("distribution.jsonl", distribution),
    ] {
        assert_eq!(
            rows,
            fs::read_to_string(dir.join(file))?
                .lines()
                .map(serde_json::from_str::<Value>)
                .collect::<Result<Vec<_>, _>>()?
        );
    }
    Ok(())
}

#[test]
fn five_ms_reservations() -> Result<()> {
    let dir = archive().join("../trace-five-ms");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    let mut timing = Vec::new();
    let mut elapsed = Vec::new();
    for name in [
        "serial-1", "both-1", "both-2", "serial-2", "serial-3", "both-3",
    ] {
        let (mode, _) = name.split_once('-').unwrap();
        let raw = read_receipt(&dir, name, 0)?;
        let image = trace_image::parse(&raw).context("image")?;
        if let Some(old) = images.insert(mode, image.clone()) {
            assert_eq!(old, image);
        }
        let serial = verified_serial(&raw)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        ensure!(live_trace_schedule(serial).is_err());
        for (key, endpoints, role) in [
            ("serial", "parent collector 2000/50000 serial", "serial"),
            ("both", "collector 2000/50000 parent serial", "endpoints"),
        ] {
            let bound = format!(
                "[rt] trace SC bound {endpoints} 200/5000 us extra refills priorities 150/225/235"
            );
            let marker = format!("[rt] lab {role} period 5ms");
            assert_eq!(
                check_period_binding(serial, &bound, Some(&marker)).is_ok(),
                key == mode
            );
        }
        ensure!(measurements(&raw, Profile::Paired).is_err());
        let (mut row, key) = segment_costs(serial, Profile::Paired)?;
        ensure!(summaries_match(&raw, &row));
        for samples in [&key[0].0, &key[0].1] {
            let count = |threshold| samples.iter().filter(|&&v| v >= threshold).count();
            elapsed.push(json!([
                name,
                count(LONG / 10),
                count(LONG),
                samples.iter().copied().map(u64::from).sum::<u64>()
            ]));
        }
        ensure!(seen.insert(key));
        for field in ["publication", "batch", "combined"] {
            row[field]["run"] = json!(name);
            timing.push(row[field].take());
        }
    }
    assert_ne!(images["serial"], images["both"]);
    for (file, rows) in [("data.jsonl", timing), ("direct.jsonl", elapsed)] {
        let expected = fs::read_to_string(dir.join(file))?
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(
            serde_json::from_slice::<Value>(&serde_json::to_vec(&rows)?)?,
            Value::Array(expected)
        );
    }
    Ok(())
}

#[test]
fn long_pair_threshold_and_order() -> Result<()> {
    let mut key: TimingKey = std::array::from_fn(|_| (vec![LONG - 1; 100], vec![LONG - 1; 100]));
    key[0].0[0] = LONG;
    key[0].1[1] = LONG;
    key[1].0[98] = LONG;
    key[1].1[98] = LONG + 1;
    let report = long_pairs(&key)?;
    assert_eq!(report["direct"]["traced_first"]["plain_only"], 1);
    assert_eq!(report["direct"]["plain_first"]["traced_only"], 1);
    assert_eq!(report["batch"]["traced_first"]["both"], 1);
    assert_eq!(report["batch"]["plain_first"]["neither"], 50);
    key[1].1.pop();
    ensure!(long_pairs(&key).is_err());
    Ok(())
}

#[test]
fn longer_paired_reservations() -> Result<()> {
    compare_long_reservations("trace-long-pair", false)
}

#[test]
fn longer_requester_without_extra_refills() -> Result<()> {
    compare_long_reservations("trace-refill-burst", true)?;
    // Compare batch position under the earlier 2 ms requester with the same
    // refill limit. Keep that independent image out of both pilot groups.
    let dir = archive().join("../trace-budget");
    let mut previous = Vec::new();
    for name in ["single-1", "single-2", "single-3"] {
        let raw = read_receipt(&dir, name, 0)?;
        let (_, key) = measurements(&raw, Profile::Paired)?;
        previous.push(json!([name, long_pairs(&key)?]));
    }
    let expected = fs::read_to_string(archive().join("../trace-refill-burst/previous.jsonl"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(previous, expected);
    Ok(())
}

fn compare_long_reservations(folder: &str, requester_only: bool) -> Result<()> {
    let dir = archive().join("..").join(folder);
    let mut images = std::collections::BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut timing = Vec::new();
    let mut pairs = Vec::new();
    for name in ["100-1", "200-1", "200-2", "100-2", "100-3", "200-3"] {
        let ms: u32 = name.split_once('-').context("missing period")?.0.parse()?;
        let raw = read_receipt(&dir, name, 0)?;
        let image = trace_image::parse(&raw).context("launch")?;
        if let Some(old) = images.insert(ms, image.clone()) {
            assert_eq!(old, image);
        }
        let serial = verified_serial(&raw)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        ensure!(live_trace_schedule(serial).is_err());
        let (mut row, key) = if requester_only {
            // Only this pair of private schedules omits the extra lab line.
            let expected = format!("[rt] trace SC bound parent {}/{} serial collector 2000/50000 us extra refills 0/56/56 priorities 150/225/235", ms * 40, ms * 1000);
            check_period_binding(serial, &expected, None)?;
            let (row, key) = measurements(&raw, Profile::Paired)?;
            ensure!(summaries_match(&raw, &row));
            tests::reported_metrics(&raw, row, key)?
        } else {
            for candidate in [100, 200] {
                let bound = format!("[rt] trace SC bound collector 2000/50000 parent serial {}/{} us extra refills priorities 150/225/235", candidate * 40, candidate * 1000);
                let marker = format!("[rt] lab endpoints period {candidate}ms");
                assert_eq!(
                    check_period_binding(serial, &bound, Some(&marker)).is_ok(),
                    ms == candidate
                );
            }
            tests::replay_diagnostic(&raw, serial)?
        };
        pairs.push(json!([name, long_pairs(&key)?]));
        ensure!(seen.insert(key));
        for field in ["publication", "batch", "combined"] {
            row[field]["run"] = json!(name);
            timing.push(row[field].take());
        }
    }
    assert_ne!(images[&100], images[&200]);
    for (file, rows) in [("data.jsonl", timing), ("pairs.jsonl", pairs)] {
        let expected = fs::read_to_string(dir.join(file))?
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(rows, expected);
    }
    Ok(())
}

#[test]
fn staggered_endpoints() -> Result<()> {
    use super::super::super::super::{trace_equal_work, verify_status_receipt, TRACE_BOUND};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-skew");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    for (mode, pair) in [
        ("base", ""),
        ("short", "1880/47000 2120/53000 "),
        ("long", "2120/53000 1880/47000 "),
    ] {
        let bound = TRACE_BOUND.replace("2000/50000", &format!("{pair}2000/50000"));
        for round in ["1", "2", "3", "equal"] {
            let equal = round == "equal";
            let id = format!("{mode}-{round}");
            let raw = read_boot_log(&dir, &id, 0)?;
            let image = trace_image::parse(&raw).context("no launch")?;
            if let Some(old) = images.insert((mode, equal), image.clone()) {
                assert_eq!(old, image);
            } else {
                ensure!(images.values().filter(|i| **i == image).count() == 1);
            }
            let serial = verified_serial(&raw)?;
            check_period_binding(serial, &bound, None)?;
            ensure!(live_trace_schedule(serial).is_ok() == pair.is_empty());
            check_fixed_pressure(serial, true)?;
            check_child_authority(serial, false)?;
            verify_status_receipt(serial)?;
            trace_equal_work::check(serial, equal)?;
            let mut printed = raw
                .lines()
                .filter_map(|l| l.strip_prefix("[xtask:test] diagnostic equal work "));
            if equal {
                let control = trace_equal_work::compare(serial)?;
                let expected: Value = serde_json::from_slice(&serde_json::to_vec(&control)?)?;
                ensure!(
                    serde_json::from_str::<Value>(printed.next().context("missing comparison")?)?
                        == expected
                );
            }
            ensure!(printed.next().is_none());
            let (row, key) = if !equal {
                let (row, key) = measurements(&raw, Profile::Paired)?;
                tests::reported_metrics(&raw, row, key)?
            } else {
                tests::replay_diagnostic(&raw, serial)?
            };
            ensure!(seen.insert(key));
            if !equal {
                ensure!(
                    ["publication", "batch", "combined"]
                        .iter()
                        .any(|k| row[*k]["within_cost_target"] == false),
                    "unexpected cost pass in {id}"
                );
            }
        }
    }
    Ok(())
}

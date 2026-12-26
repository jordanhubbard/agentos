// SPDX-License-Identifier: BSD-2-Clause
//! Account for the wall-clock deadline separately from the cost ratios.
use super::*;

const HZ: u32 = 62_500_000;
const LONG: u32 = HZ / 40;

pub(super) fn breakdown(serial: &str, key: &TimingKey) -> Result<Value> {
    let drains = super::super::super::drain_ticks(serial, true)?;
    let [(plain, traced), (control, batch)] = key;
    ensure!(key
        .iter()
        .all(|(a, b)| a.len() == drains.len() && b.len() == drains.len()));
    let mut gaps = Vec::new();
    let mut floor = Vec::with_capacity(drains.len());
    for (i, &end) in drains.iter().enumerate() {
        // A traced-first generation places the plain direct call between
        // the two traced segments. Plain-first interposes the plain batch.
        let middle = if i % 2 == 0 { plain[i] } else { control[i] };
        let transition = end
            .checked_sub(traced[i])
            .and_then(|r| r.checked_sub(middle))
            .and_then(|r| r.checked_sub(batch[i]))
            .context("segments exceed drain interval")?;
        gaps.push((middle, transition));
        // Include the one plain segment OUTSIDE the traced deadline.
        // The other plain segment is already included in end.
        let outside = if i % 2 == 0 { control[i] } else { plain[i] };
        floor.push(u64::from(end) + u64::from(outside));
    }
    let row = |i: usize| {
        json!({
            "generation":i+1, "direct":traced[i], "interposed":gaps[i].0,
            "plain_segment":if i % 2 == 0 { "direct" } else { "batch" },
            "transition":gaps[i].1, "batch_with_drain":batch[i],
            "total":drains[i], "ticks_to_deadline":HZ-drains[i]
        })
    };
    let long: Vec<_> = (0..drains.len())
        .filter(|&i| gaps[i].1 >= LONG)
        .map(row)
        .collect();
    let mut by_delay: Vec<_> = (0..drains.len()).collect();
    by_delay.sort_by_key(|&i| std::cmp::Reverse(drains[i]));
    let mut ranked: Vec<_> = (0..floor.len()).collect();
    ranked.sort_by_key(|&i| std::cmp::Reverse(floor[i]));
    let bound = |i: usize| json!({"generation":i+1,"ticks":floor[i]});
    Ok(json!({"max":row(by_delay[0]), "p99":row(by_delay[1]),
        "cycle_floor":{"sum":floor.iter().sum::<u64>(),
            "max":bound(ranked[0]),"p99":bound(ranked[1]),"ticks":floor},
        "long_transitions":long}))
}

pub(super) fn report(launches: &[Launch]) -> Value {
    let boots: Vec<_> = launches
        .iter()
        .map(|l| json!({"boot":l.boot, "log_sha256":l.log_sha256, "ticks":l.delivery}))
        .collect();
    json!({"hz":HZ,"long_transition_ticks":LONG,"boots":boots})
}

#[cfg(test)]
#[test]
fn delivery_keeps_order_and_strict_deadline() -> Result<()> {
    let key = [(vec![3; 100], vec![7; 100]), (vec![11; 100], vec![13; 100])];
    let make = |first, second| {
        (1..=100)
            .map(|i| {
                let d = match i {
                    1 => first,
                    2 => second,
                    _ => 31,
                };
                format!("peer-drain {i} {d}\n")
            })
            .collect::<String>()
    };
    let log = make(23 + LONG, 31 + LONG - 1);
    let result = breakdown(&log, &key)?;
    ensure!(
        result["max"]
            == json!({"generation":2,"direct":7,"interposed":11,
        "plain_segment":"batch","transition":LONG-1,"batch_with_drain":13,
        "total":30+LONG,"ticks_to_deadline":HZ-30-LONG})
    );
    ensure!(result["p99"]["generation"] == 1 && result["p99"]["interposed"] == 3);
    ensure!(result["long_transitions"] == json!([result["p99"]]));
    let floor = &result["cycle_floor"];
    ensure!(floor["max"] == json!({"generation":1,"ticks":LONG+34}));
    ensure!(floor["p99"] == json!({"generation":2,"ticks":LONG+33}));
    ensure!(floor["sum"] == 2 * LONG + 67 + 49 * (42 + 34));
    let near = breakdown(&make(HZ - 1, HZ - 1), &key)?;
    ensure!(near["cycle_floor"]["ticks"][0] == HZ + 10);
    ensure!(breakdown(&make(HZ - 1, HZ - 1), &key)?["max"]["generation"] == 1);
    for bad in [
        make(HZ, 31),
        make(22, 31),
        make(23, 30),
        format!("{log}peer-drain"),
        format!("{log} peer-drain 101 33"),
        log.replace("peer-drain 2 ", "peer-drain 3 "),
    ] {
        ensure!(breakdown(&bad, &key).is_err());
    }
    let missing = report(&[Launch::default()]);
    ensure!(missing["boots"][0]["ticks"].is_null());
    Ok(())
}

#[cfg(test)]
#[test]
fn pressure_cadence_replay() -> Result<()> {
    use super::super::super as launcher;
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-cadence");
    let mut systems = BTreeSet::new();
    let mut observations = BTreeSet::new();
    for (name, suffix, budget) in [
        ("base", "", "parent serial collector 2000/50000"),
        ("all25", " all25", "parent serial collector 1000/25000"),
        ("all12", " all12", "parent serial collector 500/12500"),
        (
            "half",
            " half",
            "serial 2000/50000 parent collector 1000/25000",
        ),
        (
            "quarter",
            " quarter",
            "serial 2000/50000 parent collector 500/12500",
        ),
    ] {
        let marker = format!("[rt] lab serial IRQ budget bound sporadic{suffix}");
        let bound = format!("[rt] trace SC bound {budget} us extra refills priorities 150/225/235");
        let mut images = BTreeSet::new();
        for n in 1..=3 {
            let id = format!("{name}{n}");
            let log = calls::read_boot_log(&dir, &id, 0)?;
            let serial = verified_serial(&log)?;
            let image = trace_image::parse(&log).context("image pair")?.marker();
            let hash = fs::read_to_string(dir.join(format!("{id}.sha256")))?;
            ensure!(image.split_whitespace().last() == hash.split_whitespace().next());
            images.insert(image);
            launcher::check_child_authority(serial, false)?;
            launcher::check_fixed_pressure(serial, true)?;
            launcher::verify_status_receipt(serial)?;
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[rt] lab ")
                    || s.starts_with("[rt] trace SC")
                    || s.starts_with("[child-spawn-parent] lab ")
                    || s.starts_with("[serial_pd] lab "))
                .eq([marker.as_str(), bound.as_str()]));
            ensure!(measurements(&log, Profile::Paired).is_err());
            let (cost, key) = segment_costs(serial, Profile::Paired)?;
            ensure!(summaries_match(&log, &cost));
            let ticks = breakdown(serial, &key)?;
            ensure!(observations.insert(key));
            ensure!(
                ticks["max"]["total"] == cost["combined"]["drain_max"]
                    && ticks["p99"]["total"] == cost["combined"]["drain_p99"]
            );
            let pass = ["publication", "batch", "combined"]
                .iter()
                .all(|k| cost[k]["within_cost_target"] == true);
            println!(
                "{}",
                json!({"boot":id,"all_costs":pass,"ticks":ticks,
                "plain_p99":cost["publication"]["baseline_p99"],
                "traced_p99":cost["publication"]["traced_p99"]})
            );
        }
        ensure!(images.len() == 1 && systems.insert(images.pop_first().unwrap()));
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn timely_drains_can_still_require_long_cycles() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec25/trace-intervals/series");
    let raw = calls::read_boot_log(&dir, "17", 0)?;
    let (row, key) = measurements(&raw, Profile::Paired)?;
    ensure!(summaries_match(&raw, &row));
    let delivery = breakdown(verified_serial(&raw)?, &key)?;
    ensure!(delivery["max"]["total"] == 59_478_607);
    let floor = &delivery["cycle_floor"];
    ensure!(floor["max"] == json!({"generation":35,"ticks":87_397_333}));
    ensure!(floor["p99"] == json!({"generation":19,"ticks":68_398_943}));
    Ok(())
}

#[cfg(test)]
fn lifecycle(serial: &str, floor: &Value) -> Result<Value> {
    let mut totals = [0u64; 4];
    let mut cycles = Vec::new();
    let mut minimum_margin = u64::MAX;
    for line in serial
        .lines()
        .filter(|s| s.trim_start().starts_with("cycle-ticks"))
    {
        let (tag, rest) = line.split_once(' ').context("missing cycle fields")?;
        let values = rest
            .split(' ')
            .map(str::parse::<u64>)
            .collect::<Result<Vec<_>, _>>()?;
        let [generation, phases @ ..] = values.as_slice() else {
            bail!("empty cycle")
        };
        let i = cycles.len();
        ensure!(tag == "cycle-ticks" && *generation == i as u64 + 1 && phases.len() == 4);
        let lower = floor["ticks"][i].as_u64().context("missing cycle floor")?;
        let margin = phases[2]
            .checked_sub(lower)
            .context("probe shorter than its segments")?;
        minimum_margin = minimum_margin.min(margin);
        let mut duration = 0u64;
        for (total, &delta) in totals.iter_mut().zip(phases) {
            ensure!(delta > 0 && delta <= u64::from(HZ) * 300);
            *total += delta;
            duration += delta;
        }
        cycles.push(duration);
    }
    ensure!(cycles.len() == 100);
    let total = cycles.iter().sum::<u64>();
    cycles.sort_unstable();
    Ok(
        json!({"phase_ticks":totals,"sum":total,"p99":cycles[98],"max":cycles[99],
        "minimum_probe_margin":minimum_margin,"floor_sum":floor["sum"]}),
    )
}

#[cfg(test)]
#[test]
fn lifecycle_includes_admission_and_teardown() -> Result<()> {
    use super::super::super as launcher;
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-lifecycle");
    let mut seen = BTreeSet::new();
    let mut images = std::collections::BTreeMap::new();
    for mode in ["now", "yield"] {
        let marker = format!("[child-spawn-parent] lab lifecycle {mode}");
        for round in 1..=3 {
            let id = format!("{mode}-{round}");
            let raw = calls::read_boot_log(&dir, &id, 0)?;
            let image = trace_image::parse(&raw).context("no launch")?.marker();
            if let Some(old) = images.insert(mode, image.clone()) {
                assert_eq!(old, image);
            }
            let serial = verified_serial(&raw)?;
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq([marker.as_str()]));
            launcher::live_trace_schedule(serial)?;
            launcher::verify_status_receipt(serial)?;
            launcher::check_fixed_pressure(serial, true)?;
            launcher::check_child_authority(serial, false)?;
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(measurements(&raw.replace(&marker, ""), Profile::Paired).is_err());
            let timing = breakdown(serial, &key)?;
            let floor = &timing["cycle_floor"];
            let report = lifecycle(serial, floor)?;
            ensure!(seen.insert(key));
            let first = serial
                .lines()
                .find(|s| s.starts_with("cycle-ticks "))
                .context("no cycles")?;
            for replacement in [
                "",
                "cycle-ticks 2 1 1 1 1",
                "cycle-ticks 1 1 1 1 1",
                "cycle-ticks 1 1 1 18446744073709551615 1",
            ] {
                ensure!(lifecycle(&serial.replacen(first, replacement, 1), floor).is_err());
            }
            let pass = ["publication", "batch", "combined"].map(|s| &row[s]["within_cost_target"]);
            println!("CYCLE {}", json!({"id":id,"costs":pass,"report":report}));
        }
    }
    ensure!(images["now"] != images["yield"]);
    Ok(())
}

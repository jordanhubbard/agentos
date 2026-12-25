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
    Ok(json!({"max":row(by_delay[0]), "p99":row(by_delay[1]),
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

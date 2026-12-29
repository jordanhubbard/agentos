// SPDX-License-Identifier: BSD-2-Clause
//! The child owns a fresh MCS context in every generation. Consumed
//! reports and clears charged time in microseconds. It is not a timer
//! for the parent or a measurement of physical CPU cycles.
use super::*;

const MARKER: &str = "[child-spawn-parent] lab child CPU v1";
const HZ: u64 = 62_500_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Charge {
    before: u64,
    probe: u64,
    after: u64,
    ticks: u64,
}

impl Charge {
    fn total(self) -> u64 {
        self.before + self.probe + self.after
    }
}

fn charges(serial: &str, timing: &TimingKey) -> Result<Vec<Charge>> {
    ensure!(timing.iter().all(|(a, b)| a.len() == 100 && b.len() == 100));
    ensure!(
        serial
            .lines()
            .filter(|s| s.contains("[child-spawn-parent] lab ")
                || crate::cmd_test::receipt_fragment(s, "lab", "child", "CPU"))
            .eq([MARKER]),
        "wrong child CPU marker"
    );
    // The numeric dump follows the workload. Bind each row to the
    // corresponding direct samples before its IPC timing breakdown.
    let mut records = serial.lines().filter(|line| {
        line.contains("child-cpu")
            || line.trim_start().starts_with("peer-ticks")
            || line.trim_start().starts_with("peer-ipc")
    });
    let mut result = Vec::new();
    for generation in 1..=100 {
        let i = generation - 1;
        let direct = &timing[0];
        ensure!(
            records.next()
                == Some(
                    format!("peer-ticks {generation} {} {}", direct.0[i], direct.1[i]).as_str()
                )
        );
        let line = records.next().context("missing CPU row")?;
        let [id, before, probe, after, ticks]: [u64; 5] = line
            .strip_prefix("child-cpu ")
            .context("wrong CPU row")?
            .split(' ')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| anyhow::anyhow!("wrong CPU row length"))?;
        ensure!(
            id == generation as u64
                && line == format!("child-cpu {id} {before} {probe} {after} {ticks}")
        );
        ensure!(records
            .next()
            .is_some_and(|s| s.starts_with(&format!("peer-ipc {generation} "))));
        let row = Charge {
            before,
            probe,
            after,
            ticks,
        };
        // Use wide arithmetic on untrusted input. The four non-overlapping
        // parent intervals and the charge must each fit the lifetime.
        let measured: u64 = timing
            .iter()
            .map(|(a, b)| u64::from(a[i]) + u64::from(b[i]))
            .sum();
        let cpu = u128::from(before) + u128::from(probe) + u128::from(after);
        // Each board boot is bounded by the 300 s launcher timeout.
        // Also bound the later 300-generation sums and JSON counters.
        ensure!(
            (1..=300 * HZ).contains(&ticks)
                && measured <= ticks
                && cpu * u128::from(HZ) <= u128::from(ticks) * 1_000_000,
            "inconsistent child lifetime at {generation}"
        );
        result.push(row);
    }
    ensure!(records.next().is_none(), "extra child CPU records");
    ensure!(result.iter().any(|r| r.total() > 0), "no charged CPU");
    Ok(result)
}

fn report(rows: &[Charge]) -> Value {
    let mut totals: Vec<_> = rows.iter().map(|r| r.total()).collect();
    totals.sort_unstable();
    let n = totals.len();
    let cpu: u64 = totals.iter().sum();
    let elapsed: u128 = rows.iter().map(|r| u128::from(r.ticks)).sum();
    json!({
        "generations": n,
        "total_us": cpu,
        "median_us": (totals[(n-1)/2] + totals[n/2]) as f64 / 2.0,
        "max_us": totals[n-1],
        "before_us": rows.iter().map(|r|r.before).sum::<u64>(),
        "probe_us": rows.iter().map(|r|r.probe).sum::<u64>(),
        "after_us": rows.iter().map(|r|r.after).sum::<u64>(),
        "probe_nonzero": rows.iter().filter(|r|r.probe>0).count(),
        "above_one_percent": rows.iter().filter(|r|r.total()*HZ > r.ticks*10_000).count(),
        "elapsed_ticks": elapsed,
        "charge_fraction": cpu as f64 * HZ as f64 / (elapsed as f64 * 1e6)
    })
}

#[test]
fn child_charge_integrity() -> Result<()> {
    let timing = [
        (vec![10; 100], vec![20; 100]),
        (vec![40; 100], vec![50; 100]),
    ];
    let mut serial = format!("{MARKER}\n");
    for n in 1..=100 {
        serial.push_str(&format!(
            "peer-ticks {n} 10 20\nchild-cpu {n} 1 {n} 2 10000\npeer-ipc {n} 8 18\n"
        ));
    }
    let stats = report(&charges(&serial, &timing)?);
    ensure!(stats["total_us"] == 5350 && stats["median_us"] == 53.5 && stats["probe_us"] == 5050);
    let good = "child-cpu 2 1 2 2 10000";
    for bad in [
        "",
        "child-cpu 1 1 2 2 10000",
        "child-cpu 2 1 2 2 119",
        "child-cpu 2 0 0 0 119",
        "child-cpu 2 1 2 2 10000 0",
        "child-cpu 2 1 2 2 010000",
        "child-cpu 2 18446744073709551615 1 2 10000",
        "child-cpu 2 1 2 3 18446744073709551615",
        "child-cpu 2 0 161 0 10000",
    ] {
        ensure!(charges(&serial.replace(good, bad), &timing).is_err());
    }
    for extra in [
        MARKER,
        "lab child\tCPU v2",
        good,
        " child-cpu",
        "prefix child-cpu 100",
    ] {
        ensure!(charges(&format!("{serial}{extra}\n"), &timing).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires paired child SC pilots, sustained RX and consumption diagnostics"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let base = read_receipt(&root.join("paired"), "stock-1", 0)?;
    driver_measurements(&base)?;
    for fragment in [
        " child-cpu 1 0 100 0 99999",
        "prefix lab child CPU v1",
        "lab child\tCPU v2",
    ] {
        let altered = base.replacen("peer-ticks 1 ", &format!("{fragment}\npeer-ticks 1 "), 1);
        ensure!(
            base != altered && driver_measurements(&altered).is_err(),
            "accepted observer fragment {fragment}"
        );
    }
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b";
    let short = "55192e2831391bb9480a1d5f16a1129d4fb9d5c7449a0e7b2631fc80cc015960";
    let rx = "4c104daf5d35be6b5b38daa7f761f0a4660a59ac044a47cd016cb07aed5c0856";
    let mut seen = BTreeSet::new();
    replay_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("short", Some((loader, short))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "stock", loader, rx)?;
    let mut charges_seen = BTreeSet::new();
    for (mode, image) in ["stock", "short"].into_iter().zip(CHILD_CPU_IMAGES) {
        let relabeled = base.replace(stock, image);
        ensure!(base != relabeled && driver_measurements(&relabeled).is_err());
        let mut all = Vec::new();
        for n in 1..=3 {
            let id = format!("{mode}-{n}");
            let raw = read_receipt(&root.join("observe"), &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("missing observer image")?
                .matches_pilot(loader, image));
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, mode)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (_, key) = tests::replay_diagnostic(&raw, serial)?;
            let rows = charges(serial, &key)?;
            remember_capture(&mut seen, key, serial)?;
            ensure!(
                charges_seen.insert(rows.clone()),
                "duplicate charge sequence"
            );
            println!("CHILD_CPU {id} {}", report(&rows));
            all.extend(rows);
        }
        println!("CHILD_CPU {mode} {}", report(&all));
    }
    Ok(())
}

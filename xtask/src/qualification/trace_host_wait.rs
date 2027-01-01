// SPDX-License-Identifier: BSD-2-Clause
//! Necessary savings under a fixed-baseline, additive delay model.
//! No host counter is used to adjust a guest measurement.
use super::*;
use crate::cmd_test::{
    check_child_authority, check_fixed_pressure, live_trace_schedule, verify_status_receipt,
};

const PREFIX: &str = "[xtask:test] diagnostic TCG placement ";

fn wait_ns(raw: &str, mask: &str) -> Result<u64> {
    let (header, _) = raw
        .split_once("=== Serial output ===\n")
        .context("no header")?;
    let mut pids = header
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid = pids.next().context("no QEMU pid")?.parse::<u32>()?;
    ensure!(pid > 1 && pids.next().is_none());
    let mut tids = BTreeSet::new();
    let mut wait = None;
    ensure!(raw.matches(PREFIX).count() == 3);
    for row in header.lines().filter_map(|s| s.strip_prefix(PREFIX)) {
        let fields: Vec<_> = row.splitn(7, ' ').collect();
        let [process, thread, cpus, run, delay, slices, name] = fields[..] else {
            bail!("short thread receipt")
        };
        let tid = thread.parse::<u32>()?;
        ensure!(process.parse::<u32>()? == pid && tid > 1 && tids.insert(tid));
        ensure!(mask == cpus && run.parse::<u64>()? > 0 && slices.parse::<u64>()? > 0);
        let ns = delay.parse::<u64>()?;
        match name {
            "CPU 0/TCG" => {
                ensure!(pid != tid && wait.is_none() && ns > 0);
                wait = Some(ns);
            }
            "qemu-system-aar" => (),
            _ => bail!("unexpected QEMU thread"),
        }
    }
    ensure!(tids.len() == 3 && tids.contains(&pid));
    wait.context("no vCPU")
}

// Ranks cannot increase under reductions. Leave the largest sample
// alone and clip the others to the strict p99 ceiling. For the middle
// pair maximize rank 50 (one-based) subject to order and the sum limit.
// Each tick lost there costs at least one tick on the lower half, and
// can save at most one tick on rank 51. Clamp earlier ranks to preserve
// order. This gives the minimum total reduction for both limits.
fn savings(mut plain: [u64; 100], mut traced: [u64; 100]) -> (u64, u64) {
    plain.sort_unstable();
    traced.sort_unstable();
    let tail = (11 * plain[98] - 1) / 10;
    let middle = (20 * (plain[49] + plain[50]) - 1) / 19;
    let sum = |v: &[u64]| v.iter().sum::<u64>();
    let original = sum(&traced);
    for x in &mut traced[..99] {
        *x = (*x).min(tail);
    }
    let p99 = original - sum(&traced);
    let lower = traced[49].min(middle / 2);
    traced[50] = traced[50].min(middle - lower);
    for x in &mut traced[..50] {
        *x = (*x).min(lower);
    }
    (p99, original - sum(&traced))
}

pub(super) fn minimum(key: &TimingKey, ns: u64, costs: &Value) -> Result<Value> {
    let [(a, b), (c, d)] = key;
    ensure!([a, b, c, d]
        .iter()
        .all(|v| v.len() == 100 && !v.contains(&0)));
    let samples = |x: &[u32], y: &[u32], scope: usize| {
        std::array::from_fn(|i| {
            let (p, q) = (u64::from(x[i]), u64::from(y[i]));
            [p, q, p + q][scope]
        })
    };
    let mut rows = json!({});
    let mut bounds = [0; 3];
    for (i, name) in ["publication", "batch", "combined"].into_iter().enumerate() {
        let (p99, both) = savings(samples(a, c, i), samples(b, d, i));
        ensure!(
            costs[name]["hz"] == 62_500_000 && costs[name]["within_cost_target"] == (both == 0)
        );
        bounds[i] = both;
        rows[name] = json!({"p99_ns":16*p99, "both_ns":16*both});
    }
    // Direct and batch intervals are disjoint. The combined constraint
    // covers those same intervals, so never add it to the other two.
    let lower = 16 * (bounds[0] + bounds[1]).max(bounds[2]);
    Ok(json!({"scopes":rows,"lower_ns":lower,"vcpu_wait_ns":ns,"insufficient":lower>ns}))
}

#[test]
fn strict_rank_savings() {
    let base = [19; 100];
    let mut v = [20; 100];
    // The median sum must drop from 40 to 39. With every rank tied,
    // the first fifty samples each need to lose one tick.
    assert_eq!(savings(base, v), (0, 50));
    v[99] = 100;
    assert_eq!(savings(base, v), (0, 50));
    // 22 ticks is exactly 110% of 20. The second outlier must lose a tick.
    v[98] = 22;
    assert_eq!(savings([20; 100], v), (1, 1));
    // Check the closed form against enumerating all feasible middle
    // pairs, including ties and interacting p99 / rate failures.
    for pivot in 1..=25 {
        for stride in 0..=15 {
            let mut samples = std::array::from_fn(|i| 1 + (i as u64 * stride + 7) % 39);
            let (tail, both) = savings([pivot; 100], samples);
            samples.sort_unstable();
            let p99 = (11 * pivot - 1) / 10;
            let mut best = u64::MAX;
            for lo in 1..=p99 {
                for hi in lo..=p99 {
                    if 19 * (lo + hi) >= 40 * pivot {
                        continue;
                    }
                    let mut cost = 0;
                    for (rank, x) in samples[..99].iter().enumerate() {
                        let cap = match rank {
                            0..=49 => lo,
                            50 => hi,
                            _ => p99,
                        };
                        cost += x.saturating_sub(cap);
                    }
                    best = best.min(cost);
                }
            }
            assert_eq!(best, both);
            assert!(tail <= both);
        }
    }
}

#[test]
#[ignore = "requires make qualification-trace-host-wait-replay"]
fn replay_host_wait() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for n in 1..=3 {
        for (mode, mask) in [("single", "8"), ("group", "8,10,12,14")] {
            let id = format!("{mode}-{n}");
            let raw = calls::read_boot_log(&dir.join("paired"), &id, 0)?;
            let ns = wait_ns(&raw, mask)?;
            ensure!(wait_ns(&raw, "0").is_err());
            for changed in [
                raw.replace("CPU 0/TCG", "qemu-system-aar"),
                raw.replace(PREFIX, ""),
                raw.replace(PREFIX, &format!("{PREFIX}bad ")),
                raw.replace("qemu-system-aar\n", "CPU 0/TCG\n"),
                raw.replace("QEMU pid=", "QEMU pid=1\n"),
            ] {
                ensure!(wait_ns(&changed, mask).is_err());
            }
            let mut repeat = raw.clone();
            repeat.push_str(
                raw.lines()
                    .find(|s| s.starts_with(PREFIX))
                    .context("no thread")?,
            );
            ensure!(wait_ns(&repeat, mask).is_err());
            let (serial, costs, key) = stock_diagnostic(&raw)?;
            let bounds = minimum(&key, ns, &costs)?;
            remember_capture(&mut seen, key, serial)?;
            println!("WAIT {id} {bounds}");
            println!("COST {id} {costs}");
        }
    }
    Ok(())
}

pub(super) fn stock_diagnostic(raw: &str) -> Result<(&str, Value, TimingKey)> {
    ensure!(trace_image::parse(raw)
        .context("missing trace images")?
        .matches_pilot(
            "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
            "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87"
        ));
    verified_diagnostic(raw)
}

pub(super) fn verified_diagnostic(raw: &str) -> Result<(&str, Value, TimingKey)> {
    let serial = framed_serial(raw)?;
    live_trace_schedule(serial)?;
    check_child_authority(serial, false)?;
    check_fixed_pressure(serial, true)?;
    crate::cmd_test::verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (costs, key) = tests::replay_diagnostic(raw, serial)?;
    campaign::classify(&key, &costs)?;
    Ok((serial, costs, key))
}

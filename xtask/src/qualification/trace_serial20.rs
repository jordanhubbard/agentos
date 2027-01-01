// SPDX-License-Identifier: BSD-2-Clause
//! Lab-only replay. Keep instrumented generations out of cost decisions.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    DEEP_GROUP_IMAGE, DEEP_GROUP_PHASES, SERIAL20_IMAGE, SERIAL20_PHASES, SERIAL20_RX,
};

// After trace_slices has verified every group, bound the time recoverable
// by reducing only long STATUS calls to one tick each. At least one long
// call reaches the peak. Every shorter call costs 1..threshold-1 ticks.
// Ignoring group placement can only widen the bounds.
fn credit(n: u64, sum: u64, peak: u64, slow: u64, threshold: u64) -> [u64; 2] {
    if slow == 0 {
        return [0, 0];
    }
    let short = n - slow;
    let lower = (peak + (slow - 1) * threshold).max(sum.saturating_sub(short * (threshold - 1)));
    let upper = (peak * slow).min(sum - short);
    [lower - slow, upper - slow]
}

#[test]
fn long_call_bounds_match_small_exhaustive_classes() {
    use std::collections::BTreeMap;
    let mut cases = BTreeMap::new();
    for bits in 0u32..4096 {
        let calls = [0, 3, 6, 9].map(|i| u64::from((bits >> i) & 7u32) + 1);
        let slow = calls.iter().filter(|&&x| x >= 4).count() as u64;
        let key = (
            calls.iter().sum::<u64>(),
            *calls.iter().max().unwrap(),
            slow,
        );
        let saved = calls
            .iter()
            .filter(|&&x| x >= 4)
            .map(|x| x - 1)
            .sum::<u64>();
        let range = cases.entry(key).or_insert([saved, saved]);
        range[0] = range[0].min(saved);
        range[1] = range[1].max(saved);
    }
    for ((sum, peak, slow), expected) in cases {
        assert_eq!(credit(4, sum, peak, slow, 4), expected);
    }
}

#[derive(Default, serde::Serialize)]
struct Clusters {
    // Number of batches with 0, 1, 2, 3, or >=4 long calls.
    histogram: [u32; 5],
    // Secondary diagnostic added after the first shorter-period boot.
    peak_15_to_25_ms: u32,
    allowed: u64,
    denied: u64,
    first: u64,
    second: u64,
    call_ticks: u64,
    peak: u64,
}

fn clusters(serial: &str, key: &TimingKey) -> Result<Value> {
    let mut stats = [Clusters::default(), Clusters::default()];
    let mut ranks = [Vec::new(), Vec::new()];
    let mut floors = [Vec::new(), Vec::new()];
    let mut rows = serial
        .lines()
        .filter_map(|line| line.strip_prefix("call-slices "));
    for i in 0..100 {
        for (arm, s) in stats.iter_mut().enumerate() {
            let [generation, mode, a, ap, al, d, dp, dl] =
                trace_slices::slice_fields::<8>(rows.next().context("STATUS spans")?)?
                    .map(u64::from);
            ensure!(generation as usize == i + 1 && mode as usize == arm);
            let long = al + dl;
            let ticks = if arm == 0 { key[1].0[i] } else { key[1].1[i] };
            ranks[arm].push((ticks, generation, long, a + d));
            s.histogram[long.min(4) as usize] += 1;
            s.peak_15_to_25_ms += u32::from((937_500..trace_slices::LONG).contains(&ap.max(dp)));
            s.allowed += al;
            s.denied += dl;
            s.peak = s.peak.max(long);
            s.call_ticks += a + d;
            if generation % 2 == mode {
                s.first += long;
            } else {
                s.second += long;
            }
            if arm == 1 {
                let a = credit(60, a, ap, al, trace_slices::LONG);
                let d = credit(4, d, dp, dl, trace_slices::LONG);
                for side in 0..2 {
                    let saved = u32::try_from(a[side] + d[side])?;
                    floors[side].push(
                        key[1].1[i]
                            .checked_sub(saved)
                            .context("credit exceeds batch")?,
                    );
                }
            }
        }
    }
    ensure!(rows.next().is_none());
    // Sort paired observations, never the call counts by themselves.
    // Resolve duration ties by generation and report the two central
    // observations individually as well as rank 99.
    let ranks = ranks.map(|mut rows| {
        rows.sort_unstable();
        [49, 50, 98].map(|i| {
            let (batch, generation, long, calls) = rows[i];
            json!({"batch_ticks":batch,"generation":generation,"long":long,"call_ticks":calls})
        })
    });
    let bounds = floors.map(|floor| {
        let (batch, combined) = post::batch_minima(key, &floor);
        batch.zip(combined).map(|(a, b)| a.max(b))
    });
    Ok(
        json!({"plain_ranks":ranks[0],"traced_ranks":ranks[1],"plain":stats[0],"traced":stats[1],"cap_lower_credit":bounds[0],"cap_upper_credit":bounds[1]}),
    )
}

#[test]
fn batch_positions_and_ranks_follow_generation() -> Result<()> {
    let mut raw = String::new();
    let mut key = [
        (vec![5; 100], vec![5; 100]),
        (vec![4000000; 100], vec![4000000; 100]),
    ];
    for g in 1..=100 {
        let ordinary = "60 1 0";
        let long = "1562559 1562500 1";
        let a = if g == 1 { long } else { ordinary };
        let b = if g == 2 || g == 3 { long } else { ordinary };
        raw.push_str(&format!(
            "call-slices {g} 0 {a} 4 1 0\ncall-slices {g} 1 {b} 4 1 0\n"
        ));
    }
    key[1].1[1] = 5000000;
    key[1].1[2] = 6000000;
    let v = clusters(&raw, &key)?;
    ensure!(v["traced"]["peak_15_to_25_ms"] == 0);
    let shorter = raw.replace("1562559 1562500 1", "937559 937500 0");
    let shifted = clusters(&shorter, &key)?;
    ensure!(shifted["traced"]["peak_15_to_25_ms"] == 2 && shifted["traced"]["histogram"][0] == 100);
    ensure!(v["plain"]["first"] == 0 && v["plain"]["second"] == 1);
    ensure!(v["traced"]["first"] == 1 && v["traced"]["second"] == 1);
    ensure!(v["traced"]["histogram"] == json!([98, 2, 0, 0, 0]));
    ensure!(v["traced_ranks"][2]["generation"] == 2 && v["traced_ranks"][2]["long"] == 1);
    ensure!(v["plain_ranks"][2]["generation"] == 99);
    ensure!(v["cap_lower_credit"] == 600001 && v["cap_upper_credit"] == 600001);
    Ok(())
}

fn phases(
    dir: &Path,
    prefix: &str,
    profile: &str,
    image: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    for n in 1..=3 {
        let name = format!("{prefix}-{n}");
        let raw = read_receipt(dir, &name, 0)?;
        ensure!(
            trace_image::parse(&raw)
                .context("slice identity")?
                .matches_pilot(SERIAL_LOADER, image),
            "wrong phase image for {name}"
        );
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let (split, _) = trace_slices::call_phases(serial)?;
        check_slice_report(&raw, &split)?;
        println!("STATUS_CLUSTERS {name} {}", clusters(serial, &key)?);
        remember_capture(seen, key, serial)?;
    }
    Ok(())
}

pub(super) const SERVICE: &str = "961f4408f81009d2e1fd5fdd123082aba66b83a64711b3ddcaa335fc8208fe08";

pub(super) const LAUNCHES: [&str; 11] = [
    "serial20-1",
    "serial20-2",
    "serial20-3",
    "deepgroup-1",
    "deepgroup-2",
    "deepgroup-3",
    "spans-1",
    "spans-2",
    "spans-3",
    "rx",
    "restored",
];

// A second image receipt was collected during each QEMU run, together
// with the serial service. Tie it to the same boot's post-run receipt.
fn services(dir: &Path) -> Result<()> {
    for name in LAUNCHES {
        let image = fs::read_to_string(dir.join(format!("{name}.sha256")))?;
        let service = fs::read_to_string(dir.join(format!("{name}.service")))?;
        ensure!(
            service == format!("{image}{SERVICE}  _build/qemu_virt_aarch64/serial_pd.elf\n"),
            "service mismatch for {name}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-serial20-replay"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    let old = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut seen = prior_writer_controls("deepgroup")?;
    let prior = old.join("trace-deep-group/paired");
    for name in ["stock-1", "stock-2", "stock-3", "restored"] {
        check_restored_capture(&prior, name, SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    }
    for n in 1..=3 {
        let raw = read_receipt(&prior, &format!("deepgroup-{n}"), 0)?;
        ensure!(trace_image::parse(&raw)
            .context("previous grouped image")?
            .matches_pilot(SERIAL_LOADER, DEEP_GROUP_IMAGE));
        let (_, key) = driver_measurements(&raw)?;
        remember_capture(&mut seen, key, framed_serial(&raw)?)?;
    }
    check_restored_capture(
        &old.join("trace-deep-phases/paired"),
        "restored",
        SERIAL_LOADER,
        SERIAL_STOCK,
        &mut seen,
    )?;
    services(&dir)?;
    ensure!(check_group_links(&root, "serial20")?);
    let [control, trial] = screen_captures(
        &root,
        [
            ("deepgroup", Some((SERIAL_LOADER, DEEP_GROUP_IMAGE))),
            ("serial20", Some((SERIAL_LOADER, SERIAL20_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    let raw = read_receipt(&dir, "serial20-1", 0)?;
    let serial = framed_serial(&raw)?;
    for bad in ["1000/25000", "2000/50000", "800/20001", "801/20000"] {
        let changed = serial.replace("800/20000", bad);
        ensure!(changed != serial && check_pilot_schedule(&changed, "serial20").is_err());
    }
    ensure!(check_pilot_schedule(serial, "deepgroup").is_err());
    replay_rx(&root, "serial20", SERIAL_LOADER, SERIAL20_RX)?;
    phases(
        &old.join("trace-deep-phases/paired"),
        "deepgroup",
        "deepgroup",
        DEEP_GROUP_PHASES,
        &mut seen,
    )?;
    phases(&dir, "spans", "serial20", SERIAL20_PHASES, &mut seen)?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "SERIAL20_SCREEN {}",
        json!({"deepgroup":control,"serial20":trial})
    );
    if std::env::var_os("SERIAL20_SCREEN").is_some() {
        ensure!(trial == 3, "serial20 passed {trial} of 3 full cost checks");
    }
    Ok(())
}

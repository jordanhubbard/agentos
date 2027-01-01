// SPDX-License-Identifier: BSD-2-Clause
//! Short-period serial service with sporadic replenishment on unblock.
use super::*;
use crate::cmd_test::qualification::trace_series::{SERIAL20_IMAGE, UNBLOCK_IMAGE};

// Secondary repeatability diagnostic. Compare every ordered pair of
// plain arms within a profile. No cross-boot comparison earns a pass.
pub(super) fn repeats(keys: &[TimingKey; 3]) -> Value {
    let mut rows = Vec::new();
    for (i, baseline) in keys.iter().enumerate() {
        for (j, other) in keys.iter().enumerate() {
            if i != j {
                let comparison = stock_comparison(baseline, other);
                rows.push(json!({"baseline":i+1,"other":j+1,"plain":comparison["plain"]}));
            }
        }
    }
    Value::Array(rows)
}

#[test]
fn repeat_uses_only_plain_and_keeps_both_directions() {
    let mut keys = std::array::from_fn(|_| {
        [
            (vec![100; 100], vec![200; 100]),
            (vec![100; 100], vec![200; 100]),
        ]
    });
    // Two different generations hit exactly 10% combined growth.
    keys[1][0].0[12] = 120;
    keys[1][1].0[21] = 120;
    keys[2][0].1.fill(999);
    let report = repeats(&keys);
    let rows = report.as_array().unwrap();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[0]["baseline"], 1);
    assert_eq!(rows[0]["other"], 2);
    assert_eq!(rows[0]["plain"]["combined"]["inside_limits"], false);
    assert_eq!(rows[0]["plain"]["direct"]["inside_limits"], true);
    assert_eq!(rows[2]["plain"]["combined"]["inside_limits"], true);
    assert_eq!(rows[1]["plain"]["direct"]["p99_latency_increase"], 0.0);
}

pub(super) const ORDER: [&str; 8] = [
    "unblock-1",
    "serial20-1",
    "serial20-2",
    "unblock-2",
    "unblock-3",
    "serial20-3",
    "rx",
    "restored",
];

pub(super) fn check_order(root: &Path, order: &[&str]) -> Result<()> {
    ensure!(fs::read_to_string(root.join("order"))?
        .lines()
        .eq(order.iter().copied()));
    let log = fs::read_to_string(root.join("launches"))?;
    check_launches(&log, order)
}

pub(super) fn check_launches(log: &str, order: &[&str]) -> Result<()> {
    let mut rows = log.lines();
    let mut previous = "";
    for &name in order {
        let (role, stamp) = rows
            .next()
            .and_then(|s| s.split_once(' '))
            .context("launch order")?;
        ensure!(role == name && stamp > previous && stamp.len() == 20 && stamp.ends_with('Z'));
        previous = stamp;
    }
    ensure!(rows.next().is_none());
    Ok(())
}

#[test]
fn serial_flag_is_role_specific() -> Result<()> {
    let old = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-serial20/paired");
    let raw = read_receipt(&old, "serial20-1", 0)?;
    let serial = framed_serial(&raw)?;
    ensure!(check_pilot_schedule(serial, "unblock").is_err());
    for flags in ["0/1/0", "1/0/0", "0/0/1", "1/1/0", "0/2/0"] {
        let changed = serial.replace("flags 0/0/0", &format!("flags {flags}"));
        ensure!(changed != serial);
        ensure!(check_pilot_schedule(&changed, "unblock").is_ok() == (flags == "0/1/0"));
        ensure!(check_pilot_schedule(&changed, "serial20").is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-unblock-replay"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    check_order(&root, &ORDER)?;
    ensure!(check_group_links(&root, "unblock")?);
    let mut seen = prior_controls(&[])?;
    let [control, trial] = screen_captures(
        &root,
        [
            ("serial20", Some((SERIAL_LOADER, SERIAL20_IMAGE))),
            ("unblock", Some((SERIAL_LOADER, UNBLOCK_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(
        &root,
        "unblock",
        SERIAL_LOADER,
        crate::cmd_test::qualification::trace_series::UNBLOCK_RX,
    )?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "UNBLOCK_SCREEN {}",
        json!({"serial20":control,"unblock":trial})
    );
    if std::env::var_os("UNBLOCK_SCREEN").is_some() {
        ensure!(trial == 3, "unblock passed {trial} of 3 full cost checks");
    }
    Ok(())
}

pub(super) fn prior_controls(extra: &[&str]) -> Result<BTreeSet<CaptureKey>> {
    let mut seen = prior_writer_controls("deepgroup")?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for suite in [
        "trace-deep-group",
        "trace-deep-phases",
        "trace-serial20",
        "trace-status-edges",
    ] {
        let old = base.join(suite).join("paired");
        check_restored_capture(&old, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    }
    for suite in std::iter::once("trace-serial20").chain(extra.iter().copied()) {
        let old = base.join(suite).join("paired");
        for n in 1..=3 {
            let raw = read_receipt(&old, &format!("serial20-{n}"), 0)?;
            ensure!(trace_image::parse(&raw)
                .context("old control")?
                .matches_pilot(SERIAL_LOADER, SERIAL20_IMAGE));
            let (_, key) = driver_measurements(&raw)?;
            remember_capture(&mut seen, key, framed_serial(&raw)?)?;
        }
    }
    if !extra.is_empty() {
        for suite in std::iter::once("trace-queue-edges").chain(extra.iter().copied()) {
            check_restored_capture(
                &base.join(suite).join("paired"),
                "restored",
                SERIAL_LOADER,
                SERIAL_STOCK,
                &mut seen,
            )?;
        }
    }
    Ok(seen)
}

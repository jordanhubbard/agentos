// SPDX-License-Identifier: BSD-2-Clause
//! QEMU-only FIFO space sampling at fixed 5 ms scheduling periods.
use super::*;
use crate::cmd_test::qualification::trace_series::{FIFO16_IMAGE, FIFO16_RX};

const SERVICE: &str = "cae6791fd1d4ae76ccb19a2bd380e770c21ed2d9adb99fd673c1041b029cb16b";
const RUNS: [&str; 8] = [
    "fifo16-1", "trio-1", "trio-2", "fifo16-2", "fifo16-3", "trio-3", "rx", "restored",
];

fn builds(root: &Path) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &RUNS)?;
    for name in RUNS {
        let (image, parts) = match name {
            "rx" => (FIFO16_RX, (RX_PARTS.0, RX_PARTS.1, SERVICE)),
            "restored" => (STOCK, ORIGINAL),
            _ if name.starts_with("fifo16-") => (FIFO16_IMAGE, (TIMED.0, TIMED.1, SERVICE)),
            _ => (TRIO_IMAGE, TIMED),
        };
        check_build(&root.join("paired"), name, image, Some(parts))?;
    }
    Ok(())
}

fn prior_trio() -> Result<BTreeSet<CaptureKey>> {
    let mut seen = period::previous()?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-trio");
    inputs(&root)?;
    for name in &ORDER[..6] {
        let log = read_receipt(&root.join("paired"), name, 0)?;
        remember_capture(
            &mut seen,
            driver_measurements(&log)?.1,
            framed_serial(&log)?,
        )?;
    }
    check_restored_capture(&root.join("paired"), "restored", LOADER, STOCK, &mut seen)?;
    Ok(seen)
}

// Optimistic diagnostic only. Keep direct times, pairing and plain samples
// fixed and rerank after subtracting at most one period per traced batch.
fn one_period(key: &TimingKey) -> (Option<u32>, Option<u32>) {
    let floor: Vec<_> = key[1]
        .1
        .iter()
        .map(|t| t.saturating_sub(312_500).max(1))
        .collect();
    post::batch_minima(key, &floor)
}

#[test]
#[ignore = "requires the complete FIFO16 rotation"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    builds(&root)?;
    let mut seen = prior_trio()?;
    let [control, candidate] = screen_captures(
        &root,
        [
            ("trio", Some((LOADER, TRIO_IMAGE))),
            ("fifo16", Some((LOADER, FIFO16_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "fifo16", LOADER, FIFO16_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &RUNS[..6] {
        let log = read_receipt(&root.join("paired"), name, 0)?;
        let drains = crate::cmd_test::drain_ticks(framed_serial(&log)?, true)?;
        ensure!(drains.len() == 100);
        let (_, key) = driver_measurements(&log)?;
        let (batch, combined) = one_period(&key);
        println!(
            "FIFO16_BOUND {name} {}",
            json!({"deadline":headroom(&drains)?,"batch":batch,"combined":combined})
        );
    }
    println!(
        "FIFO16_SCREEN {}",
        json!({"trio":control,"fifo16":candidate})
    );
    if std::env::var_os("FIFO16_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "fifo16 passed {candidate}/3 full cost checks"
        );
    }
    Ok(())
}

#[test]
fn single_period_preserves_direct_tail() {
    let mut key = [
        (vec![1_000_000; 100], vec![1_000_000; 100]),
        (vec![1_000_000; 100], vec![1_000_000; 100]),
    ];
    assert_eq!(one_period(&key), (Some(0), Some(0)));
    key[1].1[..2].fill(1_412_499);
    assert_eq!(one_period(&key), (Some(312_500), Some(212_500)));
    key[1].1[..2].fill(1_412_500);
    assert_eq!(one_period(&key), (None, Some(212_501)));
    key[0].1[..2].fill(1_100_000);
    assert_eq!(one_period(&key), (None, None));
}

#[test]
fn same_schedule_does_not_make_serial_images_interchangeable() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-fifo16");
    builds(&root)?;
    let paired = root.join("paired");
    for (name, wrong) in [("trio-1", FIFO16_IMAGE), ("fifo16-1", TRIO_IMAGE)] {
        let log = read_receipt(&paired, name, 0)?;
        let serial = framed_serial(&log)?;
        check_pilot_schedule(serial, "fifo16")?;
        ensure!(check_pilot_schedule(serial, "five").is_err());
        ensure!(!trace_image::parse(&log)
            .context("launch")?
            .matches_pilot(LOADER, wrong));
    }
    ensure!(check_build(&paired, "fifo16-1", FIFO16_IMAGE, Some(TIMED)).is_err());
    let mut seen = prior_trio()?;
    let previous = root.join("../trace-trio/paired");
    let log = read_receipt(&previous, "trio-1", 0)?;
    ensure!(remember_capture(
        &mut seen,
        driver_measurements(&log)?.1,
        framed_serial(&log)?
    )
    .is_err());
    Ok(())
}

#[path = "trace_batch_register.rs"]
mod batch_register;
#[path = "trace_serial_half.rs"]
mod half;
#[path = "trace_requester_half.rs"]
mod requester_half;

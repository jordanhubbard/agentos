// SPDX-License-Identifier: BSD-2-Clause
//! Halve the serial period and budget only, with both user arms unchanged.
use super::*;
use crate::cmd_test::qualification::trace_series::{HALF_IMAGE, HALF_RX};

pub(super) const ORDERED: [&str; 8] = [
    "half-1", "five-1", "five-2", "half-2", "half-3", "five-3", "rx", "restored",
];

// The same generation contributes all three intervals. The plain direct
// intervenes on odd generations, the plain batch on even generations.
pub(super) fn peaks(key: &TimingKey, drains: &[u32]) -> Result<Value> {
    ensure!(drains.len() == 100 && key.iter().all(|(a, b)| a.len() == 100 && b.len() == 100));
    let mut peak = [0; 2];
    let mut rows = [Value::Null, Value::Null];
    for (i, &elapsed) in drains.iter().enumerate() {
        let parity = i % 2;
        let direct = key[0].1[i];
        let control = key[parity].0[i];
        let batch = key[1].1[i];
        let transition = elapsed
            .checked_sub(direct)
            .and_then(|n| n.checked_sub(control))
            .and_then(|n| n.checked_sub(batch))
            .context("deadline components exceed interval")?;
        if elapsed > peak[parity] {
            peak[parity] = elapsed;
            rows[parity] = json!({"generation":i+1,"elapsed":elapsed,"traced_direct":direct,
                "plain":control,"traced_batch":batch,"transition":transition});
        }
    }
    Ok(json!({"odd":rows[0],"even":rows[1]}))
}

#[test]
fn peak_is_one_generation() {
    let key = [(vec![3; 100], vec![5; 100]), (vec![7; 100], vec![11; 100])];
    let mut drains = vec![23; 100];
    drains[45] = 30;
    let report = peaks(&key, &drains).unwrap();
    assert_eq!(report["odd"]["transition"], 4);
    assert_eq!(report["even"]["generation"], 46);
    assert_eq!(report["even"]["transition"], 7);
    drains[1] = 22;
    assert!(peaks(&key, &drains).is_err());
}

#[test]
#[ignore = "requires complete paired half-period series and RX and restoration"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let paired = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &ORDERED)?;
    for run in ORDERED {
        let (pin, parts) = match run {
            "rx" => (HALF_RX, RX_PARTS),
            "restored" => (STOCK, ORIGINAL),
            _ if run.starts_with("five-") => (TRIO_CONTROL, TIMED),
            _ => (HALF_IMAGE, TIMED),
        };
        check_build(&paired, run, pin, Some(parts))?;
    }
    let mut seen = prior_trio()?;
    let prior =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-fifo16");
    builds(&prior)?;
    for run in &RUNS[..6] {
        let raw = read_receipt(&prior.join("paired"), run, 0)?;
        remember_capture(
            &mut seen,
            driver_measurements(&raw)?.1,
            framed_serial(&raw)?,
        )?;
    }
    check_restored_capture(&prior.join("paired"), "restored", LOADER, STOCK, &mut seen)?;
    let [five, half] = screen_captures(
        &root,
        [
            ("five", Some((LOADER, TRIO_CONTROL))),
            ("half", Some((LOADER, HALF_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "half", LOADER, HALF_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &ORDERED[..6] {
        let raw = read_receipt(&paired, name, 0)?;
        let serial = framed_serial(&raw)?;
        let drains = crate::cmd_test::drain_ticks(serial, true)?;
        let key = driver_measurements(&raw)?.1;
        println!("SERIAL_PEAK {name} {}", peaks(&key, &drains)?);
    }
    println!("HALF_SCREEN {}", json!({"five":five,"half":half}));
    if std::env::var_os("HALF_SCREEN").is_some() {
        ensure!(half == 3, "half passed {half}/3 full cost checks");
    }
    Ok(())
}

#[test]
fn only_serial_interval_changes() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-serial-half/paired");
    let raw = read_receipt(&dir, "half-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_build(&dir, "half-1", HALF_IMAGE, Some(TIMED))?;
    check_pilot_schedule(serial, "half")?;
    ensure!(check_pilot_schedule(serial, "five").is_err());
    ensure!(check_build(&dir, "half-1", TRIO_CONTROL, Some(TIMED)).is_err());
    for bad in [
        "100/2500 200/5000",
        "200/5000 100/5000",
        "200/5000 200/2500",
    ] {
        let changed = serial.replace("200/5000 100/2500", bad);
        ensure!(changed != serial && check_pilot_schedule(&changed, "half").is_err());
    }
    let changed = serial.replace("56/56/56", "56/55/56");
    ensure!(changed != serial && check_pilot_schedule(&changed, "half").is_err());
    Ok(())
}

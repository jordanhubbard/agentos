// SPDX-License-Identifier: BSD-2-Clause
//! Hold the requester, service and collector ELFs fixed across both periods.
use super::*;
use crate::cmd_test::qualification::trace_series::{FIVE_CONTROL, FIVE_IMAGE, FIVE_RX};

// This clean launch clone has its own path in DWARF and the packed image.
// Never substitute its hashes for the prior frame-period campaign's pins.
const LOADER: &str = "a2f1d2529d89805437d736e66009475d8256dc8fcfd629729f4214eb0d30fe3a";
const STOCK: &str = "1b80f1eec48176992d86195b8b70023c80e56825605ee527ad6176a302525816";
const UNTREATED: (&str, &str, &str) = (
    "0ab5d85bf2df90bf5bdc275dad478269332f29f65a6042127340b6c999432183",
    "9c3f1fa6b11620fe9ca387a27be30a4919acfed9ccb73bf6addc3584de04e3a5",
    "ca11e046b4ccb21327be6ef023a1e12d577cc372e966c74cb1fcc79f19f5ad85",
);
const TIMED: (&str, &str, &str) = (
    "ae410466fb5b8d2f1177603c00ed0ab9ed316d4943dbf24a34f0589cfcb51d6b",
    "13f889a43484a83631e2a74ef99a228d6d239816b0a2e7bee95d3ff9e0ef5981",
    "c0240d3e63a6a575d462ada5e6d66e05d0c5b02ada1125ddb369a56e81e8b887",
);
const RUNS: [&str; 8] = [
    "five-1",
    "framegroup-1",
    "framegroup-2",
    "five-2",
    "five-3",
    "framegroup-3",
    "rx",
    "restored",
];

fn builds(root: &Path) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &RUNS)?;
    let dir = root.join("paired");
    for name in RUNS {
        let (image, parts) = match name.split('-').next() {
            Some("five") => (FIVE_IMAGE, Some(TIMED)),
            Some("framegroup") => (FIVE_CONTROL, Some(TIMED)),
            Some("rx") => (FIVE_RX, None),
            Some("restored") => (STOCK, Some(UNTREATED)),
            _ => anyhow::bail!("unexpected launch {name}"),
        };
        check_build(&dir, name, image, parts)?;
    }
    Ok(())
}

// Report the same absolute 2.5 and 25 ms thresholds for both schedules.
// A call can span several periods. This does not count replenishments.
fn delays(ticks: &[u32]) -> [usize; 2] {
    [156_250, 1_562_500].map(|limit| ticks.iter().filter(|&&v| v >= limit).count())
}

#[test]
#[ignore = "requires the complete frame-five rotation"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    builds(&root)?;
    let mut seen = period::previous()?;
    let [base, candidate] = screen_captures(
        &root,
        [
            ("framegroup", Some((LOADER, FIVE_CONTROL))),
            ("five", Some((LOADER, FIVE_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "five", LOADER, FIVE_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &RUNS[..6] {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        let ipc = crate::cmd_test::timing_rows(framed_serial(&raw)?, "peer-ipc ")?;
        ensure!(ipc.0.len() == 100 && ipc.1.len() == 100);
        println!(
            "DIRECT_DELAYS {name} {}",
            json!({"plain":delays(&ipc.0),"traced":delays(&ipc.1)})
        );
    }
    println!(
        "FRAME_FIVE_SCREEN {}",
        json!({"framegroup":base,"five":candidate})
    );
    if std::env::var_os("FRAME_FIVE_SCREEN").is_some() {
        ensure!(candidate == 3, "five passed {candidate}/3 full cost checks");
    }
    Ok(())
}

#[test]
fn fixed_period_and_boundaries() -> Result<()> {
    assert_eq!(delays(&[156_249, 156_250, 1_562_499, 1_562_500]), [3, 1]);
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-frame-five");
    builds(&root)?;
    for (name, other) in [("five", "framegroup"), ("framegroup", "five")] {
        let raw = read_receipt(&root.join("paired"), &format!("{name}-1"), 0)?;
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, name)?;
        ensure!(check_pilot_schedule(serial, other).is_err());
        let bad = serial.replace("56/56/56", "56/55/56");
        ensure!(bad != serial && check_pilot_schedule(&bad, name).is_err());
        if name == "five" {
            for bad in [
                "200/5000 2000/50000",
                "2000/50000 200/5000",
                "201/5000 200/5000",
            ] {
                let changed = serial.replace("200/5000 200/5000", bad);
                ensure!(changed != serial && check_pilot_schedule(&changed, name).is_err());
            }
        }
    }
    Ok(())
}

use crate::cmd_test::qualification::trace_series::{FRAME_MID_IMAGE, FRAME_MID_RX};
const MID_RUNS: [&str; 8] = [
    "mid-1",
    "framegroup-1",
    "framegroup-2",
    "mid-2",
    "mid-3",
    "framegroup-3",
    "rx",
    "restored",
];

fn mid_builds(root: &Path) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &MID_RUNS)?;
    let rx = (
        "7ce57c63435ba41b6cd3d40931dbcb13114781dfbd8189c4b840782ca45035e4",
        TIMED.1,
        TIMED.2,
    );
    for name in MID_RUNS {
        let (image, parts) = match name {
            "rx" => (FRAME_MID_RX, rx),
            "restored" => (STOCK, UNTREATED),
            _ if name.starts_with("mid-") => (FRAME_MID_IMAGE, TIMED),
            _ => (FIVE_CONTROL, TIMED),
        };
        check_build(&root.join("paired"), name, image, Some(parts))?;
    }
    Ok(())
}

// Index by two bits: traced reaches threshold (1), plain reaches it (2).
fn crossings(plain: &[u32], traced: &[u32], limit: u32) -> Result<[usize; 4]> {
    ensure!(plain.len() == traced.len());
    let mut counts = [0; 4];
    for (&p, &t) in plain.iter().zip(traced) {
        counts[2 * usize::from(p >= limit) + usize::from(t >= limit)] += 1;
    }
    Ok(counts)
}

#[test]
#[ignore = "requires frame-mid rotation"]
fn mid_rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    mid_builds(&root)?;
    let mut seen = period::previous()?;
    let prior =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-frame-five");
    builds(&prior)?;
    for name in &RUNS[..6] {
        let raw = read_receipt(&prior.join("paired"), name, 0)?;
        remember_capture(
            &mut seen,
            driver_measurements(&raw)?.1,
            framed_serial(&raw)?,
        )?;
    }
    check_restored_capture(&prior.join("paired"), "restored", LOADER, STOCK, &mut seen)?;
    let [control, candidate] = screen_captures(
        &root,
        [
            ("framegroup", Some((LOADER, FIVE_CONTROL))),
            ("frame25", Some((LOADER, FRAME_MID_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "frame25", LOADER, FRAME_MID_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &MID_RUNS[..6] {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        let (plain, traced) = crate::cmd_test::timing_rows(framed_serial(&raw)?, "peer-ipc ")?;
        ensure!(plain.len() == 100);
        println!(
            "IPC_PAIRS {name} {}",
            json!({"ms25":crossings(&plain,&traced,1_562_500)?,"ms50":crossings(&plain,&traced,3_125_000)?})
        );
    }
    println!(
        "FRAME_MID_SCREEN {}",
        json!({"framegroup":control,"frame25":candidate})
    );
    if std::env::var_os("FRAME_MID_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "25 ms passed {candidate}/3 full cost checks"
        );
    }
    Ok(())
}

#[test]
fn midpoint_endpoint_and_pair_checks() -> Result<()> {
    assert_eq!(crossings(&[1, 1, 2, 2], &[1, 2, 1, 2], 2)?, [1; 4]);
    ensure!(crossings(&[1], &[], 1).is_err());
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-frame-mid");
    mid_builds(&root)?;
    let raw = read_receipt(&root.join("paired"), "mid-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "frame25")?;
    for profile in ["mid", "five", "framegroup", "stock"] {
        ensure!(check_pilot_schedule(serial, profile).is_err());
    }
    for (from, to) in [
        ("1000/25000", "200/5000"),
        ("1000/25000", "2000/25000"),
        ("56/56/56", "56/55/56"),
    ] {
        let bad = serial.replacen(from, to, 1);
        ensure!(bad != serial && check_pilot_schedule(&bad, "frame25").is_err());
    }
    Ok(())
}

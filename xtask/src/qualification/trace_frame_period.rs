// SPDX-License-Identifier: BSD-2-Clause
//! Change one replenishment period and proportional burst at a time.
//! Keep the register STATUS and grouped collector binaries identical.
use super::*;
use crate::cmd_test::qualification::trace_series::{FRAME_DEEP, FRAME_SERIAL20, FRAME_SERIAL20_RX};

const RUNS: [&str; 11] = [
    "serial20-1",
    "framegroup-1",
    "deepgroup-1",
    "framegroup-2",
    "deepgroup-2",
    "serial20-2",
    "deepgroup-3",
    "serial20-3",
    "framegroup-3",
    "rx",
    "restored",
];

fn check_inputs(root: &Path) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &RUNS)?;
    let dir = root.join("paired");
    for name in RUNS {
        let timed = Some((FRAME_REQUESTER, GROUP_DRAIN, FRAME_SERVICE));
        let (image, parts) = match name.split('-').next() {
            Some("framegroup") => (FRAME_GROUP, timed),
            Some("deepgroup") => (FRAME_DEEP, timed),
            Some("serial20") => (FRAME_SERIAL20, timed),
            Some("rx") => (FRAME_SERIAL20_RX, None),
            Some("restored") => (SERIAL_STOCK, Some((REQUESTER, STOCK_DRAIN, STOCK_SERVICE))),
            _ => anyhow::bail!("unknown launch {name}"),
        };
        check_build(&dir, name, image, parts)?;
    }
    Ok(())
}

pub(super) fn previous() -> Result<BTreeSet<CaptureKey>> {
    let mut seen = prior()?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-frame-group/paired");
    for n in 1..=3 {
        check_restored_capture(
            &dir,
            &format!("framegroup-{n}"),
            SERIAL_LOADER,
            FRAME_GROUP,
            &mut seen,
        )?;
    }
    check_restored_capture(&dir, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    Ok(seen)
}

#[test]
#[ignore = "requires the complete frame-period rotation"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    check_inputs(&root)?;
    let mut seen = previous()?;
    let [base, deep, candidate] = screen_captures(
        &root,
        [
            ("framegroup", Some((SERIAL_LOADER, FRAME_GROUP))),
            ("deepgroup", Some((SERIAL_LOADER, FRAME_DEEP))),
            ("serial20", Some((SERIAL_LOADER, FRAME_SERIAL20))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "serial20", SERIAL_LOADER, FRAME_SERIAL20_RX)?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "FRAME_PERIOD_SCREEN {}",
        json!({"framegroup":base,"deepgroup":deep,"serial20":candidate})
    );
    if std::env::var_os("FRAME_PERIOD_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "serial20 passed {candidate}/3 full cost checks"
        );
    }
    Ok(())
}

#[test]
fn reject_other_endpoint_schedule() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-frame-period");
    check_inputs(&root)?;
    for profile in ["framegroup", "deepgroup", "serial20"] {
        let raw = read_receipt(&root.join("paired"), &format!("{profile}-1"), 0)?;
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        for other in ["framegroup", "deepgroup", "serial20"] {
            if profile != other {
                ensure!(check_pilot_schedule(serial, other).is_err());
            }
        }
        let bad = serial.replace("56/56/56", "56/55/56");
        ensure!(serial != bad && check_pilot_schedule(&bad, profile).is_err());
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Isolate the collector budget/period change at fixed 5 ms endpoints.
use super::*;
#[path = "trace_fifo16.rs"]
mod fifo16;
use crate::cmd_test::qualification::trace_series::{TRIO_CONTROL, TRIO_IMAGE, TRIO_RX};
const LOADER: &str = "e36e23e0ee0433b1171ee0ce4c79cfce7f810772fa73def1b4586634a4afda4c";
const STOCK: &str = "8ccdb7606a125b53a055045d1a4a3ccd185125ee25769f32e4855e938a91b477";
const TIMED: (&str, &str, &str) = (
    "38b5f03cf50d22a9c2e385554ec0770ba39ff68c20893ffb02ee936ef83d7a62",
    "c9e1f482bb9419affc03749fd83062771adb9051052c46e9492fca29d789ed54",
    "5256cf729876c4944d5e4c7ebfa5efd5544c2197a65b67f9f1ec32eeb3b8252f",
);
const ORIGINAL: (&str, &str, &str) = (
    "c983cb8de0209d039909a2290e7d956132b42f891be11f568aa1824c206a82e0",
    "bcce0f0c376e557bbc48d9cafa9d66d00923c90fa5933038c8b7c6a132bb8eb3",
    "6529beac7a3e89d2d4e2787b6c71962e1f4a4f490299fbff8ce83ed35e43fbd9",
);
const RX_PARTS: (&str, &str, &str) = (
    "f3c004365c2897678f8f879f143a9d9211b2c0377c38f56f96e0cf0df0c46fbe",
    "c9e1f482bb9419affc03749fd83062771adb9051052c46e9492fca29d789ed54",
    "5256cf729876c4944d5e4c7ebfa5efd5544c2197a65b67f9f1ec32eeb3b8252f",
);

const ORDER: [&str; 8] = [
    "trio-1", "five-1", "five-2", "trio-2", "trio-3", "five-3", "rx", "restored",
];

fn inputs(root: &Path) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &ORDER)?;
    for name in ORDER {
        let (pin, parts) = match name {
            "rx" => (TRIO_RX, RX_PARTS),
            "restored" => (STOCK, ORIGINAL),
            _ if name.starts_with("trio-") => (TRIO_IMAGE, TIMED),
            _ => (TRIO_CONTROL, TIMED),
        };
        check_build(&root.join("paired"), name, pin, Some(parts))?;
    }
    Ok(())
}

#[test]
#[ignore = "requires trio rotation"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    inputs(&root)?;
    let mut seen = period::previous()?;
    let [five, trio] = screen_captures(
        &root,
        [
            ("five", Some((LOADER, TRIO_CONTROL))),
            ("trio", Some((LOADER, TRIO_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "trio", LOADER, TRIO_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &ORDER[..6] {
        let log = read_receipt(&root.join("paired"), name, 0)?;
        let serial = framed_serial(&log)?;
        let drains = crate::cmd_test::drain_ticks(serial, true)?;
        ensure!(drains.len() == 100);
        println!("TRIO_DEADLINE {name} {}", headroom(&drains)?);
    }
    println!("TRIO_SCREEN {}", json!({"five":five,"trio":trio}));
    if std::env::var_os("TRIO_SCREEN").is_some() {
        ensure!(trio == 3, "trio passed {trio}/3 full cost checks");
    }
    Ok(())
}

// Include intervening control work. Do not subtract it or interpret this
// as collector CPU time. Order alternates with one-based generation.
fn headroom(drains: &[u32]) -> Result<Value> {
    let mut near = [0usize; 2];
    let mut peak = [0u32; 2];
    for (i, &elapsed) in drains.iter().enumerate() {
        ensure!((1..62_500_000).contains(&elapsed));
        near[i % 2] += usize::from(elapsed >= 31_250_000);
        peak[i % 2] = peak[i % 2].max(elapsed);
    }
    Ok(json!({"at_least_half_second_odd_even":near,"peak_ticks_odd_even":peak}))
}

#[test]
fn retain_intervening_work() -> Result<()> {
    let row = headroom(&[31_249_999, 31_250_000, 1, 62_499_999])?;
    ensure!(row["at_least_half_second_odd_even"] == json!([0, 2]));
    ensure!(row["peak_ticks_odd_even"] == json!([31_249_999, 62_499_999]));
    ensure!(headroom(&[0]).is_err() && headroom(&[62_500_000]).is_err());
    Ok(())
}

#[test]
fn collector_schedule_is_bound() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-trio");
    inputs(&root)?;
    for (name, wrong) in [("trio", "five"), ("five", "trio")] {
        let log = read_receipt(&root.join("paired"), &format!("{name}-1"), 0)?;
        let serial = framed_serial(&log)?;
        check_pilot_schedule(serial, name)?;
        ensure!(check_pilot_schedule(serial, wrong).is_err());
        for (old, new) in [
            ("56/56/56", "56/56/55"),
            ("flags 0/0/0", "flags 0/0/1"),
            ("150/225/235", "150/225/234"),
        ] {
            let bad = serial.replace(old, new);
            ensure!(bad != serial && check_pilot_schedule(&bad, name).is_err());
        }
    }
    Ok(())
}

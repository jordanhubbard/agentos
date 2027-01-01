// SPDX-License-Identifier: BSD-2-Clause
//! Replay the split wake experiment separately from one-signal qualification.
use super::super::super as launcher;
use super::*;
use std::io::Read;

use launcher::trace_wake::{counts as early_counts, FINAL};

fn read(name: &str) -> Result<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec25/trace-early")
        .join(format!("{name}.log.gz"));
    let mut log = String::new();
    flate2::read::GzDecoder::new(File::open(path)?)
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut log)?;
    Ok(log)
}

#[test]
fn ordered_early_wakes() -> Result<()> {
    let mut seen = BTreeSet::new();
    for name in ["a1", "b1", "b2", "a2", "a3", "b3"] {
        let log = read(name)?;
        let serial = verified_serial(&log)?;
        launcher::verify_status_receipt(serial)?;
        launcher::live_trace_schedule(serial)?;
        launcher::check_child_authority(serial, false)?;
        let (row, key) = if name.starts_with('b') {
            ensure!(measurements(&log, Profile::Paired).is_err());
            let (signals, consumed) = early_counts(serial)?;
            ensure!(consumed > 0);
            launcher::check_pressure_marker(serial, true, FINAL)?;
            println!("{name} early={signals} consumed={consumed}");
            let row = json!({"publication":launcher::live_peer_costs(serial,true)?,
                "batch":launcher::batch_costs(serial)?,
                "combined":launcher::notification_costs(serial,true,false,true)?.unwrap()});
            (
                row,
                [
                    launcher::timing_rows(serial, "peer-ticks ")?,
                    launcher::timing_rows(serial, "batch-ticks ")?,
                ],
            )
        } else {
            launcher::check_fixed_pressure(serial, true)?;
            measurements(&log, Profile::Paired)?
        };
        ensure!(
            seen.insert(key) && summaries_match(&log, &row),
            "invalid boot {name}"
        );
    }
    Ok(())
}

#[test]
fn reject_early_wake_miscounts() -> Result<()> {
    let log = read("b1")?;
    let serial = verified_serial(&log)?;
    let wake = "early-wake 2 49 6273472 6291769 7035648";
    ensure!(serial.contains(wake));
    early_counts(serial)?;
    for extra in [
        format!(" {wake}"),
        wake.replace(' ', "\t"),
        "early-wake".to_owned(),
        " [child-spawn-parent] lab early notification v2".to_owned(),
    ] {
        assert!(
            early_counts(&format!("{serial}\n{extra}\n")).is_err(),
            "{extra:?}"
        );
    }
    assert!(early_counts(&serial.replace(wake, &wake.replace("2 49", "02 49"))).is_err());
    for wrong in [
        "2 49 6273472 6291769",
        "1 49 6273472 6291769 7035648",
        "2 48 6273472 6291769 7035648",
        "2 49 6249999 6291769 7035648",
        "2 49 6273472 6273471 7035648",
        "2 49 6273472 6291769 6291768",
        "2 49 6273472 6291769 62500000",
        "2 0 6273472 0 0",
    ] {
        assert!(early_counts(&serial.replace(wake, &format!("early-wake {wrong}"))).is_err());
    }
    let control = read("a1")?;
    let baseline = verified_serial(&control)?;
    let marker = launcher::PAIR_SIGNALS;
    let first = baseline
        .lines()
        .find(|l| l.starts_with("peer-ticks "))
        .unwrap();
    let second = baseline
        .lines()
        .find(|l| l.starts_with("batch-ticks "))
        .unwrap();
    let pair = format!("{first}\n{second}");
    ensure!(baseline.contains(&pair));
    for bad in [
        baseline.replace(marker, &format!("{FINAL}\n{marker}")),
        baseline.replace(marker, &format!("{wake}\n{marker}")),
        baseline.replace(&pair, &format!("{second}\n{first}")),
    ] {
        assert!(launcher::paired_costs(&bad, true).is_err());
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Replay an interrupted rotation without converting the cutoff to a sample.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    drain_diagnostic, drain_failure, failure_serial, DRAIN_FAILURE, REQUESTER_HALF_IMAGE,
};

const STOPPED: [&str; 5] = ["rqhalf-1", "five-1", "five-2", "rqhalf-2", "rqhalf-3"];

#[test]
#[ignore = "requires the pinned requester trial and independent stock restoration"]
fn stopped() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &STOPPED)?;
    let mut seen = prior_trio()?;
    for (suite, order) in [("fifo16", &RUNS[..6]), ("serial-half", &half::ORDERED[..6])] {
        let prior = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../docs/qualification/jan01/trace-{suite}/paired"));
        for name in order {
            let raw = read_receipt(&prior, name, 0)?;
            remember_capture(
                &mut seen,
                driver_measurements(&raw)?.1,
                framed_serial(&raw)?,
            )?;
        }
        check_restored_capture(&prior, "restored", LOADER, STOCK, &mut seen)?;
    }
    for name in STOPPED {
        let (profile, image) = if name.starts_with("five-") {
            ("five", TRIO_CONTROL)
        } else {
            ("rqhalf", REQUESTER_HALF_IMAGE)
        };
        check_build(&dir, name, image, Some(TIMED))?;
        let failed = name == "rqhalf-3";
        let raw = read_receipt(&dir, name, if failed { 2 } else { 0 })?;
        ensure!(trace_image::parse(&raw)
            .context("pilot image")?
            .matches_pilot(LOADER, image));
        if failed {
            let (_, _, Some(cutoff)) = drain_failure(&raw).context("expiry")? else {
                anyhow::bail!("no counters")
            };
            ensure!(cutoff["generation"] == 44 && cutoff["finished"] == 63_944_364);
            let report = drain_diagnostic(
                failure_serial(&raw, DRAIN_FAILURE).context("serial")?,
                DRAIN_FAILURE,
            )
            .context("diagnostic")?;
            ensure!(
                report["first_expired_boundary"] == "before_signal"
                    && report["overrun"] == 1_444_364
            );
            ensure!(drain_failure(
                &raw.replace("peer-cutoff 44 22854885", "peer-cutoff 44 22854884")
            )
            .is_none());
            println!("REQUESTER_EXPIRY {report}");
            continue;
        }
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        ensure!(!serial.contains("release-edge"));
        let (row, key) = driver_measurements(&raw)?;
        let drains = crate::cmd_test::drain_ticks(serial, true)?;
        println!("PILOT {name} {row}");
        println!("CONCENTRATION {name} {}", concentration(&key)?);
        println!("SERIAL_PEAK {name} {}", half::peaks(&key, &drains)?);
        remember_capture(&mut seen, key, serial)?;
    }
    check_build(&dir, "restored", STOCK, Some(ORIGINAL))?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    ensure!(
        std::env::var_os("RQHALF_SCREEN").is_none(),
        "rqhalf-3 exceeded the drain deadline, incomplete series"
    );
    Ok(())
}
// Rank complete same-generation samples, never the two components
// separately. This is elapsed time in the measured arms, not CPU use.
fn concentration(key: &TimingKey) -> Result<Value> {
    ensure!(key.iter().all(|(p, t)| p.len() == 100 && t.len() == 100));
    let arm = |direct: &[u32], batch: &[u32]| {
        let mut rows: Vec<_> = direct
            .iter()
            .zip(batch)
            .enumerate()
            .map(|(i, (&d, &b))| (u64::from(d) + u64::from(b), i + 1, u64::from(d)))
            .collect();
        rows.sort_unstable();
        let top = &rows[90..];
        json!({
            "ticks":rows.iter().map(|r|r.0).sum::<u64>(),
            "top_ten_ticks":top.iter().map(|r|r.0).sum::<u64>(),
            "top_ten_direct":top.iter().map(|r|r.2).sum::<u64>(),
            "generations":top.iter().map(|r|r.1).collect::<Vec<_>>()
        })
    };
    Ok(json!({"plain":arm(&key[0].0,&key[1].0),"traced":arm(&key[0].1,&key[1].1)}))
}

#[test]
fn concentration_orders_sums_and_keeps_ties() -> Result<()> {
    let mut key = [(vec![1; 100], vec![10; 100]), (vec![2; 100], vec![20; 100])];
    key[0].0[0] = u32::MAX;
    key[1].0[1] = u32::MAX;
    let r = concentration(&key)?;
    ensure!(r["plain"]["generations"] == json!([93, 94, 95, 96, 97, 98, 99, 100, 2, 1]));
    ensure!(r["plain"]["top_ten_ticks"] == 2 * u64::from(u32::MAX) + 27);
    ensure!(r["plain"]["ticks"] == 2 * u64::from(u32::MAX) + 297);
    ensure!(r["traced"]["top_ten_direct"] == 100 && r["traced"]["ticks"] == 3000);
    key[1].1.pop();
    ensure!(concentration(&key).is_err());
    Ok(())
}

#[test]
fn only_requester_interval_changes() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-requester-half/paired");
    let raw = read_receipt(&dir, "rqhalf-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_build(&dir, "rqhalf-1", REQUESTER_HALF_IMAGE, Some(TIMED))?;
    check_pilot_schedule(serial, "rqhalf")?;
    for profile in ["five", "half", "trio"] {
        ensure!(check_pilot_schedule(serial, profile).is_err());
    }
    for bad in [
        "200/5000 100/2500",
        "100/5000 200/5000",
        "200/2500 200/5000",
    ] {
        let changed = serial.replace("100/2500 200/5000", bad);
        ensure!(changed != serial && check_pilot_schedule(&changed, "rqhalf").is_err());
    }
    ensure!(check_build(
        &dir,
        "rqhalf-1",
        crate::cmd_test::qualification::trace_series::HALF_IMAGE,
        Some(TIMED)
    )
    .is_err());
    Ok(())
}

#[test]
fn incomplete_requester_boot_is_not_stock() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{read_boot, Profile};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-requester-half/paired");
    let raw = read_receipt(&dir, "rqhalf-3", 2)?;
    let tmp = tempfile::tempdir()?;
    fs::write(tmp.path().join("1.log"), &raw)?;
    for rc in ["2\n", "0\n"] {
        fs::write(tmp.path().join("1.rc"), rc)?;
        let error = read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired)
            .err()
            .context("accepted incomplete private image")?;
        ensure!(error.to_string().contains("private period image"));
    }
    Ok(())
}

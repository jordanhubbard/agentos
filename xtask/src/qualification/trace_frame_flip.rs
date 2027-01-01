// SPDX-License-Identifier: BSD-2-Clause
//! Compare direct positions with the batch order and serial20 schedule fixed.
use super::*;
use crate::cmd_test::{self as host, qualification::trace_series::FRAME_SERIAL20};

const RUNS: [&str; 7] = [
    "normal-1", "flip-1", "flip-2", "normal-2", "normal-3", "flip-3", "restored",
];
const REVERSED_REQUESTER: &str = "52477494346f2e205504f9218454948787b682f225482ff81f4ee71b4a747d00";

// Index by execution position, not parity. The first traced generation
// under the ordinary order is generation one (zero-based index zero).
fn long_ipc(values: &[u32], even_first: bool) -> Result<[u32; 2]> {
    ensure!(values.len() == 100);
    let mut counts = [0; 2];
    for (i, &ticks) in values.iter().enumerate() {
        ensure!(ticks > 0 && ticks < 62_500_000);
        if ticks >= 1_562_500 {
            counts[(i % 2) ^ usize::from(even_first)] += 1;
        }
    }
    Ok(counts)
}

fn checked(raw: &str, flip: bool) -> Result<(Value, TimingKey)> {
    let pin = if flip {
        FRAME_FLIP_IMAGE
    } else {
        FRAME_SERIAL20
    };
    ensure!(trace_image::parse(raw)
        .context("launch identity")?
        .matches_pilot(SERIAL_LOADER, pin));
    let serial = framed_serial(raw)?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    if flip {
        ensure!(driver_measurements(raw).is_err());
        // The diagnostic verifies the exact direct-flip marker before
        // applying the common serial20 schedule and pressure checks.
        invert::diagnostic(raw, pin)
    } else {
        check_pilot_schedule(serial, "serial20")?;
        driver_measurements(raw)
    }
}

#[test]
#[ignore = "requires make qualification-trace-frame-flip-replay"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &RUNS)?;
    let previous = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-frame-period/paired");
    let mut seen = BTreeSet::new();
    for n in 1..=3 {
        let raw = read_receipt(&previous, &format!("serial20-{n}"), 0)?;
        let (_, key) = checked(&raw, false)?;
        remember_capture(&mut seen, key, framed_serial(&raw)?)?;
    }
    check_restored_capture(
        &previous,
        "restored",
        SERIAL_LOADER,
        SERIAL_STOCK,
        &mut seen,
    )?;
    for name in RUNS {
        if name == "restored" {
            check_build(
                &dir,
                name,
                SERIAL_STOCK,
                Some((REQUESTER, STOCK_DRAIN, STOCK_SERVICE)),
            )?;
            check_restored_boot(&root, name, SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
            continue;
        }
        let flip = name.starts_with("flip-");
        let (image, requester) = if flip {
            (FRAME_FLIP_IMAGE, REVERSED_REQUESTER)
        } else {
            (FRAME_SERIAL20, FRAME_REQUESTER)
        };
        check_build(
            &dir,
            name,
            image,
            Some((requester, GROUP_DRAIN, FRAME_SERVICE)),
        )?;
        let raw = read_receipt(&dir, name, 0)?;
        let serial = framed_serial(&raw)?;
        let (costs, key) = checked(&raw, flip)?;
        ensure!(checked(&raw, !flip).is_err());
        let ipc = host::timing_rows(serial, "peer-ipc ")?;
        let row = json!({
            "name":name,"costs":costs,
            "direct":positions(&key[0].0,&key[0].1,flip)?,
            "batch":positions(&key[1].0,&key[1].1,false)?,
            "ipc":positions(&ipc.0,&ipc.1,flip)?,
            "long_plain":long_ipc(&ipc.0,!flip)?,
            "long_traced":long_ipc(&ipc.1,flip)?,
            "direct_crossings":before::direct_crossings(&key[0].0,&key[0].1,&ipc.1)?
        });
        remember_capture(&mut seen, key, serial)?;
        println!("FRAME_FLIP {row}");
    }
    Ok(())
}

#[test]
fn count_first_and_second_at_threshold() -> Result<()> {
    let mut samples = vec![1_562_499; 100];
    samples[0] += 1;
    samples[2] += 1;
    samples[99] += 1;
    assert_eq!(long_ipc(&samples, false)?, [2, 1]);
    assert_eq!(long_ipc(&samples, true)?, [1, 2]);
    ensure!(long_ipc(&samples[1..], false).is_err());
    samples[1] = 62_500_000;
    ensure!(long_ipc(&samples, true).is_err());
    Ok(())
}

#[test]
fn order_and_period_are_independent_guards() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-frame-flip/paired");
    let raw = read_receipt(&dir, "flip-1", 0)?;
    checked(&raw, true)?;
    let clean = raw.replace(FLIP_DIRECT_SUFFIX, "");
    let stock = raw.replace(FRAME_FLIP_IMAGE, FRAME_SERIAL20);
    for changed in [
        clean,
        stock,
        raw.replace("800/20000", "2000/50000"),
        raw.replace(FLIP_DIRECT_SUFFIX, &FLIP_DIRECT_SUFFIX.repeat(2)),
        format!("PLACEMENT split paused main 11 8 100 8 2\n{raw}"),
    ] {
        ensure!(
            changed != raw && checked(&changed, true).is_err() && checked(&changed, false).is_err()
        );
        ensure!(driver_measurements(&changed).is_err());
    }
    Ok(())
}

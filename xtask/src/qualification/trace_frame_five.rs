// SPDX-License-Identifier: BSD-2-Clause
//! Check exact schedule and application identities for paired pressure trials.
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

use crate::cmd_test::qualification::trace_series::{
    period_dir, ALL25_IMAGE, ALL25_RX, FIFO15_IMAGE, FIFO15_RX, FIFO25_IMAGE, FIFO25_RX,
    FIFO28_IMAGE, FIFO28_RX, FIFO32_IMAGE, FIFO32_RX, FIFO3_IMAGE, FIFO3_RX, FIFOHALF_IMAGE,
    FIFOHALF_RX, MIDCARRY_IMAGE, MIDCARRY_RX, MIDFIFO_IMAGE, MIDFIFO_RX, RQ20_IMAGE, RQ20_RX,
    SERIAL17_IMAGE, SERIAL17_RX, SERIAL32_IMAGE, SERIAL32_RX, SHARED_CARRY_IMAGE, SHARED_CARRY_RX,
};
const CARRY_REQUESTER: &str = "ecb9cb364429ca5a592a14d8f719d9d1f9f342422b215bdf38ff07c158a9c053";
const CARRY_RX_REQUESTER: &str = "586557ae09c36f2a6cd9d48a9bf9661d4b88e3f2c3d4516093ea7dda711eb407";
const MIDCARRY_RUNS: [&str; 8] = [
    "midcarry-1",
    "mid-1",
    "mid-2",
    "midcarry-2",
    "midcarry-3",
    "mid-3",
    "rx",
    "restored",
];
const FIFO_SERVICE: &str = "a724e2b898e3a693507882e52936251edaacd9ae7ab18a38186fc5757949fc07";
const FIFO3_RUNS: [&str; 8] = [
    "fifo3-1", "fifo25-1", "fifo25-2", "fifo3-2", "fifo3-3", "fifo25-3", "rx", "restored",
];
const FIFO15_RUNS: [&str; 8] = [
    "fifo15-1", "fifo25-1", "fifo25-2", "fifo15-2", "fifo15-3", "fifo25-3", "rx", "restored",
];
const FIFOHALF_RUNS: [&str; 8] = [
    "fifohalf-1",
    "fifo25-1",
    "fifo25-2",
    "fifohalf-2",
    "fifohalf-3",
    "fifo25-3",
    "rx",
    "restored",
];
const FIFO28_RUNS: [&str; 8] = [
    "fifo28-1", "fifo25-1", "fifo25-2", "fifo28-2", "fifo28-3", "fifo25-3", "rx", "restored",
];
const FIFO32_RUNS: [&str; 8] = [
    "fifo32-1", "mid-1", "mid-2", "fifo32-2", "fifo32-3", "mid-3", "rx", "restored",
];
const FIFO25_RUNS: [&str; 8] = [
    "fifo25-1", "mid-1", "mid-2", "fifo25-2", "fifo25-3", "mid-3", "rx", "restored",
];
const MIDFIFO_RUNS: [&str; 8] = [
    "midfifo-1",
    "mid-1",
    "mid-2",
    "midfifo-2",
    "midfifo-3",
    "mid-3",
    "rx",
    "restored",
];
const RQ20_RUNS: [&str; 8] = [
    "rq20-1", "mid-1", "mid-2", "rq20-2", "rq20-3", "mid-3", "rx", "restored",
];
const SERIAL32_RUNS: [&str; 8] = [
    "serial32-1",
    "mid-1",
    "mid-2",
    "serial32-2",
    "serial32-3",
    "mid-3",
    "rx",
    "restored",
];
const SERIAL17_RUNS: [&str; 8] = [
    "serial17-1",
    "mid-1",
    "mid-2",
    "serial17-2",
    "serial17-3",
    "mid-3",
    "rx",
    "restored",
];
const ALL25_RUNS: [&str; 8] = [
    "all25-1", "mid-1", "mid-2", "all25-2", "all25-3", "mid-3", "rx", "restored",
];

fn mid_builds(root: &Path) -> Result<()> {
    check_rotation(root, MID_RUNS, FRAME_MID_RX)
}

const RX_REQUESTER: &str = "7ce57c63435ba41b6cd3d40931dbcb13114781dfbd8189c4b840782ca45035e4";

fn check_rotation(root: &Path, order: [&str; 8], rx_image: &str) -> Result<()> {
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &order)?;
    let rx = (RX_REQUESTER, TIMED.1, TIMED.2);
    for name in order {
        let (image, parts) = match name {
            "rx" if order == MIDCARRY_RUNS => (rx_image, (CARRY_RX_REQUESTER, rx.1, rx.2)),
            _ if name.starts_with("midcarry-") => {
                (MIDCARRY_IMAGE, (CARRY_REQUESTER, TIMED.1, TIMED.2))
            }
            "rx" if order == MIDFIFO_RUNS
                || order == FIFO25_RUNS
                || order == FIFO32_RUNS
                || order == FIFO28_RUNS
                || order == FIFO3_RUNS
                || order == FIFO15_RUNS
                || order == FIFOHALF_RUNS =>
            {
                (rx_image, (rx.0, rx.1, FIFO_SERVICE))
            }
            "rx" => (rx_image, rx),
            _ if name.starts_with("midfifo-") => (MIDFIFO_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("fifohalf-") => {
                (FIFOHALF_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE))
            }
            _ if name.starts_with("fifo3-") => (FIFO3_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("fifo15-") => (FIFO15_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("fifo28-") => (FIFO28_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("fifo25-") => (FIFO25_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("fifo32-") => (FIFO32_IMAGE, (TIMED.0, TIMED.1, FIFO_SERVICE)),
            _ if name.starts_with("rq20-") => (RQ20_IMAGE, TIMED),
            _ if name.starts_with("serial32-") => (SERIAL32_IMAGE, TIMED),
            _ if name.starts_with("serial17-") => (SERIAL17_IMAGE, TIMED),
            _ if name.starts_with("all25-") => (ALL25_IMAGE, TIMED),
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
    let mut seen = after_five()?;
    mid_screen(&root, &mut seen)
}

fn after_five() -> Result<BTreeSet<CaptureKey>> {
    let mut seen = period::previous()?;
    let prior =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-frame-five");
    builds(&prior)?;
    remember_rotation(&prior, &RUNS, &mut seen)?;
    Ok(seen)
}

fn remember_rotation(
    prior: &Path,
    order: &[&str; 8],
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    for name in &order[..6] {
        // This archived boot expired. It has no complete timing key.
        if order == &FIFO32_RUNS && *name == "fifo32-3" {
            let raw = read_receipt(&prior.join("paired"), name, 2)?;
            ensure!(crate::cmd_test::qualification::trace_series::drain_failure(&raw).is_some());
            continue;
        }
        let raw = read_receipt(&prior.join("paired"), name, 0)?;
        remember_capture(seen, driver_measurements(&raw)?.1, framed_serial(&raw)?)?;
    }
    check_restored_capture(&prior.join("paired"), "restored", LOADER, STOCK, seen)?;
    Ok(())
}

fn mid_screen(root: &Path, seen: &mut BTreeSet<CaptureKey>) -> Result<()> {
    let [control, candidate] = screen_captures(
        root,
        [
            ("framegroup", Some((LOADER, FIVE_CONTROL))),
            ("frame25", Some((LOADER, FRAME_MID_IMAGE))),
        ],
        seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(root, "frame25", LOADER, FRAME_MID_RX)?;
    check_restored_boot(root, "restored", LOADER, STOCK, seen)?;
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

// Pending time includes intervening plain work, which changes by parity.
// Sort within each parity to avoid mixing the two control paths.
fn pending_windows(ticks: &[u32]) -> Result<Value> {
    ensure!(ticks.len() == 100 && ticks.iter().all(|t| (1..62_500_000).contains(t)));
    let by_order = |offset| {
        let mut values: Vec<_> = ticks.iter().copied().skip(offset).step_by(2).collect();
        values.sort_unstable();
        json!({"median_sum":values[24]+values[25],"max":values[49],
            "ge_250ms":values.iter().filter(|&&t|t>=15_625_000).count()})
    };
    Ok(json!({"odd":by_order(0),"even":by_order(1)}))
}

// Only for the fixed interleaved order in compare_mid and fifo32_stopped.
// Keep every component at the same generation, including the control.
fn pressure(
    ticks: &[u32],
    direct: &(Vec<u32>, Vec<u32>),
    batch: &(Vec<u32>, Vec<u32>),
) -> Result<Value> {
    const LIMIT: u32 = 62_500_000;
    for values in [ticks, &direct.0, &direct.1, &batch.0, &batch.1] {
        ensure!(values.len() == 100 && values.iter().all(|v| (1..LIMIT).contains(v)));
    }
    let summarize = |offset: usize, control: &[u32]| -> Result<Value> {
        let mut peak = offset;
        let mut half = 0;
        let mut three_quarters = 0;
        let mut tight = 0;
        let measured = |i: usize| direct.1[i] + control[i] + batch.1[i];
        for i in (offset..100).step_by(2) {
            ensure!(ticks[i] >= measured(i), "overlap at generation {}", i + 1);
            if ticks[i] > ticks[peak] {
                peak = i;
            }
            half += usize::from(ticks[i] >= LIMIT / 2);
            three_quarters += usize::from(ticks[i] >= 3 * LIMIT / 4);
            tight += usize::from(control[i] > LIMIT - ticks[i]);
        }
        Ok(
            json!({"ge_500ms":half,"ge_750ms":three_quarters,"control_gt_margin":tight,
            "peak":{"generation":peak+1,"total":ticks[peak],"direct":direct.1[peak],
                "control":control[peak],"batch":batch.1[peak],"other":ticks[peak]-measured(peak)}}),
        )
    };
    Ok(json!({"odd":summarize(0,&direct.0)?,"even":summarize(1,&batch.0)?}))
}

fn report_pressure(name: &str, serial: &str, ticks: &[u32]) -> Result<()> {
    let direct = crate::cmd_test::timing_rows(serial, "peer-ticks ")?;
    let batch = crate::cmd_test::timing_rows(serial, "batch-ticks ")?;
    println!(
        "DEADLINE_PRESSURE {name} {}",
        pressure(ticks, &direct, &batch)?
    );
    Ok(())
}

#[test]
fn pressure_same_generation() -> Result<()> {
    let mut ticks = [10; 100];
    let direct = (vec![2; 100], vec![3; 100]);
    let mut batch = (vec![4; 100], vec![3; 100]);
    ticks[2] = 31_250_000;
    ticks[1] = 46_875_000;
    batch.0[1] = 15_625_000;
    let row = pressure(&ticks, &direct, &batch)?;
    ensure!(
        row["odd"]
            == json!({"ge_500ms":1,"ge_750ms":0,"control_gt_margin":0,
        "peak":{"generation":3,"total":31250000,"direct":3,"control":2,"batch":3,"other":31249992}})
    );
    ensure!(row["even"]["ge_750ms"] == 1 && row["even"]["control_gt_margin"] == 0);
    batch.0[1] += 1;
    ensure!(pressure(&ticks, &direct, &batch)?["even"]["control_gt_margin"] == 1);
    for invalid in [0, 9, 62_500_000] {
        ticks[99] = invalid;
        ensure!(pressure(&ticks, &direct, &batch).is_err());
    }
    ticks[99] = 10;
    batch.1.pop();
    ensure!(pressure(&ticks, &direct, &batch).is_err());
    Ok(())
}

#[test]
#[ignore = "requires fifo3 rotation"]
fn fifo3_rotation() -> Result<()> {
    compare_mid("fifo3", FIFO3_RUNS, FIFO3_IMAGE, FIFO3_RX, "FIFO3_SCREEN")
}

#[test]
#[ignore = "requires fifo15 rotation"]
fn fifo15_rotation() -> Result<()> {
    compare_mid(
        "fifo15",
        FIFO15_RUNS,
        FIFO15_IMAGE,
        FIFO15_RX,
        "FIFO15_SCREEN",
    )
}

#[test]
fn serial_refill_count_is_role_specific() -> Result<()> {
    for (profile, runs, rx, extra, other) in [
        ("fifo3", FIFO3_RUNS, FIFO3_RX, 3, "fifo15"),
        ("fifo15", FIFO15_RUNS, FIFO15_RX, 15, "fifo3"),
    ] {
        let root = period_dir(profile);
        check_rotation(&root, runs, rx)?;
        for name in [runs[0], "rx"] {
            let raw = read_receipt(&root.join("paired"), name, 0)?;
            let (serial, verify) = schedule_sample(&raw, name)?;
            verify(serial, profile)?;
            for control in ["fifo25", other] {
                ensure!(verify(serial, control).is_err());
            }
            let expected = format!("56/{extra}/56");
            for wrong in [
                format!("{extra}/56/56"),
                format!("56/56/{extra}"),
                "56/56/56".to_owned(),
                format!("56/{}/56", extra + 1),
            ] {
                let changed = serial.replace(&expected, &wrong);
                ensure!(serial != changed && verify(&changed, profile).is_err());
            }
            let changed = serial.replace("1000/25000", "2000/50000");
            ensure!(serial != changed && verify(&changed, profile).is_err());
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires fifohalf rotation"]
fn fifohalf_rotation() -> Result<()> {
    compare_mid(
        "fifohalf",
        FIFOHALF_RUNS,
        FIFOHALF_IMAGE,
        FIFOHALF_RX,
        "FIFOHALF_SCREEN",
    )
}

#[test]
#[ignore = "requires fifo28 rotation"]
fn fifo28_rotation() -> Result<()> {
    compare_mid(
        "fifo28",
        FIFO28_RUNS,
        FIFO28_IMAGE,
        FIFO28_RX,
        "FIFO28_SCREEN",
    )
}

#[test]
fn serial_period_requires_both_settings() -> Result<()> {
    for (profile, order, rx, expected, invalid, other) in [
        (
            "fifohalf",
            FIFOHALF_RUNS,
            FIFOHALF_RX,
            "500/12500",
            ["500/25000", "1000/12500", "501/12500"],
            "fifo28",
        ),
        (
            "fifo28",
            FIFO28_RUNS,
            FIFO28_RX,
            "1120/28000",
            ["1000/28000", "1120/25000", "1121/28000"],
            "fifohalf",
        ),
    ] {
        let root = period_dir(profile);
        check_rotation(&root, order, rx)?;
        for name in [order[0], "rx"] {
            let raw = read_receipt(&root.join("paired"), name, 0)?;
            let (serial, verify) = schedule_sample(&raw, name)?;
            verify(serial, profile)?;
            for wrong in ["fifo25", other] {
                ensure!(verify(serial, wrong).is_err());
            }
            for wrong in invalid {
                let changed = serial.replace(expected, wrong);
                ensure!(serial != changed && verify(&changed, profile).is_err());
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires fifo25 rotation"]
fn fifo25_rotation() -> Result<()> {
    compare_mid(
        "fifo25",
        FIFO25_RUNS,
        FIFO25_IMAGE,
        FIFO25_RX,
        "FIFO25_SCREEN",
    )
}

#[test]
#[ignore = "requires fifo32 rotation"]
fn fifo32_rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    if fs::read_to_string(root.join("paired/fifo32-3.rc"))? == "2\n" {
        return fifo32_stopped(&root);
    }
    compare_mid(
        "fifo32",
        FIFO32_RUNS,
        FIFO32_IMAGE,
        FIFO32_RX,
        "FIFO32_SCREEN",
    )
}

// A diagnostic replay can verify a recorded failure. Never count it as
// timing data or let the separate tail launches satisfy the cost gate.
fn fifo32_stopped(root: &Path) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        drain_diagnostic, drain_failure, failure_serial, DRAIN_FAILURE,
    };
    check_rotation(root, FIFO32_RUNS, FIFO32_RX)?;
    let paired = root.join("paired");
    let mut seen = mid_history("fifo32", FIFO32_RUNS)?;
    for name in &FIFO32_RUNS[..6] {
        let candidate = name.starts_with("fifo32-");
        let image = if candidate {
            FIFO32_IMAGE
        } else {
            FRAME_MID_IMAGE
        };
        let failed = *name == "fifo32-3";
        let raw = read_receipt(&paired, name, if failed { 2 } else { 0 })?;
        ensure!(trace_image::parse(&raw)
            .context("pilot image")?
            .matches_pilot(LOADER, image));
        if failed {
            let (count, _, Some(cutoff)) =
                drain_failure(&raw).context("invalid deadline receipt")?
            else {
                anyhow::bail!("missing cutoff counters");
            };
            let serial = failure_serial(&raw, DRAIN_FAILURE).context("failure framing")?;
            let report = drain_diagnostic(serial, DRAIN_FAILURE).context("deadline breakdown")?;
            ensure!(
                count == 16
                    && cutoff["generation"] == 16
                    && cutoff["finished"] == 88_643_176
                    && cutoff["signal_start"] == 88_479_459
                    && report["ticks"]["control"] == 48_822_549
                    && report["ticks"]["batch_before_signal"] == 38_944_252
                    && raw.contains("[xtask:test] trace drain failure ")
                    && report["first_expired_boundary"] == "before_signal"
                    && report["overrun"] == 26_143_176
                    && report["control_kind"] == "plain_batch"
            );
            ensure!(framed_serial(&raw).is_err());
            println!("STOPPED {name} {report}");
            continue;
        }
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, if candidate { "fifo32" } else { "frame25" })?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        ensure!(!serial.contains("release-edge"));
        let (row, key) = driver_measurements(&raw)?;
        remember_capture(&mut seen, key, serial)?;
        report_pressure(name, serial, &crate::cmd_test::drain_ticks(serial, true)?)?;
        println!("PILOT {name} {row}");
    }
    replay_rx(root, "fifo32", LOADER, FIFO32_RX)?;
    check_restored_boot(root, "restored", LOADER, STOCK, &mut seen)?;
    ensure!(
        std::env::var_os("FIFO32_SCREEN").is_none(),
        "fifo32-3 exceeded the drain deadline, incomplete series"
    );
    Ok(())
}

#[test]
fn fifo32_timeout_cannot_supply_a_complete_sample() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::drain_failure;
    let raw = read_receipt(&period_dir("fifo32").join("paired"), "fifo32-3", 2)?;
    ensure!(drain_failure(&raw).is_some() && driver_measurements(&raw).is_err());
    for (from, to) in [
        ("peer-cutoff 16 38944252", "peer-cutoff 16 38944251"),
        ("peer-expired 16", "peer-expired 15"),
        (
            "FAIL [board=qemu_virt_aarch64]",
            "PASS [board=qemu_virt_aarch64]",
        ),
    ] {
        let changed = raw.replacen(from, to, 1);
        ensure!(changed != raw && drain_failure(&changed).is_none());
    }
    Ok(())
}

#[test]
fn fifo25_requires_both_collector_schedule_and_service() -> Result<()> {
    check_fifo_identity(
        "fifo25",
        FIFO25_RUNS,
        (FIFO25_IMAGE, FIFO25_RX),
        ("all25", ALL25_IMAGE, ALL25_RX),
    )
}

#[test]
fn fifo32_requires_both_serial_schedule_and_service() -> Result<()> {
    check_fifo_identity(
        "fifo32",
        FIFO32_RUNS,
        (FIFO32_IMAGE, FIFO32_RX),
        ("serial32", SERIAL32_IMAGE, SERIAL32_RX),
    )
}

// For both modes the non-FIFO build has an identical schedule, and
// midfifo has the identical service. Neither establishes both identities.
fn check_fifo_identity(
    profile: &str,
    order: [&str; 8],
    (timed, rx): (&str, &str),
    (schedule, plain, plain_rx): (&str, &str, &str),
) -> Result<()> {
    let root = period_dir(profile);
    check_rotation(&root, order, rx)?;
    let paired = root.join("paired");
    for (name, image, other) in [(order[0], timed, plain), ("rx", rx, plain_rx)] {
        let raw = read_receipt(&paired, name, 0)?;
        let (serial, verify) = schedule_sample(&raw, name)?;
        verify(serial, profile)?;
        verify(serial, schedule)?;
        ensure!(verify(serial, "midfifo").is_err());
        ensure!(!trace_image::parse(&raw)
            .context("launch")?
            .matches_pilot(LOADER, other));
        let requester = if name == "rx" { RX_REQUESTER } else { TIMED.0 };
        ensure!(check_build(&paired, name, image, Some((requester, TIMED.1, TIMED.2))).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires all25 rotation"]
fn all25_rotation() -> Result<()> {
    compare_mid("all25", ALL25_RUNS, ALL25_IMAGE, ALL25_RX, "ALL25_SCREEN")
}

#[test]
#[ignore = "requires rq20 rotation"]
fn rq20_rotation() -> Result<()> {
    compare_mid("rq20", RQ20_RUNS, RQ20_IMAGE, RQ20_RX, "RQ20_SCREEN")
}

#[test]
#[ignore = "requires serial32 rotation"]
fn serial32_rotation() -> Result<()> {
    compare_mid(
        "serial32",
        SERIAL32_RUNS,
        SERIAL32_IMAGE,
        SERIAL32_RX,
        "SERIAL32_SCREEN",
    )
}

#[test]
#[ignore = "requires serial17 rotation"]
fn serial17_rotation() -> Result<()> {
    compare_mid(
        "serial17",
        SERIAL17_RUNS,
        SERIAL17_IMAGE,
        SERIAL17_RX,
        "SERIAL17_SCREEN",
    )
}

#[test]
#[ignore = "requires midfifo rotation"]
fn midfifo_rotation() -> Result<()> {
    compare_mid(
        "midfifo",
        MIDFIFO_RUNS,
        MIDFIFO_IMAGE,
        MIDFIFO_RX,
        "MIDFIFO_SCREEN",
    )
}

fn mid_history(profile: &str, order: [&str; 8]) -> Result<BTreeSet<CaptureKey>> {
    let mut seen = after_five()?;
    let prior = period_dir("frame-mid");
    mid_builds(&prior)?;
    remember_rotation(&prior, &MID_RUNS, &mut seen)?;
    if order == MIDCARRY_RUNS
        || order == RQ20_RUNS
        || order == FIFO25_RUNS
        || order == FIFO32_RUNS
        || order == FIFO3_RUNS
        || order == FIFO15_RUNS
        || order == FIFOHALF_RUNS
        || order == FIFO28_RUNS
    {
        remember_rotation(&period_dir("midcarry/shared"), &MIDCARRY_RUNS, &mut seen)?;
    }
    // Reject reuse of timings from every earlier mid-control rotation.
    for (name, runs, rx_image) in [
        ("all25", ALL25_RUNS, ALL25_RX),
        ("serial17", SERIAL17_RUNS, SERIAL17_RX),
        ("midfifo", MIDFIFO_RUNS, MIDFIFO_RX),
        ("serial32", SERIAL32_RUNS, SERIAL32_RX),
        ("midcarry", MIDCARRY_RUNS, MIDCARRY_RX),
        ("rq20", RQ20_RUNS, RQ20_RX),
        ("fifo25", FIFO25_RUNS, FIFO25_RX),
        ("fifo32", FIFO32_RUNS, FIFO32_RX),
        ("fifohalf", FIFOHALF_RUNS, FIFOHALF_RX),
        ("fifo28", FIFO28_RUNS, FIFO28_RX),
        ("fifo3", FIFO3_RUNS, FIFO3_RX),
    ] {
        if profile == name {
            break;
        }
        let earlier = period_dir(name);
        check_rotation(&earlier, runs, rx_image)?;
        remember_rotation(&earlier, &runs, &mut seen)?;
    }
    Ok(seen)
}

fn compare_mid(profile: &str, order: [&str; 8], image: &str, rx: &str, gate: &str) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    check_rotation(&root, order, rx)?;
    let mut seen = mid_history(profile, order)?;
    if order == FIFO15_RUNS {
        if let Some(first) = std::env::var_os("FIFO15_PRIOR") {
            let first = PathBuf::from(first);
            check_rotation(&first, order, rx)?;
            remember_rotation(&first, &order, &mut seen)?;
        }
    }
    let (baseline, pin) = if order == FIFO28_RUNS
        || order == FIFO3_RUNS
        || order == FIFO15_RUNS
        || order == FIFOHALF_RUNS
    {
        ("fifo25", FIFO25_IMAGE)
    } else {
        ("frame25", FRAME_MID_IMAGE)
    };
    let [control, candidate] = screen_captures(
        &root,
        [
            (baseline, Some((LOADER, pin))),
            (profile, Some((LOADER, image))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, profile, LOADER, rx)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    for name in &order[..6] {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        let serial = framed_serial(&raw)?;
        let ticks = crate::cmd_test::drain_ticks(serial, true)?;
        let (plain, traced) = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
        ensure!(plain.len() == 100);
        println!(
            "IPC_PAIRS {name} {}",
            json!({
                "ms17":crossings(&plain,&traced,1_062_500)?,
                "ms25":crossings(&plain,&traced,1_562_500)?
            })
        );
        let periods = match profile {
            "fifo25" | "fifo3" | "fifo15" => Some((25, [25, 50, 75, 100])),
            "fifo28" => Some((28, [25, 28, 50, 56])),
            "rq20" => Some((20, [20, 25, 40, 50])),
            "serial32" | "fifo32" => Some((32, [25, 32, 50, 64])),
            _ => None,
        };
        if let Some((ms, bands)) = periods {
            println!(
                "IPC_{ms}MS {name} {}",
                json!(crossings(&plain, &traced, ms * 62_500)?)
            );
            let (a, b) = crate::cmd_test::timing_rows(serial, "batch-ticks ")?;
            println!(
                "BATCH_BANDS {name} {}",
                json!({"plain":period_bands(&a,bands)?,"traced":period_bands(&b,bands)?})
            );
        }
        report_pressure(name, serial, &ticks)?;
        println!("PENDING_WINDOWS {name} {}", pending_windows(&ticks)?);
    }
    println!(
        "{gate} {}",
        json!({(baseline): control,(profile):candidate})
    );
    if std::env::var_os(gate).is_some() {
        ensure!(
            candidate == 3,
            "{profile} passed {candidate}/3 full cost checks"
        );
    }
    Ok(())
}

// Describe concentration near the first two multiples of the two endpoint
// periods. Elapsed time proximity cannot identify a kernel refill event.
fn period_bands(values: &[u32], bands: [u32; 4]) -> Result<Value> {
    ensure!(values.len() == 100);
    let mut ticks = values.to_vec();
    ticks.sort_unstable();
    let counts = bands.map(|ms| {
        ticks
            .iter()
            .filter(|&&t| t.abs_diff(ms * 62_500) <= 62_500)
            .count()
    });
    Ok(json!({"within_one_ms":counts,"median_ticks":[ticks[49],ticks[50]]}))
}

#[test]
fn period_band_edges() -> Result<()> {
    for bands in [[25u32, 32, 50, 64], [20, 25, 40, 50], [25, 50, 75, 100]] {
        let mut ticks = [1; 100];
        for (i, ms) in bands.into_iter().enumerate() {
            let center = ms * 62_500;
            ticks[i * 5..i * 5 + 5].copy_from_slice(&[
                center - 62_501,
                center - 62_500,
                center,
                center + 62_500,
                center + 62_501,
            ]);
        }
        ensure!(period_bands(&ticks, bands)?["within_one_ms"] == json!([3, 3, 3, 3]));
        ensure!(period_bands(&ticks[..99], bands).is_err());
        let descending: Vec<u32> = (1..=100).rev().collect();
        ensure!(period_bands(&descending, bands)?["median_ticks"] == json!([50, 51]));
    }
    Ok(())
}

#[test]
fn collector_period_and_order() -> Result<()> {
    let mut ticks = [1; 100];
    for value in ticks.iter_mut().step_by(2) {
        *value = 15_625_000;
    }
    ticks[0] = 62_499_999;
    let row = pending_windows(&ticks)?;
    ensure!(row["odd"] == json!({"max":62_499_999,"median_sum":31_250_000,"ge_250ms":50}));
    ensure!(row["even"] == json!({"max":1,"median_sum":2,"ge_250ms":0}));
    ticks[0] += 1;
    ensure!(pending_windows(&ticks).is_err() && pending_windows(&ticks[1..]).is_err());
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-all25");
    check_rotation(&root, ALL25_RUNS, ALL25_RX)?;
    for (name, right, wrong) in [
        ("all25-1", "all25", "frame25"),
        ("mid-1", "frame25", "all25"),
    ] {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, right)?;
        ensure!(check_pilot_schedule(serial, wrong).is_err());
        for (from, to) in [
            ("56/56/56", "56/56/55"),
            ("150/225/235", "150/225/234"),
            ("flags 0/0/0", "flags 0/0/1"),
        ] {
            let changed = serial.replace(from, to);
            ensure!(changed != serial && check_pilot_schedule(&changed, right).is_err());
        }
    }
    Ok(())
}

type ScheduleCheck = fn(&str, &str) -> Result<()>;

fn schedule_sample<'a>(raw: &'a str, run: &str) -> Result<(&'a str, ScheduleCheck)> {
    if run == "rx" {
        Ok((rx_serial(raw)?, check_rx_schedule))
    } else {
        Ok((framed_serial(raw)?, check_pilot_schedule))
    }
}

#[test]
fn endpoint_trials_require_exact_reservations() -> Result<()> {
    for (name, runs, rx, budget, period, other) in [
        ("rq20", RQ20_RUNS, RQ20_RX, 800, 20000, "req20"),
        (
            "serial17",
            SERIAL17_RUNS,
            SERIAL17_RX,
            680,
            17000,
            "serial32",
        ),
        (
            "serial32",
            SERIAL32_RUNS,
            SERIAL32_RX,
            1280,
            32000,
            "serial17",
        ),
    ] {
        let dir = period_dir(name);
        check_rotation(&dir, runs, rx)?;
        let schedule = |b, p, requester: bool| {
            if requester {
                format!("{b}/{p} 1000/25000 2000/50000")
            } else {
                format!("1000/25000 {b}/{p} 2000/50000")
            }
        };
        let requester = name == "rq20";
        let expected = schedule(budget, period, requester);
        for run in [runs[0], "rx"] {
            let raw = read_receipt(&dir.join("paired"), run, 0)?;
            let (serial, verify) = schedule_sample(&raw, run)?;
            verify(serial, name)?;
            for invalid in ["frame25", other, "stock"] {
                ensure!(verify(serial, invalid).is_err());
            }
            for wrong in [
                schedule(budget, period + 1, requester),
                schedule(budget + 1, period, requester),
                schedule(budget, period, !requester),
                expected.replace("2000/50000", "1000/25000"),
            ] {
                let changed = serial.replace(&expected, &wrong);
                ensure!(changed != serial && verify(&changed, name).is_err());
            }
        }
    }
    Ok(())
}

// A local *.elf file can satisfy check_rotation while missing from Git.
// These are text digest reports, not the linked binaries they describe.
#[test]
fn rotation_reports_survive_checkout() -> Result<()> {
    for (profile, runs) in [
        ("serial17", SERIAL17_RUNS),
        ("midfifo", MIDFIFO_RUNS),
        ("serial32", SERIAL32_RUNS),
        ("midcarry", MIDCARRY_RUNS),
        ("midcarry/shared", MIDCARRY_RUNS),
        ("rq20", RQ20_RUNS),
        ("fifo25", FIFO25_RUNS),
        ("fifo32", FIFO32_RUNS),
        ("fifohalf", FIFOHALF_RUNS),
        ("fifo3", FIFO3_RUNS),
        ("fifo15", FIFO15_RUNS),
        ("fifo28", FIFO28_RUNS),
    ] {
        let reports = runs.map(|name| format!("{name}.elf"));
        let indexed = std::process::Command::new("git")
            .current_dir(period_dir(profile).join("paired"))
            .args(["ls-files", "--error-unmatch", "--"])
            .args(&reports)
            .output()?;
        ensure!(
            indexed.status.success(),
            "{profile} reports missing from Git index: {}",
            String::from_utf8_lossy(&indexed.stderr)
        );
    }
    Ok(())
}

#[test]
fn fifo_schedule_does_not_identify_the_service() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-midfifo");
    check_rotation(&root, MIDFIFO_RUNS, MIDFIFO_RX)?;
    let paired = root.join("paired");
    for (name, other) in [("midfifo-1", FRAME_MID_IMAGE), ("mid-1", MIDFIFO_IMAGE)] {
        let raw = read_receipt(&paired, name, 0)?;
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "midfifo")?;
        check_pilot_schedule(serial, "frame25")?;
        ensure!(!trace_image::parse(&raw)
            .context("launch")?
            .matches_pilot(LOADER, other));
    }
    ensure!(check_build(&paired, "midfifo-1", MIDFIFO_IMAGE, Some(TIMED)).is_err());
    ensure!(check_build(
        &paired,
        "mid-1",
        FRAME_MID_IMAGE,
        Some((TIMED.0, TIMED.1, FIFO_SERVICE))
    )
    .is_err());
    Ok(())
}

#[test]
#[ignore = "requires requester-only writer rotation"]
fn midcarry_rotation() -> Result<()> {
    compare_mid(
        "midcarry",
        MIDCARRY_RUNS,
        MIDCARRY_IMAGE,
        MIDCARRY_RX,
        "MIDCARRY_SCREEN",
    )
}

#[test]
fn carry_keeps_the_service_and_collector_identical() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-midcarry");
    check_rotation(&root, MIDCARRY_RUNS, MIDCARRY_RX)?;
    let shared = root.join("shared/paired");
    let paired = root.join("paired");
    for name in MIDCARRY_RUNS {
        if !name.starts_with("midcarry-") && name != "rx" {
            continue;
        }
        let (image, requester, rejected) = if name == "rx" {
            (MIDCARRY_RX, CARRY_RX_REQUESTER, SHARED_CARRY_RX)
        } else {
            (MIDCARRY_IMAGE, CARRY_REQUESTER, SHARED_CARRY_IMAGE)
        };
        let raw = read_receipt(&shared, name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("shared image")?
            .matches_pilot(LOADER, rejected));
        ensure!(image != rejected);
        // Even with its own correct image and requester digest, the
        // shared include fails independently on the other two ELFs.
        let parent = if name == "rx" {
            "ebd1144e9a13c8cfe61fea6cb6dc1d7d1c78517c280797fe5de1c0880e63179e"
        } else {
            "0d2db4d19d51fe6d354b3a6aae7698f84605165da491cd9850905fc5581aa914"
        };
        let drain = "06efbb8a0f3574fa050072962be74204d901cb9ce82a13ccadac8100cdbcaba7";
        let service = "96c2bbe7a2cc02ed308747932758727d0f2a3673a85d136d9f3bb5d4a79c61a9";
        check_build(&shared, name, rejected, Some((parent, drain, service)))?;
        for replacement in [(parent, TIMED.1, service), (parent, drain, TIMED.2)] {
            ensure!(check_build(&shared, name, rejected, Some(replacement)).is_err());
        }
        ensure!(check_build(&paired, name, image, Some((TIMED.0, TIMED.1, TIMED.2))).is_err());
        ensure!(requester != TIMED.0);
    }
    Ok(())
}

const FIFO32_SLICES: &str = "5b7813bf05d1015a933755b308b894fe9753561bd5e47c5e080a84208558bf78";
const FIFO25_SLICES: &str = "a8739ac200437372f29c9db18aa9093db32f3dcab2e739d017e4bc15e914ea9e";

fn fifo_slices(
    raw: &str,
    profile: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<(Value, Value)> {
    let serial = framed_serial(raw)?;
    check_pilot_schedule(serial, profile)?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (split, phases) = trace_slices::call_phases(serial)?;
    check_slice_report(raw, &split)?;
    let (_, key) = tests::replay_diagnostic(raw, serial)?;
    let ticks = crate::cmd_test::drain_ticks(serial, true)?;
    let windows = pressure(&ticks, &key[0], &key[1])?;
    // Only even generations contain both batches inside the pending window.
    let generation = windows["even"]["peak"]["generation"]
        .as_u64()
        .context("peak")? as usize;
    let mut calls = serial
        .lines()
        .filter_map(|l| l.strip_prefix("call-slices "))
        .skip(2 * (generation - 1));
    let mut status = [0; 2];
    for (mode, sum) in status.iter_mut().enumerate() {
        let [g, arm, a, _, _, d, _, _] =
            trace_slices::slice_fields(calls.next().context("peak STATUS")?)?;
        ensure!(g as usize == generation && arm as usize == mode);
        *sum = a.checked_add(d).context("STATUS sum")?;
    }
    let bounds = super::phases::report(serial, &key, &phases)?;
    remember_capture(seen, key, serial)?;
    Ok((
        json!({"windows": windows,"even_peak_status":status,"even_peak_append_signal_wait":phases[generation-1],
        "plain":split[0]["spans"],"traced":split[1]["spans"]}),
        bounds,
    ))
}

#[test]
#[ignore = "requires make qualification-trace-fifo-slices-replay"]
fn fifo_slices_rotation() -> Result<()> {
    let launches = [
        "fifo32-1", "fifo25-1", "fifo25-2", "fifo32-2", "fifo32-3", "fifo25-3", "restored",
    ];
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &launches)?;
    let dir = root.join("paired");
    let mut seen = BTreeSet::new();
    for name in launches {
        if name == "restored" {
            check_build(&dir, name, STOCK, Some(UNTREATED))?;
            check_restored_boot(&root, name, LOADER, STOCK, &mut seen)?;
            continue;
        }
        let (profile, image) = if name.starts_with("fifo32-") {
            ("fifo32", FIFO32_SLICES)
        } else {
            ("fifo25", FIFO25_SLICES)
        };
        let parent = "0f6a649261aec3a3cd3197791d68eb522d417b57cf9da2d7ea9e05e6f2140c82";
        check_build(&dir, name, image, Some((parent, TIMED.1, FIFO_SERVICE)))?;
        let raw = read_receipt(&dir, name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("slice image")?
            .matches_pilot(LOADER, image));
        let (report, bounds) = fifo_slices(&raw, profile, &mut seen)?;
        println!("FIFO_STATUS {name} {bounds}");
        println!("FIFO_SLICES {name} {report}");
    }
    Ok(())
}

#[test]
fn fifo_slices_bind_order_schedule_and_capture() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/trace-fifo-slices/paired");
    let raw = read_receipt(&dir, "fifo32-1", 0)?;
    let mut seen = BTreeSet::new();
    let (row, bounds) = fifo_slices(&raw, "fifo32", &mut seen)?;
    ensure!(bounds["status_only"]["traced_p99"] == 12_861_647);
    ensure!(bounds["allowed_except_peak"]["traced_p99"] == 8_407_721);
    ensure!(bounds["without_peak"]["traced_p99"] == 10_499_280);
    ensure!(row["windows"]["even"]["peak"]["generation"] == 14);
    ensure!(row["even_peak_status"] == json!([16_578_775, 3_449_530]));
    ensure!(fifo_slices(&raw, "fifo32", &mut seen).is_err());
    ensure!(fifo_slices(&raw, "fifo25", &mut BTreeSet::new()).is_err());
    let changed = raw.replacen("call-slices 1 1 ", "call-slices 1 0 ", 1);
    ensure!(raw != changed && fifo_slices(&changed, "fifo32", &mut BTreeSet::new()).is_err());
    Ok(())
}

#[path = "trace_fifo_drain.rs"]
mod fifo_drain;

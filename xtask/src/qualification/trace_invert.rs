// SPDX-License-Identifier: BSD-2-Clause
//! Private comparison. Never accept reversed order as an ordinary boot.
use super::*;
use crate::cmd_test::{self as host, PAIR_SIGNALS};

const LOADER: &str = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
const STOCK: &str = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";

pub(super) fn diagnostic(raw: &str, image: &str) -> Result<(Value, TimingKey)> {
    let suffix = match image {
        INVERT_IMAGE => INVERT_SUFFIX,
        FLIP_DIRECT_IMAGE | FRAME_FLIP_IMAGE => FLIP_DIRECT_SUFFIX,
        FLIP_BATCH_IMAGE => FLIP_BATCH_SUFFIX,
        _ => anyhow::bail!("unknown order image"),
    };
    for other in [INVERT_SUFFIX, FLIP_DIRECT_SUFFIX, FLIP_BATCH_SUFFIX] {
        ensure!(raw.matches(other).count() == usize::from(other == suffix));
    }
    let (loader, schedule) = if image == FRAME_FLIP_IMAGE {
        (SERIAL_LOADER, "serial20")
    } else {
        (LOADER, "stock")
    };
    ensure!(trace_image::parse(raw)
        .context("missing image")?
        .matches_pilot(loader, image));
    reject_placement(raw)?;
    let serial = checked_serial_body(raw)?;
    let marker = format!("{PAIR_SIGNALS}{suffix}");
    ensure!(serial.lines().any(|l| l == marker));
    // Normalize only the exact completion receipt for the common checks.
    // Keep all generations and timing fields in their original order.
    let normal = serial.replace(&marker, PAIR_SIGNALS);
    check_pilot_schedule(&normal, schedule)?;
    check_extra_work(&normal, Profile::Paired)?;
    let direct = host::peer_costs(&normal)?;
    ensure!(direct.get("direct_components").is_some());
    let batch = host::batch_costs(&normal)?;
    let combined = match image {
        FLIP_DIRECT_IMAGE | FRAME_FLIP_IMAGE => {
            host::ordered_notification_costs::<true, false>(&normal, true, false, false)
        }
        FLIP_BATCH_IMAGE => {
            host::ordered_notification_costs::<false, true>(&normal, true, false, false)
        }
        _ => host::ordered_notification_costs::<true, true>(&normal, true, false, false),
    }?
    .context("missing paired costs")?;
    let key = [
        host::timing_rows(&normal, "peer-ticks ")?,
        host::timing_rows(&normal, "batch-ticks ")?,
    ];
    let row = json!({"publication":direct,"batch":batch,"combined":combined});
    tests::reported_metrics(raw, row, key)
}

#[test]
#[ignore = "requires make qualification-trace-invert-replay"]
fn replay() -> Result<()> {
    compare(false)
}

#[test]
#[ignore = "requires make qualification-trace-cross-order-replay"]
fn cross_order() -> Result<()> {
    compare(true)
}

fn compare(cross: bool) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut profiles = vec![
        ("stock", STOCK, ""),
        ("invert", INVERT_IMAGE, INVERT_SUFFIX),
    ];
    if cross {
        profiles.extend([
            ("direct", FLIP_DIRECT_IMAGE, FLIP_DIRECT_SUFFIX),
            ("batch", FLIP_BATCH_IMAGE, FLIP_BATCH_SUFFIX),
        ]);
    }
    for &(prefix, image, suffix) in &profiles {
        let inverse = matches!(image, INVERT_IMAGE | FLIP_DIRECT_IMAGE);
        let batch_inverse = matches!(image, INVERT_IMAGE | FLIP_BATCH_IMAGE);
        for n in 1..=3 {
            let id = format!("{prefix}-{n}");
            let raw = read_receipt(&root.join("paired"), &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("missing image")?
                .matches_pilot(LOADER, image));
            let serial = framed_serial(&raw)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            for &(_, other, _) in &profiles {
                if other != image {
                    ensure!(diagnostic(&raw, other).is_err());
                }
            }
            let (costs, key) = if image != STOCK {
                ensure!(driver_measurements(&raw).is_err());
                for altered in [
                    raw.replace(suffix, ""),
                    raw.replace(image, STOCK),
                    raw.replace(suffix, &format!("{suffix}{suffix}")),
                    format!("PLACEMENT split paused main 11 8 100 8 2\n{raw}"),
                ] {
                    ensure!(
                        driver_measurements(&altered).is_err()
                            && diagnostic(&altered, image).is_err()
                    );
                }
                diagnostic(&raw, image)?
            } else {
                check_pilot_schedule(serial, "stock")?;
                driver_measurements(&raw)?
            };
            let direct = positions(&key[0].0, &key[0].1, inverse)?;
            let batch = positions(&key[1].0, &key[1].1, batch_inverse)?;
            let ipc = host::timing_rows(serial, "peer-ipc ")?;
            let call = positions(&ipc.0, &ipc.1, inverse)?;
            remember_capture(&mut seen, key, serial)?;
            println!(
                "ORDER {id} {}",
                json!({"direct":direct,"batch":batch,"direct_ipc":call,"costs":costs})
            );
        }
    }
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)
}

#[test]
fn inverted_positions_preserve_rank_and_swap_both_arms() -> Result<()> {
    let plain: Vec<_> = (1..=100).collect();
    let traced: Vec<_> = (101..=200).collect();
    let a = positions(&plain, &traced, false)?;
    let b = positions(&plain, &traced, true)?;
    for mode in ["plain", "traced"] {
        for i in 0usize..2 {
            assert_eq!(a[mode][i], b[mode][1 - i]);
            let rank = format!("{mode}_middle");
            let mut expected = a[&rank][i].clone();
            expected["position"] = json!(3 - expected["position"].as_i64().unwrap());
            assert_eq!(expected, b[&rank][i]);
        }
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Exact idle reply fast path with normal STATUS fallback.
use super::*;
use crate::cmd_test::qualification::trace_series::{FOLD, FOLD_DIRTY, FOLD_FAULT, FOLD_RX};

const RUNS: [&str; 10] = [
    "fold-1",
    "framegroup-1",
    "framegroup-2",
    "fold-2",
    "fold-3",
    "framegroup-3",
    "rx",
    "fault",
    "dirty",
    "restored",
];
const PARENT: &str = "c0d0eec3958b27a2e22a87f6b75fdfb840c7a8ec7ff4d98817e3de607a66a09b";
const RX_PARENT: &str = "a8532ded1cc9b2fb10b807c2f116c3c4e0cd2a3f3d8a6c4ce5c173c8ed55d062";
const BAD_BAUD: &str = "a0ecb6867eff9fe700cabd50b53c5164dde5b44601bef354613d0886b1c3702e";
const BAD_TAIL: &str = "73147d8e03da689ee986480af12481bbdc98a2ad056061de70918f5562b7158f";

fn builds(dir: &Path) -> Result<()> {
    for name in RUNS {
        let (image, parts) = match name.split('-').next() {
            Some("fold") => (FOLD, (PARENT, GROUP_DRAIN, FRAME_SERVICE)),
            Some("framegroup") => (FRAME_GROUP, (FRAME_REQUESTER, GROUP_DRAIN, FRAME_SERVICE)),
            Some("restored") => (SERIAL_STOCK, (REQUESTER, STOCK_DRAIN, STOCK_SERVICE)),
            Some("rx") => (FOLD_RX, (RX_PARENT, GROUP_DRAIN, FRAME_SERVICE)),
            Some("fault") => (FOLD_FAULT, (PARENT, GROUP_DRAIN, BAD_BAUD)),
            Some("dirty") => (FOLD_DIRTY, (PARENT, GROUP_DRAIN, BAD_TAIL)),
            _ => anyhow::bail!("unrecognized profile {name}"),
        };
        check_build(dir, name, image, Some(parts))?;
    }
    Ok(())
}

#[test]
#[ignore = "requires the complete folded STATUS rotation"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &RUNS)?;
    builds(&dir)?;
    let mut seen = period::previous()?;
    let previous = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-frame-period/paired");
    for n in 1..=3 {
        check_restored_capture(
            &previous,
            &format!("framegroup-{n}"),
            SERIAL_LOADER,
            FRAME_GROUP,
            &mut seen,
        )?;
    }
    check_restored_capture(
        &previous,
        "restored",
        SERIAL_LOADER,
        SERIAL_STOCK,
        &mut seen,
    )?;
    let [framegroup, fold] = screen_captures(
        &root,
        [
            ("framegroup", Some((SERIAL_LOADER, FRAME_GROUP))),
            ("fold", Some((SERIAL_LOADER, FOLD))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "stock", SERIAL_LOADER, FOLD_RX)?;
    check_status_faults(
        &dir,
        SERIAL_LOADER,
        &[
            ("fault", FOLD_FAULT, BAUD_FAILURE),
            ("dirty", FOLD_DIRTY, BAD_FRAME),
        ],
    )?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "FOLD_SCREEN {}",
        json!({"framegroup":framegroup,"fold":fold})
    );
    if std::env::var_os("TRACE_FOLD_SCREEN").is_some() {
        ensure!(fold == 3, "fold passed {fold}/3 full cost checks");
    }
    Ok(())
}

#[test]
fn reject_wrong_parent_or_fault() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/trace-fold/paired");
    builds(&dir)?;
    for (name, image, parent, service) in [
        ("fold-1", FOLD, FRAME_REQUESTER, FRAME_SERVICE),
        ("framegroup-2", FRAME_GROUP, PARENT, FRAME_SERVICE),
        ("dirty", FOLD_DIRTY, PARENT, BAD_BAUD),
        ("fault", FOLD_FAULT, PARENT, BAD_TAIL),
    ] {
        ensure!(check_build(&dir, name, image, Some((parent, GROUP_DRAIN, service))).is_err());
    }
    Ok(())
}

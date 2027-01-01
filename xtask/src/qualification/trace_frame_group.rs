// SPDX-License-Identifier: BSD-2-Clause
//! Full-frame STATUS register path crossed with grouped collector writes.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    FRAME_CONTROL, FRAME_GROUP, FRAME_GROUP_DIRTY, FRAME_GROUP_FAULT, FRAME_GROUP_RX, GROUP_IMAGE,
};

#[path = "trace_frame_five.rs"]
mod five;
#[path = "trace_frame_flip.rs"]
mod flip;
#[path = "trace_fold.rs"]
mod fold;
#[path = "trace_frame_phases.rs"]
mod phases;
#[path = "trace_trio.rs"]
mod trio;

const ORDER: [&str; 13] = [
    "framegroup-1",
    "frame-1",
    "group-1",
    "frame-2",
    "group-2",
    "framegroup-2",
    "group-3",
    "framegroup-3",
    "frame-3",
    "rx",
    "fault",
    "dirty",
    "restored",
];
const FRAME_REQUESTER: &str = "0007ff9d4147b992433871c724e3bf47ed62d35462fd9eca652ba1c6b12f5c87";
const FRAME_SERVICE: &str = "d5b2c951fe5b867c0cb0d9fd28af17c1143c3388c23aec6493c721bb33e9c4e8";
const STOCK_SERVICE: &str = "961f4408f81009d2e1fd5fdd123082aba66b83a64711b3ddcaa335fc8208fe08";

fn builds(dir: &Path) -> Result<()> {
    for name in ORDER {
        let (image, parts) = match name.split('-').next() {
            Some("framegroup") => (
                FRAME_GROUP,
                Some((FRAME_REQUESTER, GROUP_DRAIN, FRAME_SERVICE)),
            ),
            Some("frame") => (
                FRAME_CONTROL,
                Some((FRAME_REQUESTER, STOCK_DRAIN, FRAME_SERVICE)),
            ),
            Some("group") => (GROUP_IMAGE, Some((REQUESTER, GROUP_DRAIN, STOCK_SERVICE))),
            Some("restored") => (SERIAL_STOCK, Some((REQUESTER, STOCK_DRAIN, STOCK_SERVICE))),
            Some("rx") => (FRAME_GROUP_RX, None),
            Some("fault") => (FRAME_GROUP_FAULT, None),
            Some("dirty") => (FRAME_GROUP_DIRTY, None),
            _ => anyhow::bail!("unknown profile {name}"),
        };
        check_build(dir, name, image, parts)?;
    }
    Ok(())
}

fn check_build(
    dir: &Path,
    name: &str,
    image: &str,
    parts: Option<(&str, &str, &str)>,
) -> Result<()> {
    ensure!(
        fs::read_to_string(dir.join(format!("{name}.sha256")))?
            == format!("{image}  _build/qemu_virt_aarch64/agentos.img\n"),
        "wrong image {name}"
    );
    if let Some((requester, drain, service)) = parts {
        let expected = format!(
            "{requester}  _build/qemu_virt_aarch64/child_spawn_parent.elf\n\
                                 {drain}  _build/qemu_virt_aarch64/log_drain.elf\n\
                                 {service}  _build/qemu_virt_aarch64/serial_pd.elf\n"
        );
        ensure!(
            fs::read_to_string(dir.join(format!("{name}.elf")))? == expected,
            "wrong linked binaries {name}"
        );
    }
    Ok(())
}

#[path = "trace_frame_period.rs"]
mod period;

fn prior() -> Result<BTreeSet<CaptureKey>> {
    let mut seen = group37::prior()?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let dir = base.join("trace-group37/paired");
    for i in 1..=3 {
        check_restored_capture(
            &dir,
            &format!("group-{i}"),
            SERIAL_LOADER,
            GROUP_IMAGE,
            &mut seen,
        )?;
        check_restored_capture(
            &base.join("trace-status-frame/paired"),
            &format!("trial-{i}"),
            "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e",
            "570cf0291b76526a4f04897a973a90faf9eed5bc301239a388c4f09733ade20a",
            &mut seen,
        )?;
    }
    check_restored_capture(&dir, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    Ok(seen)
}

#[test]
#[ignore = "requires make qualification-trace-frame-group-replay"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &ORDER)?;
    builds(&dir)?;
    let mut seen = prior()?;
    let [frame, group, joint] = screen_captures(
        &root,
        [
            ("frame", Some((SERIAL_LOADER, FRAME_CONTROL))),
            ("group", Some((SERIAL_LOADER, GROUP_IMAGE))),
            ("framegroup", Some((SERIAL_LOADER, FRAME_GROUP))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "stock", SERIAL_LOADER, FRAME_GROUP_RX)?;
    check_status_faults(
        &dir,
        SERIAL_LOADER,
        &[
            ("fault", FRAME_GROUP_FAULT, BAUD_FAILURE),
            ("dirty", FRAME_GROUP_DIRTY, BAD_FRAME),
        ],
    )?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "FRAME_GROUP_SCREEN {}",
        json!({"frame":frame,"group":group,"framegroup":joint})
    );
    if std::env::var_os("FRAME_GROUP_SCREEN").is_some() {
        ensure!(joint == 3, "framegroup passed {joint}/3 full cost checks");
    }
    Ok(())
}

#[test]
fn reject_substituted_builds_and_controls() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/trace-frame-group");
    let dir = root.join("paired");
    let order = fs::read_to_string(root.join("order"))?;
    unblock::check_launches(&order, &ORDER)?;
    ensure!(unblock::check_launches(&order.replace("frame-3", "framegroup-3"), &ORDER).is_err());
    let tmp = tempfile::tempdir()?;
    for file in fs::read_dir(&dir)? {
        let file = file?;
        if matches!(
            file.path().extension().and_then(|x| x.to_str()),
            Some("elf" | "sha256")
        ) {
            fs::copy(file.path(), tmp.path().join(file.file_name()))?;
        }
    }
    builds(tmp.path())?;
    for (src, dst) in [
        ("frame-1.elf", "framegroup-1.elf"),
        ("group-1.elf", "framegroup-2.elf"),
        ("dirty.sha256", "fault.sha256"),
    ] {
        fs::copy(dir.join(src), tmp.path().join(dst))?;
        ensure!(builds(tmp.path()).is_err());
        fs::copy(dir.join(dst), tmp.path().join(dst))?;
    }
    let mut seen = prior()?;
    let earlier = root.parent().unwrap().join("trace-group37/paired");
    ensure!(
        check_restored_capture(&earlier, "group-1", SERIAL_LOADER, GROUP_IMAGE, &mut seen).is_err()
    );
    Ok(())
}

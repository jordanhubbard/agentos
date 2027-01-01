// SPDX-License-Identifier: BSD-2-Clause
//! Separate the grouped collector and endpoint schedule from their combination.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    GROUP37_IMAGE, GROUP37_RX, GROUP_IMAGE, SERIAL37_IMAGE,
};

const ORDER: [&str; 11] = [
    "group37-1",
    "serial37-1",
    "group-1",
    "serial37-2",
    "group-2",
    "group37-2",
    "group-3",
    "group37-3",
    "serial37-3",
    "rx",
    "restored",
];

fn builds(root: &Path) -> Result<()> {
    let dir = root.join("paired");
    for name in ORDER {
        let (image, drain) = match name.split('-').next() {
            Some("group37") => (GROUP37_IMAGE, GROUP_DRAIN),
            Some("serial37") => (SERIAL37_IMAGE, STOCK_DRAIN),
            Some("group") => (GROUP_IMAGE, GROUP_DRAIN),
            Some("rx") => (GROUP37_RX, ""),
            Some("restored") => (SERIAL_STOCK, STOCK_DRAIN),
            _ => anyhow::bail!("unexpected launch {name}"),
        };
        ensure!(
            fs::read_to_string(dir.join(format!("{name}.sha256")))?
                == format!("{image}  _build/qemu_virt_aarch64/agentos.img\n"),
            "wrong image for {name}"
        );
        if name != "rx" {
            let expected = format!(
                "{REQUESTER}  _build/qemu_virt_aarch64/child_spawn_parent.elf\n\
                 {drain}  _build/qemu_virt_aarch64/log_drain.elf\n"
            );
            ensure!(
                fs::read_to_string(dir.join(format!("{name}.elf")))? == expected,
                "wrong requester or collector for {name}"
            );
        }
    }
    Ok(())
}

pub(super) fn prior() -> Result<BTreeSet<CaptureKey>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut seen = serial37::controls()?;
    let dir = base.join("trace-serial37/paired");
    for n in 1..=3 {
        check_restored_capture(
            &base.join("trace-prefix/paired"),
            &format!("group-{n}"),
            SERIAL_LOADER,
            GROUP_IMAGE,
            &mut seen,
        )?;
        let raw = read_receipt(&dir, &format!("serial37-{n}"), 0)?;
        ensure!(trace_image::parse(&raw)
            .context("previous serial37 image")?
            .matches_pilot(SERIAL_LOADER, SERIAL37_IMAGE));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "serial37")?;
        remember_capture(&mut seen, driver_measurements(&raw)?.1, serial)?;
        check_restored_capture(
            &dir,
            &format!("stock-{n}"),
            SERIAL_LOADER,
            SERIAL_STOCK,
            &mut seen,
        )?;
    }
    check_restored_capture(&dir, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    Ok(seen)
}

#[test]
#[ignore = "requires make qualification-trace-group37-replay"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &ORDER)?;
    builds(&root)?;
    let mut seen = prior()?;
    let [schedule, collector, joint] = screen_captures(
        &root,
        [
            ("serial37", Some((SERIAL_LOADER, SERIAL37_IMAGE))),
            ("group", Some((SERIAL_LOADER, GROUP_IMAGE))),
            ("group37", Some((SERIAL_LOADER, GROUP37_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "group37", SERIAL_LOADER, GROUP37_RX)?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "GROUP37_SCREEN {}",
        json!({"serial37":schedule,"group":collector,"group37":joint})
    );
    if std::env::var_os("GROUP37_SCREEN").is_some() {
        ensure!(joint == 3, "group37 passed {joint} of 3 full cost checks");
    }
    Ok(())
}

#[test]
fn reject_recycled_controls() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut seen = prior()?;
    for (suite, profile) in [
        ("trace-serial37", "serial37"),
        ("trace-group", "group"),
        ("trace-joined", "group"),
        ("trace-deep-group", "group"),
        ("trace-prefix", "group"),
    ] {
        let raw = read_receipt(&base.join(suite).join("paired"), &format!("{profile}-1"), 0)?;
        let serial = framed_serial(&raw)?;
        let key = driver_measurements(&raw)?.1;
        ensure!(
            remember_capture(&mut seen, key, serial).is_err(),
            "reused {suite}"
        );
    }
    Ok(())
}

#[test]
fn reject_swapped_links_and_schedule() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/trace-group37");
    let dir = base.join("paired");
    let scratch = tempfile::tempdir()?;
    let tmp = scratch.path().join("paired");
    fs::create_dir(&tmp)?;
    for name in ORDER {
        for ext in ["sha256", "elf"] {
            if name == "rx" && ext == "elf" {
                continue;
            }
            let file = format!("{name}.{ext}");
            fs::copy(dir.join(&file), tmp.join(file))?;
        }
    }
    builds(scratch.path())?;
    for file in ["serial37-1.elf", "serial37-1.sha256", "group-1.sha256"] {
        let target = tmp.join(
            file.replace("serial37-", "group37-")
                .replace("group-", "group37-"),
        );
        fs::copy(dir.join(file), &target)?;
        ensure!(builds(scratch.path()).is_err());
        fs::copy(dir.join(target.file_name().unwrap()), target)?;
    }
    let raw = read_receipt(&dir, "group37-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "group37")?;
    ensure!(check_pilot_schedule(serial, "stock").is_err());
    ensure!(check_pilot_schedule(&serial.replace("1480/37000", "1480/37001"), "group37").is_err());
    let order = fs::read_to_string(base.join("order"))?;
    unblock::check_launches(&order, &ORDER)?;
    ensure!(unblock::check_launches(&order.replace("group37-3", "group-3"), &ORDER).is_err());
    Ok(())
}

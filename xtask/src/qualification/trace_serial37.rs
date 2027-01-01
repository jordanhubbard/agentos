// SPDX-License-Identifier: BSD-2-Clause
//! One private 4% serial schedule. The two controls use older images.
use super::*;
use crate::cmd_test::qualification::trace_series::{ASYMMETRIC_IMAGE, SERIAL37_IMAGE, SERIAL37_RX};

// The root scheduling parameters may differ, but these two PDs must be
// byte-identical in all measured arms and the final restoration.
fn verify_builds(root: &Path) -> Result<()> {
    let dir = root.join("paired");
    let links = format!(
        "{REQUESTER}  _build/qemu_virt_aarch64/child_spawn_parent.elf\n\
         {STOCK_DRAIN}  _build/qemu_virt_aarch64/log_drain.elf\n"
    );
    for name in ORDER {
        let image = match name.split('-').next() {
            Some("stock" | "restored") => SERIAL_STOCK,
            Some("asym") => ASYMMETRIC_IMAGE,
            Some("serial37") => SERIAL37_IMAGE,
            Some("rx") => SERIAL37_RX,
            _ => anyhow::bail!("unknown launch {name}"),
        };
        let receipt = fs::read_to_string(dir.join(format!("{name}.sha256")))?;
        ensure!(
            receipt == format!("{image}  _build/qemu_virt_aarch64/agentos.img\n"),
            "wrong built image for {name}"
        );
        if name != "rx" {
            ensure!(
                fs::read_to_string(dir.join(format!("{name}.elf")))? == links,
                "requester or collector changed in {name}"
            );
        }
    }
    Ok(())
}

const ORDER: [&str; 11] = [
    "serial37-1",
    "asym-1",
    "stock-1",
    "asym-2",
    "stock-2",
    "serial37-2",
    "stock-3",
    "serial37-3",
    "asym-3",
    "rx",
    "restored",
];

pub(super) fn controls() -> Result<BTreeSet<CaptureKey>> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut seen = prior_four_controls()?;
    let dir = base.join("trace-four/paired");
    for name in ["stock-1", "stock-2", "stock-3", "restored"] {
        check_restored_capture(&dir, name, SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    }
    let dir = base.join("trace-asymmetric/paired");
    for name in ["asym-1", "asym-2", "asym-3"] {
        let raw = read_receipt(&dir, name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("previous asym image")?
            .matches_pilot(SERIAL_LOADER, ASYMMETRIC_IMAGE));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "asym")?;
        remember_capture(&mut seen, driver_measurements(&raw)?.1, serial)?;
    }
    Ok(seen)
}

// Each generation contributes once. Rows are traced first, then plain first.
// Columns are neither batch >=25ms, only first, only second, then both.
// Keep the same absolute cut across all periods. This is elapsed time,
// including descheduling, and cannot identify a particular kernel refill.
pub(super) fn paired_delays(plain: &[u32], traced: &[u32]) -> Result<[[usize; 4]; 2]> {
    ensure!(plain.len() == 100 && traced.len() == 100);
    let mut counts = [[0; 4]; 2];
    for (i, (&p, &t)) in plain.iter().zip(traced).enumerate() {
        let (first, second) = if i % 2 == 0 { (t, p) } else { (p, t) };
        let slow = |n| usize::from(n >= 25 * 62_500);
        counts[i % 2][slow(first) + 2 * slow(second)] += 1;
    }
    Ok(counts)
}

#[test]
fn position_and_inclusive_boundary() -> Result<()> {
    let mut p = [1; 100];
    let mut t = [1; 100];
    let cut = 25 * 62_500;
    p[..6].copy_from_slice(&[cut - 1, cut, cut, cut, cut, cut - 1]);
    t[..6].copy_from_slice(&[cut, cut - 1, cut, cut, cut - 1, cut - 1]);
    ensure!(paired_delays(&p, &t)? == [[47, 1, 1, 1], [48, 1, 0, 1]]);
    ensure!(paired_delays(&p[..99], &t).is_err());
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-serial37-replay"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &ORDER)?;
    verify_builds(&root)?;
    let mut seen = controls()?;
    let [stock, reference, candidate] = screen_captures(
        &root,
        [
            ("stock", Some((SERIAL_LOADER, SERIAL_STOCK))),
            ("asym", Some((SERIAL_LOADER, ASYMMETRIC_IMAGE))),
            ("serial37", Some((SERIAL_LOADER, SERIAL37_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "serial37", SERIAL_LOADER, SERIAL37_RX)?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!(
        "SERIAL37_SCREEN {}",
        json!({"stock":stock,"asym":reference,"serial37":candidate})
    );
    if std::env::var_os("SERIAL37_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "serial37 passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

#[test]
fn reject_changed_binding_and_order() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/trace-serial37");
    let raw = read_receipt(&base.join("paired"), "serial37-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "serial37")?;
    for profile in ["asym", "stock", "deep", "serial20"] {
        ensure!(check_pilot_schedule(serial, profile).is_err());
    }
    for (old, new) in [
        ("1480/37000", "1481/37000"),
        ("1480/37000", "1480/37001"),
        ("4000/100000 1480/37000", "1480/37000 4000/100000"),
        ("56/56/56 flags", "56/8/56 flags"),
        ("flags 0/0/0", "flags 0/1/0"),
    ] {
        let changed = serial.replace(old, new);
        ensure!(changed != serial && check_pilot_schedule(&changed, "serial37").is_err());
    }
    let order = fs::read_to_string(base.join("order"))?;
    unblock::check_launches(&order, &ORDER)?;
    ensure!(unblock::check_launches(&order.replace("asym-1", "stock-1"), &ORDER).is_err());
    Ok(())
}

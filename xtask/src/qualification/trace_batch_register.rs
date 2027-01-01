// SPDX-License-Identifier: BSD-2-Clause
//! Archived comparison only. Keep the two rejected builds outside the rotation.
use super::*;
use crate::cmd_test::qualification::trace_series::{
    boot_sections, failure_serial, REG_FAULT, REG_IMAGE, REG_INITIAL, REG_REFUSED, REG_RX,
};
const ORDER: [&str; 8] = [
    "regbatch-1",
    "five-1",
    "five-2",
    "regbatch-2",
    "regbatch-3",
    "five-3",
    "rx",
    "restored",
];
const MARKER: &str = "[child-spawn-parent] lab compact batch parity 2 malformed 10";
const STATUS: &str = "[child-spawn-parent] PL011 status replies verified v1";
const CLIENT: &str = "cf71a1234882ed15ec5ad57bf9da6b1753b7266f76c14d688dd0051c2cc2fb87";
const DRAIN: &str = "f9873c45558a3707dd30ef8acea4a33b4d261441c27445c55437da2a6437fd3e";
const SERVICE: &str = "1b5ef24534ab525b1541865eeb5e1fabd9f29bd593b85fe7ebeaffc665f641e1";

fn parity(serial: &str) -> Result<()> {
    ensure!(
        serial
            .lines()
            .filter(|l| l.contains("compact batch") || l.contains("PL011 status replies"))
            .eq([MARKER, STATUS]),
        "missing, extra or misplaced batch parity receipt"
    );
    Ok(())
}

fn rejected(root: &Path) -> Result<()> {
    let refused = root.join("refused");
    unblock::check_launches(&fs::read_to_string(refused.join("order"))?, &ORDER[..7])?;
    check_build(
        &refused,
        "rx",
        REG_REFUSED,
        Some((
            "6919cdbb848ed6f267147ecdde734ce5e1cd72e1e4153e9c4a055a1111820fde",
            DRAIN,
            SERVICE,
        )),
    )?;
    let raw = read_receipt(&refused, "rx", 2)?;
    ensure!(trace_image::parse(&raw)
        .context("refused RX")?
        .matches_pilot(LOADER, REG_REFUSED));
    let (serial, verdict) = boot_sections(&raw)?;
    parity(serial)?;
    let reason = "missing, misplaced or conflicting serial isolation evidence";
    ensure!(verdict == format!("FAIL [board=qemu_virt_aarch64]: {reason}"));
    ensure!(
        crate::cmd_test::check_rx_checkpoints(serial, true)
            .unwrap_err()
            .to_string()
            == reason
    );
    crate::cmd_test::check_rx_checkpoints(&serial.replacen(&format!("{MARKER}\n"), "", 1), true)?;
    let initial = root.join("initial");
    unblock::check_launches(&fs::read_to_string(initial.join("order"))?, &["regbatch-1"])?;
    for (dir, name, image, parts, reason) in [
        (
            initial.join("paired"),
            "regbatch-1",
            REG_INITIAL,
            (
                "2179decbb9bc995d9e98b45dee3c87ac84b96a28dff693270a27a3ed561478c0",
                DRAIN,
                SERVICE,
            ),
            "unexpected idle slot status",
        ),
        (
            root.join("fault"),
            "corrupt",
            REG_FAULT,
            (
                CLIENT,
                DRAIN,
                "5b81032e218b753c561a3ca24042e2bdbd355128295741fc76aa58564c84013e",
            ),
            "compact batch shape",
        ),
    ] {
        check_build(&dir, name, image, Some(parts))?;
        let raw = read_receipt(&dir, name, 2)?;
        ensure!(trace_image::parse(&raw)
            .context("failed image")?
            .matches_pilot(LOADER, image));
        let serial = failure_serial(&raw, &format!("[child-spawn-parent] FAIL {reason}"))
            .context("wrong rejection")?;
        ensure!(!serial.contains(MARKER));
    }
    Ok(())
}

#[test]
#[ignore = "requires the paired rotation, RX and fault capture"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    rejected(&root)?;
    let dir = root.join("paired");
    unblock::check_launches(&fs::read_to_string(root.join("retry-order"))?, &ORDER[6..])?;
    let mut seen = prior_trio()?;
    for (suite, order) in [
        ("fifo16", &RUNS[..6]),
        ("serial-half", &half::ORDERED[..6]),
        (
            "requester-half",
            &["rqhalf-1", "five-1", "five-2", "rqhalf-2"][..],
        ),
    ] {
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
    let mut passes = [0usize; 2];
    for name in ORDER {
        let (image, parts) = match name {
            "rx" => (
                REG_RX,
                (
                    "ea116f446ce05f7b290e7677c9ad2eaf479fc45c7c68867050f19cd2aa506976",
                    DRAIN,
                    SERVICE,
                ),
            ),
            "restored" => (STOCK, ORIGINAL),
            _ if name.starts_with("five-") => (TRIO_CONTROL, TIMED),
            _ => (REG_IMAGE, (CLIENT, DRAIN, SERVICE)),
        };
        check_build(&dir, name, image, Some(parts))?;
        let raw = read_receipt(&dir, name, 0)?;
        if name == "rx" {
            let serial = rx_serial(&raw)?;
            let probe = MARKER.replace("lab ", "probe ");
            ensure!(serial.contains(&probe));
            parity(&serial.replacen(&probe, MARKER, 1))?;
        } else if name != "restored" {
            let serial = framed_serial(&raw)?;
            ensure!(trace_image::parse(&raw)
                .context("timed image")?
                .matches_pilot(LOADER, image));
            check_pilot_schedule(serial, "five")?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            ensure!(!serial.contains("release-edge"));
            let compact = image == REG_IMAGE;
            let (row, key) = if compact {
                parity(serial)?;
                ensure!(
                    driver_measurements(&raw).unwrap_err().to_string()
                        == "experimental transport excluded from qualification"
                );
                // Strip only the independently verified lab line for private costing.
                driver_measurements(&raw.replacen(&format!("{MARKER}\n"), "", 1))?
            } else {
                ensure!(!raw.contains("compact batch"));
                driver_measurements(&raw)?
            };
            let drains = crate::cmd_test::drain_ticks(serial, true)?;
            println!("SERIAL_PEAK {name} {}", half::peaks(&key, &drains)?);
            remember_capture(&mut seen, key, serial)?;
            println!("PILOT {name} {row}");
            if ["publication", "batch", "combined"]
                .iter()
                .all(|scope| row[scope]["within_cost_target"] == true)
            {
                passes[usize::from(compact)] += 1;
            }
        }
    }
    let [control, candidate] = passes;
    replay_rx(&root, "five", LOADER, REG_RX)?;
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    let fault = root.join("fault");
    check_build(&fault, "restored", STOCK, Some(ORIGINAL))?;
    check_restored_capture(&fault, "restored", LOADER, STOCK, &mut seen)?;
    println!("REGISTER five={control}/3 regbatch={candidate}/3");
    ensure!(
        candidate == 3 || std::env::var_os("REGBATCH_SCREEN").is_none(),
        "compact batch missed strict costs"
    );
    Ok(())
}

#[test]
fn bind_parity_to_one_completed_probe() -> Result<()> {
    let ok = format!("{MARKER}\n{STATUS}");
    parity(&ok)?;
    for bad in [
        STATUS.to_owned(),
        format!("{MARKER}\n{ok}"),
        format!("{STATUS}\n{MARKER}"),
        ok.replace("10", "9"),
        ok.replace("2 malformed", "1 malformed"),
    ] {
        ensure!(parity(&bad).is_err());
    }
    Ok(())
}

#[test]
fn failed_images_cannot_report_stock_success() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{read_boot, Profile};
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/trace-batch-register");
    rejected(&root)?;
    let tmp = tempfile::tempdir()?;
    for (dir, name) in [
        ("refused", "rx"),
        ("initial/paired", "regbatch-1"),
        ("fault", "corrupt"),
    ] {
        let raw = read_receipt(&root.join(dir), name, 2)?;
        fs::write(tmp.path().join("1.log"), raw.replace(MARKER, ""))?;
        for rc in ["2\n", "0\n"] {
            fs::write(tmp.path().join("1.rc"), rc)?;
            let error = read_boot(tmp.path(), 1, &mut BTreeSet::new(), Profile::Paired)
                .err()
                .context("private image admitted")?;
            ensure!(error.to_string().contains("private period image"));
        }
    }
    Ok(())
}

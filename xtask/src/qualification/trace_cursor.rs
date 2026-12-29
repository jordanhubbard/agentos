// SPDX-License-Identifier: BSD-2-Clause
//! Check producer alignment against the records the collector actually emitted.
use super::*;

const PROBE: &str = "trace cursor coverage 100 odd 98 spans 2 wraps";
const TAG: &str = "[child_spawn_parent]\x1b[0m ";

fn cursor_profile(serial: &str) -> Result<Vec<usize>> {
    let mut records = serial.lines().filter_map(|line| {
        line.strip_prefix("\x1b[36m")
            .unwrap_or(line)
            .strip_prefix(TAG)
    });
    let ready = records.next().context("collector startup")?;
    ensure!(ready == "pressure collector ready");
    let mut cursor = ready.len() + 1;
    let mut wraps = Vec::new();
    for generation in 1..=100 {
        let peer = records.next().context("missing direct event")?;
        let batch = records.next().context("missing decision line")?;
        ensure!(format!("{TAG}{peer}") == crate::cmd_test::peer_record(generation));
        ensure!(format!("{TAG}{batch}") == crate::cmd_test::batch_record(generation));
        let bytes = peer.len() + batch.len() + 2;
        ensure!(cursor % 2 == 1 && bytes == 94);
        if cursor + bytes > 4080 {
            wraps.push(generation);
        }
        cursor = (cursor + bytes) % 4080;
    }
    ensure!(wraps == [44, 87] && cursor == 1265);
    Ok(wraps)
}

fn check_probe(serial: &str) -> Result<()> {
    ensure!(serial
        .lines()
        .filter(|line| line.contains("trace cursor coverage"))
        .eq([PROBE]));
    cursor_profile(serial)?;
    Ok(())
}

#[test]
fn cursor_receipts() -> Result<()> {
    let mut serial = format!("{TAG}pressure collector ready\n");
    for generation in 1..=100 {
        serial.push_str(&crate::cmd_test::peer_record(generation));
        serial.push('\n');
        serial.push_str(&crate::cmd_test::batch_record(generation));
        serial.push('\n');
    }
    ensure!(check_probe(&serial).is_err());
    serial.push_str(PROBE);
    check_probe(&serial)?;
    for bad in [
        serial.replace("ready", "ready "),
        serial.replace("peer 044", "peer 043"),
        serial.replace("batch 087", "batch 088"),
        serial.replace("98 spans", "99 spans"),
        format!("{serial}\n{PROBE}"),
    ] {
        ensure!(check_probe(&bad).is_err());
    }
    Ok(())
}

fn evaluate() -> Result<usize> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
    let even = "ad4353a66321f1bb0896a4b68d653454d8e63575b8efa429182c25ef60678a8b";
    let peel = "b53699d122ec7d96b4ef7b642044dd8e74936ad395e2f9767d8fd14896788140";
    let mut seen = BTreeSet::new();
    // Two initial controls used the header before the optional odd path
    // was added. Check them separately and never pool the two images.
    let early = "7b7780622709ad37cfc6dca9510a7a6f3d6079c4d740388c8923a8293253598a";
    for name in ["even-1", "even-2"] {
        let raw = read_receipt(&dir.join("early"), name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("early control identity")?
            .matches_pilot(loader, early));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "stock")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        cursor_profile(serial)?;
        let (row, key) = driver_measurements(&raw)?;
        remember_capture(&mut seen, key, serial)?;
        println!("EARLY {name} {row}");
    }
    let raw = read_receipt(&dir.join("paired"), "probe", 0)?;
    ensure!(trace_image::parse(&raw)
        .context("cursor identity")?
        .matches_pilot(loader, CURSOR_IMAGE));
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    check_probe(serial)?;
    let (_, key) = tests::replay_diagnostic(&raw, serial)?;
    remember_capture(&mut seen, key, serial)?;
    let images = [("stock", stock), ("even", even), ("peel", peel)];
    for (name, _) in images {
        for n in 1..=3 {
            let log = read_receipt(&dir.join("paired"), &format!("{name}-{n}"), 0)?;
            cursor_profile(framed_serial(&log)?)?;
        }
    }
    let [base, control, candidate] = screen_captures(
        &dir,
        images.map(|(name, image)| (name, Some((loader, image)))),
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    for (name, rx) in [
        (
            "even-rx",
            "464d59c0a110e139ed2717283581d86866e050cc00f5213fcc10784008e62cf5",
        ),
        (
            "peel-rx",
            "f29950f2c7a5ebf3eae7a6ee5f6677097a4e9383ce8186518bd9bece690d7a92",
        ),
    ] {
        replay_rx_capture(&dir, name, "stock", loader, rx)?;
    }
    replay_restoration(&dir, loader, stock, &mut seen)?;
    check_restored_boot(&dir, "peel-restore", loader, stock, &mut seen)?;
    check_restored_boot(&dir, "final-restore", loader, stock, &mut seen)?;
    println!(
        "CURSOR_SCREEN {}",
        json!({"stock":base,"byte_fallback":control,"peel":candidate,"odd":100,"wraps":[44,87]})
    );
    Ok(candidate)
}

#[test]
#[ignore = "requires Arm cursor, paired, RX and restoration logs"]
fn replay_cursor() -> Result<()> {
    evaluate().map(|_| ())
}

#[test]
#[ignore = "requires all three odd-address trials within cost"]
fn screen_cursor() -> Result<()> {
    let passed = evaluate()?;
    ensure!(passed == 3, "odd-address cost passes {passed}/3");
    Ok(())
}

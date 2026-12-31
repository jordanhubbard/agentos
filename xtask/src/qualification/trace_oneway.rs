// SPDX-License-Identifier: BSD-2-Clause
//! Private PL011 progress checks. Keep the listener independent of the
//! endpoint under test. A partial HINT sequence can never prove progress.
use super::*;

const LOADER: &str = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
const STOCK: &str = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
const PROBE: &str = "[xtask:test] lab serial progress probe v2";
const SEND: &str = "[child-spawn-parent] lab Send progress v2";
const CALL: &str = "[child-spawn-parent] lab Call progress v2";

fn observation(dir: &Path, name: &str, image: &str, rc: u32, marker: &str) -> Result<String> {
    let raw = read_receipt(dir, name, rc)?;
    ensure!(trace_image::parse(&raw)
        .context("missing image")?
        .matches_pilot(LOADER, image));
    let (serial, _) = boot_sections(&raw)?;
    ensure!(raw
        .lines()
        .filter(|l| l.contains("serial progress probe"))
        .eq([PROBE]));
    ensure!(serial
        .lines()
        .filter(|l| l.starts_with("[child-spawn-parent] lab "))
        .eq((rc == 0).then_some(marker)));
    ensure!(driver_measurements(&raw).is_err());
    Ok(raw)
}

fn progress(
    dir: &Path,
    name: &str,
    image: &str,
    profile: &str,
    marker: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    let raw = observation(dir, name, image, 0, marker)?;
    let serial = framed_serial(&raw)?;
    ensure!(std::fs::read(dir.join(format!("{name}.stages")))? == b"104\n105\n106\n107\n108\n");
    check_pilot_schedule(serial, profile)?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (_, key) = tests::replay_diagnostic(&raw, serial)?;
    remember_capture(seen, key, serial)?;
    println!("ONEWAY {name} completed");
    Ok(())
}

fn timeout(raw: &str, stages: &[u8]) -> Result<()> {
    let (serial, verdict) = boot_sections(raw)?;
    ensure!(
        verdict
            == include_str!(
                "../../../docs/qualification/dec31/trace-deep-irq/oneway/final/timeout.txt"
            )
            .trim_end()
    );
    ensure!(verdict
        .starts_with("FAIL [board=qemu_virt_aarch64]: timeout after 60s waiting for all markers"));
    ensure!(serial.lines().any(|l| l == "agentOS boot complete"));
    ensure!(serial
        .lines()
        .any(|l| l == "[serial_pd] PL011 UART ready — 115200 8N1"));
    ensure!(!serial.contains("[child-spawn-parent] FAIL") && !serial.contains("peer-ticks "));
    ensure!(
        stages == b"104\n105\n106\n",
        "expected Send return and no follow-up return"
    );
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-oneway-replay"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("oneway/final");
    let mut seen = BTreeSet::new();
    progress(
        &dir,
        "deep-send",
        "410b3fba74331f4e4f146f1551f8fb605c23eb23d78caac8e071cbfc6a3e7376",
        "deep",
        SEND,
        &mut seen,
    )?;
    progress(
        &dir,
        "irq-call",
        "3cc754bcf476d401e6f91dcd1a0860151c02c727a444e413e656b5285cddb156",
        "deepirq",
        CALL,
        &mut seen,
    )?;
    progress(
        &dir,
        "stock-send",
        "fc7462c7add1bfdea1aca02bb3935e477e3ed0227cb2fe257ba20b8e58a4b6dd",
        "stock",
        SEND,
        &mut seen,
    )?;
    let raw = observation(
        &dir,
        "irq-send",
        "f9608fe933b1eefbec2a6525352d1fc209898d58df449f9ab8a0c84d2270aca8",
        2,
        SEND,
    )?;
    let stages = std::fs::read(dir.join("irq-send.stages"))?;
    timeout(&raw, &stages)?;
    ensure!(timeout(&raw, b"104\n105\n").is_err());
    ensure!(timeout(&raw, b"104\n105\n106\n107\n").is_err());
    ensure!(timeout(
        &raw.replace("timeout after 60s", "timeout after 59s"),
        &stages
    )
    .is_err());
    check_restored_capture(&dir, "restored", LOADER, STOCK, &mut seen)?;
    println!("ONEWAY irq-send failed after Send returned, before follow-up Call returned");
    ensure!(
        std::env::var_os("ONEWAY_SCREEN").is_none(),
        "IRQ-bound serial service failed one-way progress"
    );
    Ok(())
}

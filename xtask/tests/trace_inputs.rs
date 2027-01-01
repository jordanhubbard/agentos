// SPDX-License-Identifier: BSD-2-Clause
//! Launch only after Make has built and checked the paired pressure board.
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
#[ignore = "requires make test-trace-inputs and a paired Arm image"]
fn changed_board_cannot_pass() -> Result<()> {
    let run = tempfile::tempdir()?;
    let log = run.path().join("boot.log");
    let out = fs::File::create(&log)?;
    let mut child = Command::new("timeout")
        .args(["-k", "10", "340"])
        .arg(env!("CARGO_BIN_EXE_xtask"))
        .args([
            "qemu-test",
            "--board",
            "qemu_virt_aarch64",
            "--guest-os",
            "none",
            "--no-build",
            "--assert-child-spawn",
            "--timeout-secs",
            "300",
        ])
        .env("AOS_TRACE_BATCH", "2")
        .env("TMPDIR", run.path())
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .stdout(out.try_clone()?)
        .stderr(out)
        .spawn()?;

    // Always reap the bounded command, even if injection failed. Only touch
    // the staging directory under this test's private TMPDIR.
    let injected = (|| -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(60);
        while !fs::read_to_string(&log)?.contains("[xtask:test] QEMU pid=") {
            ensure!(
                child.try_wait()?.is_none() && Instant::now() < deadline,
                "missing QEMU launch"
            );
            thread::sleep(Duration::from_millis(100));
        }
        // Allow the loader to consume the image. The two guest markers
        // below independently require a complete run despite replacement.
        thread::sleep(Duration::from_secs(2));
        let mut dirs = fs::read_dir(run.path())?.collect::<std::io::Result<Vec<_>>>()?;
        dirs.retain(|d| {
            d.file_name()
                .as_encoded_bytes()
                .starts_with(b"agentos-trace-")
        });
        ensure!(dirs.len() == 1 && dirs[0].file_type()?.is_dir());
        let image = dirs[0].path().join("_build/qemu_virt_aarch64/agentos.img");
        ensure!(image.is_file());
        let replacement = run.path().join("replacement");
        fs::write(&replacement, b"changed")?;
        fs::rename(replacement, image)?;
        Ok(())
    })();
    let status = child.wait()?;
    let capture = fs::read_to_string(log)?;
    println!("{capture}");
    injected.context("replace private system image")?;
    ensure!(status.code() == Some(1), "unexpected board status {status}");
    ensure!(capture.contains("[child-spawn-parent] OK: 100 paired serial samples below one second"));
    ensure!(capture.contains("[rt] child-spawn: expected withheld-page fault verified"));
    ensure!(
        capture.contains("FAIL [board=qemu_virt_aarch64]: staged trace inputs changed during boot")
    );
    ensure!(!capture.contains("PASS [board="));
    Ok(())
}

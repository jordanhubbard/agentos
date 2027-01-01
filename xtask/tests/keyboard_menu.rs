// SPDX-License-Identifier: BSD-2-Clause
//! Use the real terminal command with disposable regular files only.
#![cfg(target_os = "linux")]
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

fn menu(request: &[u8], configure: impl FnOnce(&mut Command)) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_xtask"));
    command
        .arg("install-media")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure(&mut command);
    let mut child = command.spawn().unwrap();
    child.stdin.take().unwrap().write_all(request).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn no_setup_before_review_and_prerequisites() {
    for request in [
        &b"2\n136315904\n251660288\nno\n"[..],
        b"3\n136315904\n251660288\n268435968\n\n",
    ] {
        let o = menu(request, |cmd| {
            cmd.env_remove("MGMT_DEPS");
        });
        assert!(o.status.success());
        let text = String::from_utf8(o.stdout).unwrap();
        assert!(text.contains("Cancelled.") && !text.contains("Build logs"));
    }
    let o = menu(b"2\n136315904\n251660288\nBUILD\n", |cmd| {
        cmd.env_remove("MGMT_DEPS");
    });
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("set MGMT_DEPS"));
    assert!(!String::from_utf8_lossy(&o.stdout).contains("Build logs"));
}

#[test]
#[ignore = "real PC and Pi inputs, private Linux scratch, USB modules, firmware and QEMU with KVM"]
fn build_and_verify() {
    let unused = tempfile::tempdir().unwrap();
    let o = menu(b"2\n136315904\n251660288\nBUILD\n", |cmd| {
        for key in [
            "BOOT_DISKS",
            "BOOT_RECEIPT",
            "INSTALLER_OUT",
            "MGMT_RESULT",
            "TRANSFER_DIR",
        ] {
            cmd.env(key, unused.path().join(key));
        }
        for key in [
            "PC99_BYTES",
            "PI5B_BYTES",
            "PC99_SHA256",
            "PI5B_SHA256",
            "INSTALLER_SHA256",
            "TRANSFER_SHA256",
        ] {
            cmd.env(key, "stale");
        }
    });
    assert!(o.status.success(), "{o:?}");
    assert_eq!(fs::read_dir(unused.path()).unwrap().count(), 0);
    let output = String::from_utf8(o.stdout).unwrap();
    println!("{output}");
    let dir = Path::new(
        output
            .split_once("Build logs and result  ")
            .unwrap()
            .1
            .lines()
            .next()
            .unwrap(),
    );
    let read = |p: &Path| serde_json::from_slice::<Value>(&fs::read(p).unwrap()).unwrap();
    let result = read(&dir.join("result.json"));
    assert_eq!(result["passed"], true);
    assert_eq!(result["physical"], false);
    assert_eq!(result["diagnostic_only"], true);
    assert_eq!(result["setup_bytes"], 128 << 20);
    assert!(result["fit"].is_null());
    let keyboard = read(&dir.join("keyboard/result.json"));
    assert_eq!(keyboard["installer"], result["sha256"]);
    for (index, bytes) in [136315904, 251660288].into_iter().enumerate() {
        let row = &keyboard["targets"][index];
        assert_eq!(row["bytes"], bytes);
        assert_eq!(row["cancel_wr_bytes"], 0);
        assert!(row["written"].as_u64().unwrap() > 0);
    }
    assert!(output.contains("Verified local keyboard installer"));
    assert!(dir.join("verify-installer-transfer.log").is_file());
}

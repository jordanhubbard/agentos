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
            "KEYBOARD_ARCHIVE",
            "PI_READER",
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
            "TRANSFER_SETUP_BYTES",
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
    let written = read(&dir.join("written/result.json"));
    let provision = read(Path::new(result["provision"].as_str().unwrap()));
    assert_eq!(written["setup"], result["sha256"]);
    assert_eq!(written["scratch_removed"], true);
    assert_eq!(written["targets"]["pi5b"]["payload_executed"], false);
    assert_eq!(
        written["targets"]["pc99"]["boots"],
        serde_json::json!(["desktop-port", "desktop-usb"])
    );
    for board in ["pc99", "pi5b"] {
        let row = &provision["evidence"][board];
        assert_eq!(written[board], row["sha256"]);
        assert_eq!(written["targets"][board]["disk_id"], row["disk_id"]);
    }
    assert!(output.contains("Verified local keyboard installer"));
    assert!(dir.join("verify-installer-transfer.log").is_file());
}

#[test]
fn root_enrollment_requires_its_own_confirmation() {
    let unused = tempfile::tempdir().unwrap();
    let out = unused.path().join("private");
    let request = b"4\n136315904\n251660288\n201327104\nBUILD\n";
    let o = menu(request, |cmd| {
        cmd.env("SSH_MENU_OUT", &out);
    });
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(o.status.success() && text.contains("Cancelled.") && text.contains("root SSH"));
    assert!(!out.exists() && !text.contains("Running provision"));
}

#[test]
#[ignore = "KVM, disposable credentials, management and Arm virt inputs"]
fn ssh_installer() {
    use std::os::unix::fs::MetadataExt;
    let private = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()
        .unwrap();
    let out = private.path().join("kit");
    let request = b"4\n136315904\n251660288\n201327104\nBUILD SSH\n";
    let launch = || {
        menu(request, |cmd| {
            cmd.env("SSH_MENU_OUT", &out)
                .env("PI_READER", "stale")
                .env("BOOT_RECEIPT", "stale")
                .env("AOS_EXPORT_TAP", "invalid")
                .env("SSH_RECHECK_FIT", "stale")
                .env("INSTALLER_SHA256", "stale");
        })
    };
    let o = launch();
    assert!(o.status.success(), "{o:?}");
    let read =
        |name: &str| serde_json::from_slice::<Value>(&fs::read(out.join(name)).unwrap()).unwrap();
    let summary = read("result.json");
    assert_eq!(summary["passed"], true);
    assert_eq!(summary["installed_ssh"], false);
    assert_eq!(summary["setup_bytes"], 201327104);
    let write = read("write/result.json");
    let installed = read("write/targets.json");
    let provision = read("current/provision.json");
    assert_eq!(write["same_inodes_checked"], true);
    assert_eq!(write["pi_uart_control"], false);
    assert_eq!(installed["pi5b"]["payload_executed"], false);
    assert_eq!(
        installed["pc99"]["boots"],
        serde_json::json!(["desktop-port", "desktop-usb"])
    );
    for board in ["pc99", "pi5b"] {
        let expected = &provision["evidence"][board];
        assert_eq!(write["disks"][board]["sha256"], expected["sha256"]);
        for key in ["disk_id", "fat_sha256"] {
            assert_eq!(installed[board][key], expected[key]);
        }
    }
    assert_eq!(out.metadata().unwrap().mode() & 0o077, 0);
    assert_eq!(
        out.join("current/operator").metadata().unwrap().mode() & 0o077,
        0
    );
    let rotation = read("rotation/result.json");
    let sessions = rotation["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 3);
    for row in sessions {
        for key in [
            "root_pty",
            "other_operator_denied",
            "other_host_denied",
            "reverse_denied",
            "ram_removal_denied",
        ] {
            assert_eq!(row[key], true);
        }
    }
    assert_eq!(summary["pi_executed"], false);
    assert_eq!(
        Path::new(summary["pc_observer"].as_str().unwrap()),
        out.join("write/observer.json")
    );
    assert_eq!(
        Path::new(summary["operator_check"].as_str().unwrap()),
        out.join("write/operator.json")
    );
    let access = read("write/operator.json");
    let observer = read("write/observer.json");
    assert_eq!(access["boot"], observer["manager"]);
    assert_eq!(access["revoked"], true);
    assert_eq!(access["uart_frames"], 2);
    assert_eq!(
        observer["manager"],
        fs::read_to_string(out.join("write/manager.id")).unwrap()
    );
    assert_eq!(observer["root_before_after"], true);
    assert_eq!(observer["revoked_new_login"], true);
    let display = read("write/display.json");
    assert_eq!(display["pc_sha256"], summary["pc99_sha256"]);
    assert_eq!(display["serial"], false);
    assert_eq!(
        read("write/combined.json")["display"],
        observer["collector"]
    );
    let debug = read("debug/result.json");
    assert_eq!(debug["direct"], false);
    assert_eq!(debug["installer_sha256"], summary["sha256"]);
    assert_eq!(debug["host_pub_sha256"], summary["host_pub_sha256"]);
    let duplicate = launch();
    assert!(
        !duplicate.status.success()
            && String::from_utf8_lossy(&duplicate.stderr).contains("SSH_MENU_OUT")
    );
    assert_eq!(summary, read("result.json"));
    private.close().unwrap();
}

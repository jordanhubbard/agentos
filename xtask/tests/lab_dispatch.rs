// SPDX-License-Identifier: BSD-2-Clause
#![cfg(target_os = "linux")]

use sha2::{Digest, Sha256};
use std::{fs, process::Command};

#[test]
fn lab_dispatch_refuses_unapproved_entry_points_before_staging() {
    let dir = tempfile::tempdir().unwrap();
    let raw = dir.path().join("pc99.raw");
    let data = b"alternate desktop";
    fs::write(&raw, data).unwrap();
    let digest = format!("{:x}", Sha256::digest(data));
    let runner = env!("CARGO_BIN_EXE_agentos-lab");
    let refuse = |args: &[&str], mode: bool, reason: &str| {
        let mut cmd = Command::new(runner);
        cmd.env_clear()
            .current_dir(dir.path())
            .env("ARM_PORT_IMAGE", &raw)
            .env("ARMVIRT_BOOT_DIR", dir.path())
            .env("PC99_INSTALLED", &raw)
            .env("PC99_INSTALLED_SHA256", &digest);
        if mode {
            cmd.env("AOS_PORTABLE_LAB", "1");
        }
        let output = cmd.args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert_eq!(
            String::from_utf8(output.stderr).unwrap().trim(),
            format!("Error: {reason}"),
            "{args:?}"
        );
        assert!(output.stdout.is_empty());
        assert!(!dir.path().join("_build").exists());
    };
    for command in [
        &["setup"][..],
        &[
            "guest-profile",
            "--profile",
            "buildroot.toml",
            "--prepare-dir",
            "x",
        ],
        &["qualification-supervisor"],
        &["qualify", "cluster-nodes", "arm"],
    ] {
        refuse(command, true, "unsupported disk lab command");
    }
    for role in ["qualify", "qualification-guard", "qualification-inner"] {
        refuse(&[role, "arm-admission"], true, "unsupported disk lab suite");
        refuse(&[role, "arm-fence"], false, "disk lab mode required");
        refuse(
            &[role, "arm-fence"],
            true,
            "portable worker requires fixed FAT media",
        );
        refuse(&[role, "arm"], true, "unsupported disk lab suite");
        refuse(&[role, "cluster-nodes"], false, "disk lab mode required");
        refuse(
            &[role, "cluster-nodes"],
            true,
            "unapproved desktop identity",
        );
    }
}

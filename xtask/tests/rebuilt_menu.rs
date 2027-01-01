// SPDX-License-Identifier: BSD-2-Clause
//! Exercise the real media command before it delegates to the guardian.
#![cfg(target_os = "linux")]
use std::fs;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Stdio};

fn reject(selectors: &[(&str, &Path)], reason: &str) {
    let scratch = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .arg("install-media")
        .env_remove("PAIR_INPUT")
        .env_remove("PC_REBUILT")
        .env_remove("PI_REBUILT")
        .envs(selectors.iter().copied())
        .env("TMPDIR", scratch.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"1\n8000000000\n16000000000\nBUILD\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains(reason),
        "{output:?}"
    );
    for log in [&output.stdout, &output.stderr] {
        assert!(!String::from_utf8_lossy(log).contains("Qualification evidence:"));
    }
    assert_eq!(scratch.path().read_dir().unwrap().count(), 0);
}

#[test]
fn select_one_source_and_require_regular_files() {
    let tmp = tempfile::tempdir().unwrap();
    let pc = ("PC_REBUILT", tmp.path());
    let pi = ("PI_REBUILT", tmp.path());
    let pair = ("PAIR_INPUT", tmp.path());
    for invalid in [&[pc][..], &[pi], &[pair, pc], &[pair, pi], &[pair, pc, pi]] {
        reject(invalid, "set either PAIR_INPUT");
    }
    reject(
        &[("PC_REBUILT", Path::new("pc.raw")), pi],
        "absolute rebuild paths",
    );
    reject(&[pc, pi], "expected regular input");
    let link = tmp.path().join("link");
    symlink(tmp.path(), &link).unwrap();
    reject(&[("PC_REBUILT", &link), pi], "expected regular input");
    let fifo = tmp.path().join("fifo");
    assert!(Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap()
        .success());
    reject(&[("PC_REBUILT", &fifo), pi], "expected regular input");
}

#[test]
#[ignore = "requires standalone PC and Pi payloads"]
fn each_rebuild_is_checked_before_provision() {
    let tmp = tempfile::tempdir().unwrap();
    let pc = tmp.path().join("pc.raw");
    let pi = tmp.path().join("pi.raw");
    let inputs = [("PC_REBUILT", pc.as_path()), ("PI_REBUILT", pi.as_path())];
    fs::File::create_new(&pc)
        .unwrap()
        .set_len(66 << 20)
        .unwrap();
    reject(&inputs, "unexpected pc99 rebuild digest");
    fs::copy(std::env::var_os("PC_REBUILT").unwrap(), &pc).unwrap();
    fs::File::create_new(&pi)
        .unwrap()
        .set_len(96 << 20)
        .unwrap();
    reject(&inputs, "unexpected pi5b rebuild digest");
    fs::copy(std::env::var_os("PI_REBUILT").unwrap(), &pi).unwrap();
    reject(&inputs, "No such file");
    fs::create_dir(tmp.path().join("virtboot")).unwrap();
    let reader = tmp.path().join("virtboot/u-boot.bin");
    fs::File::create_new(reader)
        .unwrap()
        .set_len(1058456)
        .unwrap();
    reject(&inputs, "unexpected Pi reader digest");
}

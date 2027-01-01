// SPDX-License-Identifier: BSD-2-Clause
//! Match the actual transactions submitted to the three-voter pilot.
use std::{
    io::{Read, Write},
    process::{Command, Output, Stdio},
};

const REQUEST: &[u8] =
    include_bytes!("../../docs/qualification/dec31/cm5-atomic/fixture/reservation.json");

fn run(action: &str, request: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentos-cm5-reserve"))
        .arg(action)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(request).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn matches_live_requests() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/cm5-atomic/fixture");
    for (action, name) in [
        ("reserve", "reserve"),
        ("cancel", "cancel-started"),
        ("retire", "retire"),
    ] {
        let result = run(action, REQUEST);
        assert!(result.status.success());
        let mut expected = Vec::new();
        let file = std::fs::File::open(path.join(format!("{name}.txn.gz"))).unwrap();
        flate2::read::GzDecoder::new(file)
            .read_to_end(&mut expected)
            .unwrap();
        assert_eq!(result.stdout, expected);
    }
    let id = run("id", REQUEST);
    assert!(id.status.success());
    assert_eq!(
        id.stdout,
        b"f6b1de6f5982fe150648784ceddee2f10ce04d01fef87576408eaa07525b7ba3\n"
    );
}

#[test]
fn refuses_before_output() {
    let mut big = REQUEST.to_vec();
    big.resize(8193, b' ');
    let mut unknown = serde_json::from_slice::<serde_json::Value>(REQUEST).unwrap();
    unknown["override"] = true.into();
    let extra = serde_json::to_vec(&unknown).unwrap();
    for (op, input) in [
        ("release", REQUEST),
        ("reserve", &big),
        ("retire", &extra),
        ("cancel", &REQUEST[..REQUEST.len() - 1]),
    ] {
        let result = run(op, input);
        assert!(!result.status.success() && result.stdout.is_empty() && !result.stderr.is_empty());
    }
}

#[test]
fn matches_confirmed_handoff() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/cm5-handoff/fixture");
    let input = std::fs::read(dir.join("handoff.json")).unwrap();
    for (action, file) in [
        ("resume", "resume-job"),
        ("retire-resumed", "retire-resumed"),
    ] {
        let result = run(action, &input);
        assert!(result.status.success());
        let mut expected = Vec::new();
        flate2::read::GzDecoder::new(
            std::fs::File::open(dir.join(format!("{file}.txn.gz"))).unwrap(),
        )
        .read_to_end(&mut expected)
        .unwrap();
        assert_eq!(result.stdout, expected);
    }
    let id = run("handoff-id", &input);
    assert!(id.status.success());
    let mut h: serde_json::Value = serde_json::from_slice(&input).unwrap();
    let txn = String::from_utf8(run("resume", &input).stdout).unwrap();
    assert!(txn.contains(&format!(
        "active-{}",
        std::str::from_utf8(&id.stdout).unwrap()
    )));
    assert_eq!(txn.matches("put ").count(), 15);
    assert!(!txn.contains("del "));
    assert_eq!(txn.matches("/start/").count(), 14);
    h["checkpoint"] = "0".repeat(64).into();
    let changed = run("handoff-id", &serde_json::to_vec(&h).unwrap());
    assert!(changed.status.success() && changed.stdout != id.stdout);
    for (key, value) in [
        ("epoch", h["source"]["epoch"].clone()),
        ("checkpoint", "f".repeat(63).into()),
        ("crl", "\nput evil".into()),
        ("override", true.into()),
    ] {
        let mut bad = h.clone();
        bad[key] = value;
        for op in ["handoff-id", "resume", "retire-resumed"] {
            let result = run(op, &serde_json::to_vec(&bad).unwrap());
            assert!(!result.status.success() && result.stdout.is_empty());
        }
    }
}

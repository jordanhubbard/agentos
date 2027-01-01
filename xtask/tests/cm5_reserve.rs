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

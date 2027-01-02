// SPDX-License-Identifier: BSD-2-Clause
//! Match the actual transactions submitted to the three-voter pilot.
use std::{
    io::{Read, Write},
    process::{Command, Output, Stdio},
};

const REQUEST: &[u8] =
    include_bytes!("../../docs/qualification/dec31/cm5-atomic/fixture/reservation.json");

fn archived_transaction(path: std::path::PathBuf) -> Vec<u8> {
    let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut bytes = Vec::new();
    flate2::read::GzDecoder::new(file)
        .read_to_end(&mut bytes)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    bytes
}

fn run(action: &str, request: &[u8]) -> Output {
    invoke(&[action], request)
}

fn invoke(args: &[&str], request: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agentos-cm5-reserve"))
        .args(args)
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
        let expected = archived_transaction(path.join(format!("{name}.txn.gz")));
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
        let expected = archived_transaction(dir.join(format!("{file}.txn.gz")));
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

#[test]
fn inspections_match_read_only_quorum_requests() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/cm5-inspect/restart");
    for (op, file, count) in [
        ("inspect", "reservation", 7),
        ("inspect-resumed", "handoff", 14),
    ] {
        let input = std::fs::read(dir.join(format!("{file}.json"))).unwrap();
        let result = run(op, &input);
        assert!(result.status.success());
        let expected = archived_transaction(dir.join(format!("{op}.txn.gz")));
        assert_eq!(result.stdout, expected);
        let body = std::str::from_utf8(&expected).unwrap();
        let sections: Vec<_> = body.split("\n\n").collect();
        assert_eq!(sections.len(), 4);
        assert!(sections[3].is_empty());
        assert_eq!(sections[1], sections[2]);
        assert!(sections[1].starts_with("get cm5/pool/job/"));
        assert!(!sections[1].contains('\n'));
        let compares = sections[0];
        for (key, n) in [
            ("/grant", 7),
            ("/start/", count),
            ("/board/", 6),
            ("/inventory/", 6),
            ("/fence/", 1),
            ("/tenant/", 1),
            ("/job/", 1),
            ("/quota/", 1),
        ] {
            assert_eq!(compares.matches(key).count(), n);
        }
        assert!(compares
            .lines()
            .all(|line| line.starts_with("value(") || line.starts_with("version(")));
        let mut invalid: serde_json::Value = serde_json::from_slice(&input).unwrap();
        invalid["epoch"] = "\nput unexpected value".into();
        let refused = run(op, &serde_json::to_vec(&invalid).unwrap());
        assert!(!refused.status.success() && refused.stdout.is_empty());
    }
}

#[test]
fn inspection_checks_bind_the_exact_reply() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/cm5-inspect/restart");
    let tmp = tempfile::tempdir().unwrap();
    for (op, file, stale, id) in [
        ("inspect", "reservation", "inspect-paused", "id"),
        (
            "inspect-resumed",
            "handoff",
            "inspect-rotated",
            "handoff-id",
        ),
    ] {
        let input = dir.join(format!("{file}.json"));
        let path = tmp.path().join(op);
        let invoke = || {
            Command::new(env!("CARGO_BIN_EXE_agentos-cm5-reserve"))
                .arg(format!("check-{op}"))
                .arg(&path)
                .stdin(std::fs::File::open(&input).unwrap())
                .output()
                .unwrap()
        };
        let good = dir.join(format!("{op}.log"));
        std::os::unix::fs::symlink(&good, &path).unwrap();
        assert!(!invoke().status.success());
        std::fs::remove_file(&path).unwrap();
        let bytes = std::fs::read(good).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        let result = invoke();
        assert!(result.status.success());
        let hash = run(id, &std::fs::read(&input).unwrap());
        assert_eq!(
            result.stdout,
            [&b"observed-unstarted "[..], &hash.stdout].concat()
        );
        let mut wrong = bytes.clone();
        wrong[30] ^= 1;
        for damaged in [
            wrong,
            bytes[..bytes.len() - 1].to_vec(),
            [bytes.as_slice(), b"\n"].concat(),
            std::fs::read(dir.join(format!("{stale}.log"))).unwrap(),
            std::fs::read(dir.join(if op == "inspect" {
                "inspect-resumed.log"
            } else {
                "inspect.log"
            }))
            .unwrap(),
        ] {
            std::fs::write(&path, damaged).unwrap();
            let result = invoke();
            assert!(!result.status.success() && result.stdout.is_empty());
        }
    }
}

#[test]
fn repeated_handoff_binds_every_prior_step() {
    use serde_json::{json, Value};
    let first: Value = serde_json::from_slice(include_bytes!(
        "../../docs/qualification/dec31/cm5-handoff/fixture/handoff.json"
    ))
    .unwrap();
    let invoke = |op: &str, value: &Value| run(op, &serde_json::to_vec(value).unwrap());
    let good = |op: &str, value: &Value| {
        let result = invoke(op, value);
        assert!(result.status.success(), "{result:?}");
        String::from_utf8(result.stdout).unwrap()
    };
    let step = |value: &Value| {
        json!({
            "epoch":value["epoch"], "crl":value["crl"], "checkpoint":value["checkpoint"]
        })
    };
    let mut job = first.clone();
    job["previous"] = json!([]);
    for depth in 1..=8 {
        let old = good("handoff-id", &job);
        let old_epoch = job["epoch"].clone();
        let prior = step(&job);
        job["previous"].as_array_mut().unwrap().push(prior);
        job["epoch"] = format!("{:032x}", depth).into();
        job["checkpoint"] = format!("{:064x}", depth).into();
        if depth == 8 {
            break;
        }
        let txn = good("resume", &job);
        let check = good("inspect-resumed", &job);
        let new = good("handoff-id", &job);
        assert_ne!(old, new);
        for text in [&txn, &check] {
            assert!(text.contains(&format!(
                "fence/{}\") = \"{}\"",
                first["source"]["job"].as_str().unwrap(),
                old.trim()
            )));
            assert_eq!(text.matches("/start/").count(), 7 * (depth + 2));
            assert!(text.len() < 65536);
        }
        assert_eq!(txn.matches("put ").count(), 15);
        assert!(txn.contains(&format!("resume-v4-{}-", old_epoch.as_str().unwrap())));
        assert!(good("retire-resumed", &job).contains(&format!("retired-{}", new.trim())));
        let mut changed = job.clone();
        changed["previous"][0]["checkpoint"] = "f".repeat(64).into();
        assert_ne!(new, good("handoff-id", &changed));
    }
    let rejects = |bad: &Value| {
        for op in ["handoff-id", "resume", "retire-resumed", "inspect-resumed"] {
            let result = invoke(op, bad);
            assert!(!result.status.success() && result.stdout.is_empty(), "{op}");
        }
    };
    rejects(&job);
    job["previous"].as_array_mut().unwrap().pop();
    for index in [0, 3, 6] {
        for key in ["epoch", "checkpoint", "crl", "unexpected"] {
            let mut bad = job.clone();
            bad["previous"][index][key] = "\nput forged 1".into();
            rejects(&bad);
        }
        for epoch in [
            &job["source"]["epoch"],
            &job["epoch"],
            &job["previous"][1]["epoch"],
        ] {
            let mut bad = job.clone();
            bad["previous"][index]["epoch"] = epoch.clone();
            rejects(&bad);
        }
    }
}

#[test]
fn second_transfer_matches_live_quorum_input() {
    compare_transfer("cm5-repeat");
    compare_transfer("cm5-partial");
}

fn compare_transfer(suite: &str) {
    use serde_json::Value;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31")
        .join(suite)
        .join("final");
    let first: Value =
        serde_json::from_slice(&std::fs::read(dir.join("handoff.json")).unwrap()).unwrap();
    let input = std::fs::read(dir.join("repeat.json")).unwrap();
    let repeat: Value = serde_json::from_slice(&input).unwrap();
    assert_eq!(repeat["source"], first["source"]);
    assert_eq!(repeat["previous"].as_array().unwrap().len(), 1);
    if suite == "cm5-partial" {
        assert_eq!(repeat["previous"][0]["started_workers"], 7);
        assert_eq!(repeat["checkpoint"], first["checkpoint"]);
    }
    for key in ["epoch", "crl", "checkpoint"] {
        assert_eq!(repeat["previous"][0][key], first[key]);
    }
    for (op, name) in [
        ("resume", "second-transfer"),
        ("inspect-resumed", "inspect-second"),
        ("retire-resumed", "retire-resumed"),
    ] {
        let expected = archived_transaction(dir.join(format!("{name}.txn.gz")));
        let reply = run(op, &input);
        assert!(reply.status.success());
        assert_eq!(reply.stdout, expected);
    }
    let id = run("handoff-id", &input);
    assert!(id.status.success());
    let observed = std::fs::read_to_string(dir.join("inspect-second.log")).unwrap();
    assert_eq!(
        observed,
        format!(
            "SUCCESS\n\ncm5/pool/job/{}\nactive-{}",
            first["source"]["job"].as_str().unwrap(),
            String::from_utf8(id.stdout).unwrap()
        )
    );
}

#[test]
fn interrupted_recovery_matches_exact_workers_and_pins_the_input() {
    use serde_json::{json, Value};
    let mut h: Value = serde_json::from_slice(include_bytes!(
        "../../docs/qualification/dec31/cm5-repeat/final/repeat.json"
    ))
    .unwrap();
    h["checkpoint"] = h["previous"][0]["checkpoint"].clone();
    let invoke = |action: &str, request: &Value| run(action, &serde_json::to_vec(request).unwrap());
    let good = |action: &str, request: &Value| {
        let reply = invoke(action, request);
        assert!(reply.status.success(), "{reply:?}");
        String::from_utf8(reply.stdout).unwrap()
    };
    let mut ids = std::collections::BTreeSet::new();
    let full = good("resume", &h);
    let prev = h["previous"][0]["epoch"].as_str().unwrap().to_owned();
    let job = h["source"]["job"].as_str().unwrap().to_owned();
    for mask in 0..64 {
        h["previous"][0]["started_workers"] = json!(mask);
        let id = good("handoff-id", &h);
        assert!(ids.insert(id.clone()));
        for op in ["inspect-resumed", "resume"] {
            let txn = good(op, &h);
            if mask == 63 && op == "resume" {
                assert_eq!(txn, full);
            }
            assert!(txn.contains(&format!("active-{}", id.trim())));
            assert!(txn.contains(&format!("version(\"cm5/{job}/start/{prev}\") = \"1\"")));
            for slot in 0..6 {
                let leaf = h["source"]["slots"][slot]["leaf"].as_str().unwrap();
                let version = (mask >> slot) & 1;
                assert!(txn.contains(&format!(
                    "version(\"cm5/worker/{leaf}/start/{prev}\") = \"{version}\""
                )));
            }
        }
        assert!(good("retire-resumed", &h).contains(&format!("retired-{}", id.trim())));
    }
    let reject = |bad: &Value| {
        for op in ["resume", "inspect-resumed", "retire-resumed", "handoff-id"] {
            let out = invoke(op, bad);
            assert!(!out.status.success() && out.stdout.is_empty());
        }
    };
    h["previous"][0]["started_coordinator"] = json!(true);
    assert_eq!(good("resume", &h), full);
    let mut absent = h.clone();
    absent["previous"][0]["started_coordinator"] = json!(false);
    reject(&absent);
    absent["previous"][0]
        .as_object_mut()
        .unwrap()
        .remove("started_workers");
    reject(&absent);
    absent["previous"][0]["started_workers"] = json!(1);
    reject(&absent);
    absent["previous"][0]["started_workers"] = json!(0);
    for invalid in [json!(null), json!("false"), json!(0)] {
        let mut bad = absent.clone();
        bad["previous"][0]["started_coordinator"] = invalid;
        reject(&bad);
    }
    let parent = good("handoff-id", &absent);
    assert!(ids.insert(parent.clone()));
    for action in ["resume", "inspect-resumed"] {
        let txn = good(action, &absent);
        assert_eq!(txn.matches(&format!("/start/{prev}\") = \"0\"")).count(), 7);
        assert_eq!(
            txn.matches(&format!(
                "/start/{}\") = \"1\"",
                h["source"]["epoch"].as_str().unwrap()
            ))
            .count(),
            7
        );
    }
    assert!(good("retire-resumed", &absent).contains(&format!("retired-{}", parent.trim())));
    let mut changed = absent.clone();
    changed["checkpoint"] = "e".repeat(64).into();
    reject(&changed);
    let next = json!({"epoch":h["epoch"],"crl":h["crl"],"checkpoint":h["checkpoint"]});
    absent["previous"].as_array_mut().unwrap().push(next);
    absent["epoch"] = "4".repeat(32).into();
    absent["checkpoint"] = "5".repeat(64).into();
    let txn = good("resume", &absent);
    assert!(txn.contains(&format!("active-{}\"", parent.trim())));
    assert_eq!(txn.matches(&format!("/start/{prev}\") = \"0\"")).count(), 7);
    absent["previous"][1]["checkpoint"] = "9".repeat(64).into();
    reject(&absent);

    for mask in [json!(64), json!(255), json!(-1), json!(null), json!("7")] {
        h["previous"][0]["started_workers"] = mask;
        reject(&h);
    }
    h["previous"][0]["started_workers"] = 7.into();
    let mut changed = h.clone();
    changed["checkpoint"] = "e".repeat(64).into();
    reject(&changed);
    // The next full transfer must use the partial successor as its source.
    let parent = good("handoff-id", &h);
    let next = json!({"epoch":h["epoch"],"crl":h["crl"],"checkpoint":h["checkpoint"]});
    h["previous"].as_array_mut().unwrap().push(next);
    h["epoch"] = "4".repeat(32).into();
    h["checkpoint"] = "5".repeat(64).into();
    let txn = good("resume", &h);
    assert!(txn.contains(&format!("active-{}\"", parent.trim())));
    assert!(txn.contains(&format!("fence/{job}\") = \"{}\"", parent.trim())));
    h["previous"][1]["checkpoint"] = "9".repeat(64).into();
    reject(&h);
}

#[test]
fn all_unstarted_transfers_match_live_quorum() {
    use serde_json::Value;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/cm5-eight/final");
    let mut request = std::fs::read(dir.join("handoff.json")).unwrap();
    let first: Value = serde_json::from_slice(&request).unwrap();
    let reject = |args: &[&str], req: &[u8]| {
        let out = invoke(args, req);
        assert!(!out.status.success() && out.stdout.is_empty());
    };
    reject(&["retry-unstarted"], &request);
    reject(&["retry-unstarted", "wrong"], &request);
    reject(&["retry-unstarted", &"a".repeat(32), "extra"], &request);
    for n in 2..=8 {
        let suffix = if n == 2 {
            String::new()
        } else {
            format!("-{n}")
        };
        let saved: Value = serde_json::from_slice(
            &std::fs::read(dir.join(format!("unstarted.json{suffix}"))).unwrap(),
        )
        .unwrap();
        let epoch = saved["epoch"].as_str().unwrap();
        let reply = invoke(&["retry-unstarted", epoch], &request);
        assert!(reply.status.success(), "{reply:?}");
        request = reply.stdout;
        assert_eq!(serde_json::from_slice::<Value>(&request).unwrap(), saved);
        assert_eq!(saved["previous"].as_array().unwrap().len(), n - 1);
        for key in ["source", "checkpoint", "crl"] {
            assert_eq!(saved[key], first[key]);
        }
        for step in saved["previous"].as_array().unwrap() {
            assert_eq!(step["started_workers"], 0);
            assert_eq!(step["started_coordinator"], false);
            reject(
                &["retry-unstarted", step["epoch"].as_str().unwrap()],
                &request,
            );
        }
        for (op, label) in [
            ("resume", "replace-unstarted"),
            ("inspect-resumed", "inspect-replacement"),
            ("retire-resumed", "retire-resumed"),
        ] {
            if op == "retire-resumed" && n != 8 {
                continue;
            }
            let suffix = if op == "retire-resumed" { "" } else { &suffix };
            let expected = archived_transaction(dir.join(format!("{label}{suffix}.txn.gz")));
            let actual = run(op, &request);
            assert!(actual.status.success());
            assert_eq!(actual.stdout, expected);
        }
    }
    let ninth = invoke(&["retry-unstarted", &"a".repeat(32)], &request);
    assert!(!ninth.status.success() && ninth.stdout.is_empty());
    assert!(String::from_utf8(ninth.stderr)
        .unwrap()
        .contains("handoff limit reached"));
}

#[test]
fn reconcile_retirement_only_from_the_exact_success_branch() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/cm5-terminal");
    let tmp = tempfile::tempdir().unwrap();
    for (scenario, file, op, id_op) in [
        ("basic", "reservation.json", "inspect-retired", "id"),
        (
            "eight",
            "unstarted.json-8",
            "inspect-retired-resumed",
            "handoff-id",
        ),
    ] {
        let dir = root.join(scenario);
        let reply = tmp.path().join(scenario);
        let request = std::fs::read(dir.join(file)).unwrap();
        let id = run(id_op, &request);
        assert!(id.status.success());
        let result = run(op, &request);
        assert!(result.status.success());
        let expected = archived_transaction(dir.join("inspect-retired.txn.gz"));
        assert_eq!(result.stdout, expected);
        let txn = String::from_utf8(expected).unwrap();
        assert_eq!(txn.matches("version(").count(), 14);
        assert_eq!(txn.matches("/grant\"").count(), 7);
        assert_eq!(txn.matches("get ").count(), 2);
        assert!(!txn.contains("put ") && !txn.contains("del ") && !txn.contains("/start/"));
        let good = dir.join("inspect-retired.log");
        let check = || invoke(&[&format!("check-{op}"), reply.to_str().unwrap()], &request);
        std::os::unix::fs::symlink(&good, &reply).unwrap();
        assert!(!check().status.success());
        std::fs::remove_file(&reply).unwrap();
        let bytes = std::fs::read_to_string(good).unwrap();
        std::fs::write(&reply, &bytes).unwrap();
        let checked = check();
        assert!(checked.status.success());
        assert_eq!(
            checked.stdout,
            [&b"observed-retired "[..], &id.stdout].concat()
        );
        for bad in [
            bytes.replace("SUCCESS", "FAILURE"),
            bytes.replace("retired-", "active-"),
            bytes.replace("retired-", "retired-0"),
            bytes.trim_end().to_string(),
            format!("{bytes}{}", "x".repeat(10000)),
        ] {
            std::fs::write(&reply, bad).unwrap();
            let rejected = check();
            assert!(!rejected.status.success() && rejected.stdout.is_empty());
        }
        if scenario == "eight" {
            for kind in ["board", "tenant", "grant"] {
                let conflicting =
                    std::fs::read_to_string(dir.join(format!("inspect-reused-{kind}.log")))
                        .unwrap();
                assert_eq!(conflicting, bytes.replace("SUCCESS", "FAILURE"));
                std::fs::write(&reply, conflicting).unwrap();
                assert!(!check().status.success());
            }
        }
    }
}

#[test]
fn participant_snapshot() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/cm5-starts/partial");
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("reply");
    let path = file.to_str().unwrap();
    for (name, source, expected) in [
        ("empty", "reservation", 0),
        ("paused", "reservation", -1),
        ("recovery", "handoff", 7),
        ("final", "repeat", 63),
    ] {
        let input = std::fs::read(dir.join(format!("{source}.json"))).unwrap();
        let (query, id) = if source == "reservation" {
            ("inspect-starts", "id")
        } else {
            ("inspect-starts-resumed", "handoff-id")
        };
        let check = format!("check-{query}");
        let actual = run(query, &input);
        assert!(actual.status.success());
        let txn = String::from_utf8(archived_transaction(
            dir.join(format!("snapshot-{name}.txn.gz")),
        ))
        .unwrap();
        assert_eq!(actual.stdout, txn.as_bytes());
        let reply = std::fs::read_to_string(dir.join(format!("snapshot-{name}.log"))).unwrap();
        std::fs::write(&file, &reply).unwrap();
        let verify = || invoke(&[&check, path], &input);
        let deny = || {
            let out = verify();
            assert!(!out.status.success() && out.stdout.is_empty());
        };
        if expected < 0 {
            deny();
            continue;
        }
        let allocation = String::from_utf8(run(id, &input).stdout).unwrap();
        let request: serde_json::Value = serde_json::from_slice(&input).unwrap();
        let accept = |coordinator: bool, workers: i32| {
            let result = verify();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            let obs: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
            assert_eq!(
                obs,
                serde_json::json!({"allocation":allocation.trim(),"epoch":request["epoch"],
                "started_coordinator":coordinator,"started_workers":workers})
            );
        };
        accept(expected != 0, expected);
        if name != "recovery" {
            continue;
        }
        let keys: Vec<_> = txn
            .lines()
            .filter_map(|l| l.strip_prefix("get ")?.strip_suffix(" --keys-only"))
            .collect();
        assert_eq!(keys.len(), 7);
        for key in &keys {
            assert!(txn
                .lines()
                .any(|l| l == format!("version(\"{key}\") < \"2\"")));
        }
        let footer = &reply[reply.find("\ncm5/pool/job/").unwrap()..];
        for mask in 0..128 {
            let mut rows = String::from("SUCCESS\n");
            for (i, key) in keys.iter().enumerate() {
                rows.push('\n');
                if mask & (1 << i) != 0 {
                    rows.push_str(&format!("{key}\n\n"));
                }
            }
            rows.push_str(footer);
            std::fs::write(&file, rows).unwrap();
            accept(mask & 1 != 0, mask >> 1);
        }
        for corrupt in [
            reply.trim_end().to_owned(),
            reply.clone() + "\n",
            reply.replacen("\n\n", "\n", 1),
            reply.replace(keys[1], keys[2]),
            reply.replace(keys[0], "wrong"),
            reply.replace("active-", "retired-"),
            reply.replace(allocation.trim(), "other"),
            reply.replace(keys[0], &format!("{}\nvalue", keys[0])),
            "X".repeat(2049),
        ] {
            std::fs::write(&file, corrupt).unwrap();
            deny();
        }
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(dir.join("snapshot-recovery.log"), &file).unwrap();
        deny();
        std::fs::remove_file(&file).unwrap();
    }
}

#[test]
fn cancellation_requires_the_exact_unstarted_release() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/cm5-cancel");
    let request = std::fs::read(dir.join("cancelled.json")).unwrap();
    let query = run("inspect-cancelled", &request);
    assert!(query.status.success());
    let txn =
        String::from_utf8(archived_transaction(dir.join("inspect-cancelled.txn.gz"))).unwrap();
    assert_eq!(query.stdout, txn.as_bytes());
    assert_eq!(txn.matches("/start/").count(), 7);
    assert_eq!(txn.matches("/grant\"").count(), 7);
    assert_eq!(txn.matches("version(").count(), 22);
    assert_eq!(txn.matches("get ").count(), 2);
    assert!(!txn.contains("put ") && !txn.contains("del "));

    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("reply");
    let check = |bytes: &[u8], input: &[u8]| {
        std::fs::write(&path, bytes).unwrap();
        invoke(&["check-inspect-cancelled", path.to_str().unwrap()], input)
    };
    let good = std::fs::read_to_string(dir.join("inspect-cancelled.log")).unwrap();
    let observed = check(good.as_bytes(), &request);
    assert!(observed.status.success());
    let id = String::from_utf8(run("id", &request).stdout).unwrap();
    assert_eq!(
        observed.stdout,
        format!("observed-cancelled {id}").as_bytes()
    );
    let mut changed: serde_json::Value = serde_json::from_slice(&request).unwrap();
    changed["epoch"] = "f".repeat(32).into();
    let wrong = serde_json::to_vec(&changed).unwrap();
    assert!(run("id", &wrong).status.success());
    let rejected = check(good.as_bytes(), &wrong);
    assert!(!rejected.status.success() && rejected.stdout.is_empty());
    for bad in [
        good.replace("cancelled-", "retired-"),
        good.trim_end().to_string(),
        good.repeat(2),
        std::fs::read_to_string(dir.join("cancel-active.log")).unwrap(),
        std::fs::read_to_string(dir.join("cancel-reused.log")).unwrap(),
    ] {
        let rejected = check(bad.as_bytes(), &request);
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
    }
    assert!(!run("inspect-cancelled-resumed", &request).status.success());
}

#[test]
fn fence_assertion_names_only_the_active_job_and_expected_predecessor() {
    let handoff = include_bytes!("../../docs/qualification/dec31/cm5-handoff/fixture/handoff.json");
    let repeat = include_bytes!("../../docs/qualification/dec31/cm5-partial/final/repeat.json");
    let id = |action, bytes: &[u8]| {
        let output = run(action, bytes);
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    let check = |bytes: &[u8], previous: Option<String>| {
        let request: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        let (op, current, job) = if previous.is_some() {
            (
                "record-fence-resumed",
                id("handoff-id", bytes),
                &request["source"]["job"],
            )
        } else {
            ("record-fence", id("id", bytes), &request["job"])
        };
        let job = job.as_str().unwrap();
        let key = format!("cm5/pool/fence/{job}");
        let active = format!("cm5/pool/job/{job}");
        let guard = match previous {
            Some(prior) => format!("value(\"{key}\") = \"{prior}\""),
            None => format!("version(\"{key}\") = \"0\""),
        };
        let expected = format!("value(\"{active}\") = \"active-{current}\"\n{guard}\n\nput {key} {current}\n\nget {active}\n\n");
        let result = run(op, bytes);
        assert!(result.status.success());
        assert_eq!(result.stdout, expected.as_bytes());
    };
    check(REQUEST, None);
    let first: serde_json::Value = serde_json::from_slice(handoff).unwrap();
    check(
        handoff,
        Some(id("id", &serde_json::to_vec(&first["source"]).unwrap())),
    );
    let mut prior: serde_json::Value = serde_json::from_slice(repeat).unwrap();
    let step = prior["previous"].as_array_mut().unwrap().pop().unwrap();
    for key in ["epoch", "crl", "checkpoint"] {
        prior[key] = step[key].clone();
    }
    check(
        repeat,
        Some(id("handoff-id", &serde_json::to_vec(&prior).unwrap())),
    );
    let mut invalid: serde_json::Value = serde_json::from_slice(REQUEST).unwrap();
    invalid["job"] = "bad\nput other value".into();
    for (op, input) in [
        ("record-fence", &serde_json::to_vec(&invalid).unwrap()[..]),
        ("record-fence-resumed", REQUEST),
        ("record-fence", &handoff[..]),
    ] {
        let result = run(op, input);
        assert!(!result.status.success() && result.stdout.is_empty());
    }
}

#[test]
fn fence_inspection_requires_the_exact_live_record() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("observation");
    let handoff = include_bytes!("../../docs/qualification/dec31/cm5-handoff/fixture/handoff.json");
    let repeat = include_bytes!("../../docs/qualification/dec31/cm5-partial/final/repeat.json");
    for (input, suffix, id_op) in [
        (REQUEST, "", "id"),
        (&handoff[..], "-resumed", "handoff-id"),
        (&repeat[..], "-resumed", "handoff-id"),
    ] {
        let op = format!("inspect-fence{suffix}");
        let request: serde_json::Value = serde_json::from_slice(input).unwrap();
        let source = request.get("source").unwrap_or(&request);
        let job = source["job"].as_str().unwrap();
        let id = run(id_op, input);
        assert!(id.status.success());
        let id = std::str::from_utf8(&id.stdout).unwrap().trim();
        let record = format!("cm5/pool/job/{job}");
        let fence = format!("cm5/pool/fence/{job}");
        let txn = run(&op, input);
        assert!(txn.status.success());
        assert_eq!(txn.stdout, format!("value(\"{record}\") = \"active-{id}\"\nvalue(\"{fence}\") = \"{id}\"\n\nget {fence}\n\nget {record}\n\n").as_bytes());
        let check = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            invoke(&[&format!("check-{op}"), path.to_str().unwrap()], input)
        };
        let reply = format!("SUCCESS\n\n{fence}\n{id}\n");
        let good = check(reply.as_bytes());
        assert!(good.status.success());
        assert_eq!(
            good.stdout,
            format!("observed-fence-record {id}\n").as_bytes()
        );
        for bad in [
            reply.replace("SUCCESS", "FAILURE"),
            reply.replace("fence", "job"),
            reply.replace(job, &"g".repeat(64)),
            reply.replace(id, &"0".repeat(64)),
            reply.trim_end().to_string(),
            format!("{reply}\n"),
            format!("{reply}{reply}"),
            "SUCCESS\n\nOK\n".to_owned(),
        ] {
            let result = check(bad.as_bytes());
            assert!(!result.status.success() && result.stdout.is_empty());
        }
        let mut invalid = request.clone();
        let source = if suffix.is_empty() {
            &mut invalid
        } else {
            &mut invalid["source"]
        };
        source["job"] = "bad\nput other value".into();
        let result = run(&op, &serde_json::to_vec(&invalid).unwrap());
        assert!(!result.status.success() && result.stdout.is_empty());
    }
}

#[test]
fn uncertain_fence_replies_match_mixed_quorum() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/cm5-inspect-fence");
    for scenario in ["original", "eight"] {
        let dir = root.join(scenario);
        let check = |suffix: &str, file: &str, name: &str, accepted: bool| {
            let input = std::fs::read(dir.join(file)).unwrap();
            let op = if name.starts_with("read-") {
                "inspect-fence"
            } else {
                "record-fence"
            };
            let action = format!("{op}{suffix}");
            let txn = run(&action, &input);
            assert!(txn.status.success());
            assert_eq!(
                txn.stdout,
                archived_transaction(dir.join(format!("{name}.txn.gz")))
            );
            let reply = dir.join(format!("{name}.reply"));
            if op == "record-fence" {
                // Audit the original response separately, after the live recovery.
                assert_eq!(std::fs::read(reply).unwrap(), b"SUCCESS\n\nOK\n");
            } else {
                let verdict = invoke(
                    &[&format!("check-{action}"), reply.to_str().unwrap()],
                    &input,
                );
                assert_eq!(verdict.status.success(), accepted, "{scenario}/{name}");
                if !accepted {
                    assert!(verdict.stdout.is_empty());
                    assert!(String::from_utf8_lossy(&verdict.stderr)
                        .contains("unconfirmed fence record"));
                }
            }
        };
        check("", "reservation.json", "fence-original", true);
        check("", "reservation.json", "read-absent-fence", false);
        check("", "reservation.json", "read-conflicting-fence", false);
        check("", "reservation.json", "read-original-fence", true);
        if scenario == "eight" {
            check("", "reservation.json", "read-inactive-original", false);
            check("-resumed", "handoff.json", "fence-resumed", true);
            check("-resumed", "handoff.json", "read-predecessor-fence", false);
            check("-resumed", "handoff.json", "read-resumed-fence", true);
            check("-resumed", "handoff.json", "read-retired-fence", false);
        }
    }
}

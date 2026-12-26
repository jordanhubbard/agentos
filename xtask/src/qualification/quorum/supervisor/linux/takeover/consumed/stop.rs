// SPDX-License-Identifier: BSD-2-Clause
//! One-shot stop worker. The observer owns the volume lock and never
//! accepts the worker's exit status as evidence of a successful CAS.
use super::*;

fn guard(id: &str, revision: u64) -> String {
    format!(
        r#"value("owner") = "{id}-recovered-3"
mod("owner") = "{revision}"
mod("audit/{id}/cold-start") = "{revision}"
version("audit/{id}/cold-stop") = "0""#
    )
}

pub(super) fn transaction(id: &str, revision: u64, receipt: &str) -> (String, String) {
    (
        guard(id, revision),
        format!("del owner\nput audit/{id}/cold-stop {receipt}"),
    )
}

pub(in super::super) fn worker(
    store: &Cluster,
    admission: u64,
    pin: &str,
    send: bool,
) -> Result<()> {
    ensure!(
        admission > 0 && pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid cold stop request"
    );
    if send {
        let (check, op) = transaction(&store.instance, admission, &format!("{admission}-{pin}"));
        let mut input = tempfile::tempfile()?;
        write!(input, "{check}\n\n{op}\n\nget owner\n\n")?;
        input.rewind()?;
        // The client certificate is the temporary cold identity, filed
        // under the generic controller name by roles::client_files.
        let status = store
            .ctl("controller")
            .arg("txn")
            .stdin(input)
            .stdout(std::process::Stdio::null())
            .status()?;
        ensure!(status.success(), "stop transport failed");
    }
    unsafe {
        libc::raise(libc::SIGSTOP);
    }
    bail!("stop worker resumed")
}

pub(super) fn lose(
    run: &Run,
    store: &Cluster,
    req: &mut Request,
    admission: u64,
    pin: &str,
    mode: &str,
) -> Result<()> {
    let begin = format!("audit/{}/cold-start", store.instance);
    output(
        store
            .ctl("root")
            .args(["role", "revoke-permission", "cold", &begin]),
    )?;
    output(
        store
            .ctl("root")
            .args(["role", "grant-permission", "cold", "read", &begin]),
    )?;
    roles::deny(run, store, "cold", &["put", &begin, "replace"])?;
    let files = roles::client_files(store, "cold")?;
    let send = mode != "stop-before";
    let mut wrong = pin.to_owned();
    if mode == "stop-conflict" {
        wrong.replace_range(..1, if pin.starts_with('0') { "1" } else { "0" });
    }
    req.job = Some(Job::ColdStop {
        admission,
        pin: wrong,
        send,
    });
    req.credentials = files.path().to_owned();
    let mut child = req.spawn(run, "cold-stop-worker", files.path())?;
    wait_stop(&mut child)?;
    let pid = child.0.id();
    ensure!(children(pid)?.is_empty(), "live stop client");
    child.0.kill()?;
    ensure!(
        child.0.wait()?.signal() == Some(libc::SIGKILL),
        "stop worker survived"
    );
    run.event(json!({"cold_stop_worker":pid,"sent":send,"reply_discarded":send,"killed":true,"mode":mode}))
}

// All compares and the returned key are in one read-only snapshot.
// A missing or conflicting transaction must never be replayed blindly.
pub(super) fn confirm(
    run: &Run,
    store: &Cluster,
    admission: u64,
    start: &str,
    receipt: &str,
) -> Result<u64> {
    let id = &store.instance;
    let end = format!("audit/{id}/cold-stop");
    let mut input = tempfile::tempfile()?;
    write!(
        input,
        r#"version("owner") = "0"
version("slots/3") = "0"
version("audit/{id}/cold-start") = "1"
mod("audit/{id}/cold-start") = "{admission}"
value("audit/{id}/cold-start") = "{start}"
version("{end}") = "1"
value("{end}") = "{receipt}"

get {end}

get owner

"#
    )?;
    input.rewind()?;
    let response = store
        .ctl("controller")
        .args(["txn", "-w", "json"])
        .stdin(input)
        .output()?;
    if !response.status.success() {
        ensure!(
            response.stdout.is_empty(),
            "unexpected failed stop response"
        );
        bail!("{}", String::from_utf8(response.stderr)?.trim_end());
    }
    let reply: Value = serde_json::from_slice(&response.stdout)?;
    let snapshot = reply["header"]["revision"]
        .as_u64()
        .context("missing stop snapshot")?;
    if reply["succeeded"] != true {
        run.event(json!({"cold_stop_snapshot":snapshot,"confirmed":false,"admission":admission}))?;
        bail!("cold stop unconfirmed");
    }
    let stopped = proof(&reply, snapshot, admission, &end, receipt)?;
    run.event(json!({"cold_stop_snapshot":snapshot,"confirmed":true,"admission":admission,"stop_revision":stopped}))?;
    Ok(stopped)
}

fn proof(reply: &Value, snapshot: u64, admission: u64, end: &str, receipt: &str) -> Result<u64> {
    ensure!(
        reply["responses"].as_array().is_some_and(|v| v.len() == 1),
        "unexpected stop response"
    );
    let row = &reply["responses"][0]["Response"]["response_range"];
    let kv = &row["kvs"][0];
    let stopped = kv["mod_revision"]
        .as_u64()
        .context("missing cold stop revision")?;
    ensure!(
        row["header"]["revision"] == snapshot
            && row["count"] == 1
            && kv["key"] == openssl::base64::encode_block(end.as_bytes())
            && kv["value"] == openssl::base64::encode_block(receipt.as_bytes())
            && kv["create_revision"] == stopped
            && kv["version"] == 1
            && kv.get("lease").is_none_or(|v| v == 0)
            && stopped > admission
            && stopped <= snapshot,
        "invalid stop proof"
    );
    Ok(stopped)
}

pub(super) fn outage(
    run: &Run,
    store: &Cluster,
    admission: u64,
    start: &str,
    receipt: &str,
) -> Result<()> {
    let peer = store.members[(store.index + 1) % 3].0.id() as i32;
    ensure!(
        unsafe { libc::kill(peer, libc::SIGSTOP) } == 0,
        "cannot pause stop peer"
    );
    let probe = confirm(run, store, admission, start, receipt);
    ensure!(
        unsafe { libc::kill(peer, libc::SIGCONT) } == 0,
        "cannot resume stop peer"
    );
    ensure!(probe.is_err(), "stop minority unexpectedly confirmed");
    let failure = probe.unwrap_err().to_string();
    fs::write(run.dir.join("cold-minority.stderr"), &failure)?;
    let reason = decision::quorum_timeout(&failure)?;
    run.event(json!({"cold_stop_minority_refused":true,"admission":admission,"reason":reason}))
}

#[test]
fn stop_proof_requires_permanent_exact_receipt() {
    let mut row = json!({"header":{"revision":16},"count":1,"kvs":[{"key":"aw==","value":"dg==","version":1,"create_revision":14,"mod_revision":14}]});
    let check = |r: &Value, s: &str| {
        proof(
            &json!({"responses":[{"Response":{"response_range":r}}]}),
            16,
            12,
            "k",
            s,
        )
    };
    assert_eq!(check(&row, "v").unwrap(), 14);
    assert!(check(&row, "x").is_err());
    for (key, value) in [
        ("lease", 1),
        ("version", 2),
        ("create_revision", 13),
        ("mod_revision", 17),
    ] {
        let mut altered = row.clone();
        altered["kvs"][0][key] = json!(value);
        assert!(check(&altered, "v").is_err());
    }
    row["header"]["revision"] = json!(15);
    assert!(check(&row, "v").is_err());
}

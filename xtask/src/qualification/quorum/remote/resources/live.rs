// SPDX-License-Identifier: BSD-2-Clause
//! Pre-open the four management connections while the source is running.
//! The controller supplies sequencing only. The servers sign in separately
//! to the quorum and validate all state transitions themselves.
use super::*;
use std::os::fd::OwnedFd;
mod closure;
pub(super) use closure::replace;
pub(super) use closure::voter_loss;

pub(super) fn replacement_role(fault: &str) -> Option<&str> {
    fault
        .strip_prefix("replace-")
        .or_else(|| fault.strip_prefix("reboot-"))
}

pub(super) struct Pending {
    job: Process,
    stdin: UnixStream,
    log: PathBuf,
    role: String,
    transcript: String,
}
impl Pending {
    fn arm(run: &Run, node: &Machine, command: String) -> Result<Self> {
        let (stdin, remote) = UnixStream::pair()?;
        let name = format!("live-{}", node.role);
        let job = run.launch_input(
            node.tunnel().arg(command),
            &name,
            Stdio::from(OwnedFd::from(remote)),
            true,
        )?;
        let mut lane = Self {
            job,
            stdin,
            log: run.dir.join(format!("{name}.log")),
            role: node.role.clone(),
            transcript: String::new(),
        };
        lane.expect(run, "prepared", false)?;
        Ok(lane)
    }
    fn expect(&mut self, run: &Run, reply: &str, last: bool) -> Result<()> {
        self.transcript.push_str(reply);
        self.transcript.push('\n');
        let start = Instant::now();
        if last {
            self.job
                .finish(10)
                .with_context(|| format!("{} {reply}", self.role))?;
        }
        loop {
            let seen = fs::read_to_string(&self.log)?;
            if seen == self.transcript {
                break;
            }
            ensure!(
                !last
                    && self.transcript.starts_with(&seen)
                    && start.elapsed() < Duration::from_secs(10)
                    && self.job.0.try_wait()?.is_none(),
                "{} missing {reply}, got {seen:?}",
                self.role
            );
            sleep(Duration::from_millis(2));
        }
        run.event(json!({"phase":"live-barrier","role":self.role,"reply":reply}))
    }
}
#[derive(PartialEq, Debug)]
enum Reply {
    Granted,
    Missing,
    Invalid,
}

fn grant_reply(success: bool, output: &[u8]) -> Reply {
    match (success, output) {
        (true, b"prepared\nsealed\ngranted\n") => Reply::Granted,
        (true, b"prepared\nsealed\n") => Reply::Missing,
        _ => Reply::Invalid,
    }
}

// Consume the SSH process even on timeout so retirement can rebind its
// voter tunnels. Never issue a second grant to resolve an ambiguous one.
fn confirm(run: &Run, mut lane: Pending) -> Result<Reply> {
    let status = lane.job.finish_status(10)?;
    let reply = grant_reply(status.success(), &fs::read(&lane.log)?);
    if reply == Reply::Granted {
        run.event(json!({"phase":"live-barrier","role":lane.role,"reply":"granted"}))?;
    } else {
        run.event(json!({"phase":"grant-unconfirmed","role":lane.role,
            "exit_code":status.code(),"missing":reply == Reply::Missing}))?;
    }
    Ok(reply)
}

pub(super) enum Transfer {
    Granted(Process, u32, u32),
    Interrupted(Process, String, Option<Pending>),
}

// Only the direct child's exit status is evidence of local arbiter loss.
// A live process is not a fencing proof. Both grants are still required.
fn release(
    arbiter: &mut std::process::Child,
    marker: &Path,
    require_exit: bool,
) -> Result<Option<std::process::ExitStatus>> {
    if let Some(status) = arbiter.try_wait()? {
        return Ok(Some(status));
    }
    ensure!(
        !require_exit,
        "injected arbiter exit not observed at release"
    );
    File::create_new(marker)?;
    Ok(None)
}

pub(super) fn transfer(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&Machine; 3],
    arbiter: &mut Machine,
    first: &str,
) -> Result<Transfer> {
    let fault = std::env::var("AOS_RESOURCE_INTERRUPT").unwrap_or_default();
    if let Some(drop) = std::env::var_os("AOS_MANAGEMENT_DROP") {
        ensure!(
            drop == "1" && matches!(fault.as_str(), "partition" | "isolate"),
            "management packet loss requires partition or isolate"
        );
    }
    ensure!(
        matches!(
            fault.as_str(),
            "" | "before"
                | "during"
                | "after"
                | "volume"
                | "unretired"
                | "retire"
                | "partial"
                | "observe"
                | "missing"
                | "partition"
                | "replace"
                | "reboot"
                | "voter"
                | "settle"
                | "confirm"
                | "peer"
                | "isolate"
        ),
        "invalid live fault"
    );
    let [storage, network, beta] = nodes;
    let arm = |node: &Machine| {
        let command = if fault == "missing" && first == node.role {
            "/bin/aos-custody cutover-no-reply"
        } else {
            "/bin/aos-custody cutover"
        };
        Pending::arm(run, node, command.into())
    };
    let mut disk = arm(storage)?;
    let mut net = arm(network)?;
    let cmd = format!("/bin/aos-owner {} 2 {}", links.id, links.service);
    let mut owner = Pending::arm(run, arbiter, format!("{cmd} live-owner"))?;
    let mut writer = Pending::arm(run, beta, format!("{cmd} live-start"))?;
    // Make may rebuild xtask between controller startup and guest launch.
    // Compare the running executables, independent of their path on disk.
    let runner = sha256_file(Path::new("/proc/self/exe"))?;
    run.event(json!({"phase":"live-runner","sha256":runner}))?;
    let mut child = run.launch(
        Command::new("make")
            .arg("qualification-live-migration")
            .env("AOS_LIVE_RUNNER_SHA256", runner)
            .env_remove("AOS_LAB_PARENT")
            .env_remove("AOS_RESOURCE_FENCE")
            .env("TMPDIR", "/var/tmp")
            .env("AOS_REMOTE_LANES", &links.dir),
        "transfer",
    )?;
    let started = Instant::now();
    while !links.dir.join("cut").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && started.elapsed() < Duration::from_secs(480),
            "transfer failed before remote cut"
        );
        sleep(Duration::from_millis(2));
    }
    let cut = Instant::now();
    let trace = fs::read_to_string(run.dir.join("transfer.log"))?;
    for direction in ["outbound", "inbound"] {
        let marker = format!("source gateway echo forwarded {direction}");
        ensure!(
            trace.lines().filter(|s| *s == marker).count() == 1,
            "missing authorized source echo {direction}"
        );
    }
    run.event(json!({"phase":"source-echo","outbound":true,"inbound":true}))?;
    run.event(json!({"phase":"remote-cut","instance":links.id}))?;
    let (a, b) = if first == "storage" {
        (&mut disk, &mut net)
    } else {
        (&mut net, &mut disk)
    };
    a.stdin.write_all(b"-")?;
    a.expect(run, "sealed", false)?;
    owner.stdin.write_all(b"?")?;
    owner.expect(run, "partial refused", false)?;
    b.stdin.write_all(b"-")?;
    b.expect(run, "sealed", false)?;
    if fault == "before" {
        return Ok(Transfer::Interrupted(child, fault, None));
    }
    // Both remote resources are sealed. A failed worker or missing
    // signal cannot turn either proof into a new owner or writer.
    let ready = links.dir.join("validated");
    while !ready.try_exists()? {
        if child.0.try_wait()?.is_some() || cut.elapsed() >= Duration::from_secs(60) {
            validation(run, links, store, false, true, None)?;
            ensure!(fault == "volume", "worker failed before validation");
            return Ok(Transfer::Interrupted(child, fault, None));
        }
        sleep(Duration::from_millis(2));
    }
    ensure!(
        fault != "volume" && child.0.try_wait()?.is_none(),
        "unexpected validation"
    );
    if fault == "unretired" {
        validation(run, links, store, true, true, Some((&mut owner, arbiter)))?;
        return Ok(Transfer::Interrupted(child, fault, None));
    }
    validation(run, links, store, true, true, None)?;
    owner.stdin.write_all(b"!")?;
    owner.expect(run, "ownership committed", true)?;
    if fault == "during" {
        return Ok(Transfer::Interrupted(child, fault, None));
    }
    writer.stdin.write_all(b"!")?;
    if fault == "observe" {
        // Do not wait here or tell the recovery path the process died.
        // The independent start and grant requests are still in flight.
        arbiter.process.0.kill()?;
        run.event(json!({"phase":"signal-sent","role":"arbiter","pid":arbiter.process.0.id(),"signal":libc::SIGKILL}))?;
    }
    writer.expect(run, "start permitted", true)?;
    if fault == "partial" {
        let (mut consumed, delayed) = if first == "storage" {
            (disk, net)
        } else {
            (net, disk)
        };
        consumed.stdin.write_all(b"+")?;
        consumed.expect(run, "granted", true)?;
        return Ok(Transfer::Interrupted(
            child,
            format!("partial-{first}"),
            Some(delayed),
        ));
    }
    let grants = (|| -> Result<_> {
        disk.stdin.write_all(b"+")?;
        net.stdin.write_all(b"+")?;
        let storage = confirm(run, disk);
        let network = confirm(run, net);
        Ok((storage?, network?))
    })();
    match grants {
        Ok((Reply::Granted, Reply::Granted)) if fault != "missing" => {}
        Ok((Reply::Missing, Reply::Granted)) if fault == "missing" && first == "storage" => {
            return Ok(Transfer::Interrupted(child, "missing-storage".into(), None))
        }
        Ok((Reply::Granted, Reply::Missing)) if fault == "missing" && first == "network" => {
            return Ok(Transfer::Interrupted(child, "missing-network".into(), None))
        }
        failure => {
            eprintln!("unconfirmed grant pair: {failure:?}");
            return Ok(Transfer::Interrupted(child, "uncertain".into(), None));
        }
    }
    if matches!(
        fault.as_str(),
        "partition" | "isolate" | "replace" | "reboot" | "voter"
    ) {
        return Ok(Transfer::Interrupted(
            child,
            format!("{fault}-{first}"),
            None,
        ));
    }
    if matches!(fault.as_str(), "after" | "retire") {
        return Ok(Transfer::Interrupted(child, fault, None));
    }
    if let Some(status) = release(
        &mut arbiter.process.0,
        &links.dir.join("granted"),
        fault == "observe",
    )? {
        run.event(json!({"phase":"power-loss","role":"arbiter","observed":true,"pid":arbiter.process.0.id(),
            "signal":status.signal(),"exit_code":status.code()}))?;
        return Ok(Transfer::Interrupted(child, "observed".into(), None));
    }
    run.event(
        json!({"phase":"remote-ready","instance":links.id,"elapsed_us":cut.elapsed().as_micros()}),
    )?;
    let promoted = progress(run, links.service, &links.id, 2, 0)?;
    let log = fs::read_to_string(run.dir.join("live-storage.log"))?;
    ensure!(log == "prepared\nsealed\ngranted\n", "invalid receipt");
    let sealed = fs::read_to_string(run.dir.join("live-storage.stderr"))?;
    let frozen = sealed
        .lines()
        .find_map(|s| s.strip_prefix("sealed-next "))
        .context("missing seal")?
        .parse()?;
    Ok(Transfer::Granted(child, frozen, promoted))
}

// The validator is a trusted host principal with no owner, grant or
// start write permission. Never retry a transaction of uncertain outcome.
fn validation(
    run: &Run,
    links: &Links,
    store: &Cluster,
    ready: bool,
    apply: bool,
    interrupt: Option<(&mut Pending, &mut Machine)>,
) -> Result<()> {
    let id = &links.id;
    let port = links.service;
    let decision = if ready { "ready" } else { "quarantine" };
    let label = if apply {
        "validation"
    } else {
        "validation-replay"
    };
    let mut input = tempfile::tempfile()?;
    writeln!(input, "value(\"owner\") = \"{id}-1\"")?;
    writeln!(input, "value(\"start/1\") = \"{id}-1\"")?;
    writeln!(input, "value(\"intent/2\") = \"{id}-2-{port}\"")?;
    writeln!(input, "value(\"storage\") = \"{id}-1-beta\"")?;
    writeln!(input, "value(\"network\") = \"{id}-1-beta-{port}\"")?;
    writeln!(input, "version(\"start/2\") = \"0\"")?;
    writeln!(input, "version(\"validation/2\") = \"0\"\n")?;
    writeln!(
        input,
        "put validation/2 {id}-2-{port}-{decision}\n\nget validation/2\n"
    )?;
    input.rewind()?;
    let mut command = store.ctl("validator");
    command.arg("txn");
    if apply {
        command.args(["-w", "json"]);
    }
    let mut child = run.launch_input(&mut command, label, input.into(), true)?;
    child.finish(10)?;
    let result = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
    let mut event =
        json!({"phase":label,"decision":decision,"instance":id,"port":port,"applied":apply});
    if !apply {
        ensure!(
            result.lines().next() == Some("FAILURE"),
            "unexpected validation replay"
        );
        return run.event(event);
    }
    let txn: Value = serde_json::from_str(&result)?;
    ensure!(txn["succeeded"] == true, "validation not committed");
    if !ready {
        // Exercise the conflicting compare while the credential still works.
        validation(run, links, store, true, false, None)?;
    }
    let interrupted = interrupt.is_some();
    if let Some((lane, arbiter)) = interrupt {
        run.event(json!({"phase":"unretired-ready","instance":id,"port":port,"revision":txn["header"]["revision"]}))?;
        lane.stdin.write_all(b"?")?;
        lane.expect(run, "unretired refused", true)?;
        arbiter.crash(run)?;
    }
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "validator", "validator"]),
    )?;
    for args in [
        &["put", "validation/2", "stale"][..],
        &["del", "validation/2"],
    ] {
        roles::deny(run, store, "validator", args)?;
    }
    let read: Value = serde_json::from_str(&output(store.ctl("root").args([
        "get",
        "validation/2",
        "--consistency=l",
        "-w",
        "json",
    ]))?)?;
    event["retirement"] = check_retirement(&txn, &read, &format!("{id}-2-{port}-{decision}"))?;
    let release = if ready && !interrupted {
        "ready"
    } else {
        "quarantine"
    };
    event["release"] = certify(
        run,
        links,
        store,
        &event["retirement"],
        decision,
        release,
        true,
    )?;
    if interrupted {
        certify(
            run,
            links,
            store,
            &event["retirement"],
            decision,
            "ready",
            false,
        )?;
    }
    run.event(event)
}

// Only the administrator already responsible for revocation can write
// release/2. The ready proposal alone never opens either service.
fn certify(
    run: &Run,
    links: &Links,
    store: &Cluster,
    proof: &Value,
    proposal: &str,
    decision: &str,
    apply: bool,
) -> Result<Value> {
    let id = &links.id;
    let port = links.service;
    let revision = proof["commit"]
        .as_u64()
        .context("missing validation revision")?;
    let mut input = tempfile::tempfile()?;
    writeln!(input, "mod(\"validation/2\") = \"{revision}\"")?;
    writeln!(
        input,
        "value(\"validation/2\") = \"{id}-2-{port}-{proposal}\""
    )?;
    writeln!(input, "value(\"owner\") = \"{id}-1\"")?;
    writeln!(input, "value(\"start/1\") = \"{id}-1\"")?;
    writeln!(input, "value(\"intent/2\") = \"{id}-2-{port}\"")?;
    writeln!(input, "value(\"storage\") = \"{id}-1-beta\"")?;
    writeln!(input, "value(\"network\") = \"{id}-1-beta-{port}\"")?;
    for key in ["start/2", "grant/storage/2", "grant/network/2", "release/2"] {
        writeln!(input, "version(\"{key}\") = \"0\"")?;
    }
    writeln!(
        input,
        "\nput release/2 {id}-2-{port}-{decision}\n\nget release/2\n"
    )?;
    input.rewind()?;
    let name = if apply { "release" } else { "release-replay" };
    run.launch_input(
        store.ctl("root").args(["txn", "-w", "json"]),
        name,
        input.into(),
        true,
    )?
    .finish(10)?;
    let reply: Value = serde_json::from_reader(File::open(run.dir.join(format!("{name}.log")))?)?;
    ensure!(
        reply["header"]["cluster_id"] == proof["cluster"],
        "release cluster changed"
    );
    if !apply {
        let range = &reply["responses"][0]["Response"]["response_range"];
        ensure!(
            reply.get("succeeded").is_none_or(|v| v == false)
                && range["count"] == 1
                && range["kvs"][0]["version"] == 1
                && range["kvs"][0]["value"]
                    == openssl::base64::encode_block(
                        format!("{id}-2-{port}-quarantine").as_bytes()
                    ),
            "quarantine overwritten"
        );
        run.event(
            json!({"phase":"release-replay","applied":false,"decision":"quarantine","instance":id}),
        )?;
        return Ok(Value::Null);
    }
    let committed = reply["header"]["revision"]
        .as_u64()
        .context("release revision")?;
    ensure!(
        reply["succeeded"] == true
            && committed > proof["observed"].as_u64().context("retirement snapshot")?,
        "release not committed"
    );
    Ok(json!({"decision":decision,"revision":committed}))
}

// Version one alone also describes a deleted and recreated decision.
fn check_retirement(txn: &Value, read: &Value, expected: &str) -> Result<Value> {
    let header = &txn["header"];
    let commit = header["revision"].as_u64().context("validation commit")?;
    let cluster = header["cluster_id"]
        .as_u64()
        .context("validation cluster")?;
    let observed = read["header"]["revision"]
        .as_u64()
        .context("validation snapshot")?;
    let kv = &read["kvs"][0];
    ensure!(
        txn["succeeded"] == true
            && commit > 0
            && cluster > 0
            && read["header"]["cluster_id"] == cluster
            && observed >= commit
            && read["count"] == 1
            && read["kvs"].as_array().is_some_and(|v| v.len() == 1)
            && kv["version"] == 1
            && kv["create_revision"] == commit
            && kv["mod_revision"] == commit
            && kv.get("lease").is_none_or(|v| v == 0)
            && kv["key"] == openssl::base64::encode_block(b"validation/2")
            && kv["value"] == openssl::base64::encode_block(expected.as_bytes()),
        "validation changed before credential retirement"
    );
    Ok(json!({"cluster":cluster,"commit":commit,"observed":observed}))
}

#[test]
fn retirement_pins_original_validation() -> Result<()> {
    let header = json!({"revision":12,"cluster_id":123});
    let txn = json!({"succeeded":true,"header":header});
    let read = json!({"header":header,"count":1,"kvs":[{
        "key":openssl::base64::encode_block(b"validation/2"),
        "value":openssl::base64::encode_block(b"example"),
        "version":1,"create_revision":12,"mod_revision":12
    }]});
    let check = |r: &Value| check_retirement(&txn, r, "example");
    ensure!(check(&read)?["commit"] == 12);
    let mut later = read.clone();
    later["header"]["revision"] = json!(14);
    ensure!(check(&later)?["observed"] == 14);
    // Delete and put the identical bytes again at version one.
    for field in ["mod_revision", "create_revision"] {
        later["kvs"][0][field] = json!(14);
    }
    ensure!(check(&later).is_err());
    for (pointer, value) in [
        ("/header/revision", json!(11)),
        ("/header/cluster_id", json!(321)),
        ("/kvs/0/key", json!("wrong")),
        ("/kvs/0/value", json!("wrong")),
        ("/kvs/0/version", json!(2)),
        ("/kvs/0/mod_revision", json!(11)),
        ("/kvs/0/create_revision", json!(11)),
        ("/count", json!(0)),
        ("/kvs", json!([])),
        ("/kvs", json!([read["kvs"][0], read["kvs"][0]])),
    ] {
        let mut bad = read.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        ensure!(check(&bad).is_err(), "accepted {pointer}");
    }
    let mut leased = read.clone();
    leased["kvs"][0]["lease"] = json!(2);
    ensure!(check(&leased).is_err());
    ensure!(check_retirement(&Value::Null, &read, "example").is_err());
    ensure!(check_retirement(
        &json!({"succeeded":false,"header":header}),
        &read,
        "example"
    )
    .is_err());
    Ok(())
}

#[test]
#[ignore = "requires three private etcd voters and AOS_RESOURCE_FENCE=live"]
fn recreated_validation_is_not_the_original() -> Result<()> {
    ensure!(live_mode(), "use live permissions");
    let temp = private_dir().tempdir()?;
    let run = Run {
        root: temp.path().to_owned(),
        dir: temp.path().to_owned(),
        start: Instant::now(),
    };
    let mut users = USERS.to_vec();
    users.push("validator");
    let store = Cluster::bootstrap(&run, "retirement-test", false, &users)?;
    permissions(&store, true)?;
    let value = "retirement-test-2-4096-quarantine";
    let mut input = tempfile::tempfile()?;
    writeln!(
        input,
        "version(\"validation/2\") = \"0\"\n\nput validation/2 {value}\n\nget validation/2\n"
    )?;
    input.rewind()?;
    let txn: Value = serde_json::from_str(&output(
        store
            .ctl("validator")
            .args(["txn", "-w", "json"])
            .stdin(input),
    )?)?;
    let read = || -> Result<Value> {
        Ok(serde_json::from_str(&output(store.ctl("root").args([
            "get",
            "validation/2",
            "--consistency=l",
            "-w",
            "json",
        ]))?)?)
    };
    let original = read()?;
    check_retirement(&txn, &original, value)?;
    ensure!(output(store.ctl("validator").args(["del", "validation/2"]))? == "1");
    ensure!(output(store.ctl("validator").args(["put", "validation/2", value]))? == "OK");
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "validator", "validator"]),
    )?;
    roles::deny(&run, &store, "validator", &["del", "validation/2"])?;
    let replaced = read()?;
    let old = &original["kvs"][0];
    let new = &replaced["kvs"][0];
    ensure!(
        new["version"] == 1
            && old["value"] == new["value"]
            && new["create_revision"].as_u64().context("new revision")?
                > old["create_revision"].as_u64().context("old revision")?
    );
    ensure!(
        check_retirement(&txn, &replaced, value).is_err(),
        "accepted recreated decision"
    );
    println!(
        "{}",
        json!({"original":old,"recreated":new,"rejected":true})
    );
    Ok(())
}

pub(super) fn check_quarantine(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&Machine; 2],
    beta: &Machine,
) -> Result<()> {
    ensure!(
        !links.dir.join("validated").try_exists()?,
        "unexpected receiver validation"
    );
    let decision = output(store.ctl("root").args([
        "get",
        "validation/2",
        "--consistency=l",
        "--print-value-only",
    ]))?;
    ensure!(
        decision == format!("{}-2-{}-quarantine", links.id, links.service),
        "quarantine changed"
    );
    run.event(json!({"phase":"quarantine-readback","decision":decision}))?;
    check_sealed(run, links, nodes, beta)
}

pub(super) fn retire(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&mut Machine; 2],
    beta: &Machine,
    delayed: Option<Pending>,
    fault: &str,
) -> Result<()> {
    ensure!(links.dir.join("validated").try_exists()? && !links.dir.join("granted").try_exists()?);
    // Attempt both closures even when one reply is lost. A retry requires
    // matching live service and quorum evidence. Never release here.
    // The delayed lane still owns the three loopback voter listeners.
    // Authenticate a separate command without trying to rebind them.
    let close = |node: &Machine, label: &str, expected: &str| {
        let ssh = if delayed.as_ref().is_some_and(|lane| lane.role == node.role) {
            node.ssh()
        } else {
            node.tunnel()
        };
        rpc_via(run, node, ssh, label, "5", expected)
    };
    let [storage, network] = nodes;
    closure::close_pair(run, links, store, [storage, network], beta, fault, &close)?;
    if fault.starts_with("isolate-") {
        return Ok(());
    }
    let nodes = [&*storage, &*network];
    for node in nodes {
        close(node, "repeat-retire", "refused")?;
    }
    if let Some(mut lane) = delayed {
        lane.stdin.write_all(b"+")?;
        lane.expect(run, "grant refused", true)?;
    }
    check_sealed(run, links, nodes, beta)
}

pub(super) fn check_sealed(
    run: &Run,
    links: &Links,
    nodes: [&Machine; 2],
    beta: &Machine,
) -> Result<()> {
    let before = [
        status(run, nodes[0], "sealed-before")?,
        status(run, nodes[1], "sealed-before")?,
    ];
    rpc(
        run,
        beta,
        "quarantined",
        &format!("denied {} 2", links.id),
        "inactive refused",
    )?;
    for (node, prior) in nodes.into_iter().zip(before) {
        for (label, step) in [("reseal", "0"), ("stale", "1"), ("next", "2")] {
            rpc(run, node, label, step, "refused")?;
        }
        let after = status(run, node, "sealed-after")?;
        ensure!(
            prior[0] == 0
                && after[0] == 0
                && prior[1] == after[1]
                && after[2] > prior[2]
                && after[3] > prior[3],
            "quarantined {} accepted traffic or missing retries",
            node.role
        );
    }
    let mut client = TcpStream::connect_timeout(
        &([127, 0, 0, 1], links.service).into(),
        Duration::from_secs(2),
    )?;
    client.set_read_timeout(Some(Duration::from_secs(2)))?;
    ensure!(client.read(&mut [0])? == 0, "quarantined publication");
    run.event(json!({"phase":"quarantine-confirmed","publication":false,"writers":0}))
}

// Reuse all v7 replay checks, including the raw clock samples and relay
// reconstruction. No separate, more permissive deadline for remote runs.
fn evidence(run: &Run) -> Result<PathBuf> {
    let text = fs::read_to_string(run.dir.join("transfer.log"))?;
    let mut paths = text
        .lines()
        .filter_map(|s| s.strip_prefix("Qualification evidence: "));
    let path = Path::new(paths.next().context("missing transfer evidence")?);
    ensure!(
        paths.next().is_none()
            && path.parent() == run.dir.parent()
            && path
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with("checkpoint-fp-move-")),
        "unexpected transfer evidence"
    );
    Ok(path.to_owned())
}
pub(super) fn replay(run: &Run) -> Result<Value> {
    let path = evidence(run)?;
    let row = crate::cmd_test::qualification::receiver_series::fp_trial(&path, false)?;
    ensure!(row["live"].is_object(), "missing live workload");
    fs::write(
        run.dir.join("transfer.json"),
        serde_json::to_vec_pretty(&row)?,
    )?;
    run.event(json!({"phase":"remote-replay","validator_retired":true,"source_admission":true,"voter_watch":true,"paired_settlement":true,"peer_watch":true,"instance":row["instance"],"evidence":path.file_name(),"cut":row["cut"],
        "transfer_us":row["live"]["transfer_us"],"stop_us":row["final_stop"]["through_dispatch_max_us"],
        "application_us":row["application_us"],"deadline":row["live"]["under_limit"]==true && row["under_limit"]==true}))?;
    Ok(row)
}

// The resource owner can commit before start, and both can commit
// before the receiver is told to dispatch. Never infer authority from
// a missing SSH response. Re-read the quorum and both actual services.
pub(super) fn interrupted(
    run: &Run,
    links: &Links,
    store: &Cluster,
    nodes: [&Machine; 2],
    mut child: Process,
    fault: &str,
) -> Result<Value> {
    ensure!(
        !links.dir.join("granted").try_exists()?,
        "released during fault"
    );
    if fault != "volume" {
        File::create_new(links.dir.join("abort"))?;
    }
    let _ = child.finish(100);
    ensure!(
        child.0.try_wait()?.is_some_and(|s| !s.success()),
        "transfer not aborted"
    );
    let dir = evidence(run)?;
    let report: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    ensure!(
        report["passed"] == false
            && (if fault == "volume" {
                report["error"] == "destination NBD digest mismatch"
            } else {
                report["error"]
                    .as_str()
                    .is_some_and(|e| e.contains("remote release interrupted"))
            })
            && report["cleanup"]["children_remaining"] == 0
            && report["cleanup"]["scratch_removed"] == true,
        "unrelated failure or cleanup error: {}",
        report["error"]
    );
    let mut reaped = 0;
    let mut damaged = 0;
    let mut source_hash = None;
    for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
        let row: Value = serde_json::from_str(&line?)?;
        let event = &row["event"];
        match event["phase"].as_str() {
            Some("source-reaped") => reaped += 1,
            Some("trial-volume-damaged") if event["offset"] == (64u64 << 20) - 1 => damaged += 1,
            Some("commit" | "validation-ready" | "destination-pair") if fault == "volume" => {
                bail!("corrupt receiver admitted")
            }
            Some("storage-revoked") => source_hash = event["disk"].as_str().map(str::to_owned),
            Some("destination-writer" | "remote-grant" | "dispatched" | "dispatch-intent") => {
                bail!("unexpected dispatch")
            }
            _ => {}
        }
    }
    ensure!(
        reaped == 1 && !links.dir.join("final-volume").try_exists()?,
        "missing source fence"
    );
    ensure!(
        damaged == usize::from(fault == "volume"),
        "wrong damage trial"
    );
    let owner = if matches!(fault, "before" | "volume" | "unretired") {
        1
    } else {
        2
    };
    let active = if fault == "after" { 2 } else { 0 };
    let unresolved = fault.strip_prefix("isolate-");
    for key in ["owner", "start/2", "grant/storage/2", "grant/network/2"] {
        let actual =
            output(
                store
                    .ctl("root")
                    .args(["get", key, "--consistency=l", "--print-value-only"]),
            )?;
        let expected = if key == "owner" {
            format!("{}-{owner}", links.id)
        } else if matches!(fault, "retire" | "observed" | "uncertain")
            || fault.starts_with("partial-")
            || fault.starts_with("missing-")
            || fault.starts_with("partition-")
            || fault.starts_with("voter-")
            || replacement_role(fault).is_some()
            || unresolved.is_some()
        {
            if key == "start/2" {
                format!("{}-2", links.id)
            } else if unresolved.is_some_and(|role| key == format!("grant/{role}/2")) {
                links.id.clone()
            } else if fault == "uncertain" && actual == format!("{}-cancelled", links.id) {
                format!("{}-cancelled", links.id)
            } else if fault
                .strip_prefix("partial-")
                .is_some_and(|role| key != format!("grant/{role}/2"))
            {
                format!("{}-cancelled", links.id)
            } else {
                format!("{}-retired", links.id)
            }
        } else if active == 0 {
            String::new()
        } else if key == "start/2" {
            format!("{}-2", links.id)
        } else {
            links.id.clone()
        };
        ensure!(actual == expected, "wrong {key} after {fault}: {actual:?}");
        run.event(json!({"phase":"interrupted-authority","key":key,"value":actual}))?;
    }
    for node in nodes {
        if unresolved == Some(node.role.as_str()) {
            continue;
        }
        let [epoch, _, denied, ..] = status(run, node, "interrupted")?;
        let counts = guest::sample(run, links, &node.role, node.admin, "interrupted")?;
        if unresolved.is_some() || fault.starts_with("partition-") || fault.starts_with("voter-") {
            ensure!(
                counts[3] >= 4 && (node.role != "storage" || counts[5] >= 2),
                "missing Beta denials"
            );
        }
        ensure!(
            epoch == active
                && denied > 0
                && if replacement_role(fault) == Some(node.role.as_str()) {
                    counts[0] == 0 && counts[3] >= 2 && (node.role != "storage" || counts[5] > 0)
                } else {
                    counts[0] > 0
                }
                && counts[1] == 0
                && counts[2] > 0
                && (node.role != "storage" || counts[4] > 0),
            "unexpected authority after {fault} on {}",
            node.role
        );
    }
    let hash = source_hash.context("missing source image")?;
    let active = unresolved.is_none().then_some(active);
    run.event(json!({"phase":"interrupted","fault":fault,"source_sha256":hash,"unresolved":unresolved,"active":active,"owner":owner}))?;
    Ok(
        json!({"fault":fault,"unresolved":unresolved,"active":active,"owner":owner,"source_sha256":hash}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_exact_successful_grant_can_release() {
        let good = b"prepared\nsealed\ngranted\n";
        assert_eq!(grant_reply(true, good), Reply::Granted);
        assert_eq!(grant_reply(false, good), Reply::Invalid);
        assert_eq!(grant_reply(true, b"prepared\nsealed\n"), Reply::Missing);
        for transcript in [
            b"granted\n".as_slice(),
            b"prepared\nsealed\ngrant refused\n",
            b"prepared\nsealed\ngranted",
            b"prepared\nsealed\ngranted\ngranted\n",
        ] {
            assert_eq!(grant_reply(true, transcript), Reply::Invalid);
        }
    }

    #[test]
    fn arbiter_release_requires_a_running_child() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let marker = dir.path().join("granted");
        let mut exited = Command::new("true").spawn()?;
        ensure!(exited.wait()?.success());
        ensure!(release(&mut exited, &marker, false)?.is_some());
        ensure!(!marker.try_exists()?);
        let mut child = Command::new("sleep").arg("15").spawn()?;
        let check = (|| -> Result<()> {
            ensure!(release(&mut child, &marker, true).is_err());
            ensure!(!marker.try_exists()?);
            ensure!(release(&mut child, &marker, false)?.is_none());
            ensure!(marker.is_file());
            ensure!(release(&mut child, &marker, false).is_err());
            Ok(())
        })();
        let _ = child.kill();
        child.wait()?;
        check
    }
}

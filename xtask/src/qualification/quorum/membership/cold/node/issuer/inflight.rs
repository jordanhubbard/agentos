//! Isolate the private leader only while observing one authenticated
//! UserGrantRole RPC. Never select a voter from the caller's environment.
use super::*;
use crate::cmd_test::qualification::cleanup::children;
use std::os::unix::process::ExitStatusExt;

pub(super) fn enabled() -> bool {
    std::env::var("AOS_TEST_GRANT_LOSS").as_deref() == Ok("1")
}

pub(super) fn leader(run: &Run, store: &Cluster, label: &str) -> Result<usize> {
    Ok(leader_index(&store.status(run, label)?, &store.endpoints)?.0)
}

pub(super) fn issue(run: &Run, store: &Cluster, claim: &str) -> Result<()> {
    run.event(json!({"issuer_cut":"grant-ready","claim":claim,"endpoint":store.endpoints[0]}))?;
    File::create_new(run.dir.join("cut"))?;
    let deadline = Instant::now() + Duration::from_secs(30);
    while !run.dir.join("submit").try_exists()? {
        ensure!(Instant::now() < deadline, "missed grant release");
        sleep(Duration::from_millis(10));
    }
    run.event(json!({"grant_attempt":ARM,"claim":claim}))?;
    let mut child = run.launch_query(
        store
            .ctl("root")
            .args(["user", "grant-role", "armvirt-next", ARM]),
        "grant",
    )?;
    child.finish(10)?;
    bail!("grant returned before interruption")
}

struct Paused(Vec<i32>);
impl Drop for Paused {
    fn drop(&mut self) {
        for &pid in &self.0 {
            // SAFETY: direct, unreaped children of this disposable lab.
            unsafe {
                libc::kill(pid, libc::SIGCONT);
            }
        }
    }
}
impl Paused {
    fn voters(store: &Cluster, leader: usize, followers: bool) -> Result<Self> {
        let mut held = Self(Vec::new());
        for (i, process) in store.members.iter().enumerate() {
            if (i == leader) == followers {
                continue;
            }
            let pid = i32::try_from(process.0.id())?;
            ensure!(
                pid > 1 && unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
                "voter pause failed"
            );
            held.0.push(pid);
        }
        ensure!(
            held.0.len() == if followers { 2 } else { 1 },
            "wrong private quorum"
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        for pid in &held.0 {
            loop {
                // Wait for a group stop, including the Go RPC threads. WSTOPPED
                // leaves exit handling to the owning Child on an early exit.
                let mut info = std::mem::MaybeUninit::<libc::siginfo_t>::zeroed();
                let rc = unsafe {
                    libc::waitid(
                        libc::P_PID,
                        *pid as u32,
                        info.as_mut_ptr(),
                        libc::WSTOPPED | libc::WNOHANG,
                    )
                };
                ensure!(rc == 0, "voter wait failed");
                let info = unsafe { info.assume_init() };
                if unsafe { info.si_pid() } == *pid {
                    ensure!(
                        info.si_code == libc::CLD_STOPPED
                            && unsafe { info.si_status() } == libc::SIGSTOP,
                        "unexpected voter stop"
                    );
                    break;
                }
                ensure!(Instant::now() < deadline, "voter not stopped");
                sleep(Duration::from_millis(5));
            }
        }
        Ok(held)
    }
    fn resume(mut self) -> Result<()> {
        while let Some(&pid) = self.0.last() {
            ensure!(
                unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
                "voter resume failed"
            );
            self.0.pop();
        }
        Ok(())
    }
}

type Status = std::collections::BTreeMap<String, u64>;

fn snapshot(metrics: &str) -> Result<((u64, u64), Status)> {
    let counts = rpc::service_counts(metrics, "Auth", "UserGrantRole")?;
    let mut codes = Status::new();
    for line in metrics.lines().filter(|s| {
        s.starts_with("grpc_server_handled_total{")
            && s.contains("grpc_service=\"etcdserverpb.Auth\"")
            && s.contains("grpc_method=\"UserGrantRole\"")
    }) {
        let (labels, count) = line.rsplit_once(' ').context("missing grant counter")?;
        let (_, value) = labels
            .split_once("grpc_code=\"")
            .context("missing grant status")?;
        let (code, _) = value.split_once('"').context("bad grant status")?;
        ensure!(
            !code.is_empty() && codes.insert(code.to_owned(), count.parse()?).is_none(),
            "ambiguous grant status"
        );
    }
    Ok((counts, codes))
}

fn outcome(start: &Status, end: &Status) -> Result<String> {
    let mut code = None;
    ensure!(
        start.keys().all(|key| end.contains_key(key)),
        "lost grant counters"
    );
    for (k, v) in end {
        match v.checked_sub(*start.get(k).unwrap_or(&0)) {
            Some(0) => (),
            Some(1) if code.is_none() => code = Some(k.clone()),
            _ => bail!("ambiguous grant status change"),
        }
    }
    code.context("missing grant status change")
}

pub(super) fn interrupt(
    run: &Run,
    store: &Cluster,
    dir: &Path,
    issuer: &mut Process,
) -> Result<()> {
    let index = leader(run, store, "grant-cut")?;
    let marker = fs::read_to_string(dir.join("events.jsonl"))?;
    let ready: Value = serde_json::from_str(marker.lines().last().context("no issuer")?)?;
    ensure!(
        ready["event"]["endpoint"] == store.endpoints[index],
        "grant leader changed"
    );
    let sample_grant = || snapshot(&rpc::metrics(store, index)?);
    let (baseline, before) = sample_grant()?;
    ensure!(baseline.0 == baseline.1, "unrelated grant in flight");
    let held = Paused::voters(store, index, true)?;
    File::create_new(dir.join("submit"))?;
    let deadline = Instant::now() + Duration::from_secs(3);
    let pending = loop {
        let (sample, _) = sample_grant()?;
        if sample == (baseline.0 + 1, baseline.1) {
            break sample;
        }
        ensure!(
            sample == baseline && Instant::now() < deadline,
            "missed grant RPC {sample:?}"
        );
        sleep(Duration::from_millis(5));
    };
    let [client]: [i32; 1] = children(issuer.0.id().try_into()?)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected one grant child"))?;
    ensure!(
        client > 1 && fs::read_link(format!("/proc/{client}/exe"))?.ends_with("etcdctl"),
        "wrong grant child"
    );
    // Freeze the private leader too so that it cannot observe cancellation
    // or handle the request during the kill and reap interval.
    let frozen = Paused::voters(store, index, false)?;
    issuer.0.kill()?;
    ensure!(
        issuer.0.wait()?.signal() == Some(libc::SIGKILL),
        "missed issuer kill"
    );
    let mut status = 0;
    loop {
        // SAFETY: this process is the subreaper of the pinned issuer's child.
        let got = unsafe { libc::waitpid(client, &mut status, libc::WNOHANG) };
        if got == client {
            break;
        }
        ensure!(
            got == 0 && Instant::now() < deadline,
            "grant child not reaped"
        );
        sleep(Duration::from_millis(5));
    }
    ensure!(
        libc::WIFSIGNALED(status)
            && libc::WTERMSIG(status) == libc::SIGKILL
            && fs::metadata(dir.join("grant.log"))?.len() == 0,
        "client completed or replied"
    );
    run.event(json!({"leader_held_through_reap":frozen.0,"pending":pending,"client":client}))?;
    frozen.resume()?;
    let (after, _) = sample_grant()?;
    run.event(json!({"grant_rpc":"UserGrantRole","leader":index,"followers":held.0,"baseline":baseline,"pending":pending,
        "after_client_loss":after,"client_reaped":client,"issuer":issuer.0.id(),"reply_bytes":0}))?;
    held.resume()?;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let (sample, final_codes) = sample_grant()?;
        if sample == (pending.0, pending.0) {
            let code = outcome(&before, &final_codes)?;
            return run.event(json!({"grant_rpc_finished":sample,"grpc_code":code,
                "status_before":before,"status_after":final_codes}));
        }
        ensure!(
            sample == pending && Instant::now() < deadline,
            "unsettled grant {sample:?}"
        );
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn grant_counter_scope_and_ambiguity() {
    let text = r#"grpc_server_started_total{grpc_method="UserGrantRole",grpc_service="etcdserverpb.Auth"} 3
grpc_server_handled_total{grpc_code="OK",grpc_service="etcdserverpb.Auth",grpc_method="UserGrantRole"} 2
grpc_server_handled_total{grpc_code="OK",grpc_service="etcdserverpb.KV",grpc_method="UserGrantRole"} 99
grpc_server_handled_total{grpc_code="Canceled",grpc_service="etcdserverpb.Auth",grpc_method="UserGrantRole"} 1"#;
    let (counts, end) = snapshot(text).unwrap();
    assert_eq!(counts, (3, 3));
    let start = Status::from([("OK".to_owned(), 2)]);
    assert_eq!(outcome(&start, &end).unwrap(), "Canceled");
    assert!(outcome(&end, &start).is_err());
    assert!(outcome(&end, &end).is_err());
    assert!(outcome(&Status::new(), &end).is_err());
    assert!(snapshot(&text.replace("Canceled", "OK")).is_err());
}

pub(super) fn readback(run: &Run, store: &Cluster, granted: bool) -> Result<()> {
    for (i, endpoint) in store.endpoints.iter().enumerate() {
        for (role, expected) in [(ARM, false), ("armvirt-next", granted)] {
            let mut cmd = client(endpoint, store.private.path(), "root");
            ensure!(
                read_role(&mut cmd, role, ARM)? == expected,
                "role disagreement on voter {i}"
            );
        }
        run.event(json!({"grant_readback":i,"granted":granted,"revoked":ARM}))?;
    }
    Ok(())
}

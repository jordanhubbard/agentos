//! The worker consumes a single startup permission after the host closes
//! the voter path and confirms removal of its temporary read role.
use super::*;
use roles::volume::Access;
use std::io::Write;
use std::os::unix::net::{UnixListener, UnixStream};

fn expect(stream: &mut UnixStream, expected: u8) -> Result<()> {
    let mut msg = [0];
    stream.read_exact(&mut msg)?;
    ensure!(msg == [expected], "unexpected admission message");
    Ok(())
}
fn bounded(stream: UnixStream) -> Result<UnixStream> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    Ok(stream)
}

pub(in super::super::super::super) fn verify_grant(
    run: &Run,
    cluster: &Cluster,
    access: Access,
    head: &str,
) -> Result<()> {
    let relay = link::local(run, cluster)?;
    let mut gate = bounded(UnixStream::connect("/client/gate.sock")?)?;
    let mut idle = Vec::new();
    if std::env::var_os("AOS_RELAY_FILL").is_some() {
        for _ in 0..48 {
            idle.push(UnixStream::connect("/client/voter.sock")?);
        }
        run.event(json!({"abandoned_streams":idle.len()}))?;
    }
    gate.write_all(b"R")?;
    expect(&mut gate, b'G')?;
    drop(idle);
    let verified = access.verify(run, cluster, head);
    drop(relay);
    if let Err(e) = verified {
        let timeout = e
            .to_string()
            .lines()
            .any(|l| l == "Error: context deadline exceeded");
        run.event(json!({"grant_verification_failed":true,"deadline_exceeded":timeout}))?;
        if timeout && std::env::var_os("AOS_DROP_REFUSAL").is_some() {
            run.event(json!({"worker_lost_before_refusal":true}))?;
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            bail!("worker survived");
        }
        gate.write_all(if timeout { b"T" } else { b"F" })?;
        return Err(e);
    }
    // Remove the private copy too, before any QEMU process starts.
    for entry in fs::read_dir(cluster.private.path())? {
        fs::remove_file(entry?.path())?;
    }
    gate.write_all(b"V")?;
    expect(&mut gate, b'B')?;
    ensure!(
        fs::read_dir("/client")?.next().is_none()
            && UnixStream::connect("/client/voter.sock")
                .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
        "relay survived grant removal"
    );
    run.event(json!({"relay_closed_before_boot":true,"client_files_removed":true}))
}

pub(in super::super) struct Gate(UnixListener, Option<String>);
impl Gate {
    pub(in super::super) fn bind(dir: &Path, cmd: &mut Command, access: Access) -> Result<Self> {
        let listener = UnixListener::bind(dir.join("gate.sock"))?;
        listener.set_nonblocking(true)?;
        let fault = std::env::var("AOS_RELAY_FAULT")
            .ok()
            .filter(|fault| fault.starts_with("next-") == (access == Access::Replacement));
        if access == Access::Initial
            && std::env::var("AOS_UNUSED_FAULT").as_deref() == Ok("ambiguous")
        {
            cmd.args(["--setenv", "AOS_DROP_REFUSAL", "1"]);
        }
        if fault.as_deref() == Some("saturated") {
            cmd.args(["--setenv", "AOS_RELAY_FILL", "1"]);
        }
        Ok(Self(listener, fault))
    }
    pub(in super::super) fn verify(
        self,
        run: &Run,
        store: &Cluster,
        process: &mut Process,
        relay: link::Relay,
    ) -> Result<Option<UnixStream>> {
        let start = Instant::now();
        let mut gate = loop {
            match self.0.accept() {
                Ok((stream, _)) => break bounded(stream)?,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    ensure!(
                        process.0.try_wait()?.is_none()
                            && start.elapsed() < Duration::from_secs(30),
                        "worker failed to reach admission"
                    );
                    sleep(Duration::from_millis(10));
                }
                Err(e) => return Err(e.into()),
            }
        };
        expect(&mut gate, b'R')?;
        match self.1.as_deref() {
            None => {
                gate.write_all(b"G")?;
                expect(&mut gate, b'V')?;
                drop(relay);
                return Ok(Some(gate));
            }
            Some("during" | "next-during") => interrupt(run, store, &mut gate, relay)?,
            Some("before" | "saturated") => {
                let start = Instant::now();
                drop(relay);
                let elapsed = start.elapsed();
                run.event(json!({"cut_before_read":self.1,"shutdown_us":elapsed.as_micros()}))?;
                ensure!(elapsed < Duration::from_secs(3), "relay shutdown stalled");
                gate.write_all(b"G")?;
            }
            _ => bail!("invalid relay fault"),
        }
        expect(&mut gate, b'T')?;
        run.event(json!({"relay_fault_verified":self.1}))?;
        Ok(None)
    }
}

// Only this isolated lab uses the voter. Count actual Range RPCs on
// the authenticated metrics endpoint instead of inferring TLS framing.
fn ranges(metrics: &str) -> Result<(u64, u64)> {
    let mut started = None;
    let mut handled = 0u64;
    for line in metrics.lines() {
        if !line.contains("grpc_method=\"Range\"")
            || !line.contains("grpc_service=\"etcdserverpb.KV\"")
        {
            continue;
        }
        let (name, value) = line.rsplit_once(' ').context("counter format")?;
        if name.starts_with("grpc_server_started_total{") {
            ensure!(
                started.replace(value.parse()?).is_none(),
                "duplicate started counter"
            );
        } else if name.starts_with("grpc_server_handled_total{") {
            handled = handled
                .checked_add(value.parse()?)
                .context("counter overflow")?;
        }
    }
    Ok((started.context("missing Range counters")?, handled))
}
fn counts(store: &Cluster) -> Result<(u64, u64)> {
    let dir = store.private.path();
    let data = output(
        command("/usr/bin/curl")
            .args([
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--noproxy",
                "*",
                "--max-time",
                "1",
                "--cacert",
            ])
            .arg(dir.join("member.crt"))
            .arg("--cert")
            .arg(dir.join("root.crt"))
            .arg("--key")
            .arg(dir.join("root.key"))
            .arg(format!("{}/metrics", store.endpoints[store.index])),
    )?;
    ranges(&data)
}

fn interrupt(run: &Run, store: &Cluster, gate: &mut UnixStream, relay: link::Relay) -> Result<()> {
    let (baseline, done) = counts(store)?;
    ensure!(baseline == done, "unrelated Range in flight");
    let peer = jail::Handle::open(store.members[(store.index + 1) % 3].0.id())?;
    peer.signal(libc::SIGSTOP)?;
    let result = (|| -> Result<()> {
        gate.write_all(b"G")?;
        let start = Instant::now();
        loop {
            let (seen, handled) = counts(store)?;
            if seen == baseline + 1 && handled == baseline {
                drop(relay);
                run.event(json!({"cut_during_read":true,"started":seen,"handled":handled}))?;
                return Ok(());
            }
            ensure!(
                start.elapsed() < Duration::from_secs(3),
                "no outstanding Range"
            );
            sleep(Duration::from_millis(10));
        }
    })();
    peer.signal(libc::SIGCONT)?;
    result
}

#[test]
fn range_metrics_require_one_counter_and_sum_all_statuses() {
    let started = r#"grpc_server_started_total{grpc_method="Range",grpc_service="etcdserverpb.KV",grpc_type="unary"} 7"#;
    let responses = r#"grpc_server_handled_total{grpc_code="OK",grpc_method="Range",grpc_service="etcdserverpb.KV"} 4
grpc_server_handled_total{grpc_code="PermissionDenied",grpc_method="Range",grpc_service="etcdserverpb.KV"} 2
grpc_server_started_total{grpc_method="Put",grpc_service="etcdserverpb.KV"} 4"#;
    assert_eq!(ranges(&format!("{started}\n{responses}")).unwrap(), (7, 6));
    assert!(ranges(responses).is_err());
    assert!(ranges(&format!("{started}\n{started}")).is_err());
}

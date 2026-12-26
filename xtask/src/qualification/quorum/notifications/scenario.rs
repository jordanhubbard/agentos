use super::*;
use std::os::unix::process::ExitStatusExt;

struct Lab {
    store: Cluster,
    clients: tempfile::TempDir,
    keys: tempfile::TempDir,
}

fn head(generation: u64, sequence: u64) -> Head {
    Head {
        generation,
        sequence,
    }
}
fn publish(generation: u64, sequence: u64) -> Request {
    Request::Publish {
        head: head(generation, sequence),
        data: format!("sample-{generation}-{sequence}"),
    }
}
fn subscribe(generation: u64, after: u64) -> Request {
    Request::Subscribe { generation, after }
}

impl Lab {
    fn new(run: &Run) -> Result<Self> {
        Self::bootstrap(run, &["root", "controller"])
    }
    fn bootstrap(run: &Run, principals: &[&str]) -> Result<Self> {
        let store = Cluster::bootstrap(run, "notifications", false, principals)?;
        let root = |args: &[&str]| output(store.ctl("root").args(args));
        for &name in principals {
            root(&["user", "add", name, "--no-password"])?;
        }
        root(&["user", "grant-role", "root", "root"])?;
        root(&["role", "add", "broker"])?;
        root(&[
            "role",
            "grant-permission",
            "broker",
            "--prefix",
            "readwrite",
            "notify/",
        ])?;
        root(&["user", "grant-role", "controller", "broker"])?;
        root(&["auth", "enable"])?;
        ensure!(
            root(&["put", "notify/head", "1-0"])? == "OK",
            "no initial head"
        );
        let keys = roles::client_files(&store, "controller")?;
        credentials(run, keys.path(), "server")?;
        let clients = private_dir().tempdir()?;
        fs::copy(
            keys.path().join("server.crt"),
            clients.path().join("server.crt"),
        )?;
        for name in SUBJECTS.into_iter().chain(["untrusted"]) {
            credentials(run, clients.path(), name)?;
            if name != "untrusted" {
                let file = format!("{name}.crt");
                fs::copy(clients.path().join(&file), keys.path().join(&file))?;
            }
        }
        // Client credentials are absent from the store trust bundle.
        fs::copy(
            keys.path().join("member.crt"),
            clients.path().join("member.crt"),
        )?;
        let before = fs::metadata(run.dir.join("n0.log"))?.len() as usize;
        let rejected = client(&store.endpoints[0], clients.path(), "reader1")
            .args(["get", "notify/head"])
            .output()?;
        ensure!(
            !rejected.status.success()
                && rejected.stdout.is_empty()
                && fs::read(run.dir.join("n0.log"))?
                    .get(before..)
                    .context("member log reset")?
                    .split(|b| *b == b'\n')
                    .any(rejected_issuer),
            "reader reached raw store"
        );
        run.event(json!({"reader_store_tls_denied":true,"openssl":openssl::version::version()}))?;
        Ok(Self {
            store,
            keys,
            clients,
        })
    }

    fn start(
        &self,
        run: &Run,
        label: &str,
        interrupt: Option<Head>,
    ) -> Result<(Process, SocketAddr)> {
        let config = Config {
            endpoint: self.store.endpoints[0].clone(),
            keys: self.keys.path().to_owned(),
            ready: self.keys.path().join(label),
            interrupt,
            epoch: None,
        };
        let process = Self::launch(run, label, &config)?;
        Self::ready(run, label, &config, process)
    }
    fn launch(run: &Run, label: &str, config: &Config) -> Result<Process> {
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(&mut input, config)?;
        input.rewind()?;
        let process = run.launch_input(
            Command::new(std::env::current_exe()?).arg("qualification-broker"),
            label,
            input.into(),
            true,
        )?;
        Ok(process)
    }
    fn ready(
        run: &Run,
        label: &str,
        config: &Config,
        mut process: Process,
    ) -> Result<(Process, SocketAddr)> {
        let start = Instant::now();
        loop {
            if let Ok(text) = fs::read_to_string(&config.ready) {
                if let Ok(addr) = text.trim().parse::<SocketAddr>() {
                    ensure!(addr.ip().is_loopback(), "public port");
                    run.event(json!({"broker":label,"pid":process.0.id(),"address":addr}))?;
                    return Ok((process, addr));
                }
            }
            ensure!(
                process.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(12),
                "broker startup {label}"
            );
            sleep(Duration::from_millis(20));
        }
    }

    fn tls(&self, socket: TcpStream, who: &str) -> Result<Stream> {
        let p = self.clients.path();
        let mut ctx = SslConnector::builder(SslMethod::tls_client())?;
        identity(&mut ctx, p, who)?;
        let server = cert(p, "server")?;
        let mut trust = X509StoreBuilder::new()?;
        trust.add_cert(server.clone())?;
        ctx.set_cert_store(trust.build());
        let stream = ctx
            .build()
            .connect("127.0.0.1", Timed::new(socket, 10))
            .map_err(|_| anyhow::anyhow!("broker handshake refused"))?;
        ensure!(
            stream
                .ssl()
                .peer_certificate()
                .context("missing broker cert")?
                .to_der()?
                == server.to_der()?,
            "wrong broker"
        );
        Ok(stream)
    }

    fn connect(&self, addr: SocketAddr, who: &str) -> Result<Stream> {
        self.tls(
            TcpStream::connect_timeout(&addr, Duration::from_secs(2))?,
            who,
        )
    }

    fn call(&self, addr: SocketAddr, who: &str, req: Request) -> Result<Value> {
        let mut stream = self.connect(addr, who)?;
        send(&mut stream, &req)?;
        receive(&mut stream)
    }

    fn denied(&self, addr: SocketAddr, who: &str, req: Request) -> Result<()> {
        ensure!(
            self.call(addr, who, req)? == json!({"denied":true}),
            "unexpected authorization for {who}"
        );
        Ok(())
    }

    fn open(
        &self,
        addr: SocketAddr,
        g: u64,
        after: u64,
        seq: u64,
        gap: Value,
    ) -> Result<(Stream, String)> {
        let mut stream = self.connect(addr, &format!("reader{g}"))?;
        send(&mut stream, &subscribe(g, after))?;
        let ready: Value = receive(&mut stream)?;
        let session = ready["session"]
            .as_str()
            .context("subscription refused")?
            .to_owned();
        ensure!(
            session.len() == 32
                && ready == json!({"ready":head(g,seq),"gap":gap,"session":session}),
            "unexpected gap"
        );
        Ok((stream, session))
    }

    fn push(&self, addr: SocketAddr, g: u64, seq: u64, status: &str) -> Result<()> {
        ensure!(
            self.call(addr, &format!("writer{g}"), publish(g, seq))?
                == json!({"published":head(g,seq),"delivery":status}),
            "publication verdict {g}-{seq}"
        );
        Ok(())
    }

    fn verify_audit(&self, g: u64, seq: u64, expected: &str) -> Result<u64> {
        let key = format!("notify/audit/{g}-{seq}");
        let raw = output(
            self.store
                .ctl("root")
                .args(["get", &key, "--print-value-only"]),
        )?;
        let proof: Value = serde_json::from_str(&output(
            self.store.ctl("root").args(["get", &key, "-w", "json"]),
        )?)?;
        ensure!(
            raw == expected && proof["kvs"][0]["version"] == 1,
            "audit mismatch {key}"
        );
        proof["kvs"][0]["mod_revision"]
            .as_u64()
            .context("missing revision")
    }
}

fn delivered(socket: &mut Stream, g: u64, seq: u64) -> Result<()> {
    socket.get_mut().deadline = Instant::now() + Duration::from_secs(3);
    let response: Value = receive(socket)?;
    ensure!(
        response == json!({"event":head(g,seq),"data":format!("sample-{g}-{seq}")}),
        "wrong delivery"
    );
    Ok(())
}

fn closed(socket: &mut Stream) -> Result<()> {
    socket.get_mut().deadline = Instant::now() + Duration::from_secs(3);
    match socket.read(&mut [0]) {
        Ok(0) => Ok(()),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::UnexpectedEof | std::io::ErrorKind::ConnectionReset
            ) =>
        {
            Ok(())
        }
        other => bail!("expected stream closure, got {other:?}"),
    }
}

fn stopped(child: &mut Process, signal: Option<i32>) -> Result<()> {
    let start = Instant::now();
    loop {
        if let Some(status) = child.0.try_wait()? {
            ensure!(
                !status.success() && status.signal() == signal,
                "unexpected broker exit {status}"
            );
            return Ok(());
        }
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "broker still running"
        );
        sleep(Duration::from_millis(20));
    }
}

pub(in super::super::super) fn test(run: &Run) -> Result<Value> {
    let lab = Lab::new(run)?;
    let (mut first, addr) = lab.start(run, "broker-first", Some(head(1, 4)))?;
    ensure!(
        lab.call(addr, "untrusted", subscribe(1, 0)).is_err(),
        "untrusted subscriber"
    );
    let mut malformed = lab.connect(addr, "reader1")?;
    malformed.write_all(&513u16.to_be_bytes())?;
    closed(&mut malformed)?;
    lab.denied(addr, "reader1", publish(1, 1))?;
    lab.denied(addr, "writer1", Request::Rotate { generation: 1 })?;
    lab.denied(addr, "reader2", subscribe(1, 0))?;
    lab.denied(addr, "reader1", subscribe(1, 1))?;
    let (mut slow, session) = lab.open(addr, 1, 0, 0, Value::Null)?;
    lab.push(addr, 1, 1, "queued")?;
    delivered(&mut slow, 1, 1)?;
    lab.denied(
        addr,
        "reader1",
        Request::Ack {
            head: head(1, 1),
            session: "wrong".into(),
        },
    )?;
    ensure!(
        lab.call(
            addr,
            "reader1",
            Request::Ack {
                head: head(1, 1),
                session: session.clone()
            }
        )? == json!({"accepted":head(1,1)}),
        "ack refused"
    );
    lab.push(addr, 1, 2, "queued")?;
    lab.push(addr, 1, 3, "overflow")?;
    delivered(&mut slow, 1, 2)?;
    closed(&mut slow)?;
    let (mut interrupted, _) = lab.open(addr, 1, 2, 3, json!([3, 3]))?;
    lab.denied(
        addr,
        "reader1",
        Request::Ack {
            head: head(1, 3),
            session,
        },
    )?;
    ensure!(
        lab.call(addr, "writer1", publish(1, 4)).is_err(),
        "unexpected reply at crash"
    );
    stopped(&mut first, Some(libc::SIGKILL))?;
    closed(&mut interrupted)?;
    let logs = fs::read_to_string(run.dir.join("broker-first.log"))?;
    ensure!(
        logs.contains("\"tls_rejected\":true") && logs.contains("\"malformed\":\"reader1\""),
        "unverified negative controls"
    );
    run.event(json!({"overflow_gap":[3,3],"killed_after_commit":"1-4","old_stream_closed":true}))?;

    let (mut second, addr) = lab.start(run, "broker-second", None)?;
    lab.denied(addr, "writer1", publish(1, 4))?;
    let (mut old, _) = lab.open(addr, 1, 3, 4, json!([4, 4]))?;
    // Queue the second TCP connection while the authenticated request
    // is one byte short. The broker serializes requests in accept order.
    let order = std::env::var("AOS_NOTIFY_FIRST").unwrap_or_else(|_| "publish".to_owned());
    let (leading, trailing, first_req, next_req) = match order.as_str() {
        "publish" => (
            "writer1",
            "admin",
            publish(1, 5),
            Request::Rotate { generation: 1 },
        ),
        "rotate" => {
            lab.push(addr, 1, 5, "queued")?;
            (
                "admin",
                "writer1",
                Request::Rotate { generation: 1 },
                publish(1, 6),
            )
        }
        _ => bail!("expected publish or rotate"),
    };
    let mut lead = lab.connect(addr, leading)?;
    let mut frame = Vec::new();
    send(&mut frame, &first_req)?;
    let (&last, body) = frame.split_last().context("missing frame")?;
    lead.write_all(body)?;
    let queued = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
    lead.write_all(&[last])?;
    let mut follow = lab.tls(queued, trailing)?;
    send(&mut follow, &next_req)?;
    let second_reply: Value = receive(&mut follow)?;
    let first_reply: Value = receive(&mut lead)?;
    let cut = if order == "publish" {
        ensure!(
            first_reply == json!({"published":head(1,5),"delivery":"queued"}),
            "in-flight decision"
        );
        second_reply
    } else {
        ensure!(
            second_reply == json!({"denied":true}),
            "queued stale writer accepted"
        );
        first_reply
    };
    ensure!(
        cut == json!({"cut":head(1,5),"active":head(2,0)}),
        "wrong cut"
    );
    lab.denied(addr, "writer1", publish(1, 6))?;
    lab.denied(addr, "writer1", publish(2, 1))?;
    lab.denied(addr, "reader1", subscribe(1, 5))?;
    lab.denied(addr, "reader1", subscribe(2, 0))?;
    lab.denied(addr, "admin", Request::Rotate { generation: 1 })?;
    let (mut fresh, _) = lab.open(addr, 2, 0, 0, Value::Null)?;
    lab.push(addr, 2, 1, "queued")?;
    delivered(&mut fresh, 2, 1)?;
    // Delay reading the old stream until the new event is observable.
    delivered(&mut old, 1, 5)?;
    closed(&mut old)?;
    run.event(json!({"cut":cut,"old_buffered":"1-5","new_delivery":"2-1","old_eof":true}))?;
    second.0.kill()?;
    stopped(&mut second, Some(libc::SIGKILL))?;
    closed(&mut fresh)?;

    let (mut third, addr) = lab.start(run, "broker-third", None)?;
    lab.denied(addr, "reader1", subscribe(1, 5))?;
    lab.denied(addr, "writer1", publish(2, 2))?;
    let (mut restored, _) = lab.open(addr, 2, 1, 1, Value::Null)?;
    lab.push(addr, 2, 2, "queued")?;
    delivered(&mut restored, 2, 2)?;
    // Attempt a linearizable subscription read while the only reachable
    // member lacks quorum. Do not infer anything from a timed-out write.
    for member in &lab.store.members[1..] {
        ensure!(
            unsafe { libc::kill(member.0.id() as i32, libc::SIGSTOP) } == 0,
            "cannot stop peer"
        );
    }
    let unavailable = lab.call(addr, "reader2", subscribe(2, 2));
    let exit = stopped(&mut third, None);
    for member in &lab.store.members[1..] {
        ensure!(
            unsafe { libc::kill(member.0.id() as i32, libc::SIGCONT) } == 0,
            "cannot resume peer"
        );
    }
    exit?;
    ensure!(unavailable.is_err(), "minority served cursor");
    decision::quorum_timeout(&fs::read_to_string(run.dir.join("broker-third.stderr"))?)?;
    closed(&mut restored)?;
    let (mut fourth, addr) = lab.start(run, "broker-fourth", None)?;
    let (mut live, _) = lab.open(addr, 2, 2, 2, Value::Null)?;
    lab.push(addr, 2, 3, "queued")?;
    delivered(&mut live, 2, 3)?;
    fourth.0.kill()?;
    stopped(&mut fourth, Some(libc::SIGKILL))?;
    let mut revisions = Vec::new();
    for (g, end) in [(1, 5), (2, 3)] {
        if g == 2 {
            revisions.push(lab.verify_audit(2, 0, "admin-after-1-5")?);
        }
        for s in 1..=end {
            let payload = format!("sample-{g}-{s}");
            revisions.push(lab.verify_audit(
                g,
                s,
                &format!("writer{g}-{:x}", Sha256::digest(payload.as_bytes())),
            )?);
        }
    }
    ensure!(revisions.windows(2).all(|r| r[0] < r[1]), "unordered audit");
    let audit: Value = serde_json::from_str(&output(lab.store.ctl("root").args([
        "get",
        "notify/audit/",
        "--prefix",
        "-w",
        "json",
    ]))?)?;
    ensure!(
        audit["count"] == 9 && audit["kvs"].as_array().is_some_and(|keys| keys.len() == 9),
        "extra audit records"
    );
    for label in ["first", "second", "third", "fourth"] {
        let log = fs::read_to_string(run.dir.join(format!("broker-{label}.log")))?;
        ensure!(!log.contains("sample-"), "payload logged");
    }
    Ok(
        json!({"scope":"one workload, single broker, loopback mTLS","audit_revisions":revisions,"first":order,
        "overflow_gap":[3,3],"crash_gap":[4,4],"cut":cut,"queued_before_cut_read_after_cut":true,
        "old_stream_closed":true,"raw_store_denied":true,"minority_closed":true,"last":head(2,3)}),
    )
}

// The custody path sends only typed lifecycle transitions. It never waits
// for transport or client acknowledgement during the ownership change.
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
#[derive(PartialEq)]
enum Notice {
    Rotate,
    Released,
}
pub(in super::super) struct Feed {
    tx: Option<SyncSender<(Notice, Instant)>>,
    worker: Option<std::thread::JoinHandle<Result<Value>>>,
    dropped: u32,
}
impl Feed {
    pub(in super::super) fn start(run: &Run, instance: &str) -> Result<Self> {
        let Some(mode) = std::env::var_os("AOS_NOTIFY_MODE") else {
            return Ok(Self {
                tx: None,
                worker: None,
                dropped: 0,
            });
        };
        ensure!(mode == "live" || mode == "loss", "expected live or loss");
        let (tx, rx) = sync_channel(2);
        let id = instance.to_owned();
        let observer = Run {
            dir: run.dir.join("notifications"),
            root: run.root.clone(),
            start: run.start,
        };
        fs::create_dir(&observer.dir)?;
        let worker = std::thread::Builder::new()
            .name("custody-notices".into())
            .spawn(move || observe(&observer, &id, mode == "loss", rx))?;
        Ok(Self {
            tx: Some(tx),
            worker: Some(worker),
            dropped: 0,
        })
    }
    fn submit(&mut self, event: Notice) {
        if let Some(tx) = &self.tx {
            if tx.try_send((event, Instant::now())).is_err() {
                self.dropped += 1;
            }
        }
    }
    pub(in super::super) fn rotate(&mut self) {
        self.submit(Notice::Rotate);
    }
    pub(in super::super) fn released(mut self) -> Result<Value> {
        self.submit(Notice::Released);
        self.tx.take();
        let Some(worker) = self.worker.take() else {
            return Ok(Value::Null);
        };
        let result = worker
            .join()
            .map_err(|_| anyhow::anyhow!("observer panicked"))??;
        ensure!(self.dropped == 0, "unexpected observer queue loss");
        Ok(result)
    }
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn notice(
    lab: &Lab,
    addr: SocketAddr,
    stream: &mut Stream,
    g: u64,
    id: &str,
    state: &str,
) -> Result<u64> {
    let data = format!("{id}/{state}");
    let point = head(g, 1);
    let expected = format!("writer{g}-{:x}", Sha256::digest(data.as_bytes()));
    ensure!(
        lab.call(
            addr,
            &format!("writer{g}"),
            Request::Publish {
                head: point,
                data: data.clone()
            }
        )? == json!({"published":point,"delivery":"queued"}),
        "lost notification"
    );
    stream.get_mut().deadline = Instant::now() + Duration::from_secs(3);
    let event: Value = receive(stream)?;
    ensure!(
        event == json!({"event":point,"data":data}),
        "wrong notification"
    );
    lab.verify_audit(g, 1, &expected)
}

fn observe(run: &Run, id: &str, loss: bool, rx: Receiver<(Notice, Instant)>) -> Result<Value> {
    let lab = Lab::new(run)?;
    let (mut broker, addr) = lab.start(run, "observer", None)?;
    let (mut old, _) = lab.open(addr, 1, 0, 0, Value::Null)?;
    let first = notice(&lab, addr, &mut old, 1, id, "admitted")?;
    run.event(json!({"observed":"admitted","instance":id,"revision":first}))?;
    if loss {
        broker.0.kill()?;
        stopped(&mut broker, Some(libc::SIGKILL))?;
        closed(&mut old)?;
        run.event(json!({"broker_lost":true,"instance":id}))?;
    }
    let ready = Instant::now();
    let (transition, when) = rx.recv_timeout(Duration::from_secs(650))?;
    ensure!(
        transition == Notice::Rotate && ready < when,
        "missed real rotation"
    );
    if loss {
        let (last, _) = rx.recv_timeout(Duration::from_secs(230))?;
        ensure!(
            last == Notice::Released,
            "missing release after observer loss"
        );
        let high =
            output(
                lab.store
                    .ctl("root")
                    .args(["get", "notify/head", "--print-value-only"]),
            )?;
        ensure!(high == "1-1", "unexpected post-loss delivery");
        run.event(json!({"undelivered":["rotation","release"],"instance":id}))?;
        return Ok(json!({"instance":id,"mode":"loss","observed":1,"undelivered":2,"last":high}));
    }
    let cut = lab.call(addr, "admin", Request::Rotate { generation: 1 })?;
    ensure!(
        cut == json!({"cut":head(1,1),"active":head(2,0)}),
        "wrong lifecycle cut"
    );
    closed(&mut old)?;
    let revision = lab.verify_audit(2, 0, "admin-after-1-1")?;
    lab.denied(addr, "reader1", subscribe(2, 0))?;
    let (mut new, _) = lab.open(addr, 2, 0, 0, Value::Null)?;
    let linked = Instant::now();
    run.event(json!({"rotation":revision,"old_closed":true,"instance":id}))?;
    let (last, released) = rx.recv_timeout(Duration::from_secs(230))?;
    ensure!(
        last == Notice::Released && linked < released,
        "late observer cutover"
    );
    let final_rev = notice(&lab, addr, &mut new, 2, id, "released")?;
    ensure!(
        first < revision && revision < final_rev,
        "unordered lifecycle"
    );
    run.event(json!({"observed":"released","instance":id,"revision":final_rev}))?;
    Ok(
        json!({"instance":id,"mode":"live","observed":2,"undelivered":0,"old_closed":true,
        "audit":[first,revision,final_rev],"cut_ms":linked.duration_since(when).as_millis(),
        "release_notice_ms":released.elapsed().as_millis()}),
    )
}
mod failover;
pub(super) use failover::await_owner;
pub(in super::super::super) use failover::test as failover_test;

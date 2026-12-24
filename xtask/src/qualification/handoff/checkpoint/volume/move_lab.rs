//! Cold transfer between two Linux directories under one lab controller.
//! Only the receiver selects local paths. The wire carries fixed file slots.
use super::*;
use openssl::ssl::{SslAcceptor, SslConnector, SslMethod, SslStream, SslVerifyMode};
use openssl::x509::store::X509StoreBuilder;
use quorum::notifications::{cert, identity, Timed};
use std::net::{TcpListener, TcpStream};

pub(in super::super::super::super) mod recovery;
pub(in super::super::super::super) mod series;
const MAX_GENERATIONS: u64 = 8;
const SLOTS: [(&str, u64); 4] = [
    ("manifest.json", 4096),
    ("disk.raw", BYTES),
    ("loader.elf", 256 << 20),
    ("agentos.img", 256 << 20),
];
type Stream = SslStream<Timed>;

pub(in super::super::super::super) fn tls(dir: &Path, client: bool) -> Result<(Stream, Stream)> {
    let mut server = SslAcceptor::mozilla_intermediate_v5(SslMethod::tls_server())?;
    identity(&mut server, dir, "sink")?;
    let mut trust = X509StoreBuilder::new()?;
    let sender = cert(dir, "sender")?;
    trust.add_cert(sender.clone())?;
    server.set_cert_store(trust.build());
    server.set_verify(SslVerifyMode::PEER | SslVerifyMode::FAIL_IF_NO_PEER_CERT);
    let server = server.build();
    let mut ctx = SslConnector::builder(SslMethod::tls_client())?;
    if client {
        identity(&mut ctx, dir, "sender")?;
    }
    let sink = cert(dir, "sink")?;
    let mut trust = X509StoreBuilder::new()?;
    trust.add_cert(sink.clone())?;
    ctx.set_cert_store(trust.build());
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let tx = TcpStream::connect_timeout(&listener.local_addr()?, Duration::from_secs(2))?;
    listener.set_nonblocking(true)?;
    let (rx, addr) = listener.accept()?;
    ensure!(addr == tx.local_addr()?, "unexpected volume connection");
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || server.accept(Timed::new(rx, 60)));
        let connected = ctx.build().connect("127.0.0.1", Timed::new(tx, 60));
        let accepted = worker
            .join()
            .map_err(|_| anyhow::anyhow!("TLS worker panic"))?;
        let rx = accepted.map_err(|error| anyhow::anyhow!("volume server: {error}"))?;
        let tx = connected.map_err(|error| anyhow::anyhow!("volume client: {error}"))?;
        ensure!(
            rx.ssl()
                .peer_certificate()
                .context("missing sender")?
                .to_der()?
                == sender.to_der()?
                && tx
                    .ssl()
                    .peer_certificate()
                    .context("missing sink")?
                    .to_der()?
                    == sink.to_der()?,
            "volume TLS identity mismatch"
        );
        Ok((tx, rx))
    })
}

fn header(n: u64, pin: &str) -> Result<Vec<u8>> {
    ensure!(
        (1..=MAX_GENERATIONS).contains(&n)
            && pin.len() == 64
            && pin.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid transfer header"
    );
    Ok([b"AOSVOL01".as_slice(), &n.to_be_bytes(), pin.as_bytes()].concat())
}

fn send(mut stream: Stream, source: &Store, n: u64, pin: &str, cut: bool) -> Result<()> {
    stream.write_all(&header(n, pin)?)?;
    for i in (1..=n).rev() {
        let dir = directory(&source.path().join(format!("gen-{i}")))?;
        for (name, max) in SLOTS {
            let file = import::input_file(&dir, name, max)?;
            let len = file.metadata()?.len();
            stream.write_all(&len.to_be_bytes())?;
            if cut && name == "disk.raw" {
                ensure!(
                    std::io::copy(&mut file.take(1 << 20), &mut stream)? == 1 << 20,
                    "short injection"
                );
                stream.shutdown()?;
                ensure!(stream.read(&mut [0])? == 0, "unexpected sink response");
                return Ok(());
            }
            ensure!(
                std::io::copy(&mut file.take(len), &mut stream)? == len,
                "short volume send"
            );
        }
    }
    stream.shutdown()?;
    ensure!(stream.read(&mut [0])? == 0, "unexpected sink response");
    Ok(())
}

fn receive(mut stream: Stream, destination: &Store, n: u64, pin: &str) -> Result<u64> {
    let expected = header(n, pin)?;
    let mut request = vec![0; expected.len()];
    stream.read_exact(&mut request)?;
    ensure!(request == expected, "wrong volume generation or pin");
    let mut bytes = 0;
    for i in (1..=n).rev() {
        let dir = private_dir().tempdir_in(destination.path())?;
        for (name, max) in SLOTS {
            let mut raw = [0; 8];
            stream.read_exact(&mut raw)?;
            let len = u64::from_be_bytes(raw);
            ensure!(
                (1..=max).contains(&len) && (name != "disk.raw" || len == BYTES),
                "invalid volume frame"
            );
            let mut out = File::create_new(dir.path().join(name))?;
            let written = std::io::copy(&mut (&mut stream).take(len), &mut out)?;
            if written < len {
                stream.shutdown()?;
            }
            ensure!(written == len, "short volume frame {name} at {written}");
            bytes += written;
            out.sync_all()?;
        }
        File::open(dir.path())?.sync_all()?;
        fs::rename(dir.path(), destination.path().join(format!("gen-{i}")))?;
    }
    ensure!(stream.read(&mut [0])? == 0, "trailing volume bytes");
    stream.shutdown()?;
    destination.0.sync_all()?;
    ensure!(destination.latest()? == n, "missing generation");
    verify_chain(destination, n, pin)?;
    Ok(bytes)
}

pub(super) fn verify_chain(destination: &Store, n: u64, pin: &str) -> Result<()> {
    let mut prior = pin.to_owned();
    let mut instance = None;
    for i in (1..=n).rev() {
        let scratch = private_dir().tempdir()?;
        let m = destination.stage_generation(&prior, scratch.path(), i)?;
        ensure!(
            instance.get_or_insert(m.instance.clone()) == &m.instance,
            "volume lineage changed"
        );
        prior = m.parent.unwrap_or_default();
    }
    Ok(())
}

pub(super) fn transfer(
    keys: &Path,
    source: &Store,
    destination: &Store,
    n: u64,
    pin: &str,
    cut: bool,
) -> Result<u64> {
    let (tx, rx) = tls(keys, true)?;
    std::thread::scope(|scope| {
        let worker = scope.spawn(move || send(tx, source, n, pin, cut));
        let result = receive(rx, destination, n, pin);
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("sender panic"))??;
        result
    })
}

fn board(run: &Run, label: &str, store: &Store, pin: String, mode: WriteMode) -> Result<Value> {
    let child = Run {
        dir: run.dir.join(label),
        root: run.root.clone(),
        start: run.start,
    };
    fs::create_dir(&child.dir)?;
    let receipt = boot_volume(&child, store, pin, mode)?;
    ensure!(receipt["running_writers"] == 0, "writer survived");
    run.event(json!({"reaped_board":label,"volume":receipt["volume"]}))?;
    Ok(receipt)
}

fn barrier(run: &Run, point: &str) -> Result<()> {
    if std::env::var_os("AOS_MOVE_LOSS").as_deref() == Some(std::ffi::OsStr::new(point)) {
        run.event(json!({"volume_move_loss":point}))?;
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("missed move loss");
    }
    Ok(())
}

pub(in super::super::super::super) fn test(run: &Run) -> Result<Value> {
    if let Some(point) = std::env::var_os("AOS_MOVE_LOSS") {
        ensure!(
            matches!(point.to_str(), Some("staged" | "commit" | "published"))
                || (matches!(
                    point.to_str(),
                    Some("opened" | "witness" | "orphan" | "unguarded" | "late")
                ) && std::env::var_os("AOS_VOTER_MODE").is_some_and(|m| m == "open")),
            "unknown AOS_MOVE_LOSS"
        );
    }
    let recovery = recovery::Point::requested()?;
    let source = Store::open()?;
    let path = PathBuf::from(std::env::var_os("AOS_VOLUME_DEST").context("set AOS_VOLUME_DEST")?);
    let parent = Store::lock(path.parent().context("missing destination parent")?)?;
    let name = path.file_name().context("missing destination name")?;
    let voters = recovery::park::mode(&path, recovery)?;
    if let Some(recovery::park::Mode::Audit(root)) = voters {
        return recovery::park::audit(run, &source, path, root);
    }
    if let Some(recovery::park::Mode::Open(root)) = voters {
        return recovery::park::open(run, &source, path, root);
    }
    ensure!(
        !parent.path().join(name).try_exists()?,
        "destination exists"
    );
    let initial = std::env::var("AOS_VOLUME_PIN")?;
    let meta = {
        let tmp = private_dir().tempdir()?;
        let meta = source.stage(&initial, tmp.path())?;
        if recovery == Some(recovery::Point::Durable) {
            journal::check_space(&tmp.path().join("work.raw"), &meta)?;
        }
        if recovery == Some(recovery::Point::Writing) {
            ensure!(
                meta.journal.is_none(),
                "scratch test would overwrite journal"
            );
        }
        meta
    };
    let n = meta
        .generation
        .checked_add(1)
        .context("generation overflow")?;
    header(n, &initial)?;
    let mut cluster = match recovery {
        Some(point) => quorum::roles::volume::start(run, &meta.instance, point.access())?,
        None => quorum::Cluster::start(run, &meta.instance, false)?,
    };
    cluster.reserve(run)?;
    let keys = private_dir().tempdir()?;
    for name in ["sender", "sink"] {
        quorum::credentials(run, keys.path(), name)?;
    }
    let refusal = tls(keys.path(), false)
        .err()
        .context("anonymous volume accepted")?;
    ensure!(
        refusal
            .to_string()
            .contains("peer did not return a certificate"),
        "unexpected anonymous handshake: {refusal}"
    );
    run.event(json!({"anonymous_refused":true}))?;
    let before = board(run, "origin", &source, initial.clone(), WriteMode::Publish)?;
    let pin = before["volume"]["manifest_sha256"]
        .as_str()
        .context("missing source pin")?;
    ensure!(
        before["volume"]["generation"] == n && before["volume"]["parent"] == initial,
        "unexpected successor"
    );
    let stage = private_dir()
        .prefix(".incoming-")
        .tempdir_in(parent.path())?;
    let destination = Store::lock(stage.path())?;
    let pending = destination.path().join(".incoming");
    File::create_new(&pending)?.sync_all()?;
    destination.0.sync_all()?;
    let (mut tx, rx) = tls(keys.path(), true)?;
    tx.write_all(&header(n - 1, &initial)?)?;
    ensure!(
        receive(rx, &destination, n, pin)
            .is_err_and(|e| e.to_string() == "wrong volume generation or pin"),
        "accepted stale transfer"
    );
    let failed = transfer(keys.path(), &source, &destination, n, pin, true);
    ensure!(
        failed
            .as_ref()
            .is_err_and(|e| e.to_string() == "short volume frame disk.raw at 1048576"),
        "unexpected interruption result: {failed:?}"
    );
    ensure!(
        destination.latest()? == 0 && !path.try_exists()?,
        "partial volume published"
    );
    run.event(json!({"stale_refused":true,"interrupted_bytes":1048576}))?;
    let start = Instant::now();
    let bytes = transfer(keys.path(), &source, &destination, n, pin, false)?;
    let transfer_ms = start.elapsed().as_millis();
    run.event(json!({"volume_transferred":pin,"bytes":bytes,"transfer_ms":transfer_ms}))?;
    source.stage(pin, private_dir().tempdir()?.path())?;
    let fence = File::create_new(source.path().join("retired.json"))?;
    serde_json::to_writer(&fence, &before["volume"])?;
    fence.sync_all()?;
    source.0.sync_all()?;
    drop(source);
    ensure!(
        Store::open()?
            .latest()
            .is_err_and(|e| e.to_string() == "volume source is retired"),
        "retired source reopened"
    );
    run.event(json!({"source_retired":pin}))?;
    if let Some(point) = recovery {
        let stage_path = stage.keep().canonicalize()?;
        drop(destination);
        let after = recovery::resume(
            run,
            &mut cluster,
            recovery::Job {
                stage: stage_path,
                target: path,
                point,
                replacement: false,
                source: before.clone(),
            },
            voters,
        )?;
        if after.get("voter_pin").is_some() {
            return Ok(
                json!({"source":before,"parked":after,"transfer_ms":transfer_ms,"bytes":bytes,
                "source_retired":true,"released":false,"running_writers":0,"cold":true}),
            );
        }
        return Ok(
            json!({"source":before,"destination":after,"transfer_ms":transfer_ms,"bytes":bytes,
            "resumed":point,"source_retired":true,"released":true,"running_writers":0,"cold":true}),
        );
    }
    cluster.stage_cut(run, pin)?;
    barrier(run, "staged")?;
    cluster.commit_volume(run, pin)?;
    barrier(run, "commit")?;
    let src = std::ffi::CString::new(
        stage
            .path()
            .file_name()
            .context("staging name")?
            .as_encoded_bytes(),
    )?;
    let dst = std::ffi::CString::new(name.as_encoded_bytes())?;
    let fd = parent.0.as_raw_fd();
    if unsafe { libc::renameat2(fd, src.as_ptr(), fd, dst.as_ptr(), libc::RENAME_NOREPLACE) } != 0 {
        return Err(std::io::Error::last_os_error()).context("destination publication");
    }
    parent.0.sync_all()?;
    let after = board(
        run,
        "destination",
        &destination,
        pin.to_owned(),
        WriteMode::Publish,
    )?;
    ensure!(
        after["volume"]["parent"] == pin && before["records_sha256"] == after["records_sha256"],
        "lost volume records"
    );
    barrier(run, "published")?;
    cluster.release(run)?;
    fs::remove_file(&pending)?;
    destination.0.sync_all()?;
    Ok(
        json!({"source":before,"destination":after,"transfer_ms":transfer_ms,"bytes":bytes,
        "source_retired":true,"released":true,"running_writers":0,"cold":true}),
    )
}

#[test]
fn bounded_header_and_persistent_admission() -> Result<()> {
    let pin = "1".repeat(64);
    assert_eq!(header(MAX_GENERATIONS, &pin)?.len(), 80);
    assert!(header(MAX_GENERATIONS + 1, &pin).is_err());
    assert!(header(0, &pin).is_err());
    assert!(header(1, &"x".repeat(64)).is_err());
    let root = private_dir().tempdir()?;
    let pending = root.path().join(".incoming");
    std::os::unix::fs::symlink("missing", &pending)?;
    assert!(Store::lock(root.path()).is_err());
    fs::remove_file(pending)?;
    File::create_new(root.path().join("retired.json"))?;
    assert!(Store::lock(root.path())?.latest().is_err());
    Ok(())
}

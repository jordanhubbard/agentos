//! Local storage admission for a private disposable ARM disk. Only the
//! lab controller changes the owner. QEMU gets an NBD connection.
use super::*;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt};

pub(in super::super::super) mod destination;
pub(in super::super::super) mod fenced;
mod handoff;
// HMP may return an empty string even on failure. Require a fresh
// denial for this exact QEMU peer at the provider and unchanged bytes.
pub(in super::super) fn denied_write(
    run: &Run,
    node: &mut Node,
    path: &Path,
    stage: &str,
) -> Result<()> {
    let (provider, reason) = match stage {
        "source-revoked" => ("fp", "fenced"),
        "target-early" | "target-lost" => ("destination", "withheld"),
        "target-revoked" => ("destination", "fenced"),
        _ => bail!("unknown write cut"),
    };
    ensure!(
        node.status()? == "paused",
        "write probe requires a paused board"
    );
    let pid = node.vm.0.id();
    let line = format!("{reason} peer={pid} offset=1048576 count=4096");
    let logs = if stage == "target-lost"
        && std::env::var("AOS_FP_TARGET_SCAN").is_ok_and(|m| super::super::backing::reserved(&m))
    {
        run.dir.join("primary")
    } else {
        run.dir.clone()
    };
    let count = || -> Result<usize> {
        Ok(
            fs::read_to_string(logs.join(format!("provider-{provider}.log")))?
                .lines()
                .filter(|l| *l == line)
                .count(),
        )
    };
    let previous = count()?;
    let hash = sha256_file(path)?;
    node.monitor.call(
        "human-monitor-command",
        json!({"command-line":r#"qemu-io hd0 "write -P 0xab 1048576 4096""#}),
    )?;
    ensure!(
        count()? == previous + 1 && sha256_file(path)? == hash && node.status()? == "paused",
        "missing QEMU write denial at {stage}"
    );
    run.event(json!({"phase":"qemu-write-denied","stage":stage,"pid":pid,"disk":hash}))
}

fn grant() -> Result<String> {
    let mut key = [0u8; 32];
    openssl::rand::rand_bytes(&mut key)?;
    Ok(key.iter().map(|b| format!("{b:02x}")).collect())
}

fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let mut f = File::create_new(path)?;
    f.write_all(data)?;
    f.sync_all()?;
    Ok(())
}

fn advance(dir: &Path, previous: &str, next: &str) -> Result<bool> {
    let gate = File::open(dir.join("gate"))?;
    let start = Instant::now();
    while unsafe { libc::flock(gate.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        ensure!(
            std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock
                && start.elapsed() < Duration::from_secs(3),
            "storage gate unavailable"
        );
        sleep(Duration::from_millis(10));
    }
    // Check under the same gate as the provider. Never follow a
    // dangling link and mistake it for a clean replica directory.
    match fs::symlink_metadata(dir.join("replica.pending")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
        Ok(_) => bail!("unresolved replica write"),
    }
    let owner = dir.join("owner");
    if fs::read(&owner)? != previous.as_bytes() {
        return Ok(false);
    }
    let pending = dir.join("pending");
    write_new(&pending, next.as_bytes())?;
    fs::rename(pending, owner)?;
    File::open(dir)?.sync_all()?;
    Ok(true)
}

fn wait_for(process: &mut Process, marker: &Path) -> Result<()> {
    let start = Instant::now();
    while !marker.try_exists()? {
        ensure!(
            process.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(6),
            "missing storage barrier {}",
            marker.display()
        );
        sleep(Duration::from_millis(10));
    }
    Ok(())
}

pub(super) struct Provider {
    server: Process,
    socket: PathBuf,
    pub(super) uri: String,
}

impl Provider {
    fn start(run: &Run, tools: &Path, dir: &Path, phase: &str, key: &str) -> Result<Self> {
        let socket = dir.join("disk.sock");
        ensure!(!socket.try_exists()?, "unexpected storage socket");
        let mut cmd = Command::new("nbdkit");
        cmd.args(["--foreground", "--exit-with-parent", "-U"])
            .arg(&socket)
            .arg(
                tools.join(if std::env::var_os("AOS_REMOTE_LANES").is_some() {
                    "remote-provider.so"
                } else {
                    "epoch-provider.so"
                }),
            )
            .arg(format!("root={}", dir.display()));
        if matches!(phase, "destination" | "retired") {
            cmd.arg("destination=yes");
        }
        if phase == "fp" {
            cmd.arg("source=yes");
        }
        if phase == "guest" {
            cmd.arg("guest=yes");
        }
        if phase == "fault" {
            cmd.arg("fault=readonly");
        }
        let mut server = run.launch(&mut cmd, &format!("provider-{phase}"))?;
        wait_for(&mut server, &socket)?;
        ensure!(
            socket.symlink_metadata()?.file_type().is_socket(),
            "missing NBD socket"
        );
        Ok(Self {
            server,
            socket: socket.clone(),
            uri: format!("nbd+unix:///{key}?socket={}", socket.display()),
        })
    }
    pub(super) fn stop(mut self, run: &Run) -> Result<()> {
        use std::os::unix::process::ExitStatusExt;
        ensure!(self.server.0.try_wait()?.is_none(), "provider died");
        self.server.0.kill()?;
        let status = self.server.0.wait()?;
        ensure!(
            status.signal() == Some(libc::SIGKILL),
            "unexpected provider exit"
        );
        fs::remove_file(self.socket)?;
        run.event(json!({"storage_provider_reaped":self.server.0.id()}))
    }
}

pub(super) fn exercise(run: &Run, dir: &Path, m: &Manifest) -> Result<Provider> {
    let tools = PathBuf::from(
        std::env::var_os("AOS_EPOCH_TOOLS").context("use make qualification-storage-epoch")?,
    );
    ensure!(tools.is_absolute(), "absolute helper directory required");
    let disk = dir.join("work.raw");
    journal::check_space(&disk, m)?;
    let oracle = dir.join("oracle.raw");
    fs::copy(&disk, &oracle)?;
    let expected = File::options().write(true).open(&oracle)?;
    let first = grant()?;
    let next = grant()?;
    ensure!(first != next, "duplicate grant");
    for (name, data) in [
        ("first", first.as_str()),
        ("next", next.as_str()),
        ("owner", "invalid"),
        ("gate", ""),
    ] {
        write_new(&dir.join(name), data.as_bytes())?;
    }
    File::open(dir)?.sync_all()?;
    let mut count = 0;
    for (phase, total) in [("invalid", 0), ("rotate", 4), ("fault", 4), ("restart", 5)] {
        if phase == "rotate" {
            ensure!(advance(dir, "invalid", &first)?, "unexpected initial state");
        }
        let server = Provider::start(run, &tools, dir, phase, &next)?;
        let mut probe = run.launch(
            Command::new(tools.join("epoch-probe"))
                .arg(dir)
                .arg(&m.instance)
                .arg(phase),
            &format!("client-{phase}"),
        )?;
        if phase == "rotate" {
            wait_for(&mut probe, &dir.join("queued"))?;
            ensure!(
                advance(dir, &first, &next)? && !advance(dir, &first, &first)?,
                "failed ownership transfer or replay"
            );
            let mut successor = run.launch(
                Command::new(tools.join("epoch-probe"))
                    .arg(dir)
                    .arg(&m.instance)
                    .arg("successor"),
                "client-successor",
            )?;
            successor.finish(20)?;
            let old = probe.0.id();
            let new = successor.0.id();
            let log = fs::read_to_string(run.dir.join("provider-rotate.log"))?;
            let expected_writes = [old, old, new, new]
                .iter()
                .enumerate()
                .map(|(i, pid)| {
                    format!("synced peer={pid} offset={} count=512", (6 << 20) + i * 512)
                })
                .collect::<Vec<_>>();
            ensure!(
                old != new && log.lines().eq(expected_writes.iter().map(String::as_str)),
                "wrong NBD writers or offsets"
            );
            run.event(json!({"old_writer":old,"successor":new,"storage_epoch":2,"previous_epoch_replay":false}))?;
        }
        probe.finish(20)?;
        for n in count + 1..=total {
            expected.write_all_at(
                &journal::record(&m.instance, n),
                (6 << 20) + 512 * (n as u64 - 1),
            )?;
        }
        count = total;
        let digest = sha256_file(&disk)?;
        ensure!(
            digest == sha256_file(&oracle)?
                && (count == 0 || journal::scan(&File::open(&disk)?, &m.instance)?.0 == count),
            "wrong provider contents after {phase}"
        );
        run.event(json!({"storage_phase":phase,"journal":count,"disk_sha256":digest}))?;
        if phase == "restart" {
            ensure!(
                fs::read(dir.join("owner"))? == next.as_bytes(),
                "stale grant restored"
            );
            return Ok(server);
        }
        server.stop(run)?;
    }
    bail!("provider unavailable")
}

pub(in super::super::super::super) fn test(run: &Run) -> Result<Value> {
    let pin = std::env::var("AOS_VOLUME_PIN")?;
    let input = Store::open()?;
    ensure!(input.latest()? == 2, "requires generation two");
    move_lab::verify_chain(&input, 2, &pin)?;
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path().join("copy");
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let store = Store::lock(&dir)?;
    let keys = private_dir().tempdir()?;
    for role in ["sender", "sink"] {
        quorum::credentials(run, keys.path(), role)?;
    }
    move_lab::transfer(keys.path(), &input, &store, 2, &pin, false)?;
    if let Some(mode) = std::env::var_os("AOS_STORAGE_HANDOFF") {
        let result = handoff::exercise(
            run,
            &store,
            &pin,
            mode.to_str().context("invalid handoff mode")?,
        )?;
        move_lab::verify_chain(&input, 2, &pin)?;
        return Ok(result);
    }
    let guest = boot_volume(run, &store, pin.clone(), WriteMode::Epoch)?;
    let next = guest["volume"]["manifest_sha256"]
        .as_str()
        .context("missing guest volume")?;
    ensure!(
        guest["volume"]["generation"] == 3 && guest["volume"]["parent"] == pin,
        "wrong guest publication"
    );
    let child = Run {
        dir: run.dir.join("reboot"),
        root: run.root.clone(),
        start: run.start,
    };
    fs::create_dir(&child.dir)?;
    let reboot = boot_volume(&child, &store, next.to_owned(), WriteMode::Publish)?;
    ensure!(
        reboot["volume"]["parent"] == next
            && reboot["volume"]["generation"] == 4
            && reboot["volume"]["instance"] == guest["volume"]["instance"],
        "wrong reboot disk"
    );
    move_lab::verify_chain(&input, 2, &pin)?;
    Ok(
        json!({"guest":guest,"reboot":reboot,"backend":"private unix NBD","input_verified":pin,"remote_fence":false}),
    )
}

#[test]
fn owner_compare_exchange_survives_local_reopen() -> Result<()> {
    let root = private_dir().tempdir()?;
    let dir = root.path();
    write_new(&dir.join("gate"), b"")?;
    write_new(&dir.join("owner"), b"first")?;
    let intent = dir.join("replica.pending");
    write_new(&intent, b"")?;
    for i in 0..2 {
        if i == 1 {
            std::os::unix::fs::symlink("missing", &intent)?;
        }
        assert_eq!(
            advance(dir, "first", "second").unwrap_err().to_string(),
            "unresolved replica write"
        );
        assert_eq!(fs::read(dir.join("owner"))?, b"first");
        assert!(!dir.join("pending").try_exists()?);
        fs::remove_file(&intent)?;
    }
    ensure!(advance(dir, "first", "second")?, "initial switch");
    assert!(!advance(dir, "first", "other")?);
    assert_eq!(fs::read(dir.join("owner"))?, b"second");
    write_new(&dir.join("pending"), b"partial")?;
    assert!(advance(dir, "second", "third").is_err());
    assert_eq!(fs::read(dir.join("owner"))?, b"second");
    Ok(())
}

#[cfg(test)]
#[test]
#[ignore = "requires make test-epoch-lost-ack and disposable nbdkit services"]
fn lost_ack_blocks_owner() -> Result<()> {
    let tools = PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing tools")?);
    let root = tempfile::Builder::new()
        .prefix("aos-ack-")
        .tempdir_in("/var/tmp")?;
    let status = Command::new("timeout")
        .args(["-k", "5", "30"])
        .arg(tools.join("test-epoch-replica"))
        .arg(tools.join("remote-provider.so"))
        .arg(tools.join("epoch-provider.so"))
        .arg(tools.join("epoch-late.so"))
        .arg("lost-ack")
        .current_dir(root.path())
        .status()?;
    ensure!(
        status.success(),
        "lost acknowledgement fault failed {status}"
    );
    for role in ["lost-source", "lost-destination"] {
        let dir = root.path().join(role);
        let owner = "a".repeat(64);
        assert_eq!(
            advance(&dir, &owner, &"b".repeat(64))
                .unwrap_err()
                .to_string(),
            "unresolved replica write"
        );
        assert_eq!(fs::read(dir.join("owner"))?, owner.as_bytes());
        assert!(dir.join("replica.pending").symlink_metadata()?.is_file());
        assert!(!dir.join("pending").try_exists()?);
        println!("{role} owner unchanged after real replica interruption");
    }
    Ok(())
}

// Called by the custodian only after reaping the original provider,
// probe and QEMU. The original guest connection must not be reusable.
pub(in super::super::super::super) fn retire(run: &Run, dir: &Path, id: &str) -> Result<String> {
    let old = fs::read_to_string(dir.join("first"))?;
    let next = grant()?;
    ensure!(
        old.len() == 64 && old != next && advance(dir, &old, &next)? && !advance(dir, &old, &next)?,
        "ambiguous provider owner"
    );
    if dir.join("writer").try_exists()? {
        fs::remove_file(dir.join("writer"))?;
        File::open(dir)?.sync_all()?;
    }
    let socket = dir.join("disk.sock");
    if socket.try_exists()? {
        ensure!(
            socket.symlink_metadata()?.file_type().is_socket(),
            "wrong socket"
        );
        fs::remove_file(socket)?;
    }
    let tools =
        PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing provider tools")?);
    let provider = Provider::start(run, &tools, dir, "retired", &next)?;
    run.step(
        "retired",
        &mut Command::new(tools.join("epoch-probe"))
            .arg(dir)
            .arg(id)
            .arg("retired"),
        12,
    )?;
    provider.stop(run)?;
    let hash = sha256_file(&dir.join("work.raw"))?;
    ensure!(
        fs::read_to_string(run.dir.join("retired.log"))?.trim() == format!("nbd-sha256={hash}"),
        "retired NBD readback mismatch"
    );
    run.event(json!({"phase":"provider-retired","disk":hash,"old_connection_denied":true,"write_denied":true}))?;
    Ok(hash)
}

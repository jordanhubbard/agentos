// The transfer intent is not a boot permit. Interruption leaves the lab
// quarantined. Never derive remote process death from the storage switch.
use super::*;

fn cut(run: &Run, mode: &str, point: &str) -> Result<()> {
    run.event(json!({"storage_boundary":point}))?;
    if mode == point {
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("controller survived cut");
    }
    Ok(())
}

fn activate(
    cluster: &mut quorum::Cluster,
    run: &Run,
    intent: &str,
    ack: &str,
    pin: &str,
    expected: bool,
) -> Result<()> {
    let id = &cluster.instance;
    let guard = format!(
        r#"value("owner") = "{id}-target-2"
value("fence/{id}/source-1") = "{pin}"
value("storage/{id}/intent") = "{intent}"
value("storage/{id}/ack") = "{ack}"
version("storage/{id}/active") = "0""#
    );
    let op = format!("put storage/{id}/active {ack}");
    cluster.transition(
        run,
        Some("target-2"),
        Some("storage-active"),
        expected,
        &guard,
        &op,
    )
}

pub(super) fn exercise(run: &Run, store: &Store, pin: &str, mode: &str) -> Result<Value> {
    ensure!(
        matches!(
            mode,
            "transfer"
                | "before"
                | "after"
                | "error"
                | "crash"
                | "minority"
                | "corrupt"
                | "acknowledged"
        ),
        "unknown AOS_STORAGE_HANDOFF"
    );
    let tools =
        PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing storage tools")?);
    ensure!(tools.is_absolute(), "absolute tools required");
    let tmp = private_dir().tempdir()?;
    let m = store.stage(pin, tmp.path())?;
    ensure!(
        m.generation == 2 && m.journal.is_none(),
        "expected generation two with empty journal"
    );
    let id = &m.instance;
    let disk = journal::prepare(store, &tmp.path().join("work.raw"), &m)?;
    let work = File::open(&disk)?;
    let dir = disk.parent().context("no storage directory")?;
    let first = grant()?;
    let next = grant()?;
    ensure!(first != next, "duplicate grant");
    for (name, key) in [
        ("gate", ""),
        ("owner", &first),
        ("first", &first),
        ("next", &next),
    ] {
        write_new(&dir.join(name), key.as_bytes())?;
    }
    File::open(dir)?.sync_all()?;
    let mut cluster = quorum::Cluster::start(run, id, false)?;
    cluster.reserve(run)?;
    let mut provider = Provider::start(run, &tools, dir, "guest", &first)?;
    let guest = Run {
        root: tmp.path().to_owned(),
        dir: run.dir.join("origin"),
        start: run.start,
    };
    fs::create_dir(&guest.dir)?;
    let profile = buildroot_profile(run)?;
    let (_switch, _peer) = network(&guest, tmp.path())?;
    let mut node = Node::start_inner(
        &guest,
        tmp.path(),
        Boot::Source,
        Some(&disk),
        Some(&provider.uri),
    )?;
    ensure!(node.capacity()? == 2048, "unexpected ARM capacity");
    let pid = node.vm.0.id();
    let mut cc = node.connect()?;
    wait_for_guest_console_login_on_cc(
        &node.cc,
        &mut cc,
        0,
        "buildroot",
        Some(&profile),
        Duration::from_secs(120),
        &mut node.vm.0,
        None,
    )?;
    let cmd=format!(
        "echo {id}-3 | dd of=/dev/vda bs=512 seek=10240 conv=sync,fsync && sync || exit 1; \
         for i in 1 2; do echo {id}-log-$i | dd of=/dev/vda bs=512 seek=$((12287+i)) conv=sync,fsync && sync || exit 1; done; \
         (sleep 1; echo {id}-late | dd of=/dev/vda bs=512 seek=12304 conv=sync,fsync) >/tmp/late 2>&1 & \
         printf 'writer-%s\\n' armed");
    let reply = node.challenge(&mut cc, &profile, &cmd, "writer-armed")?;
    fs::write(guest.dir.join("writer.console"), reply)?;
    wait_for(&mut provider.server, &dir.join("queued"))?;
    let (count, digest) = journal::scan(&work, id)?;
    ensure!(
        count == 2 && node.vm.0.try_wait()?.is_none(),
        "missing live writer"
    );
    let log = run.dir.join("provider-guest.log");
    let syncs = [5 << 20, 6 << 20, 6 << 20]
        .map(|offset| format!("synced peer={pid} offset={offset} count=4096"));
    ensure!(
        fs::read_to_string(&log)?
            .lines()
            .eq(syncs.iter().map(String::as_str)),
        "wrong source writer or offsets"
    );
    let head = sha256_file(&disk)?;
    let intent = format!("{:x}", Sha256::digest(format!("{id}:{pin}:{head}:{next}")));
    run.event(json!({"blocked_writer":pid,"head":head,"intent":intent,"journal":digest}))?;
    let guard =
        format!("value(\"owner\") = \"{id}-reserved-1\"\nversion(\"storage/{id}/intent\") = \"0\"");
    let op = format!("put storage/{id}/intent {intent}");
    for allowed in [true, false] {
        cluster.transition(
            run,
            Some("reserved-1"),
            Some("storage-intent"),
            allowed,
            &guard,
            &op,
        )?;
    }
    cut(run, mode, "before")?;
    ensure!(
        advance(dir, &first, &next)?,
        "old storage authority changed"
    );
    cut(run, mode, "after")?;
    if mode == "crash" {
        provider.stop(run)?;
        ensure!(sha256_file(&disk)? == head, "provider crash mutated bytes");
        bail!("quarantined after storage provider death");
    }
    write_new(&dir.join("release"), b"")?;
    let denial = format!("fenced peer={pid} offset={} count=4096", (6 << 20) + 8192);
    let start = Instant::now();
    loop {
        ensure!(
            node.vm.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(6),
            "missing live guest denial"
        );
        if fs::read_to_string(&log)?.lines().any(|line| line == denial) {
            break;
        }
        sleep(Duration::from_millis(10));
    }
    ensure!(sha256_file(&disk)? == head, "late guest write persisted");
    run.event(json!({"fenced_guest":pid,"disk_unchanged":head}))?;
    node.crash()?;
    run.event(json!({"reaped_source":pid}))?;
    if mode == "corrupt" {
        let mut byte = [0];
        work.read_exact_at(&mut byte, 12 << 20)?;
        let f = File::options().write(true).open(&disk)?;
        f.write_all_at(&[byte[0] ^ 1], 12 << 20)?;
        f.sync_all()?;
        run.event(json!({"corrupt_private_offset":12<<20}))?;
    }
    if mode == "error" {
        write_new(&dir.join("fail-read"), b"")?;
    }
    let label = if mode == "error" { "failed-ack" } else { "ack" };
    run.step(
        "storage-readback",
        Command::new(tools.join("epoch-probe"))
            .arg(dir)
            .arg(id)
            .arg(label),
        20,
    )?;
    if mode == "error" {
        ensure!(
            fs::read_to_string(&log)?.contains("injected storage read error")
                && sha256_file(&disk)? == head,
            "wrong storage error"
        );
        bail!("quarantined after storage read failure");
    }
    let readback = fs::read_to_string(run.dir.join("storage-readback.log"))?;
    let received = readback
        .lines()
        .find_map(|s| s.strip_prefix("nbd-sha256="))
        .context("missing storage digest")?;
    ensure!(received == head, "different successor NBD bytes");
    let ack = format!(
        "{:x}",
        Sha256::digest(format!("{intent}:{received}:{digest}"))
    );
    run.event(json!({"storage_readback":received,"receipt":ack}))?;
    let receipt = journal::publish(run, store, pin, &work, count, &digest)?;
    let published = receipt["manifest_sha256"]
        .as_str()
        .context("no publication pin")?;
    cluster.stage_cut(run, published)?;
    cluster.minority_read(run, "storage-minority", "staged-1")?;
    if mode == "minority" {
        bail!("quarantined after minority timeout");
    }
    cluster.commit_volume_worker(run, published)?;
    cluster.require_fenced(run)?;
    activate(&mut cluster, run, &intent, &ack, published, false)?;
    let guard = format!(
        r#"value("owner") = "{id}-target-2"
value("fence/{id}/source-1") = "{published}"
value("storage/{id}/intent") = "{intent}"
version("storage/{id}/ack") = "0""#
    );
    let op = format!("put storage/{id}/ack {ack}");
    cluster.transition(
        run,
        Some("target-2"),
        Some("storage-ack"),
        true,
        &guard,
        &op,
    )?;
    cut(run, mode, "acknowledged")?;
    for (candidate, allowed) in [
        (head.as_str(), false),
        (ack.as_str(), true),
        (ack.as_str(), false),
    ] {
        activate(&mut cluster, run, &intent, candidate, published, allowed)?;
    }
    run.event(json!({"storage_permit":ack,"generation":3}))?;
    provider.uri = format!("nbd+unix:///{next}?socket={}", provider.socket.display());
    let destination = boot_backend(
        run,
        store,
        published.to_owned(),
        WriteMode::Publish,
        Some((provider, disk.clone())),
    )?;
    ensure!(
        destination["read_generation"] == 3
            && destination["volume"]["generation"] == 4
            && destination["volume"]["parent"] == published
            && destination["volume"]["instance"] == *id,
        "wrong replacement"
    );
    cluster.release(run)?;
    Ok(
        json!({"destination":destination,"storage_ack":ack,"source_reaped":pid,"source_head":head,"released":true,"cold":true,"remote_fence":false}),
    )
}

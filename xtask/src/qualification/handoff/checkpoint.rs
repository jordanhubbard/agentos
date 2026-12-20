// Private, disposable QEMU files only. The execution stream still contains
// the complete board. Never advertise the diagnostic CPU/RAM dump as importable.
use super::super::super::{resume_guest_via_cc, suspend_guest_via_cc};
use super::*;
use std::os::unix::fs::FileExt;

pub(super) fn test(
    run: &Run,
    suite: Suite,
    (mut src, mut cc): (Node, CcClient),
    profile: &HostProfilePlan,
    id: &str,
    mut peer: UnixStream,
    mut cluster: Option<quorum::Cluster>,
) -> Result<Value> {
    if let Some(store) = &mut cluster {
        ensure!(src.capacity()? == 2048, "source reservation mismatch");
        store.reserve(run)?;
    }
    let scratch = src
        .cc
        .parent()
        .context("missing private socket directory")?
        .to_owned();
    let dir = scratch.as_path();
    let source = dir.join("source.raw");
    let dest = dir.join("target.raw");
    let before = src.challenge(
        &mut cc,
        profile,
        &format!(
            "while ! test -s /tmp/data; do sleep 1; done; \
        token={id}; echo $token >/tmp/w; cat /proc/partitions; \
        echo $token | dd of=/dev/vda bs=512 seek=2048 && sync && \
        printf 'before-%s %s %s END-%s\\n' $token $$ $(cut -d' ' -f1 /proc/uptime) ready"
        ),
        "END-ready",
    )?;
    fs::write(run.dir.join("before.console"), &before)?;
    let (pid, t) = witness(&before, &format!("before-{id}"))?;
    let start = Instant::now();
    let state = suspend_guest_via_cc(&mut cc, 0)?;
    ensure!(state == 5, "guest did not acknowledge SUSPENDED");
    let serial = run.dir.join("source.serial");
    let resets = || -> Result<usize> {
        Ok(fs::read_to_string(&serial)?
            .matches("[cc_pd] VirtIO serial ready")
            .count())
    };
    let prior = resets()?;
    drop(cc);
    while resets()? == prior {
        ensure!(
            start.elapsed() < Duration::from_secs(10),
            "CC disconnect not processed"
        );
        sleep(Duration::from_millis(25));
    }
    src.monitor.call("stop", json!({}))?;
    ensure!(src.status()? == "paused", "not frozen");
    run.event(json!({"suspended_state":state,"handle":0}))?;
    let export = export_guest(run, dir, &mut src, id, "source")?;
    let check = |path: &Path, offset: u64| -> Result<()> {
        let mut buf = vec![0; id.len()];
        File::open(path)?.read_exact_at(&mut buf, offset)?;
        ensure!(buf == id.as_bytes(), "guest write missing at {offset}");
        Ok(())
    };
    File::open(&source)?.sync_all()?;
    check(&source, 1 << 20)?;
    let hash = sha256_file(&source)?;
    let stage = dir.join("copy.partial");
    let mut copy = File::create_new(&stage)?;
    ensure!(
        std::io::copy(&mut File::open(&source)?, &mut copy)? == 64 << 20,
        "short disk"
    );
    // Prove rejection on the real staged disk before admitting a receiver.
    // The source stays paused and never shares its backing file with QEMU B.
    let publish = || -> Result<bool> {
        copy.sync_all()?;
        if sha256_file(&stage)? != hash {
            return Ok(false);
        }
        fs::rename(&stage, &dest)?;
        File::open(dir)?.sync_all()?;
        Ok(true)
    };
    copy.write_all_at(&[0xff], 1 << 20)?;
    ensure!(!publish()? && !dest.try_exists()?, "corrupt disk admitted");
    copy.write_all_at(&id.as_bytes()[..1], 1 << 20)?;
    ensure!(publish()?, "copy mismatch");
    run.event(json!({"disk_sha256":hash,"corrupt_copy_rejected":true,
                     "copy_and_export_ms":start.elapsed().as_millis()}))?;
    if matches!(suite, Suite::CheckpointImport) {
        src.quit()?;
        ensure!(src.vm.0.try_wait()?.is_some(), "live source");
        run.event(json!({"phase":"source-reaped","board_stream":false}))?;
        return import_stopped(run, dir, id, export, &hash);
    }
    let mut dst = Node::start(run, dir, "target", true, Some(&dest))?;
    ensure!(
        src.capacity()? == dst.capacity()?
            && src.monitor.call("query-version", json!({}))?
                == dst.monitor.call("query-version", json!({}))?,
        "incompatible receiver"
    );
    let timing = transfer(run, &mut src, &mut dst, dir, suite, cluster.as_mut())?;
    if matches!(suite, Suite::CheckpointLoss) {
        ensure!(
            src.vm.0.try_wait()?.is_some() && dst.vm.0.try_wait()?.is_some(),
            "a writer survived the post-commit crash"
        );
        ensure!(
            sha256_file(&source)? == hash && sha256_file(&dest)? == hash,
            "disk changed after the cut"
        );
        cluster
            .context("missing ownership store")?
            .require_fenced(run)?;
        return Ok(json!({"scope":"post-commit QEMU loss before activation",
            "instance":id,"disk_sha256":hash,"transfer":timing,
            "recorded_owner":"target-2","running_writers":0,"recovered":false}));
    }
    let (active, writable, frozen, owner) = if matches!(suite, Suite::CheckpointAbort) {
        (&mut src, &source, &dest, "source")
    } else {
        (&mut dst, &dest, &source, "target")
    };
    let body = id.repeat(1024);
    let second = &body.as_bytes()[body.len() / 2..];
    let idle = matches!(suite, Suite::CheckpointIdle);
    if !idle {
        peer.write_all(second)?;
    }
    run.event(json!({"waiting_for_cc":owner, "http_tail_withheld":idle}))?;
    // A new CC session may be retried before the first operation. Never
    // replay RESUME if its reply is lost.
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut attempts = 0;
    let mut remote = loop {
        attempts += 1;
        let budget = deadline.saturating_duration_since(Instant::now());
        ensure!(!budget.is_zero(), "receiver handshake deadline");
        let interval = if idle && attempts == 1 { 1 } else { 4 };
        match connect_cc_client(
            &active.cc,
            budget.min(Duration::from_secs(interval)),
            &mut active.vm.0,
        ) {
            Ok(client) => break client,
            Err(e) => {
                run.event(json!({"cc_attempt":attempts,"error":format!("{e:#}"),"state":active.status()?}))?;
                if attempts == 1 {
                    for cmd in ["info registers", "info irq", "info chardev"] {
                        let info = active
                            .monitor
                            .call("human-monitor-command", json!({"command-line":cmd}))?;
                        fs::write(
                            run.dir.join(cmd.replace(' ', "-")),
                            info.as_str().unwrap_or_default(),
                        )?;
                    }
                    if idle {
                        // Connect only for the pulse. Holding an unread socket
                        // can block QEMU's per-byte serial output after resume.
                        let mut port = UnixStream::connect(dir.join("target.uart"))?;
                        port.set_write_timeout(Some(Duration::from_secs(1)))?;
                        port.write_all(&[0; 8])?;
                        port.shutdown(std::net::Shutdown::Write)?;
                        drop(port);
                        run.event(json!({"host_pl011_rx_bytes":8,"http_tail_withheld":true}))?;
                    }
                }
                if Instant::now() >= deadline {
                    return Err(e);
                }
            }
        }
    };
    run.event(json!({"cc_authenticated_attempt":attempts}))?;
    ensure!(
        resume_guest_via_cc(&mut remote, 0)? == 4,
        "guest did not acknowledge RUNNING"
    );
    let resume_ms = start.elapsed().as_millis();
    if idle {
        run.event(json!({"running_before_http_tail_ms":resume_ms}))?;
        peer.write_all(second)?;
    }
    let payload = active.challenge(&mut remote, profile,
        "while ! test -e /tmp/fetched; do sleep 1; done; sha256sum /tmp/data && printf 'transfer-%s\\n' done","transfer-done")?;
    fs::write(run.dir.join("payload.console"), &payload)?;
    ensure!(
        payload.contains(&format!("{:x}", Sha256::digest(body.as_bytes()))),
        "payload mismatch"
    );
    let after = active.challenge(
        &mut remote,
        profile,
        "echo 3 >/proc/sys/vm/drop_caches && test \"$(cat /tmp/w)\" = \"$token\" && \
        test \"$(dd if=/dev/vda bs=512 skip=2048 count=1 2>/dev/null | head -1)\" = \"$token\" && \
        echo $token | dd of=/dev/vda bs=512 seek=4096 && sync && \
        printf 'after-%s %s %s END-%s\\n' $token $$ $(cut -d' ' -f1 /proc/uptime) resumed",
        "END-resumed",
    )?;
    let observed = start.elapsed().as_millis();
    fs::write(run.dir.join("after.console"), &after)?;
    let (pid2, t2) = witness(&after, &format!("after-{id}"))?;
    ensure!(
        pid == pid2 && t2 >= t,
        "guest identity or clock discontinuity"
    );
    active.quit()?;
    check(writable, 1 << 20)?;
    check(writable, 2 << 20)?;
    let expected = dir.join("expected.raw");
    fs::copy(frozen, &expected)?;
    File::options()
        .write(true)
        .open(&expected)?
        .write_all_at(format!("{id}\n").as_bytes(), 2 << 20)?;
    ensure!(
        sha256_file(writable)? == sha256_file(&expected)?,
        "unexpected disk modifications"
    );
    ensure!(sha256_file(frozen)? == hash, "inactive disk mutated");
    if let Some(store) = &mut cluster {
        ensure!(
            src.vm.0.try_wait()?.is_some() && dst.vm.0.try_wait()?.is_some(),
            "refusing to release ownership with a live writer"
        );
        run.event(json!({"phase":"before-release","running_writers":0}))?;
        store.release(run)?;
    }
    // Explicit opt-in only. Exclude the root's physical map, QMP control
    // page and sockets. Never retain partial dumps after an ordinary error.
    if std::env::var_os("AOS_KEEP_CHECKPOINT").as_deref() == Some(std::ffi::OsStr::new("1")) {
        let private = private_dir().prefix("sensitive-").tempdir_in(&run.dir)?;
        for (file, field) in [
            ("cpu.bin", "cpu_sha256"),
            ("devices.bin", "devices_sha256"),
            ("ram.bin", "ram_sha256"),
        ] {
            let dst = private.path().join(file);
            fs::copy(dir.join(file), &dst)?;
            ensure!(
                sha256_file(&dst)? == export[field],
                "retained dump mismatch"
            );
        }
        let disk = private.path().join("disk.raw");
        fs::copy(frozen, &disk)?;
        ensure!(sha256_file(&disk)? == hash, "retained disk mismatch");
        fs::write(
            private.path().join("manifest.json"),
            serde_json::to_vec_pretty(&json!({"instance":id,"disk_sha256":hash,"guest":export}))?,
        )?;
        run.event(json!({"sensitive":private.keep()}))?;
    }
    Ok(
        json!({"scope":"QEMU board with private raw disk","instance":id,"export":export,"transfer":timing,"suspend_to_resume_ack_ms":resume_ms,"challenge_ms":observed,"uptime":[t,t2],"owner":owner,"source":sha256_file(&source)?,"target":sha256_file(&dest)?}),
    )
}

// Recheck the wire image independently of the producer. No range may
// alias another queue, even on a different exported device.
fn check_queue(words: [u64; 6], regions: &mut Vec<std::ops::Range<u64>>) -> Result<()> {
    let [ready, last, num, desc, avail, used] = words;
    ensure!(
        ready == 1 && last <= u16::MAX as u64 && num.is_power_of_two() && num <= 32768,
        "invalid split queue state"
    );
    for (addr, len, alignment) in [
        (desc, 16 * num, 16),
        (avail, 6 + 2 * num, 2),
        (used, 6 + 8 * num, 4),
    ] {
        ensure!(
            addr >= 0x40000000 && addr <= 0x60000000 - len && addr % alignment == 0,
            "invalid ring range"
        );
        let end = addr + len;
        ensure!(
            regions.iter().all(|r| end <= r.start || addr >= r.end),
            "overlapping split queues"
        );
        regions.push(addr..end);
    }
    Ok(())
}

#[test]
fn exported_ring_geometry() {
    let valid = [1, 65535, 256, 0x40000000, 0x40001000, 0x40002000];
    let mut regions = Vec::new();
    check_queue(valid, &mut regions).unwrap();
    assert!(check_queue(valid, &mut regions).is_err());
    for (index, value) in [
        (0, 0),
        (1, 65536),
        (2, 65536),
        (2, 3),
        (3, 0x40000001),
        (4, 0x40000ffe),
        (5, 0x5ffffffc),
        (5, u64::MAX),
    ] {
        let mut bad = valid;
        bad[index] = value;
        assert!(check_queue(bad, &mut Vec::new()).is_err());
    }
}

fn export_guest(run: &Run, dir: &Path, src: &mut Node, id: &str, name: &str) -> Result<Value> {
    const BLOCK: u64 = 2 << 20;
    let serial = fs::read_to_string(run.dir.join(format!("{name}.serial")))?;
    let addr = serial
        .lines()
        .find_map(|line| line.strip_prefix("[rt] export page=0x"))
        .context("no export page")?;
    let page = u64::from_str_radix(addr.trim(), 16)?;
    ensure!(
        (0x40000000..0xc0000000).contains(&page) && page % 4096 == 0,
        "bad export address"
    );
    let dump = |src: &mut Node, val: u64, size: u64, path: &Path| -> Result<()> {
        src.monitor
            .call("pmemsave", json!({"val":val,"size":size,"filename":path}))?;
        ensure!(fs::metadata(path)?.len() == size, "short QMP read");
        Ok(())
    };
    let control = dir.join("control");
    dump(src, page, 4096, &control)?;
    let raw = fs::read(&control)?;
    let w = |i: usize| u64::from_le_bytes(raw[8 * i..8 * i + 8].try_into().unwrap());
    let (user, sys) = (w(4), w(5));
    ensure!(
        w(0) == 0x414f534558503031
            && w(1) == 3
            && w(392) == 62_500_000
            && w(2) == 256
            && w(3) == 0x40000000
            && user == 36
            && sys == 24
            && w(6) == 1,
        "invalid CPU export or unexpected guest layout ({}, {}, {}, {})",
        w(2),
        user,
        sys,
        w(6)
    );
    let offset = 8 * (7 + 256);
    let cpu = &raw[offset..offset + 8 * (user + sys) as usize];
    ensure!(
        cpu[..8 * user as usize].iter().any(|&b| b != 0)
            && cpu[8 * user as usize..].iter().any(|&b| b != 0),
        "empty registers"
    );
    fs::write(dir.join("cpu.bin"), cpu)?;
    let dev_start = 263 + 60;
    let mut regions = Vec::new();
    for (i, (kind, queues)) in [(2, 1), (1, 2), (3, 2)].into_iter().enumerate() {
        let base = dev_start + 23 * i;
        ensure!(
            w(base) == kind && w(base + 1) & 4 != 0 && w(base + 10) == queues,
            "device {i} not ready"
        );
        for n in 0..queues as usize {
            let q = base + 11 + 6 * n;
            check_queue(std::array::from_fn(|j| w(q + j)), &mut regions)
                .with_context(|| format!("device {i} queue {n} invalid"))?;
        }
    }
    fs::write(
        dir.join("devices.bin"),
        &raw[8 * dev_start..8 * (dev_start + 69)],
    )?;
    let mut seen = std::collections::HashSet::new();
    let mut extents: Vec<(u64, u64)> = vec![];
    for i in 7..263 {
        let p = w(i);
        ensure!(
            (0x40000000..0xc0000000).contains(&p)
                && p % BLOCK == 0
                && page / BLOCK != p / BLOCK
                && seen.insert(p),
            "invalid guest frame"
        );
        if let Some((base, len)) = extents.last_mut() {
            if *base + *len == p {
                *len += BLOCK;
                continue;
            }
        }
        extents.push((p, BLOCK));
    }
    let ram = dir.join("ram.bin");
    let mut out = File::create_new(&ram)?;
    let tmp = dir.join("extent");
    for &(val, size) in &extents {
        dump(src, val, size, &tmp)?;
        ensure!(
            std::io::copy(&mut File::open(&tmp)?, &mut out)? == size,
            "short RAM"
        );
        fs::remove_file(&tmp)?;
    }
    out.sync_all()?;
    ensure!(out.metadata()?.len() == 512 << 20, "wrong RAM length");
    let mut input = File::open(&ram)?;
    let mut buf = vec![0; 1 << 20];
    let mut found = false;
    for _ in 0..512 {
        input.read_exact(&mut buf)?;
        if buf.windows(id.len()).any(|b| b == id.as_bytes()) {
            found = true;
            break;
        }
    }
    ensure!(found, "guest token missing from RAM");
    let manifest = json!({"format":"arm64-le-v3","gpa":w(3),"ram_bytes":512<<20,"extents":extents.len(),
        "counter_hz":w(392),"virtual_ticks":w(393),
        "user_words":user,"vcpu_words":sys,"cpu_sha256":sha256_file(&dir.join("cpu.bin"))?,
        "devices_sha256":sha256_file(&dir.join("devices.bin"))?,"ram_sha256":sha256_file(&ram)?,"restorable":false});
    fs::write(dir.join("manifest.json"), serde_json::to_vec(&manifest)?)?;
    run.event(manifest.clone())?;
    Ok(manifest)
}

// An isolated, trusted emulator controller stages only the guest bytes.
// The VMM page and every destination frame come from this new boot.
fn import_stopped(run: &Run, dir: &Path, id: &str, export: Value, hash: &str) -> Result<Value> {
    const BASE: u64 = 0x40000000;
    const BLOCK: u64 = 2 << 20;
    run.make(
        "receiver-build",
        &[
            "build",
            "TARGET_ARCH=aarch64",
            "GUEST_OS=buildroot",
            "GUEST_EXPORT_TEST=1",
            "GUEST_IMPORT_TEST=1",
        ],
    )?;
    run.event(json!({"receiver_image":sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))?}))?;
    let disk = dir.join("target.raw");
    let mut dst = Node::start(run, dir, "target", false, Some(&disk))?;
    let mem = File::options()
        .read(true)
        .write(true)
        .open(dir.join("receiver.memory"))?;
    ensure!(
        mem.metadata()?.len() == 2 << 30,
        "wrong receiver memory size"
    );
    let deadline = Instant::now() + Duration::from_secs(60);
    let page = loop {
        ensure!(
            Instant::now() < deadline && dst.vm.0.try_wait()?.is_none(),
            "receiver startup deadline"
        );
        let serial = fs::read_to_string(run.dir.join("target.serial"))?;
        if let Some(line) = serial
            .split_terminator('\n')
            .find_map(|s| s.strip_prefix("[rt] export page=0x"))
        {
            if serial.ends_with('\n') || serial.contains(&format!("export page=0x{line}\n")) {
                let p = u64::from_str_radix(line.trim(), 16)?;
                ensure!(
                    (BASE..BASE + (2 << 30)).contains(&p) && p % 4096 == 0,
                    "bad receiver page"
                );
                break p - BASE;
            }
        }
        sleep(Duration::from_millis(20));
    };
    let stop_at = |dst: &mut Node, expected: u64| -> Result<()> {
        let start = Instant::now();
        loop {
            let mut b = [0; 8];
            mem.read_exact_at(&mut b, page + 48)?;
            let status = u64::from_le_bytes(b);
            ensure!(status != 8, "VMM import failed before state {expected}");
            if status == expected {
                break;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(20) && dst.vm.0.try_wait()?.is_none(),
                "receiver status {status}, expected {expected}"
            );
            sleep(Duration::from_millis(10));
        }
        dst.monitor.call("stop", json!({}))?;
        ensure!(dst.status()? == "paused", "receiver not stopped");
        Ok(())
    };
    stop_at(&mut dst, 2)?;
    let mut control = [0; 4096];
    mem.read_exact_at(&mut control, page)?;
    let word = |i: usize| u64::from_le_bytes(control[8 * i..8 * i + 8].try_into().unwrap());
    ensure!(
        word(0) == 0x414f534558503031
            && word(1) == 3
            && word(2) == 256
            && word(3) == BASE
            && word(6) == 2,
        "unexpected receiver ABI"
    );
    let mut seen = std::collections::HashSet::new();
    let mut offsets = Vec::new();
    for i in 7..263 {
        let p = word(i);
        ensure!(
            (BASE..BASE + (2 << 30)).contains(&p)
                && p % BLOCK == 0
                && p / BLOCK != (page + BASE) / BLOCK
                && seen.insert(p),
            "invalid receiver frame"
        );
        offsets.push(p - BASE);
    }
    for (file, field) in [
        ("cpu.bin", "cpu_sha256"),
        ("devices.bin", "devices_sha256"),
        ("ram.bin", "ram_sha256"),
    ] {
        ensure!(
            sha256_file(&dir.join(file))? == export[field],
            "modified {file}"
        );
    }
    let mut ram = File::open(dir.join("ram.bin"))?;
    let mut buf = vec![0; BLOCK as usize];
    for offset in offsets {
        ram.read_exact(&mut buf)?;
        mem.write_all_at(&buf, offset)?;
    }
    let cpu = fs::read(dir.join("cpu.bin"))?;
    let devices = fs::read(dir.join("devices.bin"))?;
    ensure!(
        cpu.len() == 60 * 8 && devices.len() == 69 * 8,
        "invalid import size"
    );
    let hz = export["counter_hz"].as_u64().context("missing frequency")?;
    let ticks = export["virtual_ticks"]
        .as_u64()
        .context("missing pause counter")?;
    let submit = |dst: &mut Node, device_bytes: &[u8], frequency: u64| -> Result<()> {
        mem.write_all_at(&36u64.to_le_bytes(), page + 32)?;
        mem.write_all_at(&24u64.to_le_bytes(), page + 40)?;
        mem.write_all_at(&cpu, page + 263 * 8)?;
        mem.write_all_at(device_bytes, page + 323 * 8)?;
        mem.write_all_at(&frequency.to_le_bytes(), page + 392 * 8)?;
        mem.write_all_at(&ticks.to_le_bytes(), page + 393 * 8)?;
        mem.write_all_at(&3u64.to_le_bytes(), page + 48)?;
        dst.monitor.call("cont", json!({}))?;
        Ok(())
    };
    let mut wrong: [u8; 16] = id.as_bytes().try_into().context("bad lab instance ID")?;
    wrong[0] = if wrong[0] == b'0' { b'1' } else { b'0' };
    mem.write_all_at(&wrong, page + 397 * 8)?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 4)?;
    run.event(json!({"wrong_volume_rejected":true}))?;
    mem.write_all_at(id.as_bytes(), page + 397 * 8)?;
    // Reuse the block descriptor address as the first network descriptor.
    let mut bad = devices.clone();
    bad.copy_within(14 * 8..15 * 8, (23 + 14) * 8);
    submit(&mut dst, &bad, hz)?;
    stop_at(&mut dst, 4)?;
    run.event(json!({"overlap_rejected":true}))?;
    submit(&mut dst, &devices, hz + 1)?;
    stop_at(&mut dst, 4)?;
    run.event(json!({"frequency_mismatch_rejected":true}))?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 1)?;
    let readback = private_dir().tempdir_in(dir)?;
    let received = export_guest(run, readback.path(), &mut dst, id, "target")?;
    for field in [
        "format",
        "gpa",
        "ram_bytes",
        "user_words",
        "vcpu_words",
        "ram_sha256",
        "cpu_sha256",
        "devices_sha256",
        "counter_hz",
        "virtual_ticks",
    ] {
        ensure!(
            received[field] == export[field],
            "receiver mismatch: {field}"
        );
    }
    mem.write_all_at(&6u64.to_le_bytes(), page + 48)?;
    dst.monitor.call("cont", json!({}))?;
    stop_at(&mut dst, 7)?;
    let mut clock = [0u8; 24];
    mem.read_exact_at(&mut clock, page + 394 * 8)?;
    let read = |i: usize| u64::from_le_bytes(clock[i * 8..i * 8 + 8].try_into().unwrap());
    let cval = u64::from_le_bytes(cpu[57 * 8..58 * 8].try_into().unwrap());
    ensure!(
        read(0).wrapping_sub(read(1)) == ticks && read(2) == cval,
        "timer translation mismatch"
    );
    dst.quit()?;
    ensure!(
        sha256_file(&disk)? == hash && sha256_file(&dir.join("source.raw"))? == hash,
        "disk changed during import"
    );
    Ok(
        json!({"instance":id,"scope":"fresh stopped seL4 receiver","board_stream":false,
        "wrong_volume_rejected":true,"boot_block_instance_verified":true,
        "clock":{"receiver_counter":read(0),"cntvoff":read(1),"cval":cval,"frequency_mismatch_rejected":true},
        "export":export,"readback":received,"disk_sha256":hash,"overlap_rejected":true,"activated":false}),
    )
}

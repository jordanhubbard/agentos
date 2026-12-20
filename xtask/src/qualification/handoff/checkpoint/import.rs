use super::*;

// An isolated, trusted emulator controller stages only the guest bytes.
// The VMM page and every destination frame come from this new boot.
pub(super) fn import_stopped(
    run: &Run,
    dir: &Path,
    id: &str,
    export: Value,
    hash: &str,
) -> Result<Value> {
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
    let mut dst = Node::start(run, dir, Boot::StoppedImport, Some(&disk))?;
    let mem = File::options()
        .read(true)
        .write(true)
        .open(dir.join("receiver.memory"))?;
    // Both processes now own references. A killed harness should not
    // leave a named file containing the receiver's memory.
    fs::remove_file(dir.join("receiver.memory"))?;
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
            .split_inclusive('\n')
            .filter_map(|s| s.strip_suffix('\n'))
            .find_map(|s| s.strip_prefix("[rt] export page=0x"))
        {
            let p = u64::from_str_radix(line.trim(), 16)?;
            ensure!(
                (BASE..BASE + (2 << 30)).contains(&p) && p % 4096 == 0,
                "bad receiver page"
            );
            break p - BASE;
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
            && word(1) == 5
            && word(2) == 256
            && word(3) == BASE
            && word(6) == 2,
        "unexpected receiver ABI"
    );
    let mut seen = std::collections::HashSet::new();
    let dist = word(399);
    ensure!(
        (BASE..BASE + (2 << 30)).contains(&dist) && dist % 4096 == 0 && dist != page + BASE,
        "bad receiver distributor"
    );
    let mut offsets = Vec::new();
    for i in 7..263 {
        let p = word(i);
        ensure!(
            (BASE..BASE + (2 << 30)).contains(&p)
                && p % BLOCK == 0
                && p / BLOCK != (page + BASE) / BLOCK
                && p / BLOCK != dist / BLOCK
                && seen.insert(p),
            "invalid receiver frame"
        );
        offsets.push(p - BASE);
    }
    for (file, field) in [
        ("cpu.bin", "cpu_sha256"),
        ("devices.bin", "devices_sha256"),
        ("interrupts.bin", "interrupts_sha256"),
        ("ram.bin", "ram_sha256"),
    ] {
        ensure!(
            sha256_file(&dir.join(file))? == export[field],
            "modified {file}"
        );
    }
    let mut ram = File::open(dir.join("ram.bin"))?;
    let mut buf = vec![0; BLOCK as usize];
    for &offset in &offsets {
        ram.read_exact(&mut buf)?;
        mem.write_all_at(&buf, offset)?;
    }
    let cpu = fs::read(dir.join("cpu.bin"))?;
    let devices = fs::read(dir.join("devices.bin"))?;
    let interrupts = fs::read(dir.join("interrupts.bin"))?;
    ensure!(
        interrupts.len() == 4096 + 70 * 8 && export["occupied_lrs"] == 0,
        "cannot reconstruct occupied hardware list registers"
    );
    mem.write_all_at(&interrupts[..4096], dist - BASE)?;
    mem.write_all_at(&interrupts[4096..], page + 400 * 8)?;
    ensure!(
        cpu.len() == 60 * 8 && devices.len() == 70 * 8,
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
        mem.write_all_at(&device_bytes[..552], page + 323 * 8)?;
        mem.write_all_at(&device_bytes[552..], page + 470 * 8)?;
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
    mem.write_all_at(&[interrupts[4] ^ 1], dist - BASE + 4)?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 4)?;
    mem.write_all_at(&interrupts[4..5], dist - BASE + 4)?;
    mem.write_all_at(&28u64.to_le_bytes(), page + 401 * 8)?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 4)?;
    mem.write_all_at(&0u64.to_le_bytes(), page + 401 * 8)?;
    run.event(json!({"incompatible_distributor_rejected":true,"occupied_lr_rejected":true}))?;
    // Reuse the block descriptor address as the first network descriptor.
    let mut bad = devices.clone();
    bad.copy_within(14 * 8..15 * 8, (23 + 14) * 8);
    submit(&mut dst, &bad, hz)?;
    stop_at(&mut dst, 4)?;
    run.event(json!({"overlap_rejected":true}))?;
    for (offset, mask) in [(557, 1), (558, 1), (559, 2)] {
        let mut bad = devices.clone();
        bad[offset] ^= mask;
        submit(&mut dst, &bad, hz)?;
        stop_at(&mut dst, 4)?;
    }
    run.event(json!({"wrong_mac_rejected":true,"carrier_mismatch_rejected":true,"bad_status_rejected":true}))?;
    // Fault the staged RAM itself. Derive addresses only after validating
    // the entire wire geometry, including for offline load.
    let mut regions = Vec::new();
    let mut queues = Vec::new();
    for q in [11, 34, 40, 57, 63] {
        let words = std::array::from_fn(|i| {
            let start = (q + i) * 8;
            u64::from_le_bytes(devices[start..start + 8].try_into().unwrap())
        });
        check_queue(words, &mut regions)?;
        queues.push(words);
    }
    let mut cuts = Vec::new();
    // Queue geometry guarantees each aligned field fits in one 2 MiB frame.
    let field_at = |gpa: u64| {
        let off = gpa - BASE;
        offsets[(off / BLOCK) as usize] + off % BLOCK
    };
    for (idx, [_, last, size, desc, avail, used]) in queues.into_iter().enumerate() {
        let rx = matches!(idx, 1 | 3);
        let mut indices = [0u16; 2];
        for (field, addr) in [used, avail].into_iter().enumerate() {
            let at = field_at(addr + 2);
            let mut original = [0u8; 2];
            mem.read_exact_at(&mut original, at)?;
            indices[field] = u16::from_le_bytes(original);
            let delta = if rx && field == 1 { size as u16 + 1 } else { 1 };
            let corrupt = (last as u16).wrapping_add(delta);
            ensure!(indices[field] != corrupt, "already inconsistent ring {idx}");
            mem.write_all_at(&corrupt.to_le_bytes(), at)?;
            submit(&mut dst, &devices, hz)?;
            stop_at(&mut dst, 4)?;
            mem.write_all_at(&original, at)?;
        }
        let pending = indices[1].wrapping_sub(indices[0]);
        ensure!(
            indices[0] as u64 == last && pending as u64 <= if rx { size } else { 0 },
            "inconsistent ring {idx}"
        );
        let mut rejected = Vec::new();
        if rx && pending >= 2 {
            let slot = |i: u64| field_at(avail + 4 + 2 * ((last + i) % size));
            let mut head = [0; 2];
            mem.read_exact_at(&mut head, slot(0))?;
            let index = u16::from_le_bytes(head) as u64;
            ensure!(index < size, "invalid original head");
            let entry = desc + 16 * index;
            let mut fault = |name, at, bytes: &[u8]| -> Result<()> {
                let mut saved = vec![0; bytes.len()];
                mem.read_exact_at(&mut saved, at)?;
                ensure!(saved != bytes, "ineffective {name} fault");
                mem.write_all_at(bytes, at)?;
                submit(&mut dst, &devices, hz)?;
                stop_at(&mut dst, 4)?;
                mem.write_all_at(&saved, at)?;
                rejected.push(name);
                Ok(())
            };
            fault("head", slot(0), &(size as u16).to_le_bytes())?;
            fault("duplicate", slot(1), &head)?;
            fault("cycle", field_at(entry + 12), &[3, 0, head[0], head[1]])?;
            fault("direction", field_at(entry + 12), &[0, 0])?;
            fault("metadata", field_at(entry), &used.to_le_bytes())?;
            fault("gpa", field_at(entry), &u64::MAX.to_le_bytes())?;
        }
        cuts.push(json!({"queue":idx,"size":size,"used":last,"posted":pending,
                         "chain_rejections":rejected,
                         "used_mismatch_rejected":true,"invalid_avail_rejected":true}));
    }
    run.event(json!({"ring_cuts":cuts}))?;
    submit(&mut dst, &devices, hz + 1)?;
    stop_at(&mut dst, 4)?;
    run.event(json!({"frequency_mismatch_rejected":true}))?;
    submit(&mut dst, &devices, hz)?;
    stop_at(&mut dst, 1)?;
    let readback = private_dir().tempdir_in(dir)?;
    let received = export_guest(run, readback.path(), &mut dst, id, "target")?;
    for field in [
        "format",
        "mac",
        "carrier",
        "net_status_negotiated",
        "gpa",
        "ram_bytes",
        "user_words",
        "vcpu_words",
        "ram_sha256",
        "cpu_sha256",
        "devices_sha256",
        "interrupts_sha256",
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
        "wrong_volume_rejected":true,"boot_block_instance_verified":true,"ring_cuts":cuts,
        "wrong_mac_rejected":true,"carrier_mismatch_rejected":true,"bad_status_rejected":true,
        "incompatible_distributor_rejected":true,"occupied_lr_rejected":true,
        "clock":{"receiver_counter":read(0),"cntvoff":read(1),"cval":cval,"frequency_mismatch_rejected":true},
        "export":export,"readback":received,"disk_sha256":hash,"overlap_rejected":true,"activated":false}),
    )
}

// Linux lab only. Hold the directory open through staging so replacing
// a path cannot redirect later opens. Names are constants, never supplied
// by the manifest. Bind every hash to the operator's out-of-band pin.
fn input_file(root: &File, name: &str, max: u64) -> Result<File> {
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(format!("/proc/self/fd/{}/{name}", root.as_raw_fd()))?;
    let m = file.metadata()?;
    ensure!(
        m.is_file() && m.uid() == root.metadata()?.uid() && m.len() <= max && m.nlink() == 1,
        "unsafe or oversized {name}"
    );
    Ok(file)
}

fn stage_checkpoint(input: &Path, pin: &str, dir: &Path) -> Result<Value> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let root = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(input)?;
    let m = root.metadata()?;
    // SAFETY: geteuid has no preconditions and reads only process identity.
    ensure!(
        m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "checkpoint must be owner-private"
    );
    let mut data = Vec::new();
    input_file(&root, "manifest.json", 16384)?
        .take(16385)
        .read_to_end(&mut data)?;
    ensure!(
        data.len() <= 16384 && format!("{:x}", Sha256::digest(&data)) == pin,
        "checkpoint manifest digest mismatch"
    );
    let m: Value = serde_json::from_slice(&data)?;
    let id = m["instance"].as_str().context("missing instance")?;
    let g = &m["guest"];
    ensure!(
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && g["format"] == "arm64-le-v5"
            && g["restorable"] == false
            && g["gpa"] == 0x40000000
            && g["ram_bytes"] == 512 << 20
            && g["counter_hz"] == 62_500_000
            && g["virtual_ticks"].is_u64()
            && g["user_words"] == 36
            && g["vcpu_words"] == 24
            && g["occupied_lrs"] == 0,
        "incompatible stopped guest"
    );
    for (file, len, digest) in [
        ("cpu.bin", 480, &g["cpu_sha256"]),
        ("devices.bin", 560, &g["devices_sha256"]),
        ("interrupts.bin", 4656, &g["interrupts_sha256"]),
        ("disk.raw", 64 << 20, &m["disk_sha256"]),
        ("ram.bin", 512 << 20, &g["ram_sha256"]),
    ] {
        let mut source = input_file(&root, file, len)?.take(len + 1);
        let dest = dir.join(if file == "disk.raw" {
            "source.raw"
        } else {
            file
        });
        let mut out = File::create_new(&dest)?;
        ensure!(
            std::io::copy(&mut source, &mut out)? == len && sha256_file(&dest)? == *digest,
            "bad checkpoint component {file}"
        );
        if file == "disk.raw" {
            let mut token = [0; 17];
            out.sync_all()?;
            File::open(&dest)?.read_exact_at(&mut token, 1 << 20)?;
            ensure!(
                &token[..16] == id.as_bytes() && token[16] == b'\n',
                "wrong volume instance"
            );
        }
    }
    let target = dir.join("target.raw");
    fs::copy(dir.join("source.raw"), &target)?;
    File::open(&target)?.sync_all()?;
    ensure!(
        sha256_file(&target)? == m["disk_sha256"],
        "invalid staged volume"
    );
    Ok(m)
}

pub(in super::super) fn load(run: &Run) -> Result<Value> {
    let input =
        PathBuf::from(std::env::var_os("AOS_CHECKPOINT_DIR").context("set AOS_CHECKPOINT_DIR")?);
    let pin = std::env::var("AOS_MANIFEST_SHA256")
        .context("set AOS_MANIFEST_SHA256 from trusted exporter")?;
    let tmp = private_dir().tempdir()?;
    let dir = tmp.path();
    let m = stage_checkpoint(&input, &pin, dir)?;
    let id = m["instance"].as_str().context("missing instance")?;
    let hash = m["disk_sha256"].as_str().context("missing disk hash")?;
    run.event(json!({"manifest_sha256":pin,"instance":id,"source_boot":false}))?;
    let (_switch, _peer) = network(run, dir)?;
    let mut result = import_stopped(run, dir, id, m["guest"].clone(), hash)?;
    result["manifest_sha256"] = json!(pin);
    result["source_boot"] = json!(false);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn refuses_unpinned_or_exposed_snapshot() {
        let input = private_dir().tempdir().unwrap();
        let dest = private_dir().tempdir().unwrap();
        let manifest = input.path().join("manifest.json");
        fs::write(
            &manifest,
            br#"{"instance":"0000000000000000","guest":{"format":"arm64-le-v3"}}"#,
        )
        .unwrap();
        let pin = sha256_file(&manifest).unwrap();
        let reject = |p: &str| {
            stage_checkpoint(input.path(), p, dest.path())
                .unwrap_err()
                .to_string()
        };
        assert!(reject(&pin).contains("incompatible"));
        assert!(reject("bad").contains("manifest digest"));
        fs::set_permissions(input.path(), fs::Permissions::from_mode(0o755)).unwrap();
        assert!(reject(&pin).contains("owner-private"));
        assert_eq!(fs::read_dir(dest.path()).unwrap().count(), 0);
    }

    #[test]
    fn refuses_links_and_oversized_components() {
        let input = private_dir().tempdir().unwrap();
        let root = File::open(input.path()).unwrap();
        let cpu = input.path().join("cpu.bin");
        fs::write(&cpu, [0u8; 481]).unwrap();
        assert!(input_file(&root, "cpu.bin", 480).is_err());
        symlink(&cpu, input.path().join("link")).unwrap();
        assert!(input_file(&root, "link", 481).is_err());
        fs::hard_link(&cpu, input.path().join("alias")).unwrap();
        assert!(input_file(&root, "cpu.bin", 481).is_err());
    }
}

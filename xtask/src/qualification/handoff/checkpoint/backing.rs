// Host-only AArch64 virt-10.2 source RAM, paused after storage revocation.
// The VMM layout validator supplies distinct frames in guest physical order.
use super::*;

pub(super) fn capture(
    file: &File,
    spans: &[(u64, u64)],
    output: &Path,
    id: &[u8],
    expected: u64,
    damage: bool,
) -> Result<(String, usize)> {
    const BASE: u64 = 0x40000000;
    const SIZE: u64 = 2 << 30;
    ensure!(
        file.metadata()?.len() == SIZE,
        "wrong source RAM backing length"
    );
    let mut out = File::create_new(output)?;
    let mut reader = File::open(output)?;
    std::thread::scope(|scope| {
        // Send only completed ranges. The worker rereads the output
        // independently while the producer hashes the next source span.
        let (tx, rx) = std::sync::mpsc::sync_channel::<(u64, usize)>(1);
        let verify =
            std::thread::Builder::new().spawn_scoped(scope, move || -> Result<String> {
                let mut digest = RamDigest::default();
                for (end, n) in rx {
                    digest.consume((&mut reader).take(n as u64), id)?;
                    ensure!(digest.bytes == end, "short backing readback");
                }
                digest.finish(expected)
            })?;
        let mut count = 0;
        let mut bytes = 0;
        let mut buf = vec![0; 4 << 20];
        let mut hash = Sha256::new();
        for &(address, length) in spans {
            let offset = address.checked_sub(BASE).context("below board RAM")?;
            ensure!(
                length > 0
                    && offset < SIZE
                    && length <= SIZE - offset
                    && length <= expected - bytes,
                "invalid backing extent"
            );
            let mut pos = 0;
            while pos < length {
                let n = (length - pos).min(buf.len() as u64) as usize;
                file.read_exact_at(&mut buf[..n], offset + pos)?;
                hash.update(&buf[..n]);
                bytes += n as u64;
                if damage && bytes == expected {
                    buf[n - 1] ^= 1;
                }
                out.write_all(&buf[..n])?;
                tx.send((bytes, n)).context("RAM readback exited early")?;
                pos += n as u64;
                count += 1;
            }
        }
        drop(tx);
        ensure!(bytes == expected && bytes > 0, "short source RAM");
        out.sync_all()?;
        ensure!(out.metadata()?.len() == expected, "wrong assembled length");
        let actual = verify
            .join()
            .map_err(|_| anyhow::anyhow!("backing worker failed"))??;
        ensure!(
            actual == format!("{:x}", hash.finalize()),
            "source RAM copy mismatch"
        );
        Ok((actual, count))
    })
}

#[test]
fn backing_order_bounds_and_readback() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = File::create_new(tmp.path().join("source"))?;
    let out = |name: &str| tmp.path().join(name);
    let spans = [(0xbffffffd, 3), (0x40000000, 3)];
    file.set_len(2 << 30)?;
    file.write_all_at(b"abc", (2 << 30) - 3)?;
    file.write_all_at(b"def", 0)?;
    let result = capture(&file, &spans, &out("ok"), b"cd", 6, false)?;
    assert_eq!(result, (format!("{:x}", Sha256::digest(b"abcdef")), 2));
    assert_eq!(fs::read(out("ok"))?, b"abcdef");
    assert!(capture(&file, &spans, &out("ok"), b"cd", 6, false).is_err());
    assert!(capture(&file, &spans, &out("bad"), b"cd", 6, true)
        .unwrap_err()
        .to_string()
        .contains("copy mismatch"));
    for (i, addr) in [0x3fffffff, 0xbffffffe, u64::MAX].into_iter().enumerate() {
        assert!(capture(&file, &[(addr, 3)], &out(&i.to_string()), b"ab", 3, false).is_err());
    }
    file.set_len(1)?;
    assert!(capture(&file, &spans, &out("short"), b"cd", 6, false).is_err());
    Ok(())
}

// A different QEMU machine reads the still-open, unlinked RAM file.
// It has no guest boot path, disk or NIC. Its physical base is zero.
#[cfg(target_os = "linux")]
fn check_mapping(pid: u32, file: &File) -> Result<()> {
    use std::os::unix::fs::MetadataExt;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() == 2 << 30 && meta.nlink() == 0,
        "invalid retained RAM file"
    );
    let dev = format!(
        "{:02x}:{:02x}",
        libc::major(meta.dev()),
        libc::minor(meta.dev())
    );
    let inode = meta.ino().to_string();
    let maps = fs::read_to_string(format!("/proc/{pid}/maps"))?;
    let mut count = 0;
    for line in maps.lines() {
        let mut fields = line.split_whitespace();
        let (Some(range), Some(rights), Some(offset), Some(device), Some(ino)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        if device != dev || ino != inode {
            continue;
        }
        let (start, end) = range.split_once('-').context("bad RAM range")?;
        ensure!(
            rights == "r--p"
                && u64::from_str_radix(offset, 16)? == 0
                && u64::from_str_radix(end, 16)?.checked_sub(u64::from_str_radix(start, 16)?)
                    == Some(meta.len()),
            "unsafe witness mapping"
        );
        count += 1;
    }
    ensure!(count == 1, "expected one witness mapping");
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn witness(
    run: &Run,
    dir: &Path,
    file: &File,
    extents: &[(u64, u64)],
    id: &str,
    prefix: &[String],
    expected: &str,
) -> Result<String> {
    use std::os::fd::AsRawFd;
    ensure!(!prefix.is_empty(), "no original QMP spans");
    let path = dir.join("witness.qmp");
    ensure!(
        !path.as_os_str().as_encoded_bytes().contains(&b',') && !path.try_exists()?,
        "unsafe witness socket"
    );
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.args(["-no-user-config","-nodefaults","-S","-machine","none,memory-backend=retained",
        "-accel","tcg","-cpu","cortex-a57","-smp","1","-m","2G","-display","none","-serial","none",
        "-monitor","none","-nic","none","-object"]).arg(format!(
        "memory-backend-file,id=retained,size=2G,readonly=on,rom=on,share=off,mem-path=/proc/{}/fd/{}",std::process::id(),file.as_raw_fd()))
        .arg("-qmp").arg(format!("unix:{},server=on,wait=off",path.display()));
    let mut process = run.launch(&mut cmd, "ram-witness")?;
    let pid = process.0.id();
    let mut monitor = Monitor::open(&path, &mut process)?;
    let check = |qmp: &mut Monitor| -> Result<()> {
        let status = qmp.call("query-status", json!({}))?;
        ensure!(
            status["status"] == "prelaunch" && status["running"] == false,
            "witness running"
        );
        check_mapping(pid, file)
    };
    check(&mut monitor)?;
    let tmp = dir.join("witness.span");
    let mut index = 0;
    let (hash, spans) = read_ram(extents, None, id.as_bytes(), 512 << 20, |base, size| {
        let val = base
            .checked_sub(0x40000000)
            .context("invalid witness base")?;
        ensure!(
            val.checked_add(size).is_some_and(|end| end <= 2 << 30),
            "outside retained RAM"
        );
        monitor.call("pmemsave", json!({"val":val,"size":size,"filename":tmp}))?;
        if let Some(original) = prefix.get(index) {
            ensure!(
                &sha256_file(&tmp)? == original,
                "original QMP prefix mismatch"
            );
        }
        index += 1;
        let span = File::open(&tmp)?;
        fs::remove_file(&tmp)?;
        Ok(span)
    })?;
    check(&mut monitor)?;
    ensure!(
        spans > prefix.len() && hash == expected,
        "retained RAM confirmation mismatch"
    );
    monitor.quit(&mut process)?;
    run.event(
        json!({"phase":"witness-verified","pid":pid,"spans":spans,"original":prefix,
        "sha256":hash,"bytes":512<<20,"prelaunch":true,"mapping":"r--p","exited":true}),
    )?;
    Ok(hash)
}

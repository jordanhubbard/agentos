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
    let sealed = std::env::var("AOS_FP_STAGE").as_deref() == Ok("stop-sealed");
    if sealed {
        freeze(file)?;
    }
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
        json!({"phase":"witness-verified","sealed":sealed,"pid":pid,"spans":spans,"original":prefix,
        "sha256":hash,"bytes":512<<20,"prelaunch":true,"mapping":"r--p","exited":true}),
    )?;
    Ok(hash)
}

#[cfg(target_os = "linux")]
const FIXED: i32 = libc::F_SEAL_SHRINK | libc::F_SEAL_GROW;
#[cfg(target_os = "linux")]
const LOCKED: i32 = FIXED | libc::F_SEAL_WRITE | libc::F_SEAL_SEAL;

#[cfg(target_os = "linux")]
fn lock(file: &File, flags: i32) -> Result<()> {
    use std::os::fd::AsRawFd;
    // SAFETY: the borrowed descriptor stays open. Neither command uses pointers.
    if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_ADD_SEALS, flags) } < 0 {
        return Err(std::io::Error::last_os_error()).context("source RAM seal refused");
    }
    let actual = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GET_SEALS) };
    ensure!(
        actual >= 0 && actual & flags == flags,
        "source RAM seals missing"
    );
    Ok(())
}

#[cfg(target_os = "linux")]
pub(in super::super) fn anonymous() -> Result<(File, PathBuf)> {
    use std::os::fd::{AsRawFd, FromRawFd};
    // SAFETY: static NUL-terminated name, unique ownership on success.
    let fd = unsafe {
        libc::memfd_create(
            c"agentos-source".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("source memfd");
    }
    let writer = unsafe { File::from_raw_fd(fd) };
    writer.set_len(2 << 30)?;
    lock(&writer, FIXED)?;
    let reader = File::open(format!("/proc/self/fd/{fd}"))?;
    let path = PathBuf::from(format!(
        "/proc/{}/fd/{}",
        std::process::id(),
        reader.as_raw_fd()
    ));
    Ok((reader, path))
}

#[cfg(target_os = "linux")]
fn freeze(file: &File) -> Result<()> {
    use std::os::fd::AsRawFd;
    let writer = File::options()
        .write(true)
        .open(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
    lock(&writer, LOCKED)?;
    ensure!(file.metadata()?.len() == 2 << 30, "changed source RAM size");
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn seal_excludes_shared_mappings_and_old_writers() -> Result<()> {
    // Concurrent tests may fork while this shared writable mapping is live.
    // A child could then retain the mapping past our munmap until exec.
    // Keep the real seal checks in a process with no sibling tests.
    const CHILD: &str = "AOS_ISOLATED_SEAL_CHECK";
    if std::env::var_os(CHILD).is_none() {
        let test = concat!(
            module_path!(),
            "::seal_excludes_shared_mappings_and_old_writers"
        );
        let (_, name) = test.split_once("::").context("test module name")?;
        let child = std::process::Command::new("timeout")
            .args(["-k", "2", "30"])
            .arg(std::env::current_exe()?)
            .args(["--exact", name, "--test-threads=1"])
            .env(CHILD, "1")
            .output()?;
        ensure!(
            child.status.success()
                && String::from_utf8_lossy(&child.stdout).contains("test result: ok. 1 passed"),
            "isolated seal test failed: {child:?}"
        );
        return Ok(());
    }
    use std::os::fd::AsRawFd;
    let (reader, path) = anonymous()?;
    let writer = File::options().read(true).write(true).open(&path)?;
    writer.write_all_at(b"original", 0)?;
    assert!(writer.set_len(1).is_err());
    assert!(writer.set_len((2 << 30) + 1).is_err());
    // SAFETY: no references into this page are made. Unmap exactly once.
    let mapping = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            writer.as_raw_fd(),
            0,
        )
    };
    assert_ne!(mapping, libc::MAP_FAILED);
    let rejected = freeze(&reader);
    assert_eq!(unsafe { libc::munmap(mapping, 4096) }, 0);
    assert_eq!(
        rejected
            .unwrap_err()
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .raw_os_error(),
        Some(libc::EBUSY)
    );
    freeze(&reader)?;
    assert_eq!(
        writer.write_at(b"x", 0).unwrap_err().raw_os_error(),
        Some(libc::EPERM)
    );
    assert!(writer.set_len(1).is_err());
    assert!(writer.set_len((2 << 30) + 1).is_err());
    let mut actual = [0; 8];
    reader.read_exact_at(&mut actual, 0)?;
    assert_eq!(&actual, b"original");
    assert!(freeze(&tempfile::tempfile()?).is_err());
    Ok(())
}

// The original map was validated before import. Bind every position to
// the independently dumped post-import QMP control page before file I/O.
pub(super) struct Target<'a> {
    pub mem: &'a File,
    pub page: u64,
    pub dist: u64,
    pub offsets: &'a [u64],
    pub mode: &'a str,
    pub expected: &'a str,
}

impl Target<'_> {
    pub fn scan(&self, page: u64, raw: &[u8], id: &[u8]) -> Result<String> {
        const BASE: u64 = 0x40000000;
        const FRAME: usize = 2 << 20;
        ensure!(
            raw.len() == 4096
                && self.offsets.len() == 256
                && self.mem.metadata()?.len() == 2 << 30
                && (1..=64).contains(&id.len()),
            "bad receiver backing or token"
        );
        let word = |i: usize| u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
        ensure!(
            page.checked_sub(BASE) == Some(self.page)
                && word(399) == self.dist
                && self.offsets.iter().enumerate().all(|(i, &offset)| {
                    offset < 2 << 30 && offset % FRAME as u64 == 0 && word(i + 7) == BASE + offset
                }),
            "changed receiver frame map"
        );
        if inject(self.mode) {
            let last = self.offsets[255] + FRAME as u64 - 1;
            let mut byte = [0];
            self.mem.read_exact_at(&mut byte, last)?;
            self.mem.write_all_at(&[byte[0] ^ 1], last)?;
        }
        scan_frames(self.mem, self.offsets, FRAME, id, 512 << 20)
    }
}

fn scan_frames(
    mem: &File,
    offsets: &[u64],
    frame: usize,
    id: &[u8],
    expected: u64,
) -> Result<String> {
    let mut digest = RamDigest::default();
    import::pipeline_frames(
        offsets,
        frame,
        |offset, buf| Ok(mem.read_exact_at(buf, offset)?),
        |buf| digest.update(buf, id),
    )?;
    digest.finish(expected)
}

#[test]
fn receiver_scan_checks_order_split_token_length_and_read_errors() -> Result<()> {
    let mem = tempfile::tempfile()?;
    mem.write_all_at(b"efgh5678abcd1234", 0)?;
    let map = [8, 0, 12, 4];
    let scan = |token: &[u8]| scan_frames(&mem, &map, 4, token, 16);
    assert_eq!(
        scan(b"defgh12")?,
        format!("{:x}", Sha256::digest(b"abcdefgh12345678"))
    );
    assert!(scan(b"5678abcd").is_err());
    assert!(scan_frames(&mem, &map[..3], 4, b"def", 16).is_err());
    mem.set_len(15)?;
    assert!(scan(b"def").is_err());
    Ok(())
}

#[test]
fn changed_receiver_mapping_refuses_even_fault_injection() -> Result<()> {
    let mem = tempfile::tempfile()?;
    mem.set_len(2 << 30)?;
    let offsets: Vec<_> = (0..256u64).map(|i| i << 21).collect();
    let target = Target {
        mem: &mem,
        page: 1 << 30,
        dist: 0x80001000,
        offsets: &offsets,
        mode: "damage",
        expected: "",
    };
    let mut raw = [0; 4096];
    raw[399 * 8..400 * 8].copy_from_slice(&target.dist.to_le_bytes());
    for (i, offset) in offsets.iter().enumerate() {
        raw[(i + 7) * 8..(i + 8) * 8].copy_from_slice(&(0x40000000 + offset).to_le_bytes());
    }
    assert!(target.scan(0x80001000, &raw, b"test").is_err());
    raw[262 * 8 + 2] ^= 0x20;
    let err = target.scan(0x80000000, &raw, b"test").unwrap_err();
    assert!(err.to_string().contains("changed receiver frame map"));
    let mut byte = [0xff];
    mem.read_exact_at(&mut byte, (512 << 20) - 1)?;
    assert_eq!(byte, [0]);
    mem.set_len(4096)?;
    assert!(target.scan(0x80000000, &raw, b"test").is_err());
    Ok(())
}

pub(super) fn protected(mode: &str) -> bool {
    matches!(
        mode,
        "protected" | "repair" | "repair-bad" | "repair-repeat"
    )
}

pub(super) fn inject(mode: &str) -> bool {
    mode == "damage" || (protected(mode) && mode != "protected")
}

pub(super) fn replace(mode: &str) -> bool {
    cfg!(target_os = "linux")
        && (reserved(mode) || matches!(mode, "replace" | "replace-bad-ram" | "replace-bad-disk"))
}

pub(super) fn reserved(mode: &str) -> bool {
    matches!(mode, "replace-ready" | "replace-ready-lost") || parallel_spare(mode)
}

pub(super) fn parallel_spare(mode: &str) -> bool {
    matches!(mode, "replace-parallel" | "replace-parallel-damage") || storage_loss(mode)
}

pub(super) fn storage_loss(mode: &str) -> bool {
    matches!(mode, "replace-storage" | "replace-storage-lost") || concurrent_rescue(mode)
}

pub(super) fn concurrent_rescue(mode: &str) -> bool {
    matches!(mode, "replace-storage-overlap" | "replace-storage-corrupt")
}

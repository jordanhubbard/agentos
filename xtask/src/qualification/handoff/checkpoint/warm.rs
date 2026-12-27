// Linux QEMU lab only. The standby has no connection to the lab switch
// until commit. Online disk passes receive only a read-only file descriptor.
use super::*;
use std::os::unix::{fs::MetadataExt, net::UnixListener};

// A second request reports the digest computed by the original guest
// job. Keep the split download socket exclusively for that first transfer.
pub(super) fn application_receipt(
    port: &mut UnixStream,
    body: &[u8],
    start: Instant,
) -> Result<u128> {
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut header = Vec::new();
    while !header.ends_with(b"\r\n\r\n") {
        ensure!(header.len() < 4096, "oversized receipt");
        let left = deadline.saturating_duration_since(Instant::now());
        ensure!(!left.is_zero(), "receipt timeout");
        port.set_read_timeout(Some(left))?;
        let mut byte = [0];
        port.read_exact(&mut byte)?;
        header.push(byte[0]);
    }
    let elapsed = start.elapsed().as_micros();
    let expected = format!("GET /{:x} HTTP/", Sha256::digest(body));
    ensure!(
        header.starts_with(expected.as_bytes()),
        "wrong application digest"
    );
    port.set_write_timeout(Some(Duration::from_secs(2)))?;
    port.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nok")?;
    Ok(elapsed)
}

pub(super) fn require_idle(mut port: &UnixStream) -> Result<()> {
    use std::io::Read;
    port.set_nonblocking(true)?;
    let result = port.read(&mut [0]);
    port.set_nonblocking(false)?;
    ensure!(
        matches!(result, Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock),
        "closed or active standby NIC: {result:?}"
    );
    Ok(())
}

const DISK_BYTES: u64 = 64 << 20;

// Scan both private disks. Only changed sectors cross into the standby.
// An online pass can see a torn source snapshot. Its digest authenticates
// the bytes read in this pass only. Always reconcile again after fencing.
enum Pass {
    Complete { bytes: u64, digest: String },
    Exhausted,
}

fn reconcile(input: &File, output: &File, budget: u64) -> Result<Pass> {
    for f in [input, output] {
        let m = f.metadata()?;
        ensure!(
            m.is_file() && m.nlink() == 1 && m.len() == DISK_BYTES,
            "invalid delta volume"
        );
    }
    let a = input.metadata()?;
    let b = output.metadata()?;
    ensure!(
        (a.dev(), a.ino()) != (b.dev(), b.ino()),
        "aliased delta volumes"
    );
    let mut digest = Sha256::new();
    let mut bytes = 0;
    let mut source = vec![0; 65536];
    let mut dest = vec![0; source.len()];
    for offset in (0..DISK_BYTES).step_by(source.len()) {
        input.read_exact_at(&mut source, offset)?;
        output.read_exact_at(&mut dest, offset)?;
        digest.update(&source);
        if source == dest {
            continue;
        }
        for (i, (new, old)) in source
            .chunks_exact(512)
            .zip(dest.chunks_exact(512))
            .enumerate()
        {
            if new != old {
                if bytes + 512 > budget {
                    return Ok(Pass::Exhausted);
                }
                output.write_all_at(new, offset + i as u64 * 512)?;
                bytes += 512;
            }
        }
    }
    output.sync_all()?;
    Ok(Pass::Complete {
        bytes,
        digest: format!("{:x}", digest.finalize()),
    })
}

#[derive(Debug)]
pub(super) struct DiskMismatch;
impl std::fmt::Display for DiskMismatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("standby disk digest mismatch")
    }
}

fn identity(volume: &File, path: &Path) -> Result<(u64, u64)> {
    let fd = volume.metadata()?;
    let named = fs::symlink_metadata(path)?;
    ensure!(
        named.is_file()
            && fd.nlink() == 1
            && fd.dev() == named.dev()
            && fd.ino() == named.ino()
            && fd.len() == DISK_BYTES,
        "standby volume identity or length changed"
    );
    Ok((fd.dev(), fd.ino()))
}

// Positional I/O leaves the copy cursor intact. Do not reopen a pathname
// to compute the digest of a volume already attached to the receiver.
fn check_volume(volume: &File, path: &Path, expected: &str) -> Result<()> {
    identity(volume, path)?;
    let mut digest = Sha256::new();
    let mut block = [0u8; 65536];
    for offset in (0..DISK_BYTES).step_by(block.len()) {
        volume.read_exact_at(&mut block, offset)?;
        digest.update(&block[..]);
    }
    identity(volume, path)?;
    if format!("{:x}", digest.finalize()) != expected {
        return Err(anyhow::Error::msg(DiskMismatch));
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn require_open(pid: u32, key: (u64, u64)) -> Result<()> {
    for entry in fs::read_dir(format!("/proc/{pid}/fd"))? {
        let meta = match fs::metadata(entry?.path()) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if meta.is_file() && (meta.dev(), meta.ino()) == key {
            return Ok(());
        }
    }
    bail!("receiver does not hold the staged volume")
}

fn check_attachment(node: &mut Node, volume: &File, path: &Path) -> Result<()> {
    ensure!(
        node.status()? == "paused",
        "volume check requires paused receiver"
    );
    #[cfg(target_os = "linux")]
    require_open(
        node.destination
            .as_ref()
            .map_or_else(|| node.vm.0.id(), |d| d.provider_pid()),
        identity(volume, path)?,
    )?;
    #[cfg(not(target_os = "linux"))]
    identity(volume, path)?;
    Ok(())
}

pub(super) fn verify_disk(
    node: &mut Node,
    volume: &File,
    path: &Path,
    expected: &str,
) -> Result<()> {
    check_attachment(node, volume, path)?;
    check_volume(volume, path, expected)?;
    ensure!(
        node.status()? == "paused",
        "receiver ran during volume check"
    );
    Ok(())
}

// The emitter of the NBD readback also tests a denied write. No QEMU
// probe or commit is permitted until both independent checks finish.
#[cfg(target_os = "linux")]
pub(super) fn verify_before_commit(
    run: &Run,
    node: &mut Node,
    volume: &File,
    path: &Path,
    expected: &str,
    id: &str,
) -> Result<Value> {
    check_attachment(node, volume, path)?;
    let target = node
        .destination
        .as_ref()
        .context("missing destination provider")?;
    let start = Instant::now();
    let (nbd, attached) = import::stage_pair(
        true,
        || target.readback(run, id, "early", expected),
        || check_volume(volume, path, expected),
    )?;
    let total = start.elapsed().as_micros();
    check_attachment(node, volume, path)?;
    let times = json!({"nbd_us":nbd,"attached_us":attached,"total_us":total});
    run.event(json!({"phase":"destination-pair","disk":expected,"times":times}))?;
    Ok(times)
}

// Fault only the private disk descriptor retained from standby creation.
pub(super) fn damage(volume: &File, path: &Path) -> Result<()> {
    identity(volume, path)?;
    let mut byte = [0];
    volume.read_exact_at(&mut byte, DISK_BYTES - 1)?;
    byte[0] ^= 1;
    volume.write_all_at(&byte, DISK_BYTES - 1)?;
    volume.sync_all()?;
    Ok(())
}

pub(super) struct Standby {
    pub seed: Option<precopy::Seed>,
    pub recovered_map: Option<(u64, Vec<u64>)>,
    pub node: Node,
    pub mem: File,
    pub page: u64,
    pub port: UnixStream,
    pub path: PathBuf,
    pub elapsed_ms: u128,
    pub(super) volume: File,
    expected: String,
    seeded: bool,
}

impl Standby {
    pub fn check_ready(&mut self) -> Result<()> {
        ensure!(self.node.status()? == "paused", "standby running");
        require_idle(&self.port)?;
        verify_disk(&mut self.node, &self.volume, &self.path, &self.expected)
    }

    pub(super) fn online(&mut self, run: &Run, input: &File, budget: u64) -> Result<bool> {
        let start = Instant::now();
        self.check_ready()?;
        let phase = if self.seeded {
            "disk-refresh"
        } else {
            "disk-seed"
        };
        let Pass::Complete { bytes, digest } = reconcile(input, &self.volume, budget)? else {
            require_idle(&self.port)?;
            ensure!(
                self.node.status()? == "paused",
                "budget exceeded while running"
            );
            run.event(json!({"phase":"disk-budget-exhausted","budget":budget}))?;
            return Ok(false);
        };
        self.expected = digest;
        self.check_ready()?;
        run.event(json!({"phase":phase,"delta_bytes":bytes,"elapsed_ms":start.elapsed().as_millis(),"sha256":self.expected}))?;
        self.seeded = true;
        Ok(true)
    }

    pub fn prepare(run: &Run, dir: &Path) -> Result<Self> {
        let start = Instant::now();
        let path = if cfg!(target_os = "linux") && std::env::var_os("AOS_FP_STORAGE").is_some() {
            use std::os::unix::fs::DirBuilderExt;
            let root = dir.join("destination");
            fs::DirBuilder::new().mode(0o700).create(&root)?;
            root.join("work.raw")
        } else {
            dir.join("standby.raw")
        };
        let volume = File::create_new(&path)?;
        volume.set_len(64 << 20)?;
        let blank = sha256_file(&path)?;
        let listener = UnixListener::bind(dir.join("standby"))?;
        listener.set_nonblocking(true)?;
        let (mut node, mem, page) = import::receiver(run, dir, Boot::Standby, &path)?;
        // Reaching IMPORT_READY means the virtual NIC has already connected.
        let (port, _) = listener.accept().context("missing private receiver NIC")?;
        require_idle(&port)?;
        // No switch is attached. The driver signals during RAW_OPEN
        // while net_virt is waiting for its reply. Check this before
        // activation so later NIC traffic cannot satisfy the probe.
        let serial = fs::read_to_string(run.dir.join("target.serial"))?;
        ensure!(driver_wake(&serial), "missing precommit driver wake");
        ensure!(
            node.capacity()? == 2048 && sha256_file(&path)? == blank,
            "standby changed blank disk"
        );
        let elapsed_ms = start.elapsed().as_millis();
        run.event(json!({"phase":"standby-paused","blank_sha256":blank,
                         "driver_wake_before_link":true,"switch_connected":false,"elapsed_ms":elapsed_ms}))?;
        Ok(Self {
            seed: None,
            recovered_map: None,
            node,
            mem,
            page,
            port,
            path,
            elapsed_ms,
            volume,
            expected: blank,
            seeded: false,
        })
    }

    // The source process has been reaped. Populate only the private inode
    // opened by this paused board. Renaming over its path would leave QEMU
    // serving the old inode. The VMM must also read back the disk marker.
    pub fn stage(&mut self, run: &Run, verified: &Path, digest: &str) -> Result<()> {
        self.check_ready()?;
        self.stage_ready(run, verified, digest)
    }

    // check_ready already hashed the private disk. Recheck the attachment
    // and isolation after joining the image reader, before the first write.
    pub(super) fn stage_checked(&mut self, run: &Run, verified: &Path, digest: &str) -> Result<()> {
        check_attachment(&mut self.node, &self.volume, &self.path)?;
        require_idle(&self.port)?;
        self.stage_ready(run, verified, digest)
    }

    pub(super) fn stage_ready(&mut self, run: &Run, verified: &Path, digest: &str) -> Result<()> {
        use std::os::unix::fs::OpenOptionsExt;
        let input = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(verified)?;
        let meta = input.metadata()?;
        ensure!(
            meta.is_file() && meta.nlink() == 1 && meta.len() == DISK_BYTES,
            "bad staged disk"
        );
        if self.seeded {
            let start = Instant::now();
            let Pass::Complete {
                bytes,
                digest: observed,
            } = reconcile(&input, &self.volume, 1 << 20)?
            else {
                bail!("frozen delta exceeds budget");
            };
            ensure!(observed == digest && bytes >= 512, "invalid frozen delta");
            run.event(json!({"phase":"disk-final","delta_bytes":bytes,"elapsed_ms":start.elapsed().as_millis()}))?;
        } else {
            ensure!(
                std::io::copy(&mut input.take(DISK_BYTES), &mut self.volume)? == DISK_BYTES,
                "short standby transfer"
            );
        }
        self.volume.sync_all()?;
        verify_disk(&mut self.node, &self.volume, &self.path, digest)?;
        run.event(json!({"phase":"standby-populated","disk_sha256":digest}))
    }
}

pub(super) fn driver_wake(serial: &str) -> bool {
    serial
        .split_once("[net_virt] ATTACH client=0 vmm_slot=0 ")
        .is_some_and(|(_, after)| {
            after.contains("[net_virt] driver notification received after RAW_OPEN")
        })
}

// Socket shutdown releases blocked copies on every exit, including a
// failed challenge. A direct host TAP or routable listener is unnecessary.
pub(super) struct Link {
    ends: [UnixStream; 2],
    jobs: Vec<std::thread::JoinHandle<Option<relay::Trace>>>,
}
impl Link {
    pub fn connect(dir: &Path, port: UnixStream, start: Option<Instant>) -> Result<Self> {
        require_idle(&port)?;
        let mut link = Self {
            ends: [port, UnixStream::connect(dir.join("target"))?],
            jobs: vec![],
        };
        for i in 0..2 {
            let mut from = link.ends[i].try_clone()?;
            let mut to = link.ends[1 - i].try_clone()?;
            link.jobs.push(std::thread::Builder::new().spawn(move || {
                let result = if let Some(start) = start {
                    let mut tap = relay::Tap {
                        input: from,
                        observer: relay::Observer::new(),
                        outbound: i == 0,
                        start,
                    };
                    let copied = if i == 1
                        && std::env::var("AOS_INTEGRITY_CASE").as_deref() == Ok("direct")
                        && std::env::var("AOS_FP_GATEWAY").as_deref() == Ok("hold")
                        && std::env::var("AOS_RECOVERY_FIN").as_deref() == Ok("drop-ack")
                    {
                        relay::drop_fin_ack(&mut tap.input, &mut to, &mut tap.observer, start)
                    } else {
                        std::io::copy(&mut tap, &mut to).map(|_| ())
                    };
                    if copied.is_err() {
                        tap.observer.trace.invalid = true;
                    }
                    Some(tap.observer.trace)
                } else {
                    let _ = std::io::copy(&mut from, &mut to);
                    None
                };
                let _ = to.shutdown(std::net::Shutdown::Write);
                result
            })?);
        }
        Ok(link)
    }
    pub fn finish(mut self) -> Result<Vec<relay::Trace>> {
        self.shutdown();
        self.jobs
            .drain(..)
            .filter_map(|j| {
                j.join()
                    .map_err(|_| anyhow::anyhow!("relay panicked"))
                    .transpose()
            })
            .collect()
    }
    fn shutdown(&self) {
        for end in &self.ends {
            let _ = end.shutdown(std::net::Shutdown::Both);
        }
    }
}
impl Drop for Link {
    fn drop(&mut self) {
        self.shutdown();
        for job in self.jobs.drain(..) {
            let _ = job.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wake_must_follow_primary_attach() {
        let wake = "[net_virt] driver notification received after RAW_OPEN";
        let attach = "[net_virt] ATTACH client=0 vmm_slot=0 net_pd contract v5 hw=1";
        assert!(driver_wake(&format!("{attach}\n{wake}")));
        assert!(!driver_wake(attach));
        assert!(!driver_wake(&format!("{wake}\n{attach}")));
        assert!(!driver_wake(&format!(
            "{}\n{wake}",
            attach.replace("client=0", "client=1")
        )));
    }
    #[test]
    fn receipt_requires_complete_matching_download() -> Result<()> {
        let (mut guest, mut host) = UnixStream::pair()?;
        let body = b"two halves";
        write!(guest, "GET /{:x} HTTP/1.0\r\n\r\n", Sha256::digest(body))?;
        application_receipt(&mut host, body, Instant::now())?;
        guest.set_read_timeout(Some(Duration::from_secs(2)))?;
        let mut status = [0; 12];
        guest.read_exact(&mut status)?;
        assert_eq!(&status, b"HTTP/1.0 200");
        guest.write_all(b"GET /wrong HTTP/1.0\r\n\r\n")?;
        assert!(application_receipt(&mut host, body, Instant::now()).is_err());
        guest.write_all(&[b'a'; 4096])?;
        assert!(application_receipt(&mut host, body, Instant::now()).is_err());
        Ok(())
    }
    use std::io::{Read, Write};

    #[test]
    fn private_nic_rejects_precommit_frames_and_disconnect() -> Result<()> {
        let (mut sender, port) = UnixStream::pair()?;
        require_idle(&port)?;
        sender.write_all(b"x")?;
        assert!(require_idle(&port).is_err());
        // Concurrent process launches can temporarily inherit a descriptor before exec.
        sender.shutdown(std::net::Shutdown::Write)?;
        assert!(require_idle(&port).is_err());
        Ok(())
    }

    #[test]
    fn link_forwards_both_directions_and_closes() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let listener = UnixListener::bind(dir.path().join("target"))?;
        let (mut nic, port) = UnixStream::pair()?;
        let link = Link::connect(dir.path(), port, None)?;
        let (mut switch, _) = listener.accept()?;
        for stream in [&nic, &switch] {
            stream.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
        }
        let mut buf = [0; 3];
        nic.write_all(b"out")?;
        switch.read_exact(&mut buf)?;
        assert_eq!(&buf, b"out");
        switch.write_all(b"in!")?;
        nic.read_exact(&mut buf)?;
        assert_eq!(&buf, b"in!");
        drop(link);
        assert_eq!(nic.read(&mut buf)?, 0);
        assert_eq!(switch.read(&mut buf)?, 0);
        Ok(())
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn attachment_requires_a_live_file_descriptor() -> Result<()> {
        let dir = private_dir().tempdir()?;
        let path = dir.path().join("held");
        let volume = File::create_new(&path)?;
        volume.set_len(DISK_BYTES)?;
        let key = identity(&volume, &path)?;
        let pid = std::process::id();
        require_open(pid, key)?;
        drop(volume);
        assert!(require_open(pid, key).is_err());
        Ok(())
    }

    #[test]
    fn sector_budget_bounds_partial_writes_and_rejects_aliases() -> Result<()> {
        let dir = private_dir().tempdir()?;
        let path = dir.path().join("original");
        let input = File::create_new(&path)?;
        let output = File::create_new(dir.path().join("private"))?;
        input.set_len(DISK_BYTES)?;
        output.set_len(DISK_BYTES)?;
        assert!(reconcile(&input, &input, DISK_BYTES).is_err());
        for offset in [0, 65535, 65536, DISK_BYTES - 1] {
            input.write_all_at(b"x", offset)?;
        }
        assert!(matches!(reconcile(&input, &output, 1023)?, Pass::Exhausted));
        let mut byte = [0];
        output.read_exact_at(&mut byte, 0)?;
        assert_eq!(byte, *b"x");
        output.read_exact_at(&mut byte, 65535)?;
        assert_eq!(byte, [0]);
        let Pass::Complete { bytes, digest } = reconcile(&input, &output, 1536)? else {
            bail!("exact budget refused")
        };
        assert_eq!(bytes, 1536);
        assert_eq!(digest, sha256_file(&path)?);
        check_volume(&output, &dir.path().join("private"), &digest)?;
        assert!(matches!(
            reconcile(&input, &output, 0)?,
            Pass::Complete { bytes: 0, .. }
        ));
        output.set_len(DISK_BYTES - 1)?;
        assert!(reconcile(&input, &output, DISK_BYTES).is_err());
        Ok(())
    }

    #[test]
    fn paired_readback_rejects_either_failure() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("disk");
        let disk = File::create_new(&path)?;
        disk.set_len(DISK_BYTES)?;
        let digest = sha256_file(&path)?;
        let verify = || check_volume(&disk, &path, &digest);
        import::stage_pair(true, || Ok(()), verify)?;
        let probe = import::stage_pair(true, || bail!("probe failed"), verify);
        assert_eq!(probe.unwrap_err().to_string(), "probe failed");
        damage(&disk, &path)?;
        assert!(import::stage_pair(true, || Ok(()), verify)
            .unwrap_err()
            .is::<DiskMismatch>());
        Ok(())
    }

    #[test]
    fn reject_aliased_modified_or_replaced_disk() -> Result<()> {
        use std::io::Seek;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("disk");
        let other = dir.path().join("other");
        let mut volume = File::create_new(&path)?;
        volume.set_len(64 << 20)?;
        let blank = sha256_file(&path)?;
        check_volume(&volume, &path, &blank)?;
        damage(&volume, &path)?;
        assert!(check_volume(&volume, &path, &blank)
            .unwrap_err()
            .is::<DiskMismatch>());
        damage(&volume, &path)?;
        check_volume(&volume, &path, &blank)?;
        assert_eq!(volume.stream_position()?, 0);
        volume.set_len(DISK_BYTES - 1)?;
        assert!(!check_volume(&volume, &path, &blank)
            .unwrap_err()
            .is::<DiskMismatch>());
        volume.set_len(DISK_BYTES)?;
        fs::hard_link(&path, &other)?;
        assert!(damage(&volume, &path).is_err());
        assert!(check_volume(&volume, &path, &blank).is_err());
        fs::remove_file(&other)?;
        volume.write_all_at(b"x", 0)?;
        assert!(check_volume(&volume, &path, &blank).is_err());
        fs::rename(&path, &other)?;
        File::create_new(&path)?.set_len(64 << 20)?;
        assert!(check_volume(&volume, &path, &blank).is_err());
        Ok(())
    }
}

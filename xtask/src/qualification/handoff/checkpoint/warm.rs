// Linux QEMU lab only. The standby has no connection to the lab switch
// until commit. Neither the source volume nor its socket is ever opened here.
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

fn check_volume(volume: &File, path: &Path, blank: &str) -> Result<()> {
    let fd = volume.metadata()?;
    let named = fs::symlink_metadata(path)?;
    ensure!(
        named.is_file()
            && fd.nlink() == 1
            && fd.dev() == named.dev()
            && fd.ino() == named.ino()
            && fd.len() == 64 << 20
            && sha256_file(path)? == blank,
        "standby volume changed"
    );
    Ok(())
}

pub(super) struct Standby {
    pub node: Node,
    pub mem: File,
    pub page: u64,
    pub port: UnixStream,
    pub path: PathBuf,
    pub elapsed_ms: u128,
    volume: File,
    blank: String,
}

impl Standby {
    pub fn check_ready(&mut self) -> Result<()> {
        ensure!(self.node.status()? == "paused", "standby running");
        require_idle(&self.port)?;
        check_volume(&self.volume, &self.path, &self.blank)
    }

    pub fn prepare(run: &Run, dir: &Path) -> Result<Self> {
        let start = Instant::now();
        let path = dir.join("standby.raw");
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
            node,
            mem,
            page,
            port,
            path,
            elapsed_ms,
            volume,
            blank,
        })
    }

    // The source process has been reaped. Populate only the private inode
    // opened by this paused board. Renaming over its path would leave QEMU
    // serving the old inode. The VMM must also read back the disk marker.
    pub fn stage(&mut self, run: &Run, verified: &Path, digest: &str) -> Result<()> {
        self.check_ready()?;
        ensure!(
            verified.metadata()?.len() == 64 << 20,
            "bad staged disk size"
        );
        ensure!(
            std::io::copy(&mut File::open(verified)?, &mut self.volume)? == 64 << 20,
            "short standby transfer"
        );
        self.volume.sync_all()?;
        ensure!(sha256_file(&self.path)? == digest, "standby disk mismatch");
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
                    if std::io::copy(&mut tap, &mut to).is_err() {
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
    fn reject_aliased_modified_or_replaced_disk() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("disk");
        let other = dir.path().join("other");
        let volume = File::create_new(&path)?;
        volume.set_len(64 << 20)?;
        let blank = sha256_file(&path)?;
        check_volume(&volume, &path, &blank)?;
        fs::hard_link(&path, &other)?;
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

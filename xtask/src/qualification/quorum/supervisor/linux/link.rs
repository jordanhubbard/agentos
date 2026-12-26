//! Forward TLS bytes to exactly one voter. No endpoint selection on the wire.
use super::*;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::{
    linux::net::SocketAddrExt,
    unix::net::{SocketAddr as UnixAddr, UnixListener, UnixStream},
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};

fn address(endpoint: &str) -> Result<SocketAddr> {
    let addr: SocketAddr = endpoint
        .strip_prefix("https://")
        .context("HTTPS required")?
        .parse()?;
    ensure!(
        transport::is_api(addr.ip()) && addr.port() != 0,
        "invalid voter"
    );
    Ok(addr)
}

fn forward(mut tcp: TcpStream, mut unix: UnixStream, stop: &AtomicBool) -> Result<()> {
    let timeout = Some(Duration::from_secs(1));
    tcp.set_write_timeout(timeout)?;
    unix.set_write_timeout(timeout)?;
    tcp.set_read_timeout(timeout)?;
    unix.set_read_timeout(timeout)?;
    tcp.set_nodelay(true)?;
    let mut buf = [0u8; 16384];
    let mut bytes = 0;
    let start = Instant::now();
    while !stop.load(Ordering::Relaxed)
        && start.elapsed() < Duration::from_secs(6)
        && bytes < 1 << 20
    {
        let mut fds = [tcp.as_raw_fd(), unix.as_raw_fd()].map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, 25) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        for (i, p) in fds.iter().enumerate() {
            if p.revents == 0 {
                continue;
            }
            let (src, dst): (&mut dyn Read, &mut dyn Write) = if i == 0 {
                (&mut tcp, &mut unix)
            } else {
                (&mut unix, &mut tcp)
            };
            let n = src.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            bytes += n;
            dst.write_all(&buf[..n])?;
        }
    }
    Ok(())
}

pub(in super::super::super::super) struct Relay {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}
impl Drop for Relay {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.thread.take() {
            let _ = handle.join();
        }
    }
}
impl Relay {
    fn start(
        mut accept: impl FnMut() -> std::io::Result<(TcpStream, UnixStream)> + Send + 'static,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let done = stop.clone();
        let thread = thread::spawn(move || {
            let mut connections = 0;
            while !done.load(Ordering::Relaxed) && connections < 48 {
                match accept() {
                    Ok((tcp, unix)) => {
                        connections += 1;
                        // An incomplete exchange fails the client's authenticated RPC.
                        let _ = forward(tcp, unix, &done);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        sleep(Duration::from_millis(2))
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }
}
fn canary(id: &str) -> Result<UnixAddr> {
    Ok(UnixAddr::from_abstract_name(format!("aos-volume-{id}"))?)
}

pub(in super::super) fn host(cmd: &mut Command, dir: &Path, endpoint: &str) -> Result<Relay> {
    let addr = address(endpoint)?;
    let _ = TcpStream::connect_timeout(&addr, Duration::from_secs(1))?;
    let id = std::process::id().to_string();
    let probe = UnixListener::bind_addr(&canary(&id)?)?;
    cmd.args([
        "--unshare-net",
        "--setenv",
        "AOS_HOST_NET",
        &fs::metadata("/proc/self/ns/net")?.ino().to_string(),
        "--setenv",
        "AOS_HOST_PROBE",
        &id,
    ]);
    let listener = UnixListener::bind(dir.join("voter.sock"))?;
    listener.set_nonblocking(true)?;
    Ok(Relay::start(move || {
        let _keep = &probe;
        let (unix, _) = listener.accept()?;
        Ok((
            TcpStream::connect_timeout(&addr, Duration::from_secs(1))?,
            unix,
        ))
    }))
}

pub(in super::super::super::super) fn local(run: &Run, cluster: &Cluster) -> Result<Relay> {
    let addr = address(&cluster.endpoints[cluster.index])?;
    let net = fs::metadata("/proc/self/ns/net")?.ino();
    ensure!(
        net != std::env::var("AOS_HOST_NET")?.parse::<u64>()?,
        "shared network"
    );
    let probe = canary(&std::env::var("AOS_HOST_PROBE")?)?;
    ensure!(
        UnixStream::connect_addr(&probe)
            .is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused),
        "host abstract listener reachable"
    );
    ensure!(
        TcpStream::connect_timeout(&addr, Duration::from_secs(1))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused),
        "direct API path"
    );
    let listener = TcpListener::bind(addr)?;
    listener.set_nonblocking(true)?;
    run.event(
        json!({"private_network":net,"direct_api_refused":true,"host_abstract_refused":true}),
    )?;
    Ok(Relay::start(move || {
        let (tcp, _) = listener.accept()?;
        Ok((tcp, UnixStream::connect("/client/voter.sock")?))
    }))
}

#[test]
fn relay_requires_lab_api() {
    for wrong in [
        "http://127.0.0.1:1",
        "https://127.0.0.4:1",
        "https://127.0.0.2:0",
        "https://example.org:1",
    ] {
        assert!(address(wrong).is_err());
    }
    assert_eq!(address("https://127.0.0.3:1234").unwrap().port(), 1234);
}

// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::os::{
    fd::{AsRawFd, FromRawFd},
    unix::{fs::OpenOptionsExt, net::UnixListener},
};

pub(super) struct Terminal {
    pub(super) master: File,
    pub(super) slave: File,
}
impl Terminal {
    pub(super) fn open() -> Result<Self> {
        // Allocate only disposable PTYs. No host serial-device discovery.
        let mut master = -1;
        let mut slave = -1;
        ensure!(
            unsafe {
                libc::openpty(
                    &mut master,
                    &mut slave,
                    std::ptr::null_mut(),
                    std::ptr::null(),
                    std::ptr::null(),
                )
            } == 0
        );
        let master = unsafe { File::from_raw_fd(master) };
        let slave = unsafe { File::from_raw_fd(slave) };
        for f in [&master, &slave] {
            ensure!(unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } == 0);
        }
        Ok(Self { master, slave })
    }

    fn raw(&self) -> Result<()> {
        let fd = self.slave.as_raw_fd();
        let mut t = std::mem::MaybeUninit::uninit();
        ensure!(unsafe { libc::tcgetattr(fd, t.as_mut_ptr()) } == 0);
        let mut t = unsafe { t.assume_init() };
        unsafe { libc::cfmakeraw(&mut t) };
        ensure!(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &t) } == 0);
        Ok(())
    }

    fn command(&self, image: &Path, pid: u32) -> Result<Command> {
        let input = File::options()
            .read(true)
            .custom_flags(libc::O_NOCTTY)
            .open(format!("/proc/self/fd/{}", self.slave.as_raw_fd()))?;
        let mut cmd = Command::new("/usr/bin/timeout");
        cmd.args(["-k", "2", "20", env!("CARGO_BIN_EXE_agentos-uart")])
            .env("MGMT_OUT", image)
            .env("MGMT_PID", pid.to_string())
            .stdin(input);
        Ok(cmd)
    }
}

fn denied(output: Output, reason: &str) -> Result<()> {
    ensure!(
        output.status.code() == Some(1) && String::from_utf8_lossy(&output.stderr).contains(reason),
        "{output:?}"
    );
    Ok(())
}

#[test]
fn serial_input_guards() -> Result<()> {
    let dir = tempfile::tempdir_in("/var/tmp")?;
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))?;
    let listener = UnixListener::bind(dir.path().join("channel"))?;
    listener.set_nonblocking(true)?;
    let pid = std::process::id();
    let tty = Terminal::open()?;
    denied(tty.command(dir.path(), pid)?.output()?, "expected raw")?;
    tty.raw()?;
    denied(
        tty.command(dir.path(), pid)?
            .stdin(tty.slave.try_clone()?)
            .output()?,
        "expected read-only",
    )?;
    ensure!(listener.accept().unwrap_err().kind() == std::io::ErrorKind::WouldBlock);
    denied(
        tty.command(dir.path(), pid + 1)?.output()?,
        "unexpected channel peer",
    )?;
    drop(listener.accept()?);
    for reverse in [true, false] {
        let mut cmd = tty.command(dir.path(), pid)?;
        let child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let start = Instant::now();
        let mut stream = loop {
            match listener.accept() {
                Ok((s, _)) => break s,
                Err(e)
                    if e.kind() == std::io::ErrorKind::WouldBlock
                        && start.elapsed() < Duration::from_secs(5) =>
                {
                    sleep(Duration::from_millis(10))
                }
                Err(e) => return Err(e.into()),
            }
        };
        if reverse {
            stream.write_all(b"hostile command\n")?;
        } else {
            stream.shutdown(std::net::Shutdown::Both)?;
        }
        let output = child.wait_with_output()?;
        ensure!(serde_json::from_slice::<serde_json::Value>(&output.stdout)?["ready"] == true);
        denied(output, "channel closed or reverse data")?;
        let mut poll = libc::pollfd {
            fd: tty.master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        ensure!(
            unsafe { libc::poll(&mut poll, 1, 100) } == 0,
            "unexpected terminal output"
        );
    }
    Ok(())
}

pub(super) fn exercise(
    client: &Client,
    image: &Path,
    pid: u32,
    prior: &Path,
    end: usize,
) -> Result<()> {
    let mut tty = Terminal::open()?;
    tty.raw()?;
    let mut relay = Vm(tty
        .command(image, pid)?
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?);
    let payload: Vec<_> = (0..3072).map(|n| n as u8).collect();
    tty.master.write_all(&payload)?;
    let expected = end % (1 << 20) + payload.len();
    let start = Instant::now();
    loop {
        let bytes: usize = client.command("wc -c </run/target")?.trim().parse()?;
        if bytes == expected {
            break;
        }
        ensure!(
            bytes < expected
                && start.elapsed() < Duration::from_secs(12)
                && relay.0.try_wait()?.is_none(),
            "serial capture at {bytes}, expected {expected}"
        );
        sleep(Duration::from_millis(100));
    }
    ensure!(archive_read(client, Some(prior), &prior.with_file_name("serial-input"))? == payload);
    drop(tty.master);
    ensure!(relay.0.wait()?.code() == Some(1));
    let mut error = String::new();
    std::io::Read::read_to_string(&mut relay.0.stderr.take().unwrap(), &mut error)?;
    ensure!(
        error.contains("terminal disconnected") || error.contains("terminal unavailable"),
        "{error}"
    );
    println!("serial input verified {} opaque bytes from PTY through SSH after {end}, disconnect detected",payload.len());
    Ok(())
}

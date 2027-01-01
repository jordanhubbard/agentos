// SPDX-License-Identifier: BSD-2-Clause
//! Private single-boot lab. Unlike agentos-uart, this grants write authority.
#[cfg(target_os = "linux")]
mod linux {
    use anyhow::{ensure, Context, Result};
    use std::{
        env,
        fs::File,
        io::{self, Read, Write},
        os::unix::{
            fs::MetadataExt,
            io::{AsFd, AsRawFd},
            net::UnixStream,
        },
        path::Path,
        time::{Duration, Instant},
    };
    const READY: &[u8] = b"\r\nAOS-PORT-1\r\n";
    const MATCHED: &[u8] = b"\r\nAOS payload matched\r\n";

    fn peer(root: &Path, name: &str, pid: i32) -> Result<UnixStream> {
        let socket = UnixStream::connect(root.join(name))?;
        let mut cred = std::mem::MaybeUninit::<libc::ucred>::uninit();
        let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: write a fixed-size credential into live storage before reading it.
        unsafe {
            ensure!(
                libc::getsockopt(
                    socket.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_PEERCRED,
                    cred.as_mut_ptr().cast(),
                    &mut size
                ) == 0
                    && size as usize == std::mem::size_of::<libc::ucred>()
            );
            let cred = cred.assume_init();
            ensure!(
                cred.pid == pid && cred.uid == libc::geteuid(),
                "wrong management peer"
            );
        }
        socket.set_write_timeout(Some(Duration::from_secs(2)))?;
        Ok(socket)
    }

    fn terminal() -> Result<File> {
        let tty = File::from(io::stdin().as_fd().try_clone_to_owned()?);
        let fd = tty.as_raw_fd();
        let mut t = std::mem::MaybeUninit::uninit();
        // SAFETY: fd stays open and tcgetattr must succeed before inspecting termios.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            ensure!(
                flags >= 0
                    && flags & (libc::O_ACCMODE | libc::O_NONBLOCK)
                        == libc::O_RDWR | libc::O_NONBLOCK,
                "need nonblocking read/write tty"
            );
            ensure!(libc::tcgetattr(fd, t.as_mut_ptr()) == 0, "not a tty");
            let t = t.assume_init();
            ensure!(
                t.c_iflag == 0
                    && t.c_oflag & libc::OPOST == 0
                    && t.c_lflag
                        & (libc::ECHO | libc::ECHONL | libc::ICANON | libc::ISIG | libc::IEXTEN)
                        == 0
                    && t.c_cflag
                        & (libc::CSIZE | libc::PARENB | libc::CSTOPB | libc::CRTSCTS | libc::CREAD)
                        == libc::CS8 | libc::CREAD
                    && t.c_cc[libc::VMIN] == 1
                    && t.c_cc[libc::VTIME] == 0
                    && libc::cfgetispeed(&t) == libc::B115200
                    && libc::cfgetospeed(&t) == libc::B115200,
                "need raw 115200 8N1"
            );
        }
        Ok(tty)
    }

    // While awaiting a request, any target output (including reboot text)
    // poisons this session. Never queue another command or try to resync.
    fn wait(fd: i32, guard: i32, until: Option<Instant>) -> Result<()> {
        let mut fds = [fd, guard].map(|fd| libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        });
        let ms = match until {
            None => -1,
            Some(end) => end
                .checked_duration_since(Instant::now())
                .context("deadline")?
                .as_millis() as i32,
        };
        // SAFETY: both entries are live; poll ignores negative descriptors.
        let n = unsafe { libc::poll(fds.as_mut_ptr(), 2, ms) };
        if n < 0 {
            return Err(io::Error::last_os_error().into());
        }
        ensure!(n > 0, "frame timeout");
        ensure!(fds[1].revents & libc::POLLHUP == 0, "guard disconnected");
        ensure!(fds[0].revents & libc::POLLHUP == 0, "input disconnected");
        ensure!(
            n == 1 && fds[0].revents == libc::POLLIN && fds[1].revents == 0,
            "unexpected traffic or line error"
        );
        Ok(())
    }

    fn receive(
        mut input: impl Read + AsFd,
        guard: i32,
        mut buf: &mut [u8],
        until: Option<Instant>,
    ) -> Result<()> {
        while !buf.is_empty() {
            wait(input.as_fd().as_raw_fd(), guard, until)?;
            let n = input.read(buf)?;
            ensure!(n > 0, "peer closed");
            buf = &mut buf[n..];
        }
        Ok(())
    }

    fn valid(buf: &[u8]) -> bool {
        buf[0] == 1 && buf[1] != 0 && buf.iter().fold(0, |a, b| a ^ b) == 0
    }
    fn relay(mut tty: File, mut control: UnixStream) -> Result<()> {
        loop {
            let mut req = [0; 8];
            receive(&control, tty.as_raw_fd(), &mut req[..1], None)?;
            let end = Some(Instant::now() + Duration::from_secs(3));
            receive(&control, tty.as_raw_fd(), &mut req[1..], end)?;
            ensure!(
                valid(&req)
                    && req[5..7] == [0, 0]
                    && match req[2] {
                        1 | 2 => req[3] != 0 && req[4] != 0,
                        3 => req[3..5] == [0, 0],
                        _ => false,
                    },
                "invalid request"
            );
            ensure!(tty.write(&req)? == req.len(), "partial transmission");
            let mut reply = [0; 39];
            receive(&tty, control.as_raw_fd(), &mut reply, end)?;
            ensure!(
                valid(&reply) && reply[1] == req[1] && matches!(reply[2], 4 | 5 | 129),
                "invalid reply"
            );
            control.write_all(&reply)?;
        }
    }

    pub fn run() -> Result<()> {
        ensure!(env::args_os().len() == 1);
        let root = std::path::PathBuf::from(env::var_os("MGMT_OUT").context("MGMT_OUT")?);
        let pid = env::var("MGMT_PID")?.parse::<i32>()?;
        let meta = root.symlink_metadata()?;
        ensure!(
            pid > 0
                && root.is_absolute()
                && meta.is_dir()
                && meta.mode() & 0o077 == 0
                && meta.uid() == unsafe { libc::geteuid() },
            "private management directory required"
        );
        let tty = terminal()?;
        let mut console = peer(&root, "channel", pid)?;
        let end = Some(Instant::now() + Duration::from_secs(30));
        let mut boot = Vec::new();
        let mut matched = false;
        let mut byte = [0];
        loop {
            ensure!(boot.len() < 16384, "boot limit");
            receive(&tty, -1, &mut byte, end)?;
            boot.push(byte[0]);
            if boot.ends_with(MATCHED) {
                ensure!(!matched, "duplicate hash marker");
                matched = true;
            }
            if boot.ends_with(READY) {
                ensure!(matched, "missing hash marker");
                break;
            }
            console.write_all(&byte)?;
            ensure!(!boot.ends_with(b"AOS hash refused"), "payload refused");
        }
        let control = peer(&root, "control", pid)?;
        // Publish the last byte of readiness only after both peers are checked.
        console.write_all(&byte)?;
        eprintln!("primary handoff");
        relay(tty, control).context("delivery uncertain; do not replay")
    }
}
#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    linux::run()
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("requires Linux")
}

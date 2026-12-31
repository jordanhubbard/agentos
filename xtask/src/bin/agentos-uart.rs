// SPDX-License-Identifier: BSD-2-Clause
//! Forward an already configured, read-only Linux terminal into a single
//! dedicated management VM. No tty configuration, control port or replay.
#[cfg(target_os = "linux")]
fn run() -> anyhow::Result<()> {
    use anyhow::ensure;
    use std::{
        env,
        fs::File,
        io::{self, Read, Write},
        os::unix::{
            fs::MetadataExt,
            io::{AsFd, AsRawFd},
            net::UnixStream,
        },
        path::PathBuf,
        time::Duration,
    };
    ensure!(env::args_os().len() == 1, "expected no arguments");
    let root = PathBuf::from(env::var_os("MGMT_OUT").unwrap_or_default());
    let pid = env::var("MGMT_PID")?.parse::<i32>()?;
    let meta = root.symlink_metadata()?;
    let uid = unsafe { libc::geteuid() };
    ensure!(
        pid > 0
            && root.is_absolute()
            && meta.is_dir()
            && meta.uid() == uid
            && meta.mode() & 0o077 == 0,
        "invalid management directory or PID"
    );
    let mut input = File::from(io::stdin().as_fd().try_clone_to_owned()?);
    let fd = input.as_raw_fd();
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    ensure!(
        flags >= 0 && flags & libc::O_ACCMODE == libc::O_RDONLY,
        "expected read-only input"
    );
    let mut term = std::mem::MaybeUninit::uninit();
    ensure!(
        unsafe { libc::tcgetattr(fd, term.as_mut_ptr()) } == 0,
        "expected tty"
    );
    let term = unsafe { term.assume_init() };
    // Never turn off echo or change modem control on the operator's behalf.
    ensure!(
        term.c_iflag
            & (libc::IGNBRK
                | libc::BRKINT
                | libc::PARMRK
                | libc::ISTRIP
                | libc::INLCR
                | libc::IGNCR
                | libc::ICRNL
                | libc::IXON
                | libc::IXOFF
                | libc::IUCLC)
            == 0
            && term.c_lflag
                & (libc::ECHO | libc::ECHONL | libc::ICANON | libc::ISIG | libc::IEXTEN)
                == 0
            && term.c_cflag & (libc::CSIZE | libc::PARENB | libc::CSTOPB | libc::CRTSCTS)
                == libc::CS8
            && term.c_cc[libc::VMIN] == 1
            && term.c_cc[libc::VTIME] == 0,
        "expected raw 8N1 without flow control"
    );
    let mut channel = UnixStream::connect(root.join("channel"))?;
    let mut peer = std::mem::MaybeUninit::<libc::ucred>::uninit();
    let mut size = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    ensure!(
        unsafe {
            libc::getsockopt(
                channel.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                peer.as_mut_ptr().cast(),
                &mut size,
            )
        } == 0
            && size as usize == std::mem::size_of::<libc::ucred>(),
        "missing channel credentials"
    );
    let peer = unsafe { peer.assume_init() };
    ensure!(
        peer.pid == pid && peer.uid == uid,
        "unexpected channel peer"
    );
    channel.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut poll = [fd, channel.as_raw_fd()].map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    let mut buf = [0; 4096];
    let mut sent = 0u64;
    println!("{}", serde_json::json!({"ready":true,"pid":pid}));
    loop {
        let ready = unsafe { libc::poll(poll.as_mut_ptr(), 2, -1) };
        if ready < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err.into());
        }
        ensure!(
            poll[1].revents == 0,
            "channel closed or reverse data after {sent} bytes"
        );
        ensure!(
            poll[0].revents & libc::POLLIN != 0,
            "terminal unavailable after {sent} bytes"
        );
        let n = input.read(&mut buf)?;
        ensure!(n != 0, "terminal disconnected after {sent} bytes");
        channel.write_all(&buf[..n])?;
        sent += n as u64;
    }
}

fn main() -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    return run();
    #[cfg(not(target_os = "linux"))]
    anyhow::bail!("Linux only")
}

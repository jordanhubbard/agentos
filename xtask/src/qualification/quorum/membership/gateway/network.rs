// The namespace filter installed by gateway_jail already rejects foreign
// architectures, x32 and namespace creation. This second filter covers
// new sockets and alternative ways to obtain another process's streams.
use super::*;

pub(super) fn install() -> Result<()> {
    let branch = |code, k, jt, jf| libc::sock_filter { code, jt, jf, k };
    let deny = branch(6, libc::SECCOMP_RET_ERRNO | libc::EPERM as u32, 0, 0);
    let allow = branch(6, libc::SECCOMP_RET_ALLOW, 0, 0);
    let load = |offset| branch(0x20, offset, 0, 0);
    let mut filter = vec![load(0)];
    for syscall in [
        libc::SYS_io_uring_setup,
        libc::SYS_pidfd_getfd,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
    ] {
        filter.extend([branch(0x15, syscall as u32, 0, 1), deny]);
    }
    // Only IPv4 stream sockets. Landlock checks the API destination port.
    filter.extend([
        branch(0x15, libc::SYS_socket as u32, 1, 0),
        allow,
        load(16),
        branch(0x15, libc::AF_INET as u32, 1, 0),
        deny,
        load(24),
        branch(0x54, 0xf, 0, 0),
        branch(0x15, libc::SOCK_STREAM as u32, 1, 0),
        deny,
        load(32),
        branch(0x15, 0, 2, 0),
        branch(0x15, libc::IPPROTO_TCP as u32, 1, 0),
        deny,
        allow,
    ]);
    let program = libc::sock_fprog {
        len: filter.len().try_into()?,
        filter: filter.as_mut_ptr(),
    };
    // SAFETY: the kernel copies the live array before returning. This
    // process is single-threaded and NO_NEW_PRIVS is already active.
    if unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) } != 0 {
        return Err(std::io::Error::last_os_error()).context("gateway socket filter");
    }
    ensure!(
        UnixStream::connect("/nonexistent").is_err_and(|e| e.raw_os_error() == Some(libc::EPERM)),
        "new UNIX socket allowed"
    );
    ensure!(
        std::net::UdpSocket::bind("127.0.0.1:0")
            .is_err_and(|e| e.raw_os_error() == Some(libc::EPERM)),
        "UDP socket allowed"
    );
    Ok(())
}

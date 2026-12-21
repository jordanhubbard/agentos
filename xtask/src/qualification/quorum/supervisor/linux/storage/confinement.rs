// Apply once in the single-threaded worker before launching helpers.
// This is a namespace filter, not a general syscall allowlist.
use super::*;

#[cfg(not(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_endian = "little",
    target_pointer_width = "64"
)))]
pub(super) fn install() -> Result<()> {
    bail!("unsupported worker syscall ABI")
}

#[cfg(all(
    any(target_arch = "x86_64", target_arch = "aarch64"),
    target_endian = "little",
    target_pointer_width = "64"
))]
pub(super) fn install() -> Result<()> {
    #[cfg(target_arch = "x86_64")]
    let arch = 0xc000003e;
    #[cfg(target_arch = "aarch64")]
    let arch = 0xc00000b7;
    let flags = libc::CLONE_NEWUSER
        | libc::CLONE_NEWNS
        | libc::CLONE_NEWIPC
        | libc::CLONE_NEWUTS
        | libc::CLONE_NEWNET
        | libc::CLONE_NEWPID
        | libc::CLONE_NEWCGROUP;
    let load = |k| libc::sock_filter {
        code: 0x20,
        jt: 0,
        jf: 0,
        k,
    }; // LD W ABS
    let branch = |code, k, jt, jf| libc::sock_filter { code, k, jt, jf };
    let ret = |k| libc::sock_filter {
        code: 6,
        jt: 0,
        jf: 0,
        k,
    };
    let deny = libc::SECCOMP_RET_ERRNO | libc::EPERM as u32;
    // seccomp_data begins with nr, arch, instruction_pointer and args.
    // Reject foreign syscall tables including x32. clone3's pointer
    // arguments cannot be checked by classic BPF. Return ENOSYS so
    // libc thread creation falls back to clone.
    let mut code = [
        load(4),
        branch(0x15, arch, 1, 0),
        ret(libc::SECCOMP_RET_KILL_PROCESS),
        load(0),
        branch(0x35, 0x40000000, 0, 1),
        ret(deny),
        branch(0x15, libc::SYS_unshare as u32, 0, 1),
        ret(deny),
        branch(0x15, libc::SYS_setns as u32, 0, 1),
        ret(deny),
        branch(0x15, libc::SYS_clone3 as u32, 0, 1),
        ret(libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32),
        branch(0x15, libc::SYS_clone as u32, 0, 3),
        load(16),
        branch(0x45, flags as u32, 0, 1),
        ret(deny),
        ret(libc::SECCOMP_RET_ALLOW),
    ];
    let program = libc::sock_fprog {
        len: code.len() as u16,
        filter: code.as_mut_ptr(),
    };
    // SAFETY: the verifier copies the bounded instruction array before
    // returning. No other threads can retain the earlier filter state.
    ensure!(
        fs::read_dir("/proc/self/task")?.count() == 1,
        "unexpected worker threads"
    );
    if unsafe { libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) } != 0 {
        return Err(std::io::Error::last_os_error()).context("install namespace filter");
    }
    let denied =
        |rc: i32| rc == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
    // SAFETY: SIGURG defaults to ignore. No namespace is requested.
    // Invalid fd and null clone3 arguments cannot switch or fork.
    unsafe {
        let observer = libc::getppid();
        ensure!(
            observer > 1 && denied(libc::kill(observer, libc::SIGURG)),
            "observer signal not denied"
        );
        ensure!(
            denied(libc::unshare(0)) && denied(libc::setns(-1, 0)),
            "namespace syscall not filtered"
        );
        ensure!(
            libc::syscall(libc::SYS_clone3, std::ptr::null::<u8>(), 0_usize) == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ENOSYS),
            "clone3 not filtered"
        );
    }
    Ok(())
}

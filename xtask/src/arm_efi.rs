// SPDX-License-Identifier: BSD-2-Clause
//! Linux QEMU AAVMF launches only. This is a backend compatibility
//! switch, not a sandbox. Keep the host and management VM unchanged.
use std::{io, os::unix::process::CommandExt, process::Command};

pub fn select_poll_backend(cmd: &mut Command) {
    // SAFETY: pre_exec runs in the fork child. The filter is stack-only,
    // prctl copies it synchronously, and the error path never allocates.
    unsafe {
        cmd.pre_exec(|| {
            let insn = |code, k, jf| libc::sock_filter { code, jt: 0, jf, k };
            let mut rules = [
                insn(0x20, 0, 0), // seccomp_data.nr
                insn(0x15, libc::SYS_io_uring_setup as u32, 1),
                insn(0x06, libc::SECCOMP_RET_ERRNO | libc::ENOSYS as u32, 0),
                insn(0x06, libc::SECCOMP_RET_ALLOW, 0),
            ];
            let program = libc::sock_fprog {
                len: rules.len() as u16,
                filter: rules.as_mut_ptr(),
            };
            if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0
                || libc::prctl(libc::PR_SET_SECCOMP, libc::SECCOMP_MODE_FILTER, &program) != 0
            {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

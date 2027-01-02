// SPDX-License-Identifier: BSD-2-Clause
//! Local Linux fail-stop policy for single-process children owned by
//! the same supervisor. The caller retains all Child handles and must
//! reap the target before reuse. Not a lease or a physical power fence.
use anyhow::{ensure, Context, Result};
use std::{
    io,
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    process::Child,
    thread::{self, JoinHandle},
    time::Instant,
};

fn pin(child: &mut Child) -> Result<OwnedFd> {
    ensure!(child.try_wait()?.is_none(), "child already exited");
    // SAFETY: no pointer arguments. The caller owns the unreaped child.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, child.id(), 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error().into());
    }
    // SAFETY: successful pidfd_open returns a fresh owned descriptor.
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    ensure!(child.try_wait()?.is_none(), "child exited during setup");
    Ok(fd)
}

fn exited(fds: &[&OwnedFd]) -> Result<usize> {
    let mut entries: Vec<_> = fds
        .iter()
        .map(|fd| libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        })
        .collect();
    loop {
        // SAFETY: entries is a live array and the caller holds all descriptors.
        if unsafe { libc::poll(entries.as_mut_ptr(), entries.len() as _, -1) } < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(err.into());
        }
        return entries
            .iter()
            .position(|p| p.revents & libc::POLLIN != 0)
            .context("unexpected pidfd event");
    }
}

/// Some(timestamp) means the target exited after a signal was sent.
/// None means it exited independently. Neither authorizes a new placement.
/// Dropping the handle does not cancel enforcement.
pub fn arm(manager: &mut Child, target: &mut Child) -> Result<JoinHandle<Result<Option<Instant>>>> {
    watch(manager, target, None)
}

/// Fence on exit of either the manager or its dedicated console bridge.
/// Pin all three before the caller starts the target. A single thread
/// owns the decision even if both control processes exit together.
pub fn arm_with_bridge(
    manager: &mut Child,
    target: &mut Child,
    bridge: &mut Child,
) -> Result<JoinHandle<Result<Option<Instant>>>> {
    ensure!(bridge.id() != manager.id() && bridge.id() != target.id());
    watch(manager, target, Some(pin(bridge)?))
}

fn watch(
    manager: &mut Child,
    target: &mut Child,
    bridge: Option<OwnedFd>,
) -> Result<JoinHandle<Result<Option<Instant>>>> {
    ensure!(manager.id() != target.id());
    let manager = pin(manager)?;
    let target = pin(target)?;
    Ok(thread::Builder::new()
        .name("manager-fence".into())
        .spawn(move || {
            // Target first, including simultaneous exits. No numeric PID fallback.
            let event = match &bridge {
                Some(fd) => exited(&[&target, &manager, fd]),
                None => exited(&[&target, &manager]),
            };
            if matches!(event, Ok(0)) {
                return Ok(None);
            }
            // A monitor failure also requests shutdown but can never report success.
            // SAFETY: the pidfd is held and siginfo is null for a normal signal.
            let rc = unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    target.as_raw_fd(),
                    libc::SIGKILL,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            };
            if rc < 0 {
                return Err(io::Error::last_os_error().into());
            }
            event?;
            exited(&[&target])?;
            Ok(Some(Instant::now()))
        })?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::Command;
    use std::time::Duration;

    struct Owned(Child);
    impl Drop for Owned {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn sleeper() -> Result<Owned> {
        Ok(Owned(Command::new("/usr/bin/sleep").arg("30").spawn()?))
    }

    fn finish(handle: JoinHandle<Result<Option<Instant>>>) -> Result<Option<Instant>> {
        let start = Instant::now();
        while !handle.is_finished() {
            ensure!(start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(2));
        }
        handle.join().unwrap()
    }

    #[test]
    fn stopped_target_and_unrelated_sibling() -> Result<()> {
        let mut sibling = sleeper()?;
        let mut manager = sleeper()?;
        let mut target = sleeper()?;
        let guard = arm(&mut manager.0, &mut target.0)?;
        let fd = pin(&mut target.0)?;
        // SAFETY: only our child's pidfd, no userspace signal payload.
        ensure!(
            unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    fd.as_raw_fd(),
                    libc::SIGSTOP,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            } == 0
        );
        let start = Instant::now();
        loop {
            let mut status = 0;
            // SAFETY: status is writable and this test owns the unreaped child.
            let rc = unsafe {
                libc::waitpid(
                    target.0.id() as _,
                    &mut status,
                    libc::WUNTRACED | libc::WNOHANG,
                )
            };
            if rc > 0 {
                ensure!(libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP);
                break;
            }
            ensure!(rc == 0 && start.elapsed() < Duration::from_secs(2));
            thread::sleep(Duration::from_millis(2));
        }
        ensure!(!guard.is_finished() && manager.0.try_wait()?.is_none());
        manager.0.kill()?;
        manager.0.wait()?;
        ensure!(finish(guard)?.is_some());
        ensure!(target.0.wait()?.signal() == Some(libc::SIGKILL));
        ensure!(sibling.0.try_wait()?.is_none());
        Ok(())
    }

    #[test]
    fn bridge_or_manager_exit_fences_only_the_target() -> Result<()> {
        for first in 0..3 {
            let mut manager = sleeper()?;
            let mut bridge = sleeper()?;
            let mut target = sleeper()?;
            let guard = arm_with_bridge(&mut manager.0, &mut target.0, &mut bridge.0)?;
            let victim = match first {
                0 => &mut manager.0,
                1 => &mut bridge.0,
                _ => &mut target.0,
            };
            victim.kill()?;
            victim.wait()?;
            ensure!(finish(guard)?.is_some() == (first != 2));
            ensure!(target.0.wait()?.signal() == Some(libc::SIGKILL));
            ensure!(manager.0.try_wait()?.is_some() == (first == 0));
            ensure!(bridge.0.try_wait()?.is_some() == (first == 1));
        }
        let mut manager = sleeper()?;
        let mut bridge = sleeper()?;
        let mut target = sleeper()?;
        bridge.0.kill()?;
        bridge.0.wait()?;
        ensure!(arm_with_bridge(&mut manager.0, &mut target.0, &mut bridge.0).is_err());
        ensure!(target.0.try_wait()?.is_none());
        Ok(())
    }

    #[test]
    fn target_first_and_stale_handles() -> Result<()> {
        let mut manager = sleeper()?;
        let mut target = sleeper()?;
        let guard = arm(&mut manager.0, &mut target.0)?;
        target.0.kill()?;
        target.0.wait()?;
        ensure!(finish(guard)?.is_none());
        ensure!(arm(&mut manager.0, &mut target.0).is_err());
        ensure!(arm(&mut target.0, &mut manager.0).is_err());
        ensure!(manager.0.try_wait()?.is_none());
        Ok(())
    }
}

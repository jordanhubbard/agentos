//! Wait only for our own fresh quorum or storage child. Readiness never authorizes
//! a transition. Reap the child, then let the caller check the reply.
use super::*;

pub(in super::super) fn finish(child: &mut Process, secs: u64) -> Result<&'static str> {
    #[cfg(target_os = "linux")]
    if let Some(fd) = open(child) {
        wait(child, fd, Duration::from_secs(secs))?;
        return Ok("pidfd");
    }
    fallback(child, secs)
}

fn fallback(child: &mut Process, secs: u64) -> Result<&'static str> {
    child.finish(secs)?;
    Ok("poll")
}

#[cfg(target_os = "linux")]
fn open(child: &Process) -> Option<std::os::fd::OwnedFd> {
    use std::os::fd::{FromRawFd, OwnedFd};
    // No other thread reaps this child. Even an immediate exit leaves
    // its PID reserved until we collect the status.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, child.0.id() as libc::pid_t, 0) };
    (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

#[cfg(target_os = "linux")]
fn wait(child: &mut Process, fd: std::os::fd::OwnedFd, limit: Duration) -> Result<()> {
    use std::os::fd::AsRawFd;
    let start = Instant::now();
    let mut p = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        let left = limit.saturating_sub(start.elapsed());
        ensure!(!left.is_zero(), "transaction deadline ({limit:?})");
        let ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
        match unsafe { libc::poll(&mut p, 1, ms) } {
            -1 => {
                let err = std::io::Error::last_os_error();
                if err.kind() != std::io::ErrorKind::Interrupted {
                    return Err(err.into());
                }
            }
            0 => continue,
            _ => {
                ensure!(p.revents & libc::POLLIN != 0, "bad transaction pidfd event");
                let status = child
                    .0
                    .try_wait()?
                    .context("transaction child still running")?;
                ensure!(status.success(), "transaction process failed: {status}");
                return Ok(());
            }
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn transaction_exit_requires_reaped_success() -> Result<()> {
    let spawn = |program: &str, args: &[&str]| -> Result<Process> {
        Ok(Process(
            Command::new(program).args(args).process_group(0).spawn()?,
        ))
    };
    for (program, ok) in [("true", true), ("false", false)] {
        let mut child = spawn(program, &[])?;
        let result = finish(&mut child, 2);
        assert_eq!(result.is_ok(), ok);
        if ok {
            assert_eq!(result?, "pidfd");
        }
        assert_eq!(child.0.try_wait()?.unwrap().success(), ok);
        let mut legacy = spawn(program, &[])?;
        assert_eq!(fallback(&mut legacy, 2).is_ok(), ok);
        assert_eq!(legacy.0.try_wait()?.unwrap().success(), ok);
    }
    let mut child = spawn("sleep", &["30"])?;
    let fd = open(&child).context("no pidfd")?;
    assert!(wait(&mut child, fd, Duration::from_millis(10))
        .unwrap_err()
        .to_string()
        .contains("deadline"));
    assert!(child.0.try_wait()?.is_none());
    child.0.kill()?;
    assert!(!child.0.wait()?.success());
    Ok(())
}

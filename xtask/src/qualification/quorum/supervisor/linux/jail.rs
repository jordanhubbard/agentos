//! Linux-only move workers. The quorum relay crosses a private network namespace.
use super::*;
use std::os::fd::FromRawFd;

pub(in super::super) fn command(
    run: &Run,
    cluster: &Cluster,
    tmp: &Path,
    credentials: &Path,
    volume: &Path,
    slot: &str,
) -> Result<Command> {
    let out = run.dir.join(slot);
    fs::create_dir(&out)?;
    let ctl = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join("etcdctl"))
        .find(|p| p.is_file())
        .context("missing etcdctl")?;
    let secret = cluster.private.path();
    for key in ["controller.key", "root.key"] {
        ensure!(secret.join(key).is_file(), "missing probe key");
    }
    let voter = cluster
        .members
        .iter()
        .find(|p| Path::new(&format!("/proc/{}", p.0.id())).exists())
        .context("no live voter")?;
    let mut cmd = Command::new("/usr/bin/bwrap");
    cmd.env_clear()
        .args([
            "--unshare-user",
            "--disable-userns",
            "--unshare-pid",
            "--unshare-ipc",
            "--unshare-uts",
            "--die-with-parent",
            "--cap-drop",
            "ALL",
            "--setenv",
            "PATH",
            "/tools:/usr/bin:/bin",
            "--setenv",
            "HOME",
            "/tmp",
            "--setenv",
            "TMPDIR",
        ])
        .arg(tmp)
        .args(["--setenv", "AOS_DENY_DIR"])
        .arg(secret)
        .args([
            "--setenv",
            "AOS_DENY_PIDS",
            &format!("{} {}", std::process::id(), voter.0.id()),
        ])
        .args([
            "--dev",
            "/dev",
            "--proc",
            "/proc",
            "--tmpfs",
            "/tmp",
            "--symlink",
            "usr/bin",
            "/bin",
            "--symlink",
            "usr/lib",
            "/lib",
            "--symlink",
            "usr/lib64",
            "/lib64",
        ]);
    for path in [
        "/usr/bin",
        "/usr/lib",
        "/usr/lib64",
        "/usr/share",
        "/etc/ld.so.cache",
    ] {
        cmd.args(["--ro-bind", path, path]);
    }
    cmd.arg("--ro-bind")
        .arg(ctl.canonicalize()?)
        .arg("/tools/etcdctl")
        .arg("--ro-bind")
        .arg(std::env::current_exe()?)
        .arg("/xtask")
        .arg("--ro-bind")
        .arg(run.root.join("guest-profiles"))
        .arg("/repo/guest-profiles")
        .arg("--ro-bind")
        .arg(credentials)
        .arg("/client")
        .arg("--bind")
        .arg(tmp)
        .arg(tmp)
        .arg("--bind")
        .arg(out)
        .arg(format!("/repo/_build/evidence/run/{slot}"))
        .arg("--bind")
        .arg(volume)
        .arg("/volume");
    // Pin every existing entry as a read-only mount, including .incoming.
    for entry in fs::read_dir(volume)? {
        let entry = entry?;
        ensure!(!entry.file_type()?.is_symlink(), "indirect mount");
        cmd.arg("--ro-bind")
            .arg(entry.path())
            .arg(Path::new("/volume").join(entry.file_name()));
    }
    if std::env::var_os("AOS_MOVE_SCRATCH_FAULT").is_some() {
        cmd.args(["--setenv", "AOS_MOVE_SCRATCH_FAULT", "1"]);
    }
    Ok(cmd)
}

pub(in super::super::super::super) fn probe(run: &Run) -> Result<()> {
    let secret = PathBuf::from(std::env::var("AOS_DENY_DIR")?);
    for key in ["root.key", "controller.key"] {
        ensure!(
            File::open(secret.join(key)).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "visible privileged key"
        );
    }
    for pid in std::env::var("AOS_DENY_PIDS")?.split_whitespace() {
        let pid = pid.parse::<i32>()?;
        ensure!(
            pid > 2
                && !Path::new(&format!("/proc/{pid}")).try_exists()?
                && unsafe { libc::kill(pid, 0) } == -1
                && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH),
            "visible host PID"
        );
    }
    let mut blocked = 0;
    for entry in fs::read_dir("/volume")? {
        let path = entry?.path();
        let path = if path.is_dir() {
            if !path
                .file_name()
                .unwrap()
                .as_encoded_bytes()
                .starts_with(b"gen-")
            {
                continue;
            }
            path.join("disk.raw")
        } else {
            path
        };
        File::open(&path)?;
        ensure!(
            File::options()
                .write(true)
                .open(&path)
                .is_err_and(|e| e.raw_os_error() == Some(libc::EROFS)),
            "writable predecessor"
        );
        blocked += 1;
    }
    ensure!(
        blocked >= 2
            && fs::read_to_string("/proc/self/status")?.contains("CapEff:\t0000000000000000"),
        "missing confinement"
    );
    run.event(json!({"sandbox":{"readonly":blocked,"hidden_keys":2,"hidden_processes":2,"pid":std::process::id()}}))
}

pub(in super::super::super::super) struct Handle {
    pub(super) pid: u32,
    fd: File,
}
impl Handle {
    pub(super) fn open(pid: u32) -> Result<Self> {
        let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(Self {
            pid,
            fd: unsafe { File::from_raw_fd(fd as i32) },
        })
    }
    pub(in super::super::super::super) fn kill(&self) -> Result<()> {
        self.signal(libc::SIGKILL)?;
        self.exited()
    }
    pub(super) fn signal(&self, signal: i32) -> Result<()> {
        ensure!(
            unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    self.fd.as_raw_fd(),
                    signal,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            } == 0,
            "process signal failed"
        );
        Ok(())
    }
    pub(super) fn exited(&self) -> Result<()> {
        let mut p = libc::pollfd {
            fd: self.fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        ensure!(
            unsafe { libc::poll(&mut p, 1, 10000) } == 1 && p.revents & libc::POLLIN != 0,
            "process {} survived",
            self.pid
        );
        Ok(())
    }
}

// Bubblewrap may deliver the payload status before its namespace init
// exits. Collect that one adopted process in this launch's private group.
// Leave unrelated children (including voters) to their own owners.
pub(in super::super::super::super) fn finish(
    process: &mut Process,
    secs: u64,
    killed: bool,
) -> Result<()> {
    let status = collect(process, secs)?;
    if killed {
        ensure!(
            status.code() == Some(128 + libc::SIGKILL),
            "missing sandbox SIGKILL: {status}"
        );
    } else {
        ensure!(status.success(), "sandbox failed: {status}");
    }
    Ok(())
}

pub(in super::super) fn collect(
    process: &mut Process,
    secs: u64,
) -> Result<std::process::ExitStatus> {
    // finish treats nonzero statuses as errors. The caller must validate
    // the actual exit status separately from process-group cleanup.
    let _ = process.finish(secs);
    let status = process.0.try_wait()?.context("sandbox timeout")?;
    let group = -(process.0.id() as i32);
    let start = Instant::now();
    let mut collected = false;
    loop {
        let pid = unsafe { libc::waitpid(group, std::ptr::null_mut(), libc::WNOHANG) };
        if pid < 0 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::ECHILD) {
                break;
            }
            return Err(error.into());
        }
        if pid > 0 {
            ensure!(!collected, "extra sandbox descendant");
            collected = true;
        } else {
            ensure!(
                start.elapsed() < Duration::from_secs(5),
                "sandbox init still alive"
            );
            sleep(Duration::from_millis(10));
        }
    }
    Ok(status)
}

// Bubblewrap waits outside the namespace. Its PID 1 reaps the worker.
pub(in super::super::super::super) fn stopped(process: &mut Process) -> Result<Handle> {
    let start = Instant::now();
    let me = fs::metadata(std::env::current_exe()?)?;
    loop {
        ensure!(
            process.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(130),
            "sandbox exited or timed out before barrier"
        );
        if let [init] = children(process.0.id())?.as_slice() {
            if let [worker] = children(*init as u32)?.as_slice() {
                let path = PathBuf::from(format!("/proc/{worker}"));
                if fs::read_to_string(path.join("status"))?.contains("State:\tT") {
                    let handle = Handle::open(*worker as u32)?;
                    let exe = fs::metadata(path.join("exe"))?;
                    ensure!(
                        (me.dev(), me.ino()) == (exe.dev(), exe.ino())
                            && children(*init as u32)? == [*worker],
                        "wrong stopped process"
                    );
                    return Ok(handle);
                }
            }
        }
        sleep(Duration::from_millis(25));
    }
}

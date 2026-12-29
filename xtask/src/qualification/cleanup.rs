//! Independent Linux guardian for local, disposable qualification processes.
//! It never connects to the store or decides that a workload may restart.
use super::*;
use clap::ValueEnum;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;
use std::process::ExitStatus;
mod exercise;
pub(super) use exercise::test;

// Linux resolves this in the forked child before exec. A concurrent rebuild
// can unlink the pathname returned by current_exe or install a different
// runner there. Keep the original executable for the whole recovery chain.
pub(super) const RUNNING_EXE: &str = "/proc/self/exe";

// Retain kernel process identities across the injected death, not just
// numerical PIDs that might be reused before the final checks.
pub(super) fn pin(pid: i32) -> Result<OwnedFd> {
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32 };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub(super) fn children(pid: i32) -> Result<Vec<i32>> {
    let path = format!("/proc/{pid}/task/{pid}/children");
    fs::read_to_string(path)?
        .split_whitespace()
        .map(|s| Ok(s.parse()?))
        .collect()
}

pub(super) fn protected(suite: Suite) -> bool {
    let name = suite_name(suite);
    name.starts_with("checkpoint")
        || name.starts_with("cluster")
        || matches!(
            suite,
            Suite::ArmAuthority
                | Suite::NixosDisk
                | Suite::NixosRoot
                | Suite::NixosEfi
                | Suite::NixosEfiSession
                | Suite::NixosSession
                | Suite::RockyDisk
                | Suite::RockyRoot
                | Suite::RockyEfi
                | Suite::RockyEfiSession
                | Suite::RockySession
                | Suite::ArmReconcile
                | Suite::ArmFence
                | Suite::Handoff
                | Suite::Rehearse
                | Suite::Provision
                | Suite::BootKit
                | Suite::Interrupted
                | Suite::Recovery
                | Suite::Partition
                | Suite::Storage
                | Suite::NotificationFailover
        )
}

pub(super) fn child(run: &Run, suite: Suite, mode: &str) -> Result<Command> {
    let mut cmd = Command::new(RUNNING_EXE);
    cmd.arg(mode)
        .arg(suite.to_possible_value().context("suite name")?.get_name())
        .env("AOS_LAB_PARENT", std::process::id().to_string())
        .stdin(File::open(&run.dir)?);
    Ok(cmd)
}

pub(super) fn launch(run: &Run, suite: Suite) -> Result<()> {
    // This command has no other children. Retain an independent kernel
    // reference to the directory until the guardian has exited.
    subreaper()?;
    let tmp = private_dir().prefix("aos-").tempdir()?;
    let handle = File::open(tmp.path())?;
    // Don't join the caller's timeout or terminal process group.
    let mut guard = child(run, suite, "qualification-guard")?
        .env("AOS_SCRATCH_FD", handle.as_raw_fd().to_string())
        .env("AOS_SCRATCH_PATH", tmp.path().canonicalize()?)
        .process_group(0)
        .spawn()?;
    let scratch = tmp.keep();
    let status = guard.wait()?;
    if status.code().is_none() {
        let reaped = drain()?;
        if handle.metadata()?.nlink() != 0 {
            remove_owned(&scratch, &handle)?;
        }
        let cleanup = json!({"owner_lost":false,"guardian_lost":true,
            "guardian_status":status.to_string(),"reaped":reaped,
            "children_remaining":0,"scratch_removed":true});
        publish(run, "cleanup.json", &cleanup)?;
        publish(
            run,
            "result.json",
            &json!({"schema":1,"suite":suite_name(suite),
            "passed":false,"error":"guardian terminated by signal","cleanup":cleanup}),
        )?;
    }
    ensure!(status.success(), "qualification guardian exited {status}");
    Ok(())
}

fn inherited(suite: Suite) -> Result<(Run, i32)> {
    let parent: i32 = std::env::var("AOS_LAB_PARENT")?.parse()?;
    ensure!(
        protected(suite) && parent > 1 && unsafe { libc::getppid() } == parent,
        "lost lab parent"
    );
    let root = qualification_root(suite)?;
    let dir = fs::canonicalize("/proc/self/fd/0")?;
    let evidence = root.join("_build/evidence").canonicalize()?;
    ensure!(
        dir.parent() == Some(evidence.as_path())
            && dir.is_dir()
            && !dir.join("result.json").try_exists()?
            && !dir.join("scenario.json").try_exists()?
            && dir
                .file_name()
                .and_then(|v| v.to_str())
                .is_some_and(|n| n.starts_with(&format!("{}-", suite_name(suite)))),
        "invalid evidence directory"
    );
    Ok((
        Run {
            dir,
            root,
            start: Instant::now(),
        },
        parent,
    ))
}

pub fn inner(args: Args) -> Result<()> {
    let (run, _) = inherited(args.suite)?;
    scenario(run, args.suite, "scenario.json")
}

// Nested under the normal guardian. Only the dedicated scenario process
// can reap the supervisor's descendants. Never signal a PID from a file.
pub(super) fn guest_crash(run: &Run, stage: &str, boot: Option<&Path>) -> Result<(u32, Vec<i32>)> {
    use std::os::unix::process::ExitStatusExt;
    subreaper()?;
    let mut cmd = child(run, Suite::ClusterGuestIo, "qualification-inner")?;
    cmd.env_remove("AOS_CLUSTER_GUEST_LOSS")
        .env_remove("AOS_OBSERVER_BOOT")
        .env("AOS_GUEST_CUT", stage);
    if let Some(path) = boot {
        cmd.env("AOS_OBSERVER_BOOT", path);
    }
    let mut worker = cmd.spawn()?;
    let status = worker.wait()?;
    let reaped = drain()?;
    run.event(json!({"supervisor":worker.id(),"exit":status.to_string(),"reaped":reaped}))?;
    ensure!(
        status.signal() == Some(libc::SIGKILL) && !run.dir.join("scenario.json").try_exists()?,
        "supervisor did not die at the selected cut"
    );
    Ok((worker.id(), reaped))
}

fn publish(run: &Run, name: &str, value: &Value) -> Result<()> {
    let tmp = run
        .dir
        .join(format!(".{name}.{}.pending", std::process::id()));
    let mut file = File::create_new(&tmp)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    file.sync_all()?;
    fs::rename(tmp, run.dir.join(name))?;
    Ok(())
}

// Called by a single-threaded subreaper after waiting for its direct
// child. No other thread waits on its children. A child that exits
// between the WNOHANG check and kill remains an unreaped zombie, so its
// PID cannot be recycled in that interval. Never signal a process group.
pub(super) fn drain() -> Result<Vec<i32>> {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut reaped = Vec::new();
    loop {
        let pid = unsafe { libc::waitpid(-1, std::ptr::null_mut(), libc::WNOHANG) };
        if pid < 0 {
            let e = std::io::Error::last_os_error();
            match e.raw_os_error() {
                Some(libc::ECHILD) => return Ok(reaped),
                Some(libc::EINTR) => continue,
                _ => return Err(e.into()),
            }
        }
        ensure!(
            Instant::now() < deadline,
            "descendants still present, retaining scratch"
        );
        if pid > 0 {
            reaped.push(pid);
            continue;
        }
        for word in fs::read_to_string("/proc/thread-self/children")?.split_whitespace() {
            let id: i32 = word.parse()?;
            ensure!(id > 1, "invalid descendant PID");
            let got = unsafe { libc::waitpid(id, std::ptr::null_mut(), libc::WNOHANG) };
            if got == id {
                reaped.push(id);
            }
            if got == 0 {
                unsafe {
                    libc::kill(id, libc::SIGKILL);
                }
            }
        }
        sleep(Duration::from_millis(10));
    }
}

fn check_owned(path: &Path, handle: &File) -> Result<()> {
    let expected = handle.metadata()?;
    let found = path.symlink_metadata()?;
    ensure!(
        found.is_dir() && found.dev() == expected.dev() && found.ino() == expected.ino(),
        "scratch identity changed"
    );
    Ok(())
}

fn remove_owned(path: &Path, handle: &File) -> Result<()> {
    check_owned(path, handle)?;
    match fs::remove_dir_all(path) {
        Ok(()) => return Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => (),
        Err(e) => return Err(e.into()),
    }
    // Nix store trees have immutable-by-mode directories. After reaping,
    // restore owner access only on directories below the pinned scratch FD.
    check_owned(path, handle)?;
    writable_dirs(handle)?;
    check_owned(path, handle)?;
    fs::remove_dir_all(path)?;
    Ok(())
}

fn writable_dirs(dir: &File) -> Result<()> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    if dir.metadata()?.mode() & 0o700 != 0o700 {
        dir.set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    for child in fs::read_dir(format!("/proc/self/fd/{}", dir.as_raw_fd()))? {
        let child = child?;
        if child.file_type()?.is_dir() {
            let sub = File::options()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(child.path())?;
            writable_dirs(&sub)?;
        }
    }
    Ok(())
}

fn watch(
    owner: i32,
    worker: &mut Child,
    mut witness: Option<(&Run, &mut Option<quorum::persist::Witness>)>,
) -> Result<(ExitStatus, bool)> {
    loop {
        if unsafe { libc::getppid() } != owner {
            let _ = worker.kill();
            return Ok((worker.wait()?, true));
        }
        if let Some(status) = worker.try_wait()? {
            return Ok((status, false));
        }
        if let Some((run, slot)) = witness.as_mut() {
            let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
            let rc = unsafe {
                libc::waitid(
                    libc::P_PID,
                    worker.id(),
                    &mut info,
                    libc::WSTOPPED | libc::WNOHANG,
                )
            };
            if rc < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            if unsafe { info.si_pid() } == worker.id() as i32 {
                ensure!(
                    info.si_code == libc::CLD_STOPPED
                        && unsafe { info.si_status() } == libc::SIGSTOP,
                    "unexpected stop"
                );
                if std::env::var("AOS_MOVE_LOSS").as_deref() == Ok("unguarded") {
                    unsafe {
                        libc::raise(libc::SIGKILL);
                    }
                    bail!("guardian survived");
                }
                let result = quorum::persist::observe_stop(run, worker.id());
                worker.kill()?;
                if let Ok(stage) = result {
                    **slot = Some(stage);
                } else if let Err(e) = result {
                    publish(run, "witness-denied.json", &json!({"denied":e.to_string()}))?;
                }
                return Ok((worker.wait()?, false));
            }
        }
        sleep(Duration::from_millis(25));
    }
}

pub(super) fn subreaper() -> Result<()> {
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "subreaper unavailable"
    );
    Ok(())
}

pub fn guard(args: Args) -> Result<()> {
    let (run, owner) = inherited(args.suite)?;
    subreaper()?;
    let fd: u32 = std::env::var("AOS_SCRATCH_FD")?.parse()?;
    let handle = File::open(format!("/proc/{owner}/fd/{fd}"))?;
    let scratch =
        PathBuf::from(std::env::var_os("AOS_SCRATCH_PATH").context("missing launcher path")?);
    check_owned(&scratch, &handle)?;
    ensure!(
        unsafe { libc::getppid() } == owner
            && scratch.parent() == Some(std::env::temp_dir().canonicalize()?.as_path())
            && scratch
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("aos-"))
            && handle.metadata()?.mode() & 0o777 == 0o700
            && fs::read_dir(&scratch)?.next().is_none(),
        "invalid launcher scratch"
    );
    let mut cmd = child(&run, args.suite, "qualification-inner")?;
    cmd.env_remove("AOS_GUEST_CUT")
        .env_remove("AOS_FENCE_CHILD")
        .env_remove("AOS_OBSERVER_BOOT")
        .env_remove("AOS_SCRATCH_FD")
        .env_remove("AOS_SCRATCH_PATH")
        .env("TMPDIR", &scratch);
    let guardian = std::process::id();
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() != guardian as i32
            {
                return Err(std::io::Error::from(std::io::ErrorKind::Interrupted));
            }
            Ok(())
        });
    }
    let mut worker = cmd.spawn()?;
    let ready = publish(
        &run,
        "guardian.json",
        &json!({"owner":owner,"guardian":guardian,"worker":worker.id(),"scratch":scratch}),
    );
    if ready.is_err() {
        let _ = worker.kill();
    }
    let mut observed = None;
    let observe = matches!(args.suite, Suite::CheckpointVolumeMove)
        && std::env::var("AOS_VOTER_MODE").as_deref() == Ok("open")
        && matches!(
            std::env::var("AOS_MOVE_LOSS").as_deref(),
            Ok("witness" | "orphan" | "unguarded" | "late")
        );
    let watched = watch(owner, &mut worker, observe.then_some((&run, &mut observed)));
    if watched.is_err() {
        let _ = worker.kill();
        let _ = worker.wait();
    }
    let reaped = drain()?;
    remove_owned(&scratch, &handle)?;
    let (status, lost) = watched?;
    let cleanup = json!({"owner_lost":lost,"worker_status":status.to_string(),"reaped":reaped,
        "children_remaining":0,"scratch_removed":true});
    publish(&run, "cleanup.json", &cleanup)?;
    ready?;
    let mut report=fs::read(run.dir.join("scenario.json")).ok().and_then(|b|serde_json::from_slice::<Value>(&b).ok())
        .unwrap_or_else(||json!({"schema":1,"suite":suite_name(args.suite),"passed":false,"error":"scenario terminated without receipt"}));
    if lost || !status.success() || !reaped.is_empty() {
        report["passed"] = json!(false);
        if report["error"].is_null() {
            report["error"] = json!("owner lost, abnormal exit or orphaned child");
        }
    }
    use std::os::unix::process::ExitStatusExt;
    if !lost
        && unsafe { libc::getppid() } == owner
        && status.signal() == Some(libc::SIGKILL)
        && !run.dir.join("scenario.json").try_exists()?
    {
        if let Some(stage) = observed {
            report["witness"] = quorum::persist::witness(&run, worker.id(), stage, &reaped)?;
        }
    }
    report["cleanup"] = cleanup;
    publish(&run, "result.json", &report)?;
    if !lost {
        println!("{report}");
    }
    ensure!(
        report["passed"] == true,
        "qualification failed, see {}",
        run.dir.display()
    );
    Ok(())
}

#[test]
fn cleanup_rejects_replacement_and_preserves_symlink_target() -> Result<()> {
    let base = private_dir().tempdir()?;
    let path = base.path().join("scratch");
    let moved = base.path().join("moved");
    let sibling = base.path().join("sibling");
    fs::create_dir(&path)?;
    let handle = File::open(&path)?;
    fs::write(&sibling, b"unrelated")?;
    std::os::unix::fs::symlink(&sibling, path.join("link"))?;
    fs::rename(&path, &moved)?;
    fs::create_dir(&path)?;
    assert!(remove_owned(&path, &handle).is_err());
    fs::remove_dir(&path)?;
    std::os::unix::fs::symlink(&moved, &path)?;
    assert!(remove_owned(&path, &handle).is_err());
    fs::remove_file(&path)?;
    fs::rename(&moved, &path)?;
    use std::os::unix::fs::PermissionsExt;
    let store = path.join("store");
    fs::create_dir(&store)?;
    fs::hard_link(&sibling, store.join("file"))?;
    let mode = sibling.metadata()?.mode();
    std::os::unix::fs::symlink(base.path(), store.join("outside"))?;
    fs::set_permissions(store, fs::Permissions::from_mode(0o555))?;
    remove_owned(&path, &handle)?;
    assert_eq!(sibling.metadata()?.mode(), mode);
    assert_eq!(fs::read(sibling)?, b"unrelated");
    assert!(!path.try_exists()?);
    Ok(())
}

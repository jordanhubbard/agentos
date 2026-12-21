use super::*;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileTypeExt;

// Retain kernel process identities across the injected death, not just
// numerical PIDs that might be reused before the final checks.
fn pin(pid: i32) -> Result<OwnedFd> {
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32 };
    if fd < 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn dead(fd: &OwnedFd) -> Result<bool> {
    let mut p = libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    ensure!(
        unsafe { libc::poll(&mut p, 1, 0) } >= 0,
        "pidfd poll failed"
    );
    Ok(p.revents & libc::POLLIN != 0)
}

fn children(pid: i32) -> Result<Vec<i32>> {
    let path = format!("/proc/{pid}/task/{pid}/children");
    fs::read_to_string(path)?
        .split_whitespace()
        .map(|s| Ok(s.parse()?))
        .collect()
}

fn events(dir: &Path) -> Result<Vec<Value>> {
    let bytes = fs::read(dir.join("events.jsonl"))?;
    bytes
        .split_inclusive(|b| *b == b'\n')
        .filter(|s| s.ends_with(b"\n"))
        .map(|line| Ok(serde_json::from_slice::<Value>(line)?["event"].clone()))
        .collect()
}

fn phase(run: &Run, base: &Path, case: &str) -> Result<Value> {
    let arm = case == "arm";
    let live = arm || matches!(case, "booted" | "guardian");
    let suite = if arm {
        "arm-authority"
    } else if live {
        "cluster"
    } else {
        "cluster-roles"
    };
    let mut owner = run.launch(
        Command::new(std::env::current_exe()?)
            .args(["qualify", suite])
            .env("TMPDIR", base),
        case,
    )?;
    let start = Instant::now();
    let dir = loop {
        ensure!(
            owner.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(10),
            "no lab started"
        );
        let log = fs::read_to_string(run.dir.join(format!("{case}.log")))?;
        if let Some(name) = log
            .lines()
            .find_map(|s| s.strip_prefix("Qualification evidence: "))
        {
            let dir = PathBuf::from(name);
            if dir.join("guardian.json").exists() && dir.join("events.jsonl").exists() {
                break dir;
            }
        }
        sleep(Duration::from_millis(5));
    };
    let meta: Value = serde_json::from_reader(File::open(dir.join("guardian.json"))?)?;
    let worker = i32::try_from(meta["worker"].as_u64().context("missing worker")?)?;
    let guardian = i32::try_from(meta["guardian"].as_u64().context("missing guardian")?)?;
    let scratch = PathBuf::from(meta["scratch"].as_str().context("missing scratch")?);
    ensure!(
        scratch.parent() == Some(base) && meta["owner"] == owner.0.id(),
        "unexpected owner"
    );
    let worker_fd = pin(worker)?;
    let guardian_fd = pin(guardian)?;
    ensure!(
        children(owner.0.id() as i32)?.contains(&guardian) && children(guardian)?.contains(&worker),
        "foreign worker"
    );
    let serial = if arm {
        "healthy/port-quorum-control.serial"
    } else {
        "source.serial"
    };
    let mut pins = vec![];
    let mut arm_children = Vec::new();
    let mut names = vec![];
    let (key, socket) = loop {
        ensure!(
            owner.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(360),
            "missed {case} injection"
        );
        let e = events(&dir)?;
        let ready = match case {
            "arm" => {
                let evidence = dir.join("healthy");
                evidence.join("events.jsonl").exists()
                    && events(&evidence)?.iter().any(|v| {
                        v["operator"] == "port-quorum-control"
                            && v["header"][3] == 1
                            && v["counters"][0].as_u64().unwrap_or(0) > 0
                    })
            }
            "early" => e.iter().any(|v| v["passed"] == "controller"),
            "worker" => e.iter().any(|v| v["transport"] == "peer"),
            _ => {
                e.iter().any(|v| v["leader_reaped"].is_number())
                    && e.iter()
                        .any(|v| v["login"].is_string() && v["owner"] == "source")
            }
        };
        if ready {
            let paths = fs::read_dir(&scratch)?
                .map(|p| Ok(p?.path()))
                .collect::<Result<Vec<_>>>()?;
            let key = paths
                .iter()
                .map(|p| p.join("controller.key"))
                .find(|f| f.is_file())
                .context("no key at injection")?;
            let socket = paths
                .iter()
                .map(|p| p.join(if arm { "uart" } else { "source.qmp" }))
                .find(|f| {
                    f.symlink_metadata()
                        .is_ok_and(|m| m.file_type().is_socket())
                });
            if live {
                ensure!(
                    socket.is_some() && dir.join(serial).metadata()?.len() > 0,
                    "no live guest evidence"
                );
            }
            for pid in children(worker)? {
                let Ok(fd) = pin(pid) else { continue };
                let Ok(comm) = fs::read_to_string(format!("/proc/{pid}/comm")) else {
                    continue;
                };
                if matches!(comm.trim(), "etcd" | "qemu-system-aar" | "qemu-system-x86")
                    && !dead(&fd)?
                {
                    if arm {
                        arm_children.push(pid);
                    }
                    names.push(comm.trim().to_owned());
                    pins.push(fd);
                }
            }
            let voters = names.iter().filter(|s| s.as_str() == "etcd").count();
            ensure!(
                voters
                    == match case {
                        "early" => 0,
                        "worker" | "arm" => 3,
                        _ => 2,
                    },
                "wrong voter count: {names:?}"
            );
            ensure!(
                !live || names.iter().any(|s| s == "qemu-system-aar"),
                "missing pinned guest"
            );
            break (key, socket);
        }
        sleep(Duration::from_millis(if live { 25 } else { 5 }));
    };
    let injected = Instant::now();
    if matches!(case, "arm" | "worker" | "guardian") {
        let victim = if arm || case == "worker" {
            &worker_fd
        } else {
            &guardian_fd
        };
        ensure!(
            unsafe {
                libc::syscall(
                    libc::SYS_pidfd_send_signal,
                    victim.as_raw_fd(),
                    libc::SIGKILL,
                    std::ptr::null::<libc::siginfo_t>(),
                    0,
                )
            } == 0,
            "pidfd kill failed"
        );
    } else if live {
        let group = owner.0.id() as i32;
        ensure!(
            group > 1
                && unsafe { libc::getpgid(group) } == group
                && unsafe { libc::getpgid(guardian) } == guardian,
            "unexpected group"
        );
        ensure!(
            unsafe { libc::kill(-group, libc::SIGKILL) } == 0,
            "launcher group kill failed"
        );
    } else {
        owner.0.kill()?;
    }
    loop {
        ensure!(
            injected.elapsed() < Duration::from_secs(25),
            "cleanup deadline"
        );
        if dir.join("result.json").exists() && owner.0.try_wait()?.is_some() {
            break;
        }
        sleep(Duration::from_millis(20));
    }
    let report: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let proof = &report["cleanup"];
    ensure!(
        !owner.0.wait()?.success()
            && report["passed"] == false
            && proof["owner_lost"] == matches!(case, "early" | "booted")
            && (case != "guardian" || (proof["guardian_lost"] == true && dead(&guardian_fd)?))
            && proof["children_remaining"] == 0
            && proof["scratch_removed"] == true
            && dead(&worker_fd)?,
        "bad cleanup proof"
    );
    if arm {
        let mut reaped: Vec<i32> = serde_json::from_value(proof["reaped"].clone())?;
        reaped.sort_unstable();
        arm_children.sort_unstable();
        let log = fs::read_to_string(dir.join(serial))?;
        ensure!(
            arm_children.len() == 4
                && reaped == arm_children
                && log.contains("AOS node resumed=1")
                && !log.contains("eviction complete")
                && !log.contains("resumed=2"),
            "missed active Arm cut"
        );
    }
    for fd in &pins {
        ensure!(dead(fd)?, "live child after cleanup");
    }
    ensure!(
        !scratch.try_exists()?
            && !key.try_exists()?
            && !socket.map(|s| s.try_exists()).transpose()?.unwrap_or(false),
        "scratch survived"
    );
    let e = events(&dir)?;
    ensure!(
        !e.is_empty() && !e.iter().any(|v| v["released"] == true),
        "unexpected release"
    );
    if case == "early" {
        ensure!(!e.iter().any(|v| v["launch"] == "n0"), "early cut missed");
    }
    if live {
        ensure!(dir.join(serial).metadata()?.len() > 0, "lost serial");
    }
    Ok(
        json!({"case":case,"run":dir.file_name().and_then(|s| s.to_str()).context("invalid evidence id")?,"pinned":names,"cleanup":proof,"elapsed_ms":injected.elapsed().as_millis()}),
    )
}

pub(in super::super) fn test(run: &Run, arm: bool) -> Result<Value> {
    let base = private_dir().tempdir()?.keep();
    let sibling = base.join("unrelated");
    fs::write(&sibling, b"still here")?;
    let mut sentinel = run.launch(Command::new("sleep").arg("600"), "sentinel")?;
    let mut trials = Vec::new();
    let cases: &[&str] = if arm {
        &["arm"]
    } else {
        &["early", "worker", "booted", "guardian"]
    };
    for &case in cases {
        let result = phase(run, &base, case)?;
        ensure!(
            sentinel.0.try_wait()?.is_none() && fs::read(&sibling)? == b"still here",
            "unrelated state affected"
        );
        run.event(result.clone())?;
        trials.push(result);
    }
    fs::remove_file(sibling)?;
    fs::remove_dir(&base)?;
    Ok(json!({"trials":trials,"sentinel_survived":true}))
}

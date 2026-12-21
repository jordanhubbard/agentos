// Keep the guardian's private quorum tree outside the filesystem access
// granted to worker builds and their descendants. Linux Landlock ABI 3.
use super::*;
use std::os::fd::FromRawFd;

#[repr(C, packed)]
struct Beneath {
    rights: u64,
    parent: i32,
}
const ALL: u64 = (1 << 15) - 1;
const READ: u64 = 1 | 4 | 8;

fn allow(rules: &File, path: &Path, rights: u64, secret: &Path) -> Result<()> {
    let path = path.canonicalize()?;
    ensure!(
        !secret.starts_with(&path) && !path.starts_with(secret),
        "overlapping credential roots"
    );
    let dir = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | libc::O_DIRECTORY)
        .open(&path)?;
    let rule = Beneath {
        rights,
        parent: dir.as_raw_fd(),
    };
    // SAFETY: PATH_BENEATH uses a packed u64 and signed descriptor. Both
    // descriptors and the attribute remain live throughout the call.
    if unsafe {
        libc::syscall(
            libc::SYS_landlock_add_rule,
            rules.as_raw_fd(),
            1_u32,
            &rule,
            0_u32,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error()).context("landlock path");
    }
    Ok(())
}

pub(in super::super::super) fn restrict(req: &Request, secret: &Path) -> Result<()> {
    ensure!(
        req.phase == Phase::Storage && secret.canonicalize()? == secret,
        "bad secret root"
    );
    let protected = secret.join("root.key");
    ensure!(protected.is_file(), "missing private root");
    for entry in fs::read_dir("/proc/self/fd")? {
        let path = entry?.path();
        if let Ok(target) = fs::read_link(path) {
            ensure!(!target.starts_with(secret), "inherited quorum file");
        }
    }
    // SAFETY: the initial ruleset ABI is a single u64 bitmap. No
    // descriptor is borrowed by the kernel beyond this syscall.
    let fd = unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, &ALL, 8_usize, 0_u32) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("Landlock ABI 3 required");
    }
    // SAFETY: syscall produced a new owned descriptor.
    let rules = unsafe { File::from_raw_fd(fd as i32) };
    for name in [
        "/usr",
        "/etc",
        "/proc",
        "/sys",
        "/opt",
        "/run",
        "/home",
        "/mnt",
        "/var/lib",
        "/var/cache",
    ] {
        let path = Path::new(name);
        if path.is_dir() {
            allow(&rules, path, READ, secret)?;
        }
    }
    for name in ["/dev", "/tmp", "/var/tmp"] {
        let path = Path::new(name);
        if !secret.starts_with(path) {
            allow(&rules, path, ALL, secret)?;
        }
    }
    allow(&rules, &req.root()?, ALL, secret)?;
    allow(&rules, &std::env::temp_dir(), ALL, secret)?;
    allow(&rules, &req.credentials, READ, secret)?;
    if let Some(job) = &req.custody {
        allow(&rules, &job.sealed, READ, secret)?;
    }
    // SAFETY: apply only to this worker before any workload launch.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0_u32) } != 0
    {
        return Err(std::io::Error::last_os_error()).context("restrict storage worker");
    }
    for name in [
        "root.key",
        "controller.key",
        "api-0.key",
        "fp-initial.key",
        "fp-custodian.key",
    ] {
        for path in [
            secret.join(name),
            PathBuf::from("/proc/self/root")
                .join(secret.strip_prefix("/")?)
                .join(name),
        ] {
            ensure!(
                File::open(path).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
                "private key reachable"
            );
        }
    }
    let deny = client(&req.endpoint, &req.credentials, "controller")
        .args(["put", "slots/4", "worker-escape"])
        .output()?;
    ensure!(
        !deny.status.success()
            && deny.stdout.is_empty()
            && String::from_utf8(deny.stderr)?.lines().last()
                == Some("Error: etcdserver: permission denied"),
        "worker capacity mutation was not denied"
    );
    fs::write(
        req.evidence.join(if req.custody.is_some() {
            "custodian-isolation.json"
        } else {
            "controller-isolation.json"
        }),
        serde_json::to_vec(
            &json!({"instance":req.instance,"direct_denials":5,"proc_denials":5,"inherited_secret_files":0,"unauthorized_slot_denied":true}),
        )?,
    )?;
    Ok(())
}

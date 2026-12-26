// Keep the guardian's private quorum tree outside the filesystem access
// granted to worker builds and their descendants. Linux Landlock ABI 6.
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
    grant_path(rules, path, rights, secret, libc::O_DIRECTORY)
}
fn grant_path(rules: &File, path: &Path, rights: u64, secret: &Path, flags: i32) -> Result<()> {
    let path = path.canonicalize()?;
    ensure!(
        !secret.starts_with(&path) && !path.starts_with(secret),
        "overlapping credential roots"
    );
    let dir = File::options()
        .read(true)
        .custom_flags(libc::O_PATH | flags)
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
    // SAFETY: the ruleset has three consecutive u64 fields. No
    // descriptor is borrowed by the kernel beyond this syscall.
    let attr = [ALL, 0, 3]; // filesystem rights, no TCP restrictions, scope abstract sockets and signals
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            attr.as_ptr(),
            std::mem::size_of_val(&attr),
            0_u32,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("Landlock ABI 6 required");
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
    let repo = req.root()?;
    allow(&rules, &repo, READ, secret)?;
    let out = req.evidence.join(if req.custody.is_some() {
        "custodian"
    } else {
        "worker"
    });
    fs::create_dir(&out)?;
    allow(&rules, &out, ALL, secret)?;
    for tool in ["etcdctl", "nbdkit"] {
        let path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
            .map(|p| p.join(tool))
            .find(|p| p.is_file())
            .context("missing host tool")?
            .canonicalize()?;
        allow(
            &rules,
            path.parent().context("tool directory")?,
            READ,
            secret,
        )?;
    }
    for path in std::env::split_paths(&std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default()) {
        if path.is_absolute() && path.is_dir() {
            allow(&rules, &path, READ, secret)?;
        }
    }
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
    confinement::install()?;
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
    for path in [
        repo.join("Makefile"),
        repo.join("_build/qemu_virt_aarch64/agentos.img"),
        req.evidence.join("events.jsonl"),
        PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing epoch tools")?)
            .join("epoch-probe"),
    ] {
        ensure!(
            File::open(&path).is_ok()
                && File::options()
                    .write(true)
                    .open(&path)
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "writable or missing protected input {path:?}"
        );
    }
    let id = &req.instance;
    let mut denied = vec![
        format!("activation/{id}/recovered-3"),
        format!("activation/{id}/target-2"),
        format!("audit/{id}/staged-1"),
        format!("fence/{id}/storage-1"),
        format!("fence/{id}/destination-3"),
        format!("fence/{id}/retired-2"),
        "slots/4".to_owned(),
        "owner".into(),
        "slots/3".into(),
        format!("cooldown/{id}"),
        format!("audit/{id}/target-2"),
        format!("fence/{id}/source-1"),
        format!("fence/{id}/destination-2"),
    ];
    denied.sort();
    for key in &denied {
        let deny = client(&req.endpoint, &req.credentials, "controller")
            .args(["put", key.as_str(), "worker-escape"])
            .output()?;
        ensure!(
            !deny.status.success()
                && deny.stdout.is_empty()
                && String::from_utf8(deny.stderr)?.lines().last()
                    == Some("Error: etcdserver: permission denied"),
            "worker capacity mutation was not denied"
        );
    }
    fs::write(
        out.join(if req.custody.is_some() {
            "custodian-isolation.json"
        } else {
            "controller-isolation.json"
        }),
        serde_json::to_vec(
            &json!({"instance":req.instance,"direct_denials":5,"proc_denials":5,"inherited_secret_files":0,"unauthorized_slot_denied":true,"signal_and_namespace_probes":true,"protected_inputs":4,"denied_keys":denied}),
        )?,
    )?;
    Ok(())
}

// Only an inherited monitor, one API port, a client directory and the
// etcdctl runtime. The port rule is not an IP filter. TLS pins the API.
pub(in super::super::super::super) fn gateway_jail(
    secret: &Path,
    keys: &Path,
    port: u16,
) -> Result<()> {
    ensure!(
        port > 0 && secret.is_absolute() && secret.join("root.key").is_file(),
        "invalid gateway jail"
    );
    let attr = [ALL, 3, 3];
    // SAFETY: Landlock copies the three u64 fields synchronously.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            attr.as_ptr(),
            std::mem::size_of_val(&attr),
            0_u32,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("gateway ruleset");
    }
    // SAFETY: successful create above returned a new owned descriptor.
    let rules = unsafe { File::from_raw_fd(fd as i32) };
    let net = [2_u64, port as u64];
    // SAFETY: NET_PORT takes two u64 fields. Both are live through the call.
    if unsafe {
        libc::syscall(
            libc::SYS_landlock_add_rule,
            rules.as_raw_fd(),
            2_u32,
            net.as_ptr(),
            0_u32,
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error()).context("gateway network rule");
    }
    let tool = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|dir| dir.join("etcdctl"))
        .find(|path| path.is_file())
        .context("no etcdctl")?;
    grant_path(&rules, &tool, 5, secret, 0)?;
    grant_path(&rules, Path::new("/dev/null"), 6, secret, 0)?;
    for path in ["/usr/lib", "/usr/lib64", "/proc/self/task"] {
        if Path::new(path).is_dir() {
            allow(&rules, Path::new(path), READ, secret)?;
        }
    }
    allow(&rules, keys, 12, secret)?;
    // SAFETY: private worker, no thread or privilege changes after this point.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0_u32) } != 0
    {
        return Err(std::io::Error::last_os_error()).context("gateway landlock");
    }
    confinement::install()?;
    for key in ["controller", "root", "pc-1", "arm-1", "pc-2", "arm-2"] {
        ensure!(
            File::open(secret.join(format!("{key}.key")))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "read private key"
        );
    }
    Ok(())
}

// Cold launchers have a private scratch root. Never grant the host's
// shared temp tree, where the operator keeps the voter data and keys.
pub(in super::super::super::super) fn launcher_jail(
    secret: &Path,
    input: &Path,
    evidence: &Path,
    scratch: &Path,
) -> Result<()> {
    ensure!(
        secret.canonicalize()? == secret,
        "noncanonical authority root"
    );
    for entry in fs::read_dir("/proc/self/fd")? {
        if let Ok(target) = fs::read_link(entry?.path()) {
            ensure!(!target.starts_with(secret), "inherited authority file");
        }
    }
    let attr = [ALL, 0, 3];
    // SAFETY: attr holds the filesystem, network and scope masks.
    let fd = unsafe {
        libc::syscall(
            libc::SYS_landlock_create_ruleset,
            attr.as_ptr(),
            std::mem::size_of_val(&attr),
            0_u32,
        )
    };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("Landlock ABI 6 required");
    }
    // SAFETY: the successful syscall returned an owned file descriptor.
    let rules = unsafe { File::from_raw_fd(fd as i32) };
    for dir in ["/usr", "/etc", "/sys", "/proc", "/run"] {
        allow(&rules, Path::new(dir), READ, secret)?;
    }
    let ctl = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .map(|p| p.join("etcdctl"))
        .find(|p| p.is_file())
        .context("missing etcdctl")?;
    grant_path(&rules, &ctl, 1 | 4, secret, 0)?;
    allow(&rules, input, READ, secret)?;
    for dir in [scratch, evidence, Path::new("/dev")] {
        allow(&rules, dir, ALL, secret)?;
    }
    // SAFETY: applies only to this worker thread and its descendants.
    if unsafe { libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) } != 0
        || unsafe { libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0_u32) } != 0
    {
        return Err(std::io::Error::last_os_error()).context("restrict launcher");
    }
    confinement::install()?;
    for key in ["root.key", "api-0.key", "peer-0.key", "controller.key"] {
        ensure!(
            File::open(secret.join(key))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "authority file accessible"
        );
    }
    Ok(())
}

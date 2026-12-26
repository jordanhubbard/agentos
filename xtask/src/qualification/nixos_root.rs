//! No host Nix installation. Build in a private store from a pinned
//! release, then sign the local closure for a second, offline store.
use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
const BIN: &str = "/nix/store/96lpzmbwqhg735jhbc1p1vh78fdbwls2-system-path/bin";
const SYSTEM: &str =
    "/nix/store/cwyx0czc0alcsamz85h4cin2lirnb3ab-nixos-system-aos-nixos-26.05.16147.048a61b1bf7f";
const RELEASE: &str =
    "https://releases.nixos.org/nixos/26.05/nixos-26.05.16147.048a61b1bf7f/nixexprs.tar.xz";
const CONFIG: &str = include_str!("guest-configuration.nix");
const EFI_SYSTEM: &str = nix_kernel::BASE;
const EFI_INITRD: &str = "b93e13da6ac0d227425bd42a3ace8b269fbda0693faf7c792f64b98e994a9374";

pub(super) fn sandbox(dir: &Path, online: bool) -> Command {
    let mut cmd = Command::new("bwrap");
    cmd.args([
        "--clearenv",
        "--uid",
        "0",
        "--gid",
        "0",
        "--unshare-pid",
        "--unshare-ipc",
        "--unshare-uts",
        "--die-with-parent",
        "--new-session",
        "--dev",
        "/dev",
        "--proc",
        "/proc",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        "/build",
        "--symlink",
        BIN,
        "/bin",
        "--symlink",
        BIN,
        "/usr/bin",
        "--setenv",
        "PATH",
        BIN,
        "--setenv",
        "HOME",
        "/tmp",
        "--setenv",
        "USER",
        "root",
        "--setenv",
        "NIX_CONF_DIR",
        "/etc/nix",
        "--setenv",
        "NIX_CONFIG",
        "sandbox = false\nbuild-users-group =\nmax-jobs = 3\ncores = 3\n",
        "--setenv",
        "NIX_SSL_CERT_FILE",
        "/etc/ssl/certs/ca-certificates.crt",
        "--setenv",
        "NIX_PATH",
        "nixpkgs=/nixpkgs:nixos-config=/configuration.nix",
        "--chdir",
        "/tmp",
    ]);
    cmd.arg("--bind").arg(dir.join("nix")).arg("/nix");
    for (local, dest) in [
        ("passwd", "/etc/passwd"),
        ("group", "/etc/group"),
        ("nixpkgs", "/nixpkgs"),
        ("configuration.nix", "/configuration.nix"),
    ] {
        cmd.arg("--ro-bind").arg(dir.join(local)).arg(dest);
    }
    if online {
        for file in ["/etc/resolv.conf", "/etc/ssl/certs"] {
            cmd.args(["--ro-bind", file, file]);
        }
    } else {
        cmd.arg("--unshare-net");
    }
    cmd
}
fn verify(path: &Path, digest: &str) -> Result<()> {
    ensure!(
        output(Command::new("sha256sum").arg(path))?
            .split_whitespace()
            .next()
            == Some(digest),
        "pin mismatch for {}",
        path.display()
    );
    Ok(())
}
fn build(run: &Run, dir: &Path, system: &str, config: &str) -> Result<()> {
    run.step(
        "fetch",
        Command::new(std::env::current_exe()?).args([
            "fetch-guest",
            "--profile",
            "nixos-amd64-pci.toml",
        ]),
        600,
    )?;
    let iso = run.root.join("_build/guest-images/nixos/medium.iso");
    verify(
        &iso,
        "e5af03c4566327c5889cefb327aeadfd657435a45e759bbcaceb52b410b9ac77",
    )?;
    let archive = dir.join("nixexprs.tar.xz");
    run.step(
        "expressions",
        Command::new("curl")
            .args([
                "-q",
                "--proto",
                "=https",
                "--max-time",
                "180",
                "-fsSL",
                RELEASE,
                "-o",
            ])
            .arg(&archive),
        200,
    )?;
    verify(
        &archive,
        "3b0ac94355027ba5a9be6db21c4f1168c69ab89f7db47f0876e0925d23b25773",
    )?;
    let pkgs = dir.join("nixpkgs");
    fs::create_dir(&pkgs)?;
    run.step(
        "extract",
        Command::new("tar")
            .args(["--no-same-owner", "-xf"])
            .arg(&archive)
            .args(["--strip-components=1", "-C"])
            .arg(pkgs),
        180,
    )?;
    let store = dir.join("nix/store");
    fs::create_dir_all(dir.join("nix/var/nix"))?;
    // /nix-store.squashfs starts at ISO LBA 47862 in this release only.
    run.step(
        "store",
        Command::new("unsquashfs")
            .args([
                "-processors",
                "4",
                "-no-xattrs",
                "-no-progress",
                "-o",
                &(47862 * 2048).to_string(),
                "-d",
            ])
            .arg(&store)
            .arg(iso),
        300,
    )?;
    fs::set_permissions(&store, fs::Permissions::from_mode(0o755))?;
    fs::write(dir.join("configuration.nix"), config)?;
    fs::write(dir.join("passwd"), "root:x:0:0:root:/tmp:/bin/sh\n")?;
    fs::write(dir.join("group"), "root:x:0:\n")?;
    run.launch_input(
        sandbox(dir, false).args(["/bin/nix-store", "--load-db"]),
        "register",
        File::open(store.join("nix-path-registration"))?.into(),
        true,
    )?
    .finish(120)?;
    run.step(
        "build",
        sandbox(dir, true).args([
            "/bin/nix-build",
            "/nixpkgs/nixos",
            "-A",
            "system",
            "--no-out-link",
        ]),
        1800,
    )?;
    ensure!(
        fs::read_to_string(run.dir.join("build.log"))?
            .lines()
            .last()
            == Some(system),
        "unexpected system closure"
    );
    Ok(())
}

fn install(
    run: &Run,
    dir: &Path,
    public: Option<String>,
    system: &str,
    config: &str,
    efi: bool,
) -> Result<PathBuf> {
    let guest = dir.join("guest");
    let keys = dir.join("keys");
    let output_dir = dir.join("output");
    for path in [&guest, &keys, &output_dir] {
        fs::create_dir(path)?;
    }

    if let Some(public) = public {
        let ssh = guest.join("root/.ssh");
        fs::create_dir_all(&ssh)?;
        fs::set_permissions(&ssh, fs::Permissions::from_mode(0o700))?;
        let auth = ssh.join("authorized_keys");
        fs::write(&auth, public)?;
        fs::set_permissions(auth, fs::Permissions::from_mode(0o600))?;
        let server = guest.join("etc/ssh");
        fs::create_dir_all(&server)?;
        installed_session::generate(run, &server.join("ssh_host_ed25519_key"), "host-key")?;
    }
    run.step(
        "issue",
        sandbox(dir, false).arg("--bind").arg(&keys).args([
            "/sign",
            "/bin/nix-store",
            "--generate-binary-cache-key",
            "aos-test-1",
            "/sign/private",
            "/sign/public",
        ]),
        30,
    )?;
    run.step(
        "sign",
        sandbox(dir, false).arg("--ro-bind").arg(&keys).args([
            "/sign",
            "/bin/nix",
            "--extra-experimental-features",
            "nix-command",
            "store",
            "sign",
            "--recursive",
            "--key-file",
            "/sign/private",
            system,
        ]),
        180,
    )?;
    // No network and only the current build's public key added for this copy.
    let public = fs::read_to_string(keys.join("public"))?;
    run.step(
        "install",
        sandbox(dir, false).arg("--bind").arg(&guest).args([
            "/guest",
            "/bin/nix",
            "--extra-experimental-features",
            "nix-command",
            "--extra-trusted-public-keys",
            public.trim(),
            "copy",
            "--to",
            "/guest",
            system,
        ]),
        300,
    )?;
    let closure = output(sandbox(dir, false).arg("--bind").arg(&guest).args([
        "/guest",
        "/bin/nix-store",
        "--store",
        "/guest",
        "-qR",
        system,
    ]))?;
    ensure!(
        closure.lines().count() == 536 && closure.lines().any(|s| s == system),
        "unexpected guest inventory"
    );
    fs::write(run.dir.join("closure.txt"), closure)?;
    for path in [
        "etc/nixos",
        "nix/var/nix/profiles",
        "boot",
        "dev",
        "proc",
        "sys",
        "root",
        "tmp",
        "var",
        "run",
    ] {
        fs::create_dir_all(guest.join(path))?;
    }
    for (name, mode) in [("root", 0o700), ("tmp", 0o1777)] {
        fs::set_permissions(guest.join(name), fs::Permissions::from_mode(mode))?;
    }
    fs::write(guest.join("etc/nixos/configuration.nix"), config)?;
    File::create_new(guest.join("etc/NIXOS"))?;
    symlink(system, guest.join("nix/var/nix/profiles/system-1-link"))?;
    symlink("system-1-link", guest.join("nix/var/nix/profiles/system"))?;
    if nix_kernel::enabled() {
        nix_kernel::install(run, dir, &guest, &keys, &public)?;
    }
    ensure!(
        guest
            .join(system.trim_start_matches('/'))
            .join("init")
            .symlink_metadata()?
            .len()
            > 0,
        "missing init"
    );
    let cache = run.root.join(if efi {
        "_build/guest-images/nixos-efi"
    } else {
        "_build/guest-images/nixos-root"
    });
    fs::create_dir_all(&cache)?;
    for (artifact, pin) in [
        (
            "kernel",
            "34b8b1bfd2364d42f66b8f258e4498ce445d4cda373c55cb7c5b4d6a10ac2580",
        ),
        (
            "initrd",
            if efi {
                EFI_INITRD
            } else {
                "a41be93554b47614ad39d732288c1b32c086d32ab6870df669cd218d754b051b"
            },
        ),
    ] {
        run.step(
            artifact,
            sandbox(dir, false).arg("--bind").arg(&output_dir).args([
                "/out",
                "/bin/cp",
                "-L",
                &format!("{system}/{artifact}"),
                &format!("/out/{artifact}"),
            ]),
            30,
        )?;
        let source = output_dir.join(artifact);
        verify(&source, pin)?;
        if efi {
            let file = guest.join("boot").join(artifact);
            let mut out = File::create_new(&file)?;
            std::io::copy(&mut File::open(&source)?, &mut out)?;
            out.sync_all()?;
            verify(&file, pin)?;
        }
        let destination = cache.join(artifact);
        if destination.try_exists()? {
            verify(&destination, pin)?;
        } else {
            let mut dest = File::create_new(destination)?;
            std::io::copy(&mut File::open(source)?, &mut dest)?;
            dest.sync_all()?;
        }
    }
    run.step(
        "image",
        Command::new("bwrap")
            .args([
                "--uid",
                "0",
                "--gid",
                "0",
                "--unshare-all",
                "--clearenv",
                "--ro-bind",
                "/usr",
                "/usr",
                "--symlink",
                "usr/lib",
                "lib",
                "--symlink",
                "usr/lib64",
                "lib64",
                "--dev",
                "/dev",
                "--proc",
                "/proc",
                "--tmpfs",
                "/tmp",
                "--ro-bind",
                "/etc/mke2fs.conf",
                "/etc/mke2fs.conf",
                "--ro-bind",
            ])
            .arg(&guest)
            .args(["/guest", "--bind"])
            .arg(&output_dir)
            .args([
                "/images",
                "/usr/sbin/mke2fs",
                "-q",
                "-t",
                "ext4",
                "-L",
                "AOSNIX",
                "-d",
                "/guest",
                "/images/nixos.raw",
                "8G",
            ]),
        180,
    )?;
    let disk = run.dir.join("nixos.raw");
    ensure!(
        !disk.to_str().context("invalid path")?.contains(','),
        "invalid QEMU path"
    );
    run.step(
        "retain",
        Command::new("cp")
            .args(["--sparse=always", "--reflink=auto"])
            .arg(output_dir.join("nixos.raw"))
            .arg(&disk),
        120,
    )?;
    ensure!(disk.metadata()?.len() == 8 << 30, "short image");
    Ok(disk)
}

pub(super) fn test(run: &Run, session: bool, efi: bool) -> Result<Value> {
    let scratch = private_dir().tempdir()?;
    cleanup::subreaper()?;
    let system = if efi { EFI_SYSTEM } else { SYSTEM };
    let config = if efi {
        CONFIG.replace("/dev/vda", "/dev/vda1")
    } else {
        CONFIG.to_owned()
    };
    build(run, scratch.path(), system, &config)?;
    if nix_kernel::enabled() {
        nix_kernel::build(run, scratch.path(), &config)?;
    }
    let temp = private_dir().tempdir()?;
    let key = temp.path().join("client");
    let public = session
        .then(|| installed_session::generate(run, &key, "client-key"))
        .transpose()?;
    let disk = install(run, scratch.path(), public, system, &config, efi)?;
    let server = session
        .then(|| {
            fs::read_to_string(
                scratch
                    .path()
                    .join("guest/etc/ssh/ssh_host_ed25519_key.pub"),
            )
        })
        .transpose()?;
    finish_builder(run)?;
    drop(scratch);
    if efi {
        let (installed, digest) = disk_efi::nixos(run, &disk, system)?;
        let pid = installed_session::boot(run, &installed, "nixos-amd64-efi.toml")?;
        let text = fs::read_to_string(run.dir.join("root.console"))?;
        ensure!(
            text.contains("EXT4-fs (vda1): mounted filesystem")
                && text.contains("aos-nixos login:")
                && text.contains(system),
            "missing NixOS EFI proof"
        );
        if let Some(public) = server {
            disk_efi::verify_boot(run, &installed, "root")?;
            let public = public
                .split_whitespace()
                .take(2)
                .collect::<Vec<_>>()
                .join(" ");
            installed_session::prove(
                run,
                pid,
                &installed,
                &key,
                &public,
                "nixos-amd64-efi-session.toml",
            )?;
        }
        return Ok(
            json!({"system":system,"closure_paths":536,"login_prompt":true,"authenticated":session,"disk_efi":digest,"pid":pid,"console":sha256_file(&run.dir.join("root.console"))?}),
        );
    }
    let first = installed_session::boot(run, &disk, "nixos-amd64-root.toml")?;
    if let Some(public) = server {
        let public = public
            .split_whitespace()
            .take(2)
            .collect::<Vec<_>>()
            .join(" ");
        installed_session::prove(run, first, &disk, &key, &public, "nixos-amd64-session.toml")?;
    }
    Ok(
        json!({"system":SYSTEM,"closure_paths":536,"login_prompt":true,"authenticated":session,"console":sha256_file(&run.dir.join("root.console"))?}),
    )
}

// Bubblewrap exits after receiving its command status. The inner PID 1
// can then be adopted by a subreaper. Only the synchronous build runs
// in this interval. Require all namespace helpers to exit successfully
// and restore normal guardian ownership before starting any QEMU process.
fn finish_builder(run: &Run) -> Result<()> {
    let limit = Instant::now() + Duration::from_secs(5);
    let mut helpers = Vec::new();
    loop {
        ensure!(Instant::now() < limit, "builder child still running");
        let mut status = 0;
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        if pid > 0 {
            ensure!(
                libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
                "namespace helper {pid} failed: {status}"
            );
            helpers.push(pid);
        } else if pid == 0 {
            std::thread::sleep(Duration::from_millis(10));
        } else {
            match std::io::Error::last_os_error().raw_os_error() {
                Some(libc::ECHILD) => break,
                Some(libc::EINTR) => continue,
                _ => bail!("cannot reap builder"),
            }
        }
    }
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 0, 0, 0, 0) } == 0,
        "cannot release builder subreaper"
    );
    run.event(json!({"builder_exits":helpers,"children_remaining":0}))
}

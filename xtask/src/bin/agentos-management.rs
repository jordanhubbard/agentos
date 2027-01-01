// SPDX-License-Identifier: BSD-2-Clause
//! Loopback service processor. Only USB labs get a fresh virtual scratch disk.
#[cfg(target_os = "linux")]
struct Boot {
    kernel: std::fs::File,
    initrd: std::fs::File,
    arm: bool,
    usb_bytes: Option<u64>,
}

// QEMU opens its boot files after exec. Even a retained descriptor to
// the original inode would allow an in-place rewrite after verification.
#[cfg(target_os = "linux")]
fn snapshot(input: std::fs::File) -> anyhow::Result<std::fs::File> {
    use anyhow::{ensure, Context};
    use std::{
        fs::{File, Permissions},
        io::{self, Read, Seek},
        os::unix::{fs::PermissionsExt, io::FromRawFd},
    };
    const LIMIT: u64 = 128 << 20;
    ensure!(
        input.metadata()?.len() <= LIMIT,
        "oversized management boot input"
    );
    // SAFETY: static C string. Duplicate above stdio for QEMU below.
    let fd = unsafe {
        libc::memfd_create(
            c"agentos-management".as_ptr(),
            libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error()).context("management boot snapshot");
    }
    // SAFETY: memfd_create returned a fresh descriptor owned only here.
    let mut file = unsafe { File::from_raw_fd(fd) };
    file.set_permissions(Permissions::from_mode(0o600))?;
    let copied = io::copy(&mut input.take(LIMIT + 1), &mut file)?;
    ensure!(copied <= LIMIT, "oversized management boot input");
    let seals = libc::F_SEAL_WRITE | libc::F_SEAL_GROW | libc::F_SEAL_SHRINK | libc::F_SEAL_SEAL;
    // SAFETY: file keeps fd open and F_ADD_SEALS takes an integer mask.
    if unsafe { libc::fcntl(fd, libc::F_ADD_SEALS, seals) } < 0 {
        return Err(io::Error::last_os_error()).context("seal management boot snapshot");
    }
    file.rewind()?;
    // SAFETY: duplicate the sealed file for inheritance by QEMU. F_DUPFD
    // selects an unused non-CLOEXEC descriptor above stdin/out/err.
    let inherited = unsafe { libc::fcntl(fd, libc::F_DUPFD, 3) };
    if inherited < 0 {
        return Err(io::Error::last_os_error()).context("pass management boot snapshot");
    }
    // SAFETY: exclusively own the new descriptor returned by F_DUPFD.
    Ok(unsafe { File::from_raw_fd(inherited) })
}

#[cfg(target_os = "linux")]
fn consume(root: &std::path::Path) -> anyhow::Result<Boot> {
    use anyhow::{ensure, Context};
    use sha2::{Digest, Sha256};
    use std::{
        fs::File,
        io::{self, Read},
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };

    let private = |name: &str| -> anyhow::Result<File> {
        let file = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(root.join(name))
            .with_context(|| format!("cannot open management input {name}"))?;
        let m = file.metadata()?;
        ensure!(
            m.is_file()
                && m.nlink() == 1
                && m.mode() & 0o077 == 0
                && m.uid() == unsafe { libc::geteuid() },
            "unsafe management input {name}"
        );
        Ok(file)
    };
    let mut record = Vec::new();
    private("enrollment")
        .context("enrollment unavailable, build a fresh management image")?
        .take(1024)
        .read_to_end(&mut record)?;
    let mut expected = String::new();
    let mut stage = String::new();
    let mut kernel = snapshot(private("linux")?)?;
    let mut initrd = snapshot(private("initrd")?)?;
    for (name, file) in [
        ("linux", &mut kernel),
        ("initrd", &mut initrd),
        ("host.pub", &mut private("host.pub")?),
        ("rootfs/etc/stage", &mut private("rootfs/etc/stage")?),
        (
            "rootfs/root/.ssh/authorized_keys",
            &mut private("rootfs/root/.ssh/authorized_keys")?,
        ),
    ] {
        let mut hash = Sha256::new();
        if name == "rootfs/etc/stage" {
            file.take(64).read_to_string(&mut stage)?;
            hash.update(stage.as_bytes());
        } else {
            io::copy(file, &mut hash)?;
        }
        expected.push_str(&format!("{:x}  {name}\n", hash.finalize()));
    }
    ensure!(
        record == expected.as_bytes(),
        "management enrollment mismatch"
    );
    ensure!(
        matches!(
            stage.as_str(),
            "installer\n"
                | "arm-installer\n"
                | "runtime\n"
                | "arm-runtime\n"
                | "pc-runtime\n"
                | "pc-usb-lab\n"
                | "pi-usb-lab\n"
                | "pc-usb-full\n"
                | "pi-usb-full\n"
        ),
        "invalid management stage"
    );
    // Only one concurrent launcher can unlink this entry. Persist its
    // absence before exec, even if QEMU subsequently fails to start.
    std::fs::remove_file(root.join("enrollment")).context("enrollment unavailable")?;
    File::open(root)?.sync_all()?;
    Ok(Boot {
        kernel,
        initrd,
        arm: stage == "arm-runtime\n",
        usb_bytes: match stage.as_str() {
            "pc-usb-lab\n" => Some(66 << 20),
            "pi-usb-lab\n" => Some(96 << 20),
            "pc-usb-full\n" => Some(8_000_000_000),
            "pi-usb-full\n" => Some(16_000_000_000),
            _ => None,
        },
    })
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    use anyhow::{ensure, Context};
    use std::{
        env,
        os::unix::{fs::MetadataExt, io::AsRawFd, process::CommandExt},
        process::Command,
    };
    let root = std::fs::canonicalize(
        env::var_os("MGMT_OUT").ok_or_else(|| anyhow::anyhow!("MGMT_OUT required"))?,
    )?;
    let port = env::var("MGMT_PORT")?.parse::<u16>()?;
    let m = root.metadata()?;
    ensure!(
        port >= 1024
            && m.is_dir()
            && m.uid() == unsafe { libc::geteuid() }
            && m.mode() & 0o077 == 0
            && !root.join("channel").try_exists()?
            && !root.join("control").try_exists()?,
        "need private image directory, unused channel and unprivileged port"
    );
    let mut qemu = Command::new("qemu-system-x86_64");
    let boot = consume(&root)?;
    // The caller cannot name or reuse a target. QEMU opens the inherited
    // descriptor so replacing a directory entry cannot redirect writes.
    let _scratch = if let Some(bytes) = boot.usb_bytes {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::File::options()
            .read(true)
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.join("scratch.raw"))
            .context("cannot create fresh USB scratch disk")?;
        file.set_len(bytes)?;
        let fd = file.as_raw_fd();
        ensure!(
            fd > 2 && unsafe { libc::fcntl(fd, libc::F_SETFD, 0) } == 0,
            "scratch fd inheritance"
        );
        qemu.args([
            "-device",
            "qemu-xhci",
            "-drive",
            &format!("if=none,id=usbtarget,format=raw,file=/proc/self/fd/{fd}"),
            "-device",
            "usb-storage,drive=usbtarget,serial=AOS-MANAGED,removable=on",
        ]);
        Some(file)
    } else {
        None
    };
    if boot.arm {
        qemu.args(["-chardev", "socket,id=ctrl,path=control,server=on,wait=off"]);
    }

    qemu.current_dir(root).args([
        "-accel",
        "kvm",
        "-cpu",
        "host",
        "-m",
        "1024",
        "-nodefaults",
        "-no-reboot",
        "-display",
        "none",
        "-monitor",
        "none",
        "-serial",
        "stdio",
        "-kernel",
        &format!("/proc/self/fd/{}", boot.kernel.as_raw_fd()),
        "-initrd",
        &format!("/proc/self/fd/{}", boot.initrd.as_raw_fd()),
        "-append",
        "console=ttyS0 quiet net.ifnames=0 panic=1",
        "-netdev",
        &format!("user,id=ssh,restrict=on,hostfwd=tcp:127.0.0.1:{port}-:22"),
        "-device",
        "virtio-net-pci,netdev=ssh",
        "-chardev",
        "socket,id=target,path=channel,server=on,wait=off",
        "-device",
        "virtio-serial-pci",
        "-device",
        "virtserialport,chardev=target,name=diagnostic,nr=1",
    ]);
    if boot.arm {
        qemu.args(["-device", "virtserialport,chardev=ctrl,name=control,nr=2"]);
    }
    let err = qemu.exec();
    Err(anyhow::Error::new(err).context("cannot execute management QEMU"))
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("Linux KVM required")
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn sealed_snapshot_is_independent_and_inheritable() -> anyhow::Result<()> {
    use std::{fs, io::Write, os::fd::AsRawFd};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("linux");
    fs::write(&path, b"kernel")?;
    let mut frozen = snapshot(fs::File::open(&path)?)?;
    let fd = frozen.as_raw_fd();
    assert!(fd >= 3);
    // SAFETY: both queries use a live descriptor with no pointer arguments.
    assert_eq!(unsafe { libc::fcntl(fd, libc::F_GETFD) }, 0);
    let locks = libc::F_SEAL_WRITE | libc::F_SEAL_SHRINK | libc::F_SEAL_GROW | libc::F_SEAL_SEAL;
    let actual = unsafe { libc::fcntl(fd, libc::F_GET_SEALS) };
    assert!(actual >= 0);
    assert_eq!(actual & locks, locks);
    fs::write(&path, b"edited")?;
    fs::remove_file(path)?;
    assert!(frozen.write_all(b"!").is_err());
    assert!(frozen.set_len(0).is_err());
    assert!(frozen.set_len(8).is_err());
    assert_eq!(fs::read(format!("/proc/self/fd/{fd}"))?, b"kernel");
    Ok(())
}

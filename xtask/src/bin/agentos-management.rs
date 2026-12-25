// SPDX-License-Identifier: BSD-2-Clause
//! Diskless service processor on a private loopback port. No host filesystem.
#[cfg(target_os = "linux")]
fn consume(root: &std::path::Path) -> anyhow::Result<bool> {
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
    for name in [
        "linux",
        "initrd",
        "host.pub",
        "rootfs/etc/stage",
        "rootfs/root/.ssh/authorized_keys",
    ] {
        let mut file = private(name)?;
        let mut hash = Sha256::new();
        if name == "rootfs/etc/stage" {
            file.take(64).read_to_string(&mut stage)?;
            hash.update(stage.as_bytes());
        } else {
            io::copy(&mut file, &mut hash)?;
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
            "installer\n" | "arm-installer\n" | "runtime\n" | "arm-runtime\n"
        ),
        "invalid management stage"
    );
    // Only one concurrent launcher can unlink this entry. Persist its
    // absence before exec, even if QEMU subsequently fails to start.
    std::fs::remove_file(root.join("enrollment")).context("enrollment unavailable")?;
    File::open(root)?.sync_all()?;
    Ok(stage == "arm-runtime\n")
}

#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    use anyhow::ensure;
    use std::{
        env,
        os::unix::{fs::MetadataExt, process::CommandExt},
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
    let arm = consume(&root)?;
    if arm {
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
        "linux",
        "-initrd",
        "initrd",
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
    if arm {
        qemu.args(["-device", "virtserialport,chardev=ctrl,name=control,nr=2"]);
    }
    let err = qemu.exec();
    Err(anyhow::Error::new(err).context("cannot execute management QEMU"))
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("Linux KVM required")
}

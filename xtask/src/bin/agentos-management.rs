// SPDX-License-Identifier: BSD-2-Clause
//! Diskless service processor on a private loopback port. No host filesystem.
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
            && m.mode() & 0o077 == 0
            && !root.join("channel").try_exists()?,
        "need private image directory, unused channel and unprivileged port"
    );
    let mut qemu = Command::new("qemu-system-x86_64");
    let arm = std::fs::read_to_string(root.join("rootfs/etc/stage"))? == "arm-runtime\n";
    if arm {
        ensure!(!root.join("control").try_exists()?, "control socket exists");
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
    Err(err.into())
}
#[cfg(not(target_os = "linux"))]
fn main() {
    panic!("Linux KVM required")
}

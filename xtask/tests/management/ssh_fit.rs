// SPDX-License-Identifier: BSD-2-Clause
//! Rotation replaces the whole private setup disk. Removing authorized_keys
//! inside one running RAM filesystem cannot revoke an old disk.
use super::*;
use serde_json::Value;

struct Enrollment {
    root: PathBuf,
    image: PathBuf,
    disk: String,
    host: String,
}

impl Enrollment {
    fn load(dir: &Path, prefix: &str) -> Result<Self> {
        let root = dir.join(prefix);
        fs::create_dir(&root)?;
        let image = root.join("image");
        let (disk, host) = stage_pinned(&root, &image, prefix)?;
        Ok(Self {
            root,
            image,
            disk,
            host,
        })
    }

    fn boot(
        &self,
        other: &Self,
        dir: &Path,
        out: &Path,
        candidate: Option<(&Path, &str)>,
        control: bool,
    ) -> Result<Value> {
        fs::create_dir(dir)?;
        fs::create_dir(out)?;
        let base = self.image.join("installer.raw");
        let (disk, digest) = candidate.unwrap_or((&base, &self.disk));
        fs::hard_link(disk, dir.join("installer.raw"))?;
        fs::hard_link(self.image.join("host.pub"), dir.join("host.pub"))?;
        let (client, mut cmd) = manager_vm(&self.root, dir, candidate.is_some(), false)?;
        let mut machine = vm(&mut cmd, &out.join("qemu.log"))?;
        let menu = wait_screen(&client, "Select a board")?;
        ensure!(
            menu_matches(&menu, control, false),
            "unexpected SSH installer profile"
        );
        let id = management_boot(&client)?;
        // The controlling PTY may echo setup input amidst the output.
        // Require a successful PTY command, then check its private receipt
        // byte-for-byte from a separate pinned, non-terminal SSH channel.
        client.command(concat!(
            "test -t 0 && test -t 1 && test ! -e /root/check && ",
            "test \"$(id -u)\" = 0 && test \"$(cat /etc/stage)\" = usb-menu && ",
            "cat /proc/sys/kernel/random/boot_id >/root/check"
        ))?;
        ensure!(
            client.command("cat /root/check")? == format!("{id}\n"),
            "wrong PTY boot receipt"
        );
        client.deny(&other.root.join("operator"), "Permission denied")?;
        let stale = Client {
            address: client.address,
            port: client.port,
            key: client.key.clone(),
            pin: dir.join("stale"),
        };
        fs::write(
            &stale.pin,
            format!(
                "[127.0.0.1]:{} {}",
                client.port,
                fs::read_to_string(other.image.join("host.pub"))?
            ),
        )?;
        stale.deny(&stale.key, "Host key verification failed")?;
        let reverse = client.noninteractive(
            &client.key,
            "true",
            &[
                "-o",
                "ExitOnForwardFailure=yes",
                "-R",
                "127.0.0.1:0:127.0.0.1:1",
            ],
        )?;
        ensure!(
            reverse.status.code() == Some(255)
                && String::from_utf8_lossy(&reverse.stderr)
                    .contains("remote port forwarding failed for listen port 0")
        );
        let mut monitor = UnixStream::connect(dir.join("monitor"))?;
        let uart = if candidate.is_some() {
            debug_probe(&client, dir, out, &mut monitor, false)?;
            Some(fs::metadata(out.join("uart"))?.len())
        } else {
            None
        };
        ensure!(management_boot(&client)? == id);
        client.command("rm /root/.ssh/authorized_keys")?;
        client.deny(&client.key, "Permission denied")?;
        poweroff(&mut machine, &mut monitor)?;
        check(&dir.join("installer.raw"), digest)?;
        Ok(
            json!({"boot":id,"installer":digest,"host_pub_sha256":self.host,"root_pty":true,"other_operator_denied":true,"other_host_denied":true,"reverse_denied":true,"ram_removal_denied":true,"arm_uart_bytes":uart}),
        )
    }
}

fn qualify_rotation(out: &Path, control: bool) -> Result<()> {
    let size = env::var("SETUP_BYTES")?.parse::<u64>()?;
    local::fit_setup::capacity(size)?;
    let output = PathBuf::from(env::var("SSH_SETUP_RAW")?);
    let parent = xtask::media_transfer::private_parent(&output)?;
    ensure!(
        !output.try_exists()? && !output.is_symlink(),
        "private output exists"
    );
    let scratch = tempfile::tempdir_in(parent)?;
    let root = scratch.path();
    let previous = Enrollment::load(root, "PREVIOUS")?;
    let current = Enrollment::load(root, "INSTALLER")?;
    ensure!(
        previous.host != current.host && previous.disk != current.disk,
        "distinct host and disk required"
    );
    let fitted = local::fit_setup::prepare(&output, size, &current.image.join("installer.raw"))?;
    let pin = ok(Command::new("sha256sum").arg(fitted.path()).output()?)?
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    ensure!(pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()));
    let mut rows = Vec::new();
    for name in ["prior", "replacement", "cold"] {
        let record = if name == "prior" {
            previous.boot(&current, &root.join(name), &out.join(name), None, control)?
        } else {
            current.boot(
                &previous,
                &root.join(name),
                &out.join(name),
                Some((fitted.path(), &pin)),
                control,
            )?
        };
        ensure!(rows.iter().all(|v: &Value| v["boot"] != record["boot"]));
        fs::write(
            out.join(name).join("session.json"),
            serde_json::to_vec_pretty(&record)?,
        )?;
        rows.push(record);
    }
    scratch.close()?;
    fitted.persist_noclobber(&output)?;
    File::open(parent)?.sync_all()?;
    let receipt = json!({"passed":true,"pi_uart_control":control,"physical":false,"writable_disks":0,"installer_sha256":pin,"source_sha256":current.disk,"host_pub_sha256":current.host,"bytes":size,"persistent_revocation":false,"sessions":rows});
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    println!("verified private SSH setup {output:?} {pin}");
    Ok(())
}

#[test]
#[ignore = "private enrolled setup credentials and an independent Arm virt target"]
fn rotate() -> Result<()> {
    report("MGMT_RESULT", |out| qualify_rotation(out, false))
}

#[test]
#[ignore = "private Pi control setup credentials and independent Arm virt target"]
fn rotate_control() -> Result<()> {
    report("MGMT_RESULT", |out| qualify_rotation(out, true))
}

//! Opt-in Rocky kernel pair for the disposable installed EFI test.
use super::*;
use std::io::{Read, Seek, SeekFrom};

fn pinned_copy(source: &Path, target: &Path, digest: &str) -> Result<()> {
    const MAX: u64 = 64 << 20;
    let meta = fs::symlink_metadata(source)?;
    ensure!(
        meta.is_file() && meta.len() > 0 && meta.len() <= MAX,
        "invalid kernel package"
    );
    let mut copy = File::create_new(target)?;
    let copied = std::io::copy(&mut File::open(source)?.take(MAX + 1), &mut copy)?;
    ensure!(
        copied == meta.len() && sha256_file(target)? == digest,
        "kernel package mismatch for {}",
        source.display()
    );
    Ok(())
}

pub(super) const NEXT: &str = "5.14.0-741.38.1.el9_9.x86_64";
pub(in super::super) fn enabled() -> bool {
    std::env::var_os("AOS_TEST_ROCKY_KERNEL").is_some()
}

// Stage pinned packages on the offline private partition before the first
// nested VMX boot. Only the running guest may install or select a kernel.
pub(super) fn stage(run: &Run, part: &Path, disk: &Path, offset: u64, size: u64) -> Result<()> {
    let cache =
        PathBuf::from(std::env::var_os("AOS_TEST_ROCKY_KERNEL").context("missing kernel cache")?);
    let mut input = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(run.dir.join("stage.debugfs"))?;
    let dir = private_dir().tempdir()?;
    let mut pins = Vec::new();
    for (i, row) in include_str!("rocky-kernel.sha256").lines().enumerate() {
        let (hash, name) = row.split_once("  ").context("invalid kernel pin")?;
        let staged = dir.path().join(format!("k{i}.rpm"));
        ensure!(
            staged
                .to_str()
                .context("invalid staging path")?
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_./".contains(&c)),
            "unsafe staging path"
        );
        pinned_copy(&cache.join(name), &staged, hash)?;
        pins.push(hash);
        writeln!(input, "write {} /root/k{i}.rpm", staged.display())?;
        writeln!(
            input,
            "dump /root/k{i}.rpm {}/read{i}",
            dir.path().display()
        )?;
    }
    ensure!(pins.len() == 4, "kernel set incomplete");
    input.rewind()?;
    run.launch_input(
        Command::new("debugfs").args(["-w", "-f", "-"]).arg(part),
        "stage-kernel",
        input.into(),
        false,
    )?
    .finish(90)?;
    // debugfs can return success after an individual command failed.
    for (i, hash) in pins.iter().enumerate() {
        ensure!(
            sha256_file(&dir.path().join(format!("read{i}")))? == *hash,
            "missing or altered staged RPM"
        );
    }
    let mut raw = fs::OpenOptions::new().write(true).open(disk)?;
    ensure!(
        raw.metadata()?.is_file()
            && raw.metadata()?.len() == rocky_root::BYTES
            && offset
                .checked_add(size)
                .is_some_and(|end| end <= rocky_root::BYTES)
            && fs::metadata(part)?.len() == size,
        "invalid installer disk"
    );
    raw.seek(SeekFrom::Start(offset))?;
    ensure!(
        std::io::copy(&mut File::open(part)?, &mut raw)? == size,
        "short partition"
    );
    raw.sync_all()?;
    run.event(json!({"kernel_packages":pins,"candidate":NEXT}))
}

pub(in super::super) fn prove(
    stage: &str,
    key: &Path,
    port: u16,
    known: &Path,
    deadline: Instant,
) -> Result<()> {
    let old = disk_efi::VERSION;
    let expected = if stage == "restart" { NEXT } else { old };
    let mut cmd = format!("set -eu\nuname -r\ntest \"$(uname -r)\" = {expected}\n");
    match stage {
        "session" => {
            for (i, row) in include_str!("rocky-kernel.sha256").lines().enumerate() {
                let (hash, _) = row.split_once("  ").unwrap();
                cmd.push_str(&format!("echo '{hash}  /root/k{i}.rpm' | sha256sum -c -\n"));
            }
            cmd.push_str(&format!(r#"test ! -e /boot/aos-new
rpmkeys --checksig /root/k[0-3].rpm
test ! -e /etc/dracut.conf.d/99-agentos-console.conf
printf '%s\n' 'force_drivers+=" virtio_console "' >/etc/dracut.conf.d/99-agentos-console.conf
systemctl enable serial-getty@hvc0.service
rpm -ivh --quiet /root/k[0-3].rpm >/root/aos-install.log 2>&1 || {{ tail -c 1000 /root/aos-install.log; exit 1; }}
rpm -q kernel-core-{old} kernel-core-{NEXT}
test -s /boot/vmlinuz-{NEXT}
test -s /boot/initramfs-{NEXT}.img
lsinitrd /boot/initramfs-{NEXT}.img > /root/aos-initramfs.list
grep -F '/virtio_console.ko' /root/aos-initramfs.list
systemctl is-enabled serial-getty@hvc0.service
echo early-console-present
select_pair() {{
    test -s "/boot/vmlinuz-$1" && test -s "/boot/initramfs-$1.img" &&
    printf '%s\n' "$1" >/boot/aos-pending && sync && mv /boot/aos-pending /boot/aos-new
}}
if select_pair missing; then exit 1; fi
test ! -e /boot/aos-new
echo missing-pair-refused
select_pair {NEXT}
"#));
        }
        "restart" => cmd.push_str(&format!(
            "grep -Fx {NEXT} /boot/aos-new\nrm /boot/aos-new\n"
        )),
        "rollback" => cmd.push_str(&format!(
            "test ! -e /boot/aos-new\nrpm -q kernel-core-{NEXT}\n"
        )),
        _ => bail!("invalid kernel trial stage"),
    }
    cmd.push_str("sync\necho kernel-stage-ok");
    let child = super::super::seeded_ssh_command(key, port, known, "root")
        .arg(cmd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // Installing modules and building the new initramfs can span minutes.
    // Other authenticated probes retain the ordinary 45-second cap.
    let out = if stage == "session" {
        super::super::wait_ssh_until(child, deadline)?
    } else {
        super::super::wait_ssh_probe(child, deadline.saturating_duration_since(Instant::now()))?
    };
    let stdout = String::from_utf8(out.stdout)?;
    println!("kernel trial {stage} {stdout}");
    ensure!(
        out.status.success() && stdout.lines().last() == Some("kernel-stage-ok"),
        "kernel stage failed ({}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    Ok(())
}

// The supervisor must see the selected kernel in early boot as well as
// on the authenticated session. The stage environment alone proves neither.
fn check_stage(stage: &str, console: &str, log: &str) -> Result<&'static str> {
    let expected = match stage {
        "session" | "rollback" => disk_efi::VERSION,
        "restart" => NEXT,
        _ => bail!("unknown Rocky stage"),
    };
    let versions: Vec<_> = console
        .lines()
        .filter_map(|line| {
            line.split_once("] Linux version ")?
                .1
                .split_whitespace()
                .next()
        })
        .collect();
    ensure!(
        versions == [expected],
        "wrong kernel console for {stage}: {versions:?}"
    );
    let mut lines = log
        .lines()
        .skip_while(|line| !line.starts_with("kernel trial "));
    ensure!(
        lines.next() == Some(format!("kernel trial {stage} {expected}").as_str()),
        "wrong SSH kernel for {stage}"
    );
    let mut proof = Vec::new();
    for line in lines {
        if line == "kernel-stage-ok" {
            let has = |value: &str| proof.iter().filter(|&&l| l == value).count() == 1;
            if stage == "session" {
                for i in 0..4 {
                    ensure!(
                        has(&format!("/root/k{i}.rpm: OK"))
                            && has(&format!("/root/k{i}.rpm: digests signatures OK")),
                        "missing kernel package proof {i}"
                    );
                }
                ensure!(
                    has("early-console-present")
                        && has("missing-pair-refused")
                        && has(&format!("kernel-core-{}", disk_efi::VERSION)),
                    "incomplete kernel pair check"
                );
            }
            let marker = if stage == "restart" {
                NEXT.to_string()
            } else {
                format!("kernel-core-{NEXT}")
            };
            ensure!(has(&marker), "missing candidate evidence for {stage}");
            return Ok(expected);
        }
        proof.push(line);
    }
    bail!("missing kernel proof terminator")
}

pub(super) fn verify(run: &Run, stage: &str, log: &str) -> Result<()> {
    let console = fs::read_to_string(run.dir.join(format!("{stage}.console")))?;
    let version = check_stage(stage, &console, log)?;
    run.event(json!({"kernel_stage":stage,"uname":version,"console_matches":true}))
}

#[test]
fn kernel_stage_binds_console_ssh_and_selection() -> Result<()> {
    let old = disk_efi::VERSION;
    let boot = format!("[ 0.1] Linux version {NEXT} (build)");
    let log = format!("kernel trial restart {NEXT}\n{NEXT}\nkernel-stage-ok\n");
    assert_eq!(check_stage("restart", &boot, &log)?, NEXT);
    assert!(check_stage("restart", &boot.replace(NEXT, old), &log).is_err());
    assert!(check_stage("restart", &boot, &log.replace(NEXT, old)).is_err());
    assert!(check_stage("restart", &boot, &log.replace("kernel-stage-ok", "")).is_err());
    assert!(check_stage("rollback", &boot, &log).is_err());
    let boot = boot.replace(NEXT, old);
    let mut session = format!(
        "kernel trial session {old}\nkernel-core-{old}\nkernel-core-{NEXT}\nearly-console-present\nmissing-pair-refused\n"
    );
    for i in 0..4 {
        session.push_str(&format!(
            "/root/k{i}.rpm: OK\n/root/k{i}.rpm: digests signatures OK\n"
        ));
    }
    session.push_str("kernel-stage-ok\n");
    assert!(check_stage(
        "session",
        &boot,
        &session.replace("early-console-present", "")
    )
    .is_err());
    assert_eq!(check_stage("session", &boot, &session)?, old);
    assert!(check_stage("session", &boot, &session.replace("k2.rpm", "k3.rpm")).is_err());
    assert!(check_stage("session", &boot, &session.replace("signatures OK", "OK")).is_err());
    assert!(check_stage(
        "session",
        &boot,
        &session.replace("missing-pair-refused", "")
    )
    .is_err());
    Ok(())
}

#[test]
fn refuse_altered_and_indirect_packages() -> Result<()> {
    let tmp = private_dir().tempdir()?;
    let source = tmp.path().join("source");
    let link = tmp.path().join("link");
    fs::write(&source, b"control")?;
    let pin = sha256_file(&source)?;
    pinned_copy(&source, &tmp.path().join("first"), &pin)?;
    std::os::unix::fs::symlink(&source, &link)?;
    assert!(pinned_copy(&link, &tmp.path().join("second"), &pin).is_err());
    fs::write(&source, b"changed")?;
    assert!(pinned_copy(&source, &tmp.path().join("third"), &pin).is_err());
    Ok(())
}

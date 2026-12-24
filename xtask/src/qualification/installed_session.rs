use super::*;
pub(super) fn generate(run: &Run, key: &Path, stage: &str) -> Result<String> {
    run.step(
        stage,
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "aos-test", "-f"])
            .arg(&key),
        15,
    )?;
    let public = fs::read_to_string(key.with_extension("pub"))?;
    Ok(public)
}
pub(super) fn pin(run: &Run, part: &Path) -> Result<String> {
    let view = |query: &str| output(Command::new("debugfs").args(["-R", query]).arg(&part));
    // The login probe stops QEMU without an orderly guest shutdown.
    // Replay only on the temporary copy, never on the disk under test.
    run.step(
        "journal",
        Command::new("e2fsck")
            .args(["-p", "-E", "journal_only"])
            .arg(&part),
        120,
    )?;
    let key = view("cat /etc/ssh/ssh_host_ed25519_key.pub")?;
    let mut fields = key.split_whitespace();
    ensure!(fields.next() == Some("ssh-ed25519"), "missing host key");
    let data = fields.next().context("empty host key")?;
    ensure!(
        data.len() == 68
            && data
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b)),
        "invalid host key"
    );
    Ok(format!("ssh-ed25519 {data}"))
}
pub(super) fn prove(
    run: &Run,
    first: u32,
    disk: &Path,
    key: &Path,
    public: &str,
    profile: &str,
) -> Result<()> {
    let exe = std::env::current_exe()?;
    let restart = profile.replace("-session.toml", "-restart.toml");
    let mut pids = vec![first];
    let mut ids = Vec::new();
    #[cfg(target_os = "linux")]
    let mut moved = None;
    #[cfg(target_os = "linux")]
    let mut retired_export = None;
    let trial = rocky_kernel::enabled() && profile == "rocky-amd64-efi-session.toml";
    let loader = grub::enabled();
    let mut stages = vec![("session", profile), ("restart", restart.as_str())];
    if trial || loader || nix_kernel::enabled() {
        stages.push(("rollback", restart.as_str()));
    }
    for (stage, profile) in stages {
        let mut command = Command::new(&exe);
        command.env_remove("AOS_ROCKY_STAGE");
        command.env_remove("AOS_GRUB_EXPECT");
        command.env_remove("AOS_NIXOS_STAGE");
        if nix_kernel::enabled() {
            command.env("AOS_NIXOS_STAGE", stage);
        }
        if loader {
            command.env(
                "AOS_GRUB_EXPECT",
                if stage == "restart" { "2.14" } else { "2.12" },
            );
        }
        if trial {
            command.env("AOS_ROCKY_STAGE", stage);
        }
        #[cfg(target_os = "linux")]
        let disk = if stage == "restart"
            && profile.ends_with("-efi-restart.toml")
            && std::env::var("AOS_TEST_EFI_MOVE").as_deref() == Ok("1")
        {
            moved = Some(disk_move::transfer(run, disk)?);
            moved.as_ref().unwrap().destination.as_path()
        } else {
            disk
        };
        let mut medium = disk;
        #[cfg(target_os = "linux")]
        let mut export = None;
        #[cfg(target_os = "linux")]
        if std::env::var_os("AOS_EFI_FENCE").is_some() {
            ensure!(
                std::env::var("AOS_TEST_EFI_MOVE").as_deref() == Ok("1")
                    && profile.ends_with(&format!("-efi-{stage}.toml")),
                "fencing requires EFI transfer"
            );
            export = Some(efi_fence::Export::start(run, disk, stage)?);
            medium = &export.as_ref().unwrap().uri;
        }
        let port = std::net::TcpListener::bind(("127.0.0.1", 0))?
            .local_addr()?
            .port();
        let known = run.dir.join(format!("{stage}.known_hosts"));
        fs::write(&known, format!("[127.0.0.1]:{port} {public}\n"))?;
        let result = run.step(
            stage,
            command
                .env_remove("AOS_TEST_MEDIA_LOAD")
                .env("AOS_TEST_HIDE_POPCNT", "0")
                .args([
                    "qemu-test",
                    "--board",
                    "x86_64_generic_vtx",
                    "--guest-os",
                    "none",
                    "--assert-vmx-exit",
                    "--assert-firmware-reset",
                    "--assert-x86-linux-login",
                    "--x86-boot-profile",
                    profile,
                    "--x86-block-image",
                ])
                .arg(medium)
                .args([
                    "--x86-block-write",
                    "--timeout-secs",
                    if trial { "900" } else { "480" },
                    "--ssh-port",
                    &port.to_string(),
                    "--x86-ssh-key",
                ])
                .arg(&key)
                .arg("--x86-ssh-known-hosts")
                .arg(&known),
            if trial { 1250 } else { 950 },
        );
        let log = fs::read_to_string(run.dir.join(format!("{stage}.log")))?;
        let pid = capture(run, stage, &log);
        result?;
        let pid = pid?;
        #[cfg(target_os = "linux")]
        if let Some(mut current) = export {
            current.withdraw(run, pid)?;
            if stage == "session" {
                retired_export = Some(current);
            } else {
                retired_export
                    .as_mut()
                    .context("missing source export")?
                    .deny(run, 2)?;
            }
        }
        if profile.ends_with("-efi-session.toml") || profile.ends_with("-efi-restart.toml") {
            disk_efi::verify_boot(run, disk, stage)?;
            if nix_kernel::enabled() {
                nix_kernel::verify(run, stage, &log)?;
            }
            if trial {
                rocky_kernel::verify(run, stage, &log)?;
            }
        }
        ensure!(!pids.contains(&pid), "duplicate QEMU PID");
        pids.push(pid);
        ids.push(identity(&fs::read_to_string(
            run.dir.join(format!("{stage}.terminal")),
        )?)?);
        ensure!(
            log.contains("profile functional SSH session passed; guest poweroff observed"),
            "missing authenticated session"
        );
        if loader {
            let ver = if stage == "restart" { "2.14" } else { "2.12" };
            ensure!(
                log.contains(&format!("authenticated loader {ver}")),
                "no SSH loader readback"
            );
            run.event(json!({"authenticated_loader":ver,"boot":stage}))?;
            if stage != "rollback" {
                grub::replace(run, disk, stage == "session")?;
            }
        }
    }
    compare(&ids[0], &ids[1])?;
    if trial || loader || nix_kernel::enabled() {
        compare(&ids[0], &ids[2])?;
        compare(&ids[1], &ids[2])?;
    }
    #[cfg(target_os = "linux")]
    if let Some(receipt) = moved {
        receipt.verify_retired(run)?;
    }
    run.event(json!({"qemu_pids":pids,"identity":ids,"shutdowns":ids.len()}))
}
pub(super) fn boot(run: &Run, disk: &Path, profile: &str) -> Result<u32> {
    let status = run.step(
        "boot",
        Command::new(std::env::current_exe()?)
            .env_remove("AOS_TEST_MEDIA_LOAD")
            .env("AOS_TEST_HIDE_POPCNT", "0")
            .args([
                "qemu-test",
                "--board",
                "x86_64_generic_vtx",
                "--guest-os",
                "none",
                "--assert-vmx-exit",
                "--assert-firmware-reset",
                "--assert-x86-linux-login",
                "--x86-boot-profile",
                profile,
                "--x86-block-image",
            ])
            .arg(disk)
            .args(["--x86-block-write", "--timeout-secs", "360"]),
        900,
    );
    let log = fs::read_to_string(run.dir.join("boot.log"))?;
    let pid = capture(run, "root", &log);
    status?;
    pid
}

fn capture(run: &Run, stage: &str, log: &str) -> Result<u32> {
    let console = log
        .lines()
        .find_map(|line| line.strip_prefix("[xtask:test] Intel Linux console transcript: "))
        .context("missing guest console")?;
    let path = fs::canonicalize(console)?;
    ensure!(
        path.starts_with(fs::canonicalize(run.root.join("_build/tmp"))?) && path.is_file(),
        "wrong transcript"
    );
    let target = run.dir.join(format!("{stage}.console"));
    fs::copy(path, &target)?;
    let pid = log
        .lines()
        .find_map(|line| line.strip_prefix("[xtask:test] QEMU pid="))
        .context("missing QEMU PID")?
        .parse::<u32>()?;
    ensure!(pid > 1, "invalid QEMU PID");
    let mut event = json!({"stage":stage,"qemu_pid":pid,"console_sha256":sha256_file(&target)?});
    if stage != "root" {
        let dir = log
            .lines()
            .find_map(|line| {
                line.strip_prefix("[xtask:test] ")
                    .and_then(|s| s.split_once(" functional SSH evidence: "))
                    .map(|(_, d)| d)
            })
            .context("no session evidence")?;
        let path = fs::canonicalize(Path::new(dir).join("terminal.log"))?;
        ensure!(
            path.starts_with(fs::canonicalize(run.root.join("_build/evidence"))?) && path.is_file(),
            "wrong PTY path"
        );
        let dest = run.dir.join(format!("{stage}.terminal"));
        fs::copy(path, &dest)?;
        event["pty_sha256"] = json!(sha256_file(&dest)?);
    }
    run.event(event)?;
    Ok(pid)
}

fn identity(log: &str) -> Result<[String; 3]> {
    let mut records = log.lines().filter_map(|l| l.strip_prefix("AOS-ID "));
    let mut fields = records
        .next()
        .context("no identity")?
        .split_ascii_whitespace();
    let ids = std::array::from_fn(|_| fields.next().unwrap_or_default().to_owned());
    ensure!(
        records.next().is_none() && fields.next().is_none(),
        "ambiguous identity"
    );
    for (id, n) in ids.iter().zip([36, 32, 36]) {
        ensure!(
            id.len() == n
                && id.bytes().enumerate().all(|(i, c)| {
                    if n == 36 && matches!(i, 8 | 13 | 18 | 23) {
                        c == b'-'
                    } else {
                        c.is_ascii_hexdigit()
                    }
                }),
            "malformed identity"
        );
    }
    Ok(ids)
}

fn compare(before: &[String; 3], after: &[String; 3]) -> Result<()> {
    ensure!(
        before[0] != after[0] && before[1..] == after[1..],
        "boot ID repeated or machine/root changed"
    );
    Ok(())
}

#[test]
fn restart_requires_new_boot_and_same_machine_and_volume() -> Result<()> {
    let one = "12345678-1234-1234-1234-123456789abc";
    let two = "87654321-1234-1234-1234-123456789abc";
    let line = format!("AOS-ID {one} {} {two}\r\n", "a".repeat(32));
    let first = identity(&line)?;
    assert!(identity(&line.repeat(2)).is_err());
    assert!(identity(&line.replace('-', ".")).is_err());
    assert!(identity(&format!("echo {line}")).is_err());
    assert!(compare(&first, &first).is_err());
    let mut next = identity(&line.replace(one, two))?;
    compare(&first, &next)?;
    next[2] = one.to_string();
    assert!(compare(&first, &next).is_err());
    next[2] = two.to_string();
    next[1] = "b".repeat(32);
    assert!(compare(&first, &next).is_err());
    Ok(())
}

#[test]
fn session_evidence_requires_local_console_and_terminal() -> Result<()> {
    let base = private_dir().tempdir()?;
    let root = base.path().canonicalize()?;
    let tmp = root.join("_build/tmp");
    let guest = root.join("_build/evidence/guest-session-fixture");
    let dir = root.join("output");
    fs::create_dir_all(&tmp)?;
    fs::create_dir_all(&guest)?;
    fs::create_dir(&dir)?;
    let console = tmp.join("console");
    let terminal = guest.join("terminal.log");
    let report=format!("[xtask:test] QEMU pid=123\n[xtask:test] Intel Linux console transcript: {}\n[xtask:test] fixture functional SSH evidence: {}\n",console.display(),guest.display());
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    let outside = run.root.join("unrelated");
    fs::write(&outside, "protected")?;
    std::os::unix::fs::symlink(&outside, &console)?;
    assert!(capture(&run, "session", &report).is_err());
    assert!(!run.dir.join("session.console").exists());
    fs::remove_file(&console)?;
    fs::write(&console, "console")?;
    std::os::unix::fs::symlink(&outside, &terminal)?;
    assert!(capture(&run, "session", &report).is_err());
    assert!(!run.dir.join("session.terminal").exists());
    fs::remove_file(&terminal)?;
    fs::write(&terminal, "terminal")?;
    assert!(capture(&run, "session", &report.replace("pid=123", "pid=0")).is_err());
    assert_eq!(capture(&run, "session", &report)?, 123);
    assert_eq!(fs::read(run.dir.join("session.terminal"))?, b"terminal");
    assert_eq!(fs::read(run.dir.join("session.console"))?, b"console");
    Ok(())
}

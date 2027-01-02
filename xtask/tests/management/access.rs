// SPDX-License-Identifier: BSD-2-Clause
//! Exercise the operator-facing executable against an enrolled management VM.
use super::*;
use anyhow::Context;
use sha2::{Digest, Sha256};
use std::os::unix::fs::PermissionsExt;
fn tool() -> &'static str {
    if env::var("AOS_ACCESS_INSTALLED").as_deref() == Ok("1") {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../_build/tools/agentos-ssh")
    } else {
        env!("CARGO_BIN_EXE_agentos-ssh")
    }
}

fn record_client(out: &Path) -> Result<()> {
    if env::var("AOS_ACCESS_INSTALLED").as_deref() == Ok("1") {
        let digest = Sha256::digest(fs::read(tool())?);
        fs::write(
            out.join("client.sha256"),
            format!("{digest:x}  _build/tools/agentos-ssh\n"),
        )?;
    }
    Ok(())
}

fn status(dir: &Path, pin: &str, port: u16) -> Result<Output> {
    Ok(Command::new("/usr/bin/timeout")
        .args(["12", tool(), "--loopback", &port.to_string()])
        .arg(dir)
        .args([pin, "status"])
        .output()?)
}
fn denial(output: Output, code: i32, reason: &str) -> Result<()> {
    ensure!(
        output.status.code() == Some(code)
            && output.stdout.is_empty()
            && String::from_utf8_lossy(&output.stderr).contains(reason),
        "expected {code} {reason}, got {output:?}"
    );
    Ok(())
}
fn terminal(
    dir: &Path,
    pin: &str,
    port: u16,
    mode: &str,
    boot: Option<&str>,
    keys: &str,
) -> Result<(i32, String)> {
    let mut child = Command::new("/usr/bin/timeout")
        .args([
            "15",
            "/usr/bin/script",
            "-qefc",
            r#"set -- "$MODE"; if test -n "$BOOT"; then set -- "$MODE" "$BOOT"; fi; exec "$CLIENT" --loopback "$PORT" "$DIR" "$PIN" "$@""#,
            "/dev/null",
        ])
        .env("CLIENT", tool())
        .env("PORT", port.to_string())
        .env("DIR", dir)
        .env("PIN", pin)
        .env("MODE", mode)
        .env("BOOT", boot.unwrap_or_default())
        .env("SHELL", "/bin/sh")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    input.write_all(keys.as_bytes())?;
    let r = child.wait_with_output()?;
    Ok((r.status.code().unwrap_or(-1), String::from_utf8(r.stdout)?))
}

#[test]
#[ignore = "private fitted manager and QEMU loopback only"]
fn operator() -> Result<()> {
    report("MGMT_RESULT", |out| {
        ensure!(env::var("SSH_RECHECK_FIT")? == "1");
        let tmp = tempfile::tempdir()?;
        let root = tmp.path();
        let image = root.join("image");
        let (raw, pin) = stage_enrolled(root, &image)?;
        let (client, mut q) = manager_vm(root, &image, false, false)?;
        let mut machine = vm(&mut q, &out.join("qemu.log"))?;
        let mut monitor = UnixStream::connect(image.join("monitor")).or_else(|_| {
            sleep(Duration::from_millis(500));
            UnixStream::connect(image.join("monitor"))
        })?;
        wait_screen(&client, "Select a board")?;
        let boot = check_and_revoke(&client, root, &image, &pin, false)?;
        poweroff(&mut machine, &mut monitor)?;
        check(&image.join("installer.raw"), &raw)?;
        tmp.close()?;
        record_client(out)?;
        let row = json!({"passed":true,"physical":false,"writable_disks":0,"installer":raw,"host_pub_sha256":pin,"boot":boot,"root_pty":true,"menu_cancel":true,"wrong_host_denied":true,"wrong_operator_denied":true,"revoked":true});
        fs::write(out.join("result.json"), serde_json::to_vec_pretty(&row)?)?;
        Ok(())
    })
}

// Run the standalone client in parallel with the existing independent
// observer. Use only its private loopback export and the external host pin.
pub(super) fn before(c: &Client, image: &Path, boot: &str) -> Result<()> {
    ensure!(c.address == "127.0.0.1");
    let user = c.key.with_file_name("client");
    fs::create_dir(&user)?;
    fs::set_permissions(&user, fs::Permissions::from_mode(0o700))?;
    for (from, name) in [
        (c.key.clone(), "operator"),
        (image.join("host.pub"), "host.pub"),
    ] {
        let to = user.join(name);
        fs::copy(from, &to)?;
        fs::set_permissions(to, fs::Permissions::from_mode(0o600))?;
    }
    ensure!(
        ok(status(&user, &env::var("INSTALLER_HOST_SHA256")?, c.port)?)? == format!("{boot}\n")
    );
    Ok(())
}

pub(super) fn stream(c: &Client, out: &Path, index: usize, arm: &str, display: &str) -> Result<()> {
    ensure!(c.address == "127.0.0.1");
    let request = |mode: &str, args: &[&str]| -> Result<Output> {
        Ok(Command::new("/usr/bin/timeout")
            .args(["12", tool(), "--loopback", &c.port.to_string()])
            .arg(c.key.with_file_name("client"))
            .arg(env::var("INSTALLER_HOST_SHA256")?)
            .arg(mode)
            .args(args)
            .output()?)
    };
    let run = |args: &[&str]| request("capture", args);
    if index == 1 {
        let frames: Vec<serde_json::Value> =
            serde_json::from_slice(&fs::read(out.join("frames.json"))?)?;
        ensure!(matches!(frames.len(), 2 | 3));
        let frame = fs::read(out.join(format!("usb-runtime-{}.frame", frames.len() - 1)))?;
        let header: serde_json::Value =
            serde_json::from_slice(frame.split(|b| *b == b'\n').next().unwrap())?;
        let offset = header["offset"].as_u64().unwrap().to_string();
        let r = run(&[display, &offset])?;
        ensure!(
            r.status.success() && r.stdout == frame,
            "operator display mismatch"
        );
    } else {
        denial(run(&[])?, 1, "collector unavailable")?;
        denial(request("text", &[])?, 1, "collector unavailable")?;
    }
    denial(
        run(&["--usb", "1", "AOS-LAB", display, "0"])?,
        1,
        "different management boot",
    )?;
    denial(
        request("text", &["--usb", "1", "AOS-LAB", display, "0"])?,
        1,
        "different management boot",
    )?;
    let prior = fs::read(out.join(format!("a{}", index - 1)))?;
    let header: serde_json::Value =
        serde_json::from_slice(prior.split(|b| *b == b'\n').next().unwrap())?;
    let offset = header["offset"].as_u64().unwrap_or(0) + header["length"].as_u64().unwrap();
    let r = run(&["--usb", "1", "AOS-LAB", arm, &offset.to_string()])?;
    ensure!(
        r.status.success() && r.stdout == fs::read(out.join(format!("a{index}")))?,
        "operator UART mismatch"
    );
    let view = request("text", &["--usb", "1", "AOS-LAB", arm, &offset.to_string()])?;
    ensure!(view.status.success());
    let text = String::from_utf8(view.stdout)?;
    let mut lines = text.lines();
    let payload = r.stdout.splitn(2, |b| *b == b'\n').nth(1).unwrap();
    ensure!(!payload.is_empty());
    ensure!(
        lines.next()
            == Some(
                format!(
                    "collector={arm} first={offset} next={} skipped=0",
                    offset + payload.len() as u64
                )
                .as_str()
            )
    );
    let mut cursor = 0;
    for line in lines {
        let (position, encoded) = line.split_once(" | ").context("missing row separator")?;
        ensure!(position == format!("{:016x}", offset + cursor as u64));
        let start = cursor;
        let mut bytes = encoded.bytes();
        while let Some(b) = bytes.next() {
            let decoded = match b {
                b'\\' => match bytes.next() {
                    Some(b'\\') => b'\\',
                    Some(b'x') => {
                        let digits = [
                            bytes.next().context("missing digit")?,
                            bytes.next().context("missing digit")?,
                        ];
                        u8::from_str_radix(std::str::from_utf8(&digits)?, 16)?
                    }
                    _ => anyhow::bail!("bad console escape"),
                },
                b' '..=b'~' => b,
                _ => anyhow::bail!("unsafe terminal byte"),
            };
            ensure!(payload.get(cursor) == Some(&decoded));
            cursor += 1;
        }
        ensure!((1..=64).contains(&(cursor - start)));
    }
    ensure!(cursor == payload.len());
    fs::write(out.join(format!("a{index}.txt")), text)?;
    Ok(())
}
pub(super) fn after(c: &Client, out: &Path, boot: &str, revoked: bool) -> Result<()> {
    ensure!(c.address == "127.0.0.1");
    let result = status(
        &c.key.with_file_name("client"),
        &env::var("INSTALLER_HOST_SHA256")?,
        c.port,
    )?;
    if revoked {
        record_client(out)?;
        denial(result, 255, "Permission denied")?;
        fs::write(
            out.join("operator.json"),
            serde_json::to_vec_pretty(
                &json!({"boot":boot,"revoked":true,"display_frames":1,"uart_frames":2,"text_frames":2,"stale_denied":true,"physical":false}),
            )?,
        )?;
    } else {
        ensure!(ok(result)? == format!("{boot}\n"));
    }
    Ok(())
}

#[test]
fn reject_before_connect() -> Result<()> {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let host = dir.join("host.pub");
    let key = dir.join("operator");
    let line = format!("ssh-ed25519 {} test\n", "A".repeat(68));
    let write = |path: &Path, text: &str| -> Result<()> {
        fs::write(path, text)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        Ok(())
    };
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let reject = |args: &[&str], reason: &str| -> Result<()> {
        let pin = format!("{:x}", Sha256::digest(line.as_bytes()));
        let result = Command::new("/usr/bin/timeout")
            .args(["3", tool(), "--loopback", &port.to_string()])
            .arg(dir)
            .arg(pin)
            .args(args)
            .output()?;
        denial(result, 1, reason)
    };
    write(&host, &line)?;
    write(&key, "not a key")?;
    let session = "00000000-0000-0000-0000-000000000000";
    for (args, reason) in [
        (vec!["capture", "--usb", "1", "x;id"], "invalid USB"),
        (vec!["capture", "--usb", "2", "AOS-LAB"], "invalid USB"),
        (vec!["capture", "--usb", "1", "x\nid"], "invalid USB"),
        (vec!["capture", "--usb", "0", ""], "invalid USB"),
        (vec!["capture", "bad", "0"], "invalid session"),
        (vec!["capture", session, "01"], "invalid offset"),
        (vec!["capture", session, "+1"], "invalid offset"),
        (
            vec!["capture", session, "18446744073709551616"],
            "too large",
        ),
        (vec!["shell", "id"], "unexpected arguments"),
        (vec!["shell-reviewed"], "expected one reviewed boot ID"),
        (
            vec!["install-reviewed", session, "0"],
            "expected one reviewed boot ID",
        ),
        (
            vec!["install-reviewed", "00000000-0000-0000-0000-00000000000A"],
            "invalid reviewed boot ID",
        ),
        (
            vec!["shell-reviewed", "00000000-0000-0000-0000-0000000000;0"],
            "invalid reviewed boot ID",
        ),
        (vec!["shell-reviewed", session], "local terminal"),
        (vec!["install-reviewed", session], "local terminal"),
        (vec!["install"], "local terminal"),
        (vec!["shell"], "local terminal"),
    ] {
        reject(&args, reason)?;
    }
    fs::remove_file(&key)?;
    symlink(&host, &key)?;
    reject(&["status"], "Too many levels")?;
    fs::remove_file(&key)?;
    ok(Command::new("mkfifo").arg(&key).output()?)?;
    reject(&["status"], "private regular input")?;
    fs::remove_file(&host)?;
    ok(Command::new("mkfifo").arg(&host).output()?)?;
    reject(&["status"], "private regular input")?;
    ensure!(matches!(listener.accept(),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
    Ok(())
}

pub(super) fn check_and_revoke(
    client: &Client,
    root: &Path,
    image: &Path,
    pin: &str,
    control: bool,
) -> Result<String> {
    let boot = management_boot(client)?;
    let port = client.port;
    let user = root.join("access");
    fs::create_dir(&user)?;
    fs::set_permissions(&user, fs::Permissions::from_mode(0o700))?;
    let host = user.join("host.pub");
    let key = user.join("operator");
    fs::copy(image.join("host.pub"), &host)?;
    fs::set_permissions(&host, fs::Permissions::from_mode(0o600))?;
    fs::copy(&client.key, &key)?;
    let current = || -> Result<()> {
        ensure!(ok(status(&user, &pin, port)?)? == format!("{boot}\n"));
        Ok(())
    };
    current()?;
    denial(status(&user, &"0".repeat(64), port)?, 1, "digest mismatch")?;
    fs::write(&key, b"mode check only")?;
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644))?;
    denial(status(&user, &pin, port)?, 1, "private regular input")?;
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600))?;
    fs::copy(&client.key, &key)?;
    let other = root.join("other");
    ok(Command::new("ssh-keygen")
        .args(["-q", "-t", "ed25519", "-N", "", "-f"])
        .arg(&other)
        .output()?)?;
    let bytes = fs::read(other.with_extension("pub"))?;
    fs::write(&host, &bytes)?;
    let alternate = format!("{:x}", Sha256::digest(&bytes));
    denial(
        status(&user, &alternate, port)?,
        255,
        "Host key verification failed",
    )?;
    fs::write(&host, fs::read(image.join("host.pub"))?)?;
    fs::copy(other, &key)?;
    denial(status(&user, &pin, port)?, 255, "Permission denied")?;
    fs::copy(&client.key, &key)?;
    current()?;
    let (rc, menu) = terminal(&user, &pin, port, "install", None, "\n")?;
    ensure!(
        rc == 2 && menu.contains("Select a board") && menu_matches(&menu, control, false),
        "installer {rc}: {menu}"
    );
    let (rc,shell)=terminal(&user,&pin,port,"shell",None,"test -t 0 && test -t 1 && test \"$(id -u)\" = 0 && cat /proc/sys/kernel/random/boot_id >/root/access-proof\nexit\n")?;
    ensure!(rc == 0, "shell {rc}: {shell}");
    ensure!(client.command("cat /root/access-proof")?.trim() == boot);
    // Same enrollment, different reviewed boot. No command may run.
    let stale = "00000000-0000-0000-0000-000000000000";
    ensure!(boot != stale);
    for mode in ["shell-reviewed", "install-reviewed"] {
        let (rc, reply) = terminal(
            &user,
            pin,
            port,
            mode,
            Some(stale),
            "touch /root/stale-access\nexit\n",
        )?;
        ensure!(
            rc == 73
                && reply.contains("different management boot")
                && !reply.contains("Select a board"),
            "stale {mode} returned {rc}"
        );
    }
    client.command("test ! -e /root/stale-access")?;
    let (rc, menu) = terminal(&user, pin, port, "install-reviewed", Some(&boot), "\n")?;
    ensure!(rc == 2 && menu.contains("Select a board") && menu_matches(&menu, control, false));
    let (rc, _) = terminal(&user, pin, port, "shell-reviewed", Some(&boot),
        "test -t 0 && test -t 1 && test \"$(id -u)\" = 0 && cat /proc/sys/kernel/random/boot_id >/root/reviewed-proof\nexit\n")?;
    ensure!(rc == 0 && client.command("cat /root/reviewed-proof")?.trim() == boot);
    println!("PASS reviewed installer and root PTY, both stale boot refusals");
    current()?;
    client.command("rm /root/.ssh/authorized_keys")?;
    denial(status(&user, &pin, port)?, 255, "Permission denied")?;
    Ok(boot)
}

pub(super) fn verify_installer(
    client: &Client,
    out: &Path,
    image: &Path,
    control: bool,
) -> Result<String> {
    let root = client
        .key
        .parent()
        .context("missing private operator directory")?;
    let pin = format!("{:x}", Sha256::digest(fs::read(image.join("host.pub"))?));
    let boot = check_and_revoke(client, root, image, &pin, control)?;
    fs::write(
        out.join("access.json"),
        serde_json::to_vec_pretty(&json!({
            "boot":boot,"host_pub_sha256":pin,"root_pty":true,"menu_cancel":true,
            "wrong_host_denied":true,"wrong_operator_denied":true,"revoked":true,
            "pi_uart_control":control,"physical":false
        }))?,
    )?;
    Ok(boot)
}

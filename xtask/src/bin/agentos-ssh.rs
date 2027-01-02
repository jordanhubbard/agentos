// SPDX-License-Identifier: BSD-2-Clause
//! Operator access to the separate enrolled Linux management station.
#[path = "place/inventory.rs"]
mod inventory;
#[path = "console_io/pair.rs"]
mod pair;
use anyhow::{bail, ensure, Result};
#[path = "console_io/enrollment.rs"]
mod enrollment;
use enrollment::input;
use std::{
    io::{IsTerminal, Write},
    path::Path,
    process::{Command, ExitCode, Stdio},
};

#[path = "console_io/wire.rs"]
mod wire;

fn check_reply(data: &[u8], args: &[String]) -> Result<wire::Frame> {
    let frame = wire::parse(data)?;
    let cursor = match args {
        [flag, _, _, rest @ ..] if flag == "--usb" => rest,
        rest => rest,
    };
    match cursor {
        [] => ensure!(frame.schema == 1, "unexpected cursor"),
        [id, offset] => {
            let requested = offset.parse::<u64>()?;
            let expected = requested.max(frame.capture.discarded_bytes);
            ensure!(
                frame.schema == 2
                    && frame.boot_id == *id
                    && frame.first() == expected
                    && frame.skipped == Some(expected - requested)
                    && frame.end() >= requested,
                "different collector or cursor"
            );
        }
        _ => bail!("unexpected capture parameters"),
    }
    Ok(frame)
}

// Render only validated metadata. Keep a one-to-one representation of the
// payload even when the device prints literal escapes, CR or partial lines.
fn console_text(frame: &wire::Frame, data: &[u8], mut out: impl Write) -> Result<()> {
    let payload = &data[data.len() - frame.length as usize..];
    writeln!(
        out,
        "collector={} first={} next={} skipped={}",
        frame.boot_id,
        frame.first(),
        frame.end(),
        frame.skipped.unwrap_or(frame.capture.discarded_bytes)
    )?;
    let mut at = frame.first();
    for line in payload.split_inclusive(|b| *b == b'\n') {
        for row in line.chunks(64) {
            write!(out, "{at:016x} | ")?;
            for &b in row {
                match b {
                    b'\\' => out.write_all(b"\\\\")?,
                    b' '..=b'~' => out.write_all(&[b])?,
                    _ => write!(out, "\\x{b:02x}")?,
                }
            }
            writeln!(out)?;
            at += row.len() as u64;
        }
    }
    out.flush()?;
    Ok(())
}

// SSH sends one remote shell command. Only these wire tokens can be appended.
fn capture(args: &[String]) -> Result<String> {
    let mut command = String::from("aos-capture");
    let cursor = match args {
        [flag, slot, serial, rest @ ..] if flag == "--usb" => {
            ensure!(
                matches!(slot.as_str(), "0" | "1")
                    && (1..=64).contains(&serial.len())
                    && serial
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-')),
                "invalid USB selector"
            );
            command.push_str(&format!(" --usb {slot} {serial}"));
            rest
        }
        rest => rest,
    };
    match cursor {
        [] => {}
        [uuid, offset] => {
            ensure!(wire::valid_boot(uuid), "invalid session");
            ensure!(
                offset.parse::<u64>()?.to_string() == *offset,
                "invalid offset"
            );
            command.push_str(&format!(" {uuid} {offset}"));
        }
        _ => bail!("expected [--usb SLOT SERIAL] [SESSION OFFSET]"),
    }
    Ok(command)
}

fn main() -> Result<ExitCode> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag, state, role, operation] = args.as_slice() {
        if flag == "--pair" {
            return pair::run(Path::new(state), role, operation);
        }
    }
    let (local, args) = match &args[..] {
        [flag, p, rest @ ..] if flag == "--loopback" => (Some(p.parse::<u16>()?), rest),
        rest => (None, rest),
    };
    let [dir, pin, mode, extra @ ..] = args else {
        bail!(
            "usage: agentos-ssh [--loopback PORT] PRIVATE_DIR HOST_PUB_SHA256 status|install|shell|install-reviewed BOOT|shell-reviewed BOOT|capture|text [--usb SLOT SERIAL] [SESSION OFFSET]"
        )
    };
    let (address, port) = enrollment::endpoint(local)?;
    let interactive = match mode.as_str() {
        "capture" | "text" => false,
        "shell-reviewed" | "install-reviewed" => {
            let [boot] = extra else {
                bail!("expected one reviewed boot ID")
            };
            ensure!(wire::valid_boot(boot), "invalid reviewed boot ID");
            true
        }
        "status" | "install" | "shell" => {
            ensure!(extra.is_empty(), "unexpected arguments");
            mode != "status"
        }
        _ => bail!(
            "expected status, install, shell, install-reviewed, shell-reviewed, capture or text"
        ),
    };
    if interactive {
        ensure!(
            std::io::stdin().is_terminal() && std::io::stdout().is_terminal(),
            "local terminal required"
        );
    }
    let (key, text) = enrollment::credentials(dir, pin)?;
    let (mut ssh, _hosts) = client(
        address,
        port,
        &key,
        &text,
        if interactive { "-t" } else { "-T" },
    )?;
    match mode.as_str() {
        "capture" | "text" => {
            ensure!(
                mode == "text" || !std::io::stdout().is_terminal(),
                "redirect raw console frames to a private file"
            );
            ssh.stdin(Stdio::null()).arg(capture(extra)?);
        }
        "status" => {
            ssh.stdin(Stdio::null())
                .arg("test \"$(id -u)\" = 0 && cat /proc/sys/kernel/random/boot_id");
        }
        "install" => {
            ssh.arg("/bin/agentos-install");
        }
        "shell-reviewed" | "install-reviewed" => {
            let action = if mode == "shell-reviewed" {
                "/bin/sh -i"
            } else {
                "/bin/agentos-install"
            };
            // Match the validated UUID inside the session that runs the action.
            // A separate status connection could reach a different boot.
            ssh.arg(format!(r#"test "$(id -u)" = 0 && test "$(cat /proc/sys/kernel/random/boot_id)" = '{}' || {{ echo 'different management boot' >&2; exit 73; }}; exec {action}"#, extra[0]));
        }
        "shell" => {}
        _ => unreachable!("validated operation"),
    }
    if matches!(mode.as_str(), "capture" | "text") {
        return capture_reply(ssh, extra, mode == "text", None);
    }
    let status = ssh.status()?;
    Ok(ExitCode::from(status.code().unwrap_or(255) as u8))
}

fn capture_reply(
    mut ssh: Command,
    extra: &[String],
    text: bool,
    boot: Option<&str>,
) -> Result<ExitCode> {
    let mut child = ssh.stdout(Stdio::piped()).spawn()?;
    let result = wire::bounded(child.stdout.take().expect("piped SSH stdout"));
    if result.is_err() {
        let _ = child.kill();
    }
    let status = child.wait()?;
    let data = result?;
    if !status.success() {
        return Ok(ExitCode::from(status.code().unwrap_or(255) as u8));
    }
    let frame = check_reply(&data, extra)?;
    if let Some(expected) = boot {
        ensure!(frame.boot_id == expected, "different collector boot");
    }
    if text {
        console_text(
            &frame,
            &data,
            std::io::BufWriter::new(std::io::stdout().lock()),
        )?;
    } else {
        std::io::stdout().write_all(&data)?;
    }
    Ok(ExitCode::SUCCESS)
}

#[test]
fn refuse_stale_or_partial_frames() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/ssh-access/observer");
    let first = std::fs::read(root.join("a0"))?;
    let next = std::fs::read(root.join("a1"))?;
    let last = std::fs::read(root.join("a2"))?;
    check_reply(&first, &[])?;
    let initial = wire::parse(&first)?;
    let mut args = vec![
        "--usb".into(),
        "1".into(),
        "AOS-LAB".into(),
        initial.boot_id,
        "0".into(),
    ];
    check_reply(&next, &args)?;
    // Runtime managers use their own boot ID directly, without a USB selector.
    let cursor = &args[3..];
    ensure!(capture(cursor)? == format!("aos-capture {} 0", cursor[0]));
    check_reply(&next, cursor)?;
    ensure!(check_reply(&first, cursor).is_err());
    ensure!(check_reply(&next[..next.len() - 1], cursor).is_err());
    ensure!(check_reply(
        &next,
        &["00000000-0000-0000-0000-000000000000".into(), "0".into()]
    )
    .is_err());
    ensure!(check_reply(&next, &[]).is_err() && check_reply(&first, &args).is_err());
    ensure!(
        check_reply(&next[..next.len() - 1], &args).is_err() && check_reply(&last, &args).is_err()
    );
    args[4] = wire::parse(&next)?.end().to_string();
    check_reply(&last, &args)?;
    ensure!(check_reply(&next, &args).is_err());
    args[3] = "00000000-0000-0000-0000-000000000000".into();
    ensure!(check_reply(&last, &args).is_err());
    ensure!(wire::bounded(std::io::repeat(0)).is_err());
    Ok(())
}

#[test]
fn terminal_bytes_and_loss() -> Result<()> {
    let id = "00000000-0000-0000-0000-000000000001";
    let mut raw=format!(r#"{{"schema":2,"boot_id":"{id}","offset":1048576,"skipped":7,"length":256,"capture":{{"rotations":2,"target_start":2097152,"discarded_bytes":1048576}}}}"#).into_bytes();
    raw.push(b'\n');
    // The cursor must cover the start of the current segment.
    raw.extend(0..=255);
    let args = [id.into(), "1048569".into()];
    ensure!(check_reply(&raw, &args).is_err());
    let mut data=format!(r#"{{"schema":2,"boot_id":"{id}","offset":1048576,"skipped":7,"length":1048576,"capture":{{"rotations":2,"target_start":2097152,"discarded_bytes":1048576}}}}"#).into_bytes();
    data.push(b'\n');
    data.extend(0..=255);
    data.resize(data.len() + 1048576 - 256, b'a');
    let frame = check_reply(&data, &args)?;
    let mut out = Vec::new();
    console_text(&frame, &data, &mut out)?;
    ensure!(out.iter().all(|b| matches!(b, b' '..=b'~' | b'\n')));
    let text = String::from_utf8(out)?;
    ensure!(text.starts_with(&format!(
        "collector={id} first=1048576 next=2097152 skipped=7\n"
    )));
    ensure!(text.lines().all(|line| line.len() <= 19 + 4 * 64));
    ensure!(text.contains(r"\x1b") && text.contains(r"[\\]") && text.contains(r"\xff"));
    Ok(())
}
fn client(
    address: &str,
    port: u16,
    key: &Path,
    text: &str,
    tty: &str,
) -> Result<(Command, tempfile::NamedTempFile)> {
    let hosts = enrollment::known_hosts(key, text, "agentos-manager")?;
    let mut ssh = Command::new("/usr/bin/ssh");
    ssh.env_clear()
        .env("LC_ALL", "C")
        .env("TERM", "xterm")
        .args([
            "-F",
            "/dev/null",
            "-o",
            "BatchMode=yes",
            "-o",
            "ConnectTimeout=5",
            "-o",
            "ServerAliveInterval=10",
            "-o",
            "ServerAliveCountMax=3",
            "-o",
            "IdentitiesOnly=yes",
            "-o",
            "IdentityAgent=none",
            "-o",
            "ForwardAgent=no",
            "-o",
            "ClearAllForwardings=yes",
            "-o",
            "StrictHostKeyChecking=yes",
            "-o",
            "HostKeyAlias=agentos-manager",
            "-o",
            "HostKeyAlgorithms=ssh-ed25519",
            "-o",
            "GlobalKnownHostsFile=/dev/null",
            "-o",
            "UpdateHostKeys=no",
            "-o",
            "PreferredAuthentications=publickey",
            "-o",
        ])
        .arg(format!("UserKnownHostsFile={}", hosts.path().display()))
        .arg("-i")
        .arg(key)
        .arg("-p")
        .arg(port.to_string())
        .arg(tty)
        .arg(format!("root@{address}"));
    Ok((ssh, hosts))
}

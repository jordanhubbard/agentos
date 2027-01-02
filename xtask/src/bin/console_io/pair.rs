// SPDX-License-Identifier: BSD-2-Clause
//! Operator access to a short-lived saved pair. No placement credentials.
use super::{
    client, input,
    inventory::{inventory, loopback, Member},
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    io::{IsTerminal, Read},
    path::Path,
    process::{ExitCode, Stdio},
};
use xtask::media_transfer::private_parent;

fn read(path: &Path, limit: u64) -> Result<String> {
    let mut text = String::new();
    input(path, limit)?
        .take(limit + 1)
        .read_to_string(&mut text)?;
    ensure!(text.len() as u64 <= limit, "oversized operator input");
    Ok(text)
}

fn select(raw: &str, role: &str) -> Result<Member> {
    let index = match role {
        "arm-runtime" => 0,
        "pc-runtime" => 1,
        _ => bail!("expected arm-runtime or pc-runtime"),
    };
    let mut pool = inventory(raw)?;
    ensure!(pool.len() == 2, "expected both managers");
    let parent = Path::new(&pool[0].identity)
        .parent()
        .context("missing operator directory")?;
    for (manager, name) in pool.iter().zip(["arm-runtime", "pc-runtime"]) {
        ensure!(
            manager.address == loopback()
                && manager.boot == manager.boot.to_ascii_lowercase()
                && Path::new(&manager.identity) == parent.join(name)
                && Path::new(&manager.known_hosts) == parent.join(name).with_extension("pin"),
            "unexpected operator endpoint"
        );
    }
    Ok(pool.swap_remove(index))
}

fn reviewed_boot(boot: &str) -> Result<()> {
    ensure!(
        std::env::var("PAIR_BOOT").as_deref() == Ok(boot),
        "PAIR_BOOT must match the current role boot"
    );
    Ok(())
}

pub(super) fn run(state: &Path, role: &str, operation: &str) -> Result<ExitCode> {
    let session = state.join("session.json");
    private_parent(&session)?;
    let manager = select(&read(&session, 16384)?, role)?;
    let key = Path::new(&manager.identity);
    let parent = private_parent(key)?;
    ensure!(
        parent.canonicalize()? == parent,
        "noncanonical operator directory"
    );
    let pin = read(Path::new(&manager.known_hosts), 4096)?;
    let host = pin
        .strip_prefix(&format!("[127.0.0.1]:{} ", manager.port))
        .context("wrong manager host pin")?;
    let raw = operation == "capture-reviewed";
    let console = raw || matches!(operation, "console" | "console-next");
    let mut cursor = Vec::new();
    if console {
        if raw {
            ensure!(
                !std::io::stdout().is_terminal(),
                "redirect raw console frames to a private file"
            );
        }
        if operation != "console" {
            reviewed_boot(&manager.boot)?;
        }
        // First archive frame uses schema 1. Every continuation and
        // both escaped snapshot commands require the schema 2 cursor.
        if !raw || std::env::var_os("PAIR_OFFSET").is_some() {
            let offset = if operation == "console" {
                "0".to_owned()
            } else {
                std::env::var("PAIR_OFFSET").context("set PAIR_OFFSET to the previous next byte")?
            };
            cursor = vec![manager.boot.clone(), offset];
        }
    }
    if operation == "shell-reviewed" {
        reviewed_boot(&manager.boot)?;
    }
    let shell = matches!(operation, "shell" | "shell-reviewed");
    let action = match operation {
        _ if console => super::capture(&cursor)?,
        _ if shell => "exec /bin/sh -i".to_owned(),
        "stop" => {
            reviewed_boot(&manager.boot)?;
            "echo ready".to_owned()
        }
        "status" => "echo ready".to_owned(),
        _ => bail!("expected shell, shell-reviewed, console, console-next, capture-reviewed, status or stop"),
    };
    let (mut ssh, _hosts) = client(
        "127.0.0.1",
        manager.port,
        key,
        host,
        if shell { "-tt" } else { "-T" },
    )?;
    // Check identity in the very session used for the operation. All
    // interpolated tokens passed the fixed role and UUID grammars above.
    ssh.arg(format!("test \"$(id -u)\" = 0 && test \"$(cat /proc/sys/kernel/random/boot_id)\" = '{}' && test \"$(cat /etc/stage)\" = '{role}' && {action}", manager.boot));
    if shell {
        return Ok(ExitCode::from(ssh.status()?.code().unwrap_or(255) as u8));
    }
    if console {
        ssh.stdin(Stdio::null());
        return super::capture_reply(ssh, &cursor, !raw, Some(&manager.boot));
    }
    let mut child = ssh.stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
    let mut reply = Vec::new();
    let read = child.stdout.take().unwrap().take(7).read_to_end(&mut reply);
    let status = child.wait()?;
    ensure!(
        status.success() && read? == 6 && reply == b"ready\n",
        "manager identity check failed"
    );
    let mut result = serde_json::json!({"role":role,"boot":manager.boot,"root":true});
    if operation == "stop" {
        let socket = std::os::unix::net::UnixDatagram::unbound()?;
        socket.set_nonblocking(true)?;
        ensure!(
            socket.send_to(manager.boot.as_bytes(), parent.join("stop.sock"))?
                == manager.boot.len()
        );
        result["stop_requested"] = true.into();
    }
    println!("{}", result);
    Ok(ExitCode::SUCCESS)
}

#[test]
fn require_exact_local_pair() -> Result<()> {
    use serde_json::json;
    let pool = json!([
        {"identity":"/tmp/test/arm-runtime","known_hosts":"/tmp/test/arm-runtime.pin","boot":"12345678-1234-1234-1234-123456789012","port":1234},
        {"identity":"/tmp/test/pc-runtime","known_hosts":"/tmp/test/pc-runtime.pin","boot":"22345678-1234-1234-1234-123456789012","port":1235}
    ]);
    let raw = pool.to_string();
    assert_eq!(select(&raw, "arm-runtime")?.port, 1234);
    assert_eq!(select(&raw, "pc-runtime")?.port, 1235);
    assert!(select(&raw, "runtime").is_err());
    for bad in [
        format!("{raw}{raw}"),
        json!([pool[0]]).to_string(),
        json!([pool[1], pool[0]]).to_string(),
        raw.replace("1235", "1234"),
        raw.replace("1235", "1.5"),
        raw.replace("22345678", "12345678"),
        raw.replace("22345678", "2234567'"),
        raw.replace("pc-runtime.pin", "arm-runtime.pin"),
        raw.replace("/tmp/test/pc", "/other/test/pc"),
        raw.replace("/tmp/test/", "/tmp/%h/"),
        raw.replace("\"port\":1235", "\"address\":\"10.0.2.15\",\"port\":1235"),
    ] {
        assert!(select(&bad, "arm-runtime").is_err(), "{bad}");
    }
    Ok(())
}

#[test]
fn session_must_be_private_regular_input() -> Result<()> {
    use std::{
        fs,
        os::unix::fs::{symlink, PermissionsExt},
        process::Command,
    };
    let root = tempfile::tempdir()?;
    fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700))?;
    let session = root.path().join("session.json");
    let check = || {
        run(root.path(), "pc-runtime", "status")
            .unwrap_err()
            .to_string()
    };
    assert!(Command::new("mkfifo").arg(&session).status()?.success());
    assert!(check().contains("private regular input"));
    fs::remove_file(&session)?;
    let file = root.path().join("other");
    fs::write(&file, "[]")?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600))?;
    symlink(&file, &session)?;
    assert!(run(root.path(), "pc-runtime", "status").is_err());
    fs::remove_file(&session)?;
    fs::rename(file, &session)?;
    fs::set_permissions(&session, fs::Permissions::from_mode(0o644))?;
    assert!(check().contains("private regular input"));
    fs::set_permissions(&session, fs::Permissions::from_mode(0o600))?;
    fs::write(&session, vec![0; 16385])?;
    assert!(check().contains("private regular input"));
    Ok(())
}

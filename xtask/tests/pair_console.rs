// SPDX-License-Identifier: BSD-2-Clause
//! Opt-in test against an installed pair with a quiet, published debug window.
#![cfg(target_os = "linux")]
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::process::{Command, Output};

fn operator(role: &str, operation: &str, boot: &str, offset: &str) -> Result<Command> {
    let mut command = Command::new("/usr/bin/timeout");
    command
        .args(["-k", "2", "15", env!("CARGO_BIN_EXE_agentos-ssh"), "--pair"])
        .arg(std::env::var_os("PAIR_STATE").context("set PAIR_STATE")?)
        .args([role, operation])
        .env_remove("PAIR_BOOT")
        .env_remove("PAIR_OFFSET");
    if !boot.is_empty() {
        command.env("PAIR_BOOT", boot);
    }
    if !offset.is_empty() {
        command.env("PAIR_OFFSET", offset);
    }
    Ok(command)
}

fn read(role: &str, operation: &str, boot: &str, offset: &str) -> Result<Output> {
    Ok(operator(role, operation, boot, offset)?.output()?)
}

fn text(output: Output) -> Result<String> {
    ensure!(
        output.status.success(),
        "operator failed: {}",
        output.status
    );
    Ok(String::from_utf8(output.stdout)?)
}

const ROLES: [&str; 2] = ["arm-runtime", "pc-runtime"];

fn current_boots() -> Result<Vec<String>> {
    let mut boots = Vec::new();
    for role in ROLES {
        let status: Value = serde_json::from_str(&text(read(role, "status", "", "")?)?)?;
        ensure!(status["role"] == role && status["root"] == true);
        boots.push(status["boot"].as_str().context("missing boot")?.to_owned());
    }
    ensure!(boots[0] != boots[1]);
    Ok(boots)
}

#[test]
#[ignore = "requires serve-qemu-pair with stable console data on both roles"]
fn resume() -> Result<()> {
    let boots = current_boots()?;
    for (i, role) in ROLES.into_iter().enumerate() {
        let boot = &boots[i];
        let full = text(read(role, "console", "ignored", "invalid")?)?;
        let (header, body) = full.split_once('\n').context("missing frame")?;
        let end = header
            .strip_prefix(&format!("collector={boot} first=0 next="))
            .and_then(|s| s.strip_suffix(" skipped=0"))
            .context("unexpected loss or identity")?
            .parse::<u64>()?;
        let (_, suffix) = body.split_once('\n').context("missing payload")?;
        let first = u64::from_str_radix(suffix.get(..16).context("expected second row")?, 16)?;
        ensure!(first > 0 && first < end);
        for (offset, expected) in [(0, body), (first, suffix), (end, "")] {
            let reply = text(read(role, "console-next", boot, &offset.to_string())?)?;
            ensure!(
                reply
                    == format!("collector={boot} first={offset} next={end} skipped=0\n{expected}"),
                "different suffix for {role} at {offset}"
            );
        }
        for (id, offset, reason) in [
            ("", "0", "PAIR_BOOT"),
            (&boots[1 - i], "0", "PAIR_BOOT"),
            ("00000000-0000-0000-0000-000000000000", "0", "PAIR_BOOT"),
            (boot, "", "PAIR_OFFSET"),
            (boot, "01", "invalid offset"),
            (boot, "18446744073709551616", "too large"),
            (boot, "18446744073709551615", "cursor beyond console end"),
        ] {
            let refused = read(role, "console-next", id, offset)?;
            ensure!(
                refused.status.code() == Some(1)
                    && refused.stdout.is_empty()
                    && String::from_utf8_lossy(&refused.stderr).contains(reason),
                "expected {reason} refusal for {role}, offset {offset:?}, got {}",
                refused.status
            );
        }
        println!("{role} first={first} end={end} exact suffix, empty end and seven refusals");
    }
    Ok(())
}

#[test]
#[ignore = "requires serve-qemu-pair with both SSH managers"]
fn reviewed_shell() -> Result<()> {
    use std::{io::Write, process::Stdio};
    let boots = current_boots()?;
    for (i, role) in ROLES.into_iter().enumerate() {
        for id in ["", &boots[1 - i], "00000000-0000-0000-0000-000000000000"] {
            let denied = read(role, "shell-reviewed", id, "")?;
            ensure!(
                denied.status.code() == Some(1)
                    && denied.stdout.is_empty()
                    && String::from_utf8_lossy(&denied.stderr).contains("PAIR_BOOT"),
                "missing reviewed boot refusal for {role}"
            );
        }
        let boot = &boots[i];
        let mut child = operator(role, "shell-reviewed", boot, "")?
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let sent = child.stdin.take().unwrap().write_all(
            b"test -t 0 && test -t 1 && printf 'verified %s %s %s\\n' \"$(id -u)\" \"$(cat /etc/stage)\" \"$(cat /proc/sys/kernel/random/boot_id)\"\nexit\n"
        );
        let reply = child.wait_with_output()?;
        sent?;
        let body = text(reply)?;
        let expected = format!("verified 0 {role} {boot}");
        ensure!(
            body.lines().filter(|line| *line == expected).count() == 1,
            "missing or ambiguous root PTY proof for {role}"
        );
        println!("{role} reviewed root PTY and three boot refusals");
    }
    Ok(())
}

fn watcher(dir: &std::path::Path, role: &str, boot: &str, samples: u16) -> Result<Command> {
    let binary = match std::env::var_os("PAIR_CLIENTS") {
        Some(path) => std::path::PathBuf::from(path).join("agentos-console"),
        None => env!("CARGO_BIN_EXE_agentos-console").into(),
    };
    let mut cmd = Command::new(binary);
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env(
            "PAIR_STATE",
            std::env::var_os("PAIR_STATE").context("set PAIR_STATE")?,
        )
        .env("PAIR_ROLE", role)
        .env("PAIR_BOOT", boot)
        .env("MGMT_ARCHIVE", dir)
        .env("MGMT_SAMPLES", samples.to_string())
        .env("MGMT_INTERVAL_SECONDS", "1");
    Ok(cmd)
}

fn refuse(cmd: &mut Command, reason: &str) -> Result<()> {
    let out = cmd.output()?;
    ensure!(
        out.status.code() == Some(1)
            && out.stdout.is_empty()
            && String::from_utf8_lossy(&out.stderr).contains(reason),
        "missing refusal {reason}"
    );
    Ok(())
}

#[test]
#[ignore = "requires serve-qemu-pair with both SSH managers"]
fn watch() -> Result<()> {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let boots = current_boots()?;
    let scratch = tempfile::tempdir()?;
    for (i, role) in ROLES.into_iter().enumerate() {
        let boot = &boots[i];
        let start = scratch.path().join(role);
        let mut child = watcher(&start, role, boot, 2)?
            .arg("--pair-watch")
            .env("MGMT_INTERVAL_SECONDS", "60")
            .stdout(Stdio::piped())
            .spawn()?;
        // A row is published only after the SSH child was reaped and
        // frame 000 installed. Stop during the pause before request two.
        let mut line = String::new();
        let read = BufReader::new(child.stdout.take().unwrap()).read_line(&mut line);
        let _ = child.kill();
        let status = child.wait()?;
        ensure!(
            read? > 0 && !status.success(),
            "no completed prefix for {role}"
        );
        let first: Value = serde_json::from_str(&line)?;
        ensure!(first["boot_id"] == *boot && first["length"].as_u64().unwrap_or(0) > 0);
        let pin = first["archive_sha256"].as_str().context("prefix digest")?;
        let audit: Value = serde_json::from_str(&text(
            watcher(&start, role, boot, 1)?
                .arg("--audit")
                .env("MGMT_ARCHIVE_SHA256", pin)
                .output()?,
        )?)?;
        ensure!(audit["pin_verified"] == true && audit["next"] == first["next"]);
        let last = audit["last_sha256"].as_str().context("last digest")?;
        let prior = start.join("000");
        let resumed = start.with_extension("resume");
        let resume = |id: &str| -> Result<Command> {
            let mut cmd = watcher(&resumed, role, id, 2)?;
            cmd.env("MGMT_PREVIOUS", &prior)
                .env("MGMT_PREVIOUS_SHA256", last);
            Ok(cmd)
        };
        refuse(
            resume(&boots[1 - i])?.arg("--pair-watch"),
            "different prior boot",
        )?;
        refuse(
            resume(boot)?
                .env_remove("MGMT_PREVIOUS_SHA256")
                .arg("--pair-watch"),
            "pin the previous",
        )?;
        refuse(
            resume(boot)?
                .env("MGMT_PREVIOUS_SHA256", "0".repeat(64))
                .arg("--pair-watch"),
            "prior frame digest mismatch",
        )?;
        refuse(
            resume(boot)?.env("PAIR_OFFSET", "0").arg("--pair-watch"),
            "cursor from MGMT_PREVIOUS",
        )?;
        ensure!(!resumed.exists());
        let stale = start.with_extension("stale");
        refuse(
            watcher(&stale, role, &boots[1 - i], 1)?.arg("--pair-watch"),
            "management SSH failed",
        )?;
        ensure!(stale.read_dir()?.count() == 0);
        let rows = text(resume(boot)?.arg("--pair-watch").output()?)?;
        let rows: Vec<Value> = rows
            .lines()
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()?;
        ensure!(
            rows.len() == 2
                && rows
                    .iter()
                    .all(|r| r["boot_id"] == *boot && r["skipped"] == 0)
                && rows[0]["offset"] == first["next"]
                && rows[1]["offset"] == rows[0]["next"]
        );
        let final_pin = rows[1]["archive_sha256"]
            .as_str()
            .context("resume digest")?;
        refuse(resume(boot)?.arg("--pair-watch"), "new absolute archive")?;
        refuse(
            resume(boot)?
                .env("MGMT_ARCHIVE_SHA256", "0".repeat(64))
                .arg("--audit"),
            "watch digest mismatch",
        )?;
        let summary: Value = serde_json::from_str(&text(
            resume(boot)?
                .arg("--audit")
                .env("MGMT_ARCHIVE_SHA256", final_pin)
                .output()?,
        )?)?;
        ensure!(
            summary["pin_verified"] == true
                && summary["boot_id"] == *boot
                && summary["start"] == first["next"]
                && summary["next"] == rows[1]["next"]
                && summary["skipped"] == 0
        );
        println!(
            "{role} verified prefix through {}, two resumed samples through {}, seven refusals",
            first["next"], summary["next"]
        );
    }
    Ok(())
}

#[test]
fn pair_watch_refuses_ambiguous_inputs_before_creating_an_archive() -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::io::Write;

    let root = tempfile::tempdir()?;
    let dest = root.path().join("new");
    let mut prior = tempfile::NamedTempFile::new_in(root.path())?;
    let bytes = include_bytes!("../../docs/qualification/jan01/ssh-access/observer/a0");
    prior.write_all(bytes)?;
    let pin = format!("{:x}", Sha256::digest(bytes));
    let start = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentos-console"));
        cmd.env_clear()
            .arg("--pair-watch")
            .env("MGMT_ARCHIVE", &dest)
            .env("MGMT_SAMPLES", "1")
            .env("MGMT_INTERVAL_SECONDS", "1")
            .env("PAIR_STATE", root.path())
            .env("PAIR_BOOT", "00000000-0000-0000-0000-000000000000")
            .env("PAIR_ROLE", "pc-runtime");
        cmd
    };
    for (var, value, reason) in [
        ("PAIR_BOOT", "bad", "invalid pair selection"),
        ("PAIR_ROLE", "arm-installer", "invalid pair selection"),
        ("PAIR_STATE", "relative", "invalid pair selection"),
        ("PAIR_OFFSET", "0", "cursor from MGMT_PREVIOUS"),
        ("MGMT_USB", "0:adapter", "cursor from MGMT_PREVIOUS"),
        ("MGMT_SAMPLES", "257", "1 to 256 samples"),
        ("MGMT_INTERVAL_SECONDS", "0", "1 to 60 seconds"),
    ] {
        refuse(start().env(var, value), reason)?;
    }
    refuse(
        start().env("MGMT_PREVIOUS", prior.path()),
        "pin the previous",
    )?;
    refuse(
        start()
            .env("MGMT_PREVIOUS", prior.path())
            .env("MGMT_PREVIOUS_SHA256", pin),
        "different prior boot",
    )?;
    ensure!(!dest.exists());
    Ok(())
}

#[path = "pair_console/transport.rs"]
mod transport;

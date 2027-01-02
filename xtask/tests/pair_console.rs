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

// SPDX-License-Identifier: BSD-2-Clause
//! Text frontend only. The provision guardian owns staging and verification.
use super::provision::capacity;
use crate::media_capacity::{PC99_MIN, PI5B_MIN, SETUP_MIN as BASE};
use anyhow::{ensure, Result};
use std::io::{self, BufRead, Read, Write};
mod keyboard;
mod ssh;

#[derive(Debug, PartialEq)]
struct Plan {
    pc: u64,
    pi: u64,
    setup: Option<u64>,
    ssh: bool,
    control: bool,
}

fn ask(input: &mut impl BufRead, out: &mut impl Write, prompt: &str) -> Result<String> {
    write!(out, "{prompt} ")?;
    out.flush()?;
    let mut line = String::new();
    input.take(64).read_line(&mut line)?;
    ensure!(line.ends_with('\n'), "incomplete or oversized response");
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn plan(input: &mut impl BufRead, out: &mut impl Write) -> Result<Option<Plan>> {
    writeln!(out, "agentOS  |  Diagnostic boot media\n\n  1  Prepare HP UEFI and Raspberry Pi 5B images\n  2  Include a 128 MiB x86-64 UEFI keyboard installer\n  3  Include a keyboard installer sized for a separate USB drive\n  4  Build a private x86-64 UEFI SSH installer for a separate USB drive\n  5  Private SSH installer with Pi 5B UART control (trusted cable only)\n  q  Quit\n\nCreates new files only. No physical write or cluster installation.")?;
    let choice = match ask(input, out, "Choice [q]:")?.as_str() {
        "" | "q" => return Ok(None),
        "1" => 1,
        "2" => 2,
        "3" => 3,
        "4" => 4,
        "5" => 5,
        _ => anyhow::bail!("unknown choice"),
    };
    writeln!(
        out,
        "Use exact capacities in bytes for disks with 512-byte logical sectors."
    )?;
    let pc = capacity(&ask(input, out, "HP UEFI (PC99):")?, PC99_MIN)?;
    let pi = capacity(&ask(input, out, "Pi 5B:")?, PI5B_MIN)?;
    let setup = match choice {
        1 => None,
        2 => Some(BASE),
        _ => Some(capacity(
            &ask(input, out, "Separate installer USB drive:")?,
            BASE,
        )?),
    };
    writeln!(out, "\nReview     HP GPT {pc} bytes   |   Pi MBR {pi} bytes\nOutput     New boot-disks directory under _build/evidence\nHardware   Physical boot remains unverified")?;
    let control = choice == 5;
    let ssh = choice == 4 || control;
    if ssh {
        writeln!(out, "Setup      {} bytes, private root SSH shell on installer only\nOutput     SSH_MENU_OUT = {:?}\nWarning    Protect operator key and disk. Never publish either.", setup.unwrap(),std::env::var_os("SSH_MENU_OUT"))?;
        let confirm = if control {
            writeln!(out,"Pi 5B     rpi5b_2gb control. Anyone on the debug UART can start and stop agents without login.\n           Isolate the cable. SSH does not protect this port or the bootloader.")?;
            "BUILD SSH CONTROL"
        } else {
            "BUILD SSH"
        };
        if ask(
            input,
            out,
            &format!("Type {confirm} to create new credentials, anything else cancels:"),
        )? != confirm
        {
            return Ok(None);
        }
        return Ok(Some(Plan {
            pc,
            pi,
            setup,
            ssh,
            control,
        }));
    }
    if let Some(bytes) = setup {
        writeln!(out,"Setup      {bytes} bytes, local keyboard disk, no SSH keys\nChecks     Write and read back both virtual USB disks in QEMU, then verify the transfer")?;
    }
    Ok((ask(
        input,
        out,
        "Type BUILD to prepare the selected images, anything else cancels:",
    )? == "BUILD")
        .then_some(Plan {
            pc,
            pi,
            setup,
            ssh,
            control,
        }))
}

pub fn run() -> Result<()> {
    let Some(plan) = plan(&mut io::stdin().lock(), &mut io::stdout().lock())? else {
        println!("Cancelled. No images created.");
        return Ok(());
    };
    let Plan {
        pc,
        pi,
        setup,
        ssh,
        control,
    } = plan;
    if setup.is_some() {
        keyboard::preflight()?;
        if ssh {
            ssh::destination()?;
        }
    }
    let staged;
    let path = |key| std::env::var_os(key).map(std::path::PathBuf::from);
    let pair = match (path("PAIR_INPUT"), path("PC_REBUILT"), path("PI_REBUILT")) {
        (Some(pair), None, None) => pair,
        (None, Some(pc), Some(pi)) => {
            ensure!(
                pc.is_absolute() && pi.is_absolute(),
                "expected absolute rebuild paths"
            );
            staged = super::provision::rebuilt_pair(&pc, &pi, control)?;
            staged.path().to_owned()
        }
        _ => anyhow::bail!("set either PAIR_INPUT alone or both PC_REBUILT and PI_REBUILT"),
    };
    ensure!(
        std::path::Path::new(&pair).is_absolute(),
        "expected absolute PAIR_INPUT"
    );
    let mut command = std::process::Command::new(std::env::current_exe()?);
    command
        .args(["qualify", "provision"])
        .env("PAIR_INPUT", &pair)
        .env_remove("AOS_EFI_PROVISION")
        .env("AOS_PI_CONTROL", if control { "1" } else { "0" })
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .env("PC99_BYTES", pc.to_string())
        .env("PI5B_BYTES", pi.to_string());
    if let Some(size) = setup {
        return keyboard::build(command, &plan, size, &pair.join("arm/virtboot.bin"));
    }
    let result = command.status()?;
    ensure!(result.success(), "media preparation failed ({result})");
    println!("Verified both images. See boot-disks in the evidence directory above.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn control_requires_separate_review() -> Result<()> {
        for (choice, answer, expected) in [
            (5, "BUILD SSH", None),
            (5, "BUILD", None),
            (4, "BUILD SSH CONTROL", None),
            (5, "BUILD SSH CONTROL", Some(true)),
            (4, "BUILD SSH", Some(false)),
        ] {
            let mut out = Vec::new();
            let input = format!("{choice}\n136315392\n251659776\n201327104\n{answer}\n");
            let result = plan(&mut input.as_bytes(), &mut out)?;
            assert_eq!(
                result.map(|p| {
                    assert!(p.ssh);
                    p.control
                }),
                expected
            );
            let text = String::from_utf8(out)?;
            if choice == 5 {
                let warning = text.find("without login").unwrap();
                assert!(text.find("private root SSH").unwrap() < warning);
                assert!(warning < text.find("Type BUILD SSH CONTROL").unwrap());
            }
        }
        Ok(())
    }

    #[test]
    fn checked_receipt_follows_review() -> Result<()> {
        use super::super::provision::reviewed_record;
        for (input, expected) in [
            (
                include_str!("../../../docs/qualification/jan01/pi-primary/provision.json"),
                "1",
            ),
            (
                include_str!("../../../docs/qualification/jan01/ssh-menu/fitted/provision.json"),
                "0",
            ),
        ] {
            let receipt = serde_json::from_str(input)?;
            for selected in ["0", "1"] {
                let mode = Some(std::ffi::OsStr::new(selected));
                assert_eq!(
                    reviewed_record(&receipt, "pi5b", mode).is_ok(),
                    selected == expected
                );
                reviewed_record(&receipt, "pc99", mode)?;
            }
        }
        Ok(())
    }

    #[test]
    fn explicit_review_only() {
        let run = |s: &str| plan(&mut s.as_bytes(), &mut Vec::new());
        for s in [
            "",
            "2\n",
            "3\n",
            "3\n8000000000\n16000000000\n134217727\nBUILD\n",
            "3\n8000000000\n16000000000\n134217729\nBUILD\n",
            "4\n",
            "1\n512\n",
            "1\n8000000001\n",
            "1\n8000000000\n16000000000\nBUILD",
            &"1".repeat(80),
        ] {
            assert!(run(s).is_err());
        }
        assert_eq!(
            run("3\n8000000000\n16000000000\n134218240\nBUILD\n")
                .unwrap()
                .unwrap()
                .setup,
            Some(BASE + 512)
        );
        assert_eq!(
            run("2\n8000000000\n16000000000\nBUILD\n").unwrap(),
            Some(Plan {
                pc: 8000000000,
                pi: 16000000000,
                setup: Some(BASE),
                ssh: false,
                control: false
            })
        );
        for s in [
            "2\n8000000000\n16000000000\nno\n",
            "q\n",
            "\n",
            "1\n8000000000\n16000000000\nyes\n",
        ] {
            assert_eq!(run(s).unwrap(), None);
        }
        assert_eq!(
            run("1\r\n8000000000\n16000000000\nBUILD\n").unwrap(),
            Some(Plan {
                pc: 8000000000,
                pi: 16000000000,
                setup: None,
                ssh: false,
                control: false
            })
        );
    }
}

// SPDX-License-Identifier: BSD-2-Clause
//! Text frontend only. The provision guardian owns staging and verification.
use super::provision::{capacity, WrittenProfile};
use crate::media_capacity::{PC99_MIN, PI5B_MIN, SETUP_MIN as BASE};
use crate::media_inventory::Inventory;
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
    profile: WrittenProfile,
}

fn ask(input: &mut impl BufRead, out: &mut impl Write, prompt: &str) -> Result<String> {
    write!(out, "{prompt} ")?;
    out.flush()?;
    let mut line = String::new();
    input.take(64).read_line(&mut line)?;
    ensure!(line.ends_with('\n'), "incomplete or oversized response");
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn load_inventory(path: &std::path::Path) -> Result<Inventory> {
    use std::os::unix::fs::OpenOptionsExt;
    ensure!(
        path.is_absolute(),
        "set MEDIA_INVENTORY to an absolute file path"
    );
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && (1..=4096).contains(&meta.len()),
        "expected a small regular inventory file"
    );
    let mut bytes = Vec::new();
    file.take(meta.len() + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 == meta.len(), "inventory length changed");
    Inventory::parse(&bytes)
}

fn plan(
    input: &mut impl BufRead,
    out: &mut impl Write,
    inventory: Option<&std::path::Path>,
) -> Result<Option<Plan>> {
    writeln!(out, "agentOS  |  Diagnostic boot media\n\n  1  Prepare HP UEFI and Raspberry Pi 5B images\n  2  Include a 128 MiB x86-64 UEFI keyboard installer\n  3  Include a keyboard installer sized for a separate USB drive\n  4  Build a private x86-64 UEFI SSH installer for a separate USB drive\n  5  Private SSH installer with Pi 5B UART control (trusted cable only)\n  6  Keyboard installer with HP local F10 then F6 startup and Pi diagnostic\n  7  Private SSH installer with HP local F10 then F6 startup and Pi diagnostic\n  q  Quit\n\nCreates new files only. No physical write or cluster installation.")?;
    if inventory.is_some() {
        writeln!(out, "MEDIA_INVENTORY set. Use i3, i4, i5, i6 or i7 for the corresponding option with imported sizes, or q to cancel.")?;
    }
    let answer = ask(input, out, "Choice [q]:")?;
    let choice = match answer.as_str() {
        "" | "q" => return Ok(None),
        "i3" if inventory.is_some() => 3,
        "i4" if inventory.is_some() => 4,
        "i5" if inventory.is_some() => 5,
        "i7" if inventory.is_some() => 7,
        "i6" if inventory.is_some() => 6,
        _ if inventory.is_some() => anyhow::bail!("unset MEDIA_INVENTORY for manual entry"),
        "1" => 1,
        "2" => 2,
        "3" => 3,
        "4" => 4,
        "5" => 5,
        "6" => 6,
        "7" => 7,
        _ => anyhow::bail!("unknown choice"),
    };
    let (pc, pi, setup) = if let Some(path) = inventory {
        let inv = load_inventory(path)?;
        writeln!(out, "Imported sizes only. Verify each role against the original inventory. Devices are not rechecked.")?;
        for (role, disk) in [("HP", &inv.pc99), ("Pi", &inv.pi5b), ("Setup", &inv.setup)] {
            writeln!(
                out,
                "{role:6} {} USB {} seq {} {} bytes",
                disk.path, disk.serial, disk.sequence, disk.bytes
            )?;
        }
        (inv.pc99.bytes, inv.pi5b.bytes, Some(inv.setup.bytes))
    } else {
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
        (pc, pi, setup)
    };
    writeln!(out, "\nReview     HP GPT {pc} bytes   |   Pi MBR {pi} bytes\nOutput     New boot-disks directory under _build/evidence\nHardware   Physical boot remains unverified")?;
    let profile = match choice {
        5 => WrittenProfile::PiControl,
        6 | 7 => WrittenProfile::LocalKeys,
        _ => WrittenProfile::Diagnostic,
    };
    let control = profile == WrittenProfile::PiControl;
    let ssh = matches!(choice, 4 | 5 | 7);
    if profile == WrittenProfile::LocalKeys {
        writeln!(out,"HP startup requires F10 then F6 within 12 seconds on each boot. Local intent only. Anyone controlling the firmware keyboard can start the diagnostic.")?;
    }
    if ssh {
        writeln!(out, "Setup      {} bytes, private root SSH shell on installer only\nOutput     SSH_MENU_OUT = {:?}\nWarning    Protect operator key and disk. Never publish either.", setup.unwrap(),std::env::var_os("SSH_MENU_OUT"))?;
        let confirm = if control {
            writeln!(out,"Pi 5B     rpi5b_2gb control. Anyone on the debug UART can start and stop agents without login.\n           Isolate the cable. SSH does not protect this port or the bootloader.")?;
            "BUILD SSH CONTROL"
        } else if profile == WrittenProfile::LocalKeys {
            writeln!(
                out,
                "SSH observes the PC display through a separate bridge. Press the keys locally."
            )?;
            "BUILD SSH LOCAL KEYS"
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
            profile,
        }));
    }
    if let Some(bytes) = setup {
        writeln!(out,"Setup      {bytes} bytes, local keyboard disk, no SSH keys\nChecks     Write and read back both virtual USB disks in QEMU, then verify the transfer")?;
    }
    let confirm = if profile == WrittenProfile::LocalKeys {
        "BUILD LOCAL KEYS"
    } else {
        "BUILD"
    };
    Ok((ask(
        input,
        out,
        &format!("Type {confirm} to prepare the selected images, anything else cancels:"),
    )? == confirm)
        .then_some(Plan {
            pc,
            pi,
            setup,
            ssh,
            profile,
        }))
}

pub fn run() -> Result<()> {
    let inventory = std::env::var_os("MEDIA_INVENTORY").map(std::path::PathBuf::from);
    let Some(plan) = plan(
        &mut io::stdin().lock(),
        &mut io::stdout().lock(),
        inventory.as_deref(),
    )?
    else {
        println!("Cancelled. No images created.");
        return Ok(());
    };
    let Plan {
        pc,
        pi,
        setup,
        ssh,
        profile,
    } = plan;
    let keys = profile == WrittenProfile::LocalKeys;
    let control = profile == WrittenProfile::PiControl;
    if setup.is_some() {
        keyboard::preflight()?;
        if ssh {
            ssh::destination()?;
        }
    }
    let staged;
    let path = |key| std::env::var_os(key).map(std::path::PathBuf::from);
    let pair = match (path("PAIR_INPUT"), path("PC_REBUILT"), path("PI_REBUILT")) {
        (Some(pair), None, None) if !keys => pair,
        (Some(_), None, None) => {
            anyhow::bail!("local keys require PC_REBUILT=consent.raw and PI_REBUILT")
        }
        (None, Some(pc), Some(pi)) => {
            ensure!(
                pc.is_absolute() && pi.is_absolute(),
                "expected absolute rebuild paths"
            );
            staged = super::provision::rebuilt_pair(&pc, &pi, profile)?;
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
    if keys {
        command.env("AOS_EFI_PROVISION", "local-keys");
    }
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
    const CAPTURE: &str = include_str!("../../../docs/qualification/jan02/usb-plan/plan.json");
    #[test]
    fn imported_review_preserves_mode_and_confirmation() -> Result<()> {
        let file = tempfile::NamedTempFile::new()?;
        std::fs::write(file.path(), CAPTURE)?;
        for (choice, confirm) in [
            (3, "BUILD"),
            (4, "BUILD SSH"),
            (5, "BUILD SSH CONTROL"),
            (6, "BUILD LOCAL KEYS"),
            (7, "BUILD SSH LOCAL KEYS"),
        ] {
            for answer in [
                "",
                "BUILD",
                "BUILD SSH",
                "BUILD SSH CONTROL",
                "BUILD LOCAL KEYS",
                "BUILD SSH LOCAL KEYS",
            ] {
                let text = format!("i{choice}\n{answer}\n");
                let mut output = Vec::new();
                let imported = plan(&mut text.as_bytes(), &mut output, Some(file.path()))?;
                let manual = format!("{choice}\n201327104\n136315904\n251660288\n{answer}\n");
                assert_eq!(
                    imported,
                    plan(&mut manual.as_bytes(), &mut Vec::new(), None)?
                );
                assert_eq!(imported.is_some(), answer == confirm);
                let output = String::from_utf8(output)?;
                let review = output.split_once(&format!("Type {confirm} ")).unwrap().0;
                for row in [
                    "HP     /dev/sdc USB THREE seq 13 201327104 bytes",
                    "Pi     /dev/sda USB ONE seq 11 136315904 bytes",
                    "Setup  /dev/sdb USB TWO seq 12 251660288 bytes",
                ] {
                    assert!(review.contains(row), "{review}");
                }
            }
        }
        assert!(plan(&mut &b"3\n"[..], &mut Vec::new(), Some(file.path())).is_err());
        assert!(plan(&mut &b"i3\n"[..], &mut Vec::new(), None).is_err());
        Ok(())
    }

    #[test]
    fn refuse_ambiguous_or_unsafe_import_before_confirmation() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("inventory");
        for (from, to) in [
            ("THREE", "ONE"),
            ("THREE", "bad\\nserial"),
            ("sdc", "sda"),
            ("sdc", "sdc1"),
            (": 13,", ": 11,"),
            (": 13,", ": 0,"),
            ("201327104", "201327105"),
            ("136315904", "69206016"),
            ("251660288", "100663296"),
            ("true", "false"),
            ("\"schema\": 1", "\"schema\": 2"),
            ("\"schema\": 1", "\"schema\": 1, \"schema\": 1"),
            ("{", "{\"confirm\": \"BUILD\","),
        ] {
            assert!(CAPTURE.contains(from));
            std::fs::write(&path, CAPTURE.replacen(from, to, 1))?;
            let mut output = Vec::new();
            assert!(
                plan(&mut &b"i3\nBUILD\n"[..], &mut output, Some(&path)).is_err(),
                "{from}"
            );
            assert!(!String::from_utf8(output)?.contains("Type BUILD"));
        }
        std::fs::write(&path, format!("{CAPTURE}{}", " ".repeat(4096)))?;
        assert!(load_inventory(&path).is_err());
        std::fs::write(&path, CAPTURE)?;
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&path, &link)?;
        assert!(load_inventory(&link).is_err());
        assert!(load_inventory(dir.path()).is_err());
        Ok(())
    }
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
            let result = plan(&mut input.as_bytes(), &mut out, None)?;
            assert_eq!(
                result.map(|p| {
                    assert!(p.ssh);
                    p.profile == WrittenProfile::PiControl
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
        let run = |s: &str| plan(&mut s.as_bytes(), &mut Vec::new(), None);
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
                profile: WrittenProfile::Diagnostic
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
                profile: WrittenProfile::Diagnostic
            })
        );
    }
}

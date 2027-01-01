// SPDX-License-Identifier: BSD-2-Clause
//! Text frontend only. The provision guardian owns staging and verification.
use super::provision::capacity;
use anyhow::{ensure, Result};
use std::io::{self, BufRead, Read, Write};

fn ask(input: &mut impl BufRead, out: &mut impl Write, prompt: &str) -> Result<String> {
    write!(out, "{prompt} ")?;
    out.flush()?;
    let mut line = String::new();
    input.take(64).read_line(&mut line)?;
    ensure!(line.ends_with('\n'), "incomplete or oversized response");
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

fn plan(input: &mut impl BufRead, out: &mut impl Write) -> Result<Option<(u64, u64)>> {
    writeln!(out, "agentOS  |  Diagnostic boot media\n\n  1  Prepare HP UEFI and Raspberry Pi 5B images\n  q  Quit\n\nCreates new files only. No physical write, SSH manager or cluster installation.")?;
    match ask(input, out, "Choice [q]:")?.as_str() {
        "" | "q" => return Ok(None),
        "1" => (),
        _ => anyhow::bail!("unknown choice"),
    }
    writeln!(
        out,
        "Use exact capacities in bytes for disks with 512-byte logical sectors."
    )?;
    let pc = capacity(&ask(input, out, "HP UEFI (PC99):")?, 66 << 20)?;
    let pi = capacity(&ask(input, out, "Pi 5B:")?, 96 << 20)?;
    writeln!(out, "\nReview     HP GPT {pc} bytes   |   Pi MBR {pi} bytes\nOutput     New boot-disks directory under _build/evidence\nHardware   Physical boot remains unverified")?;
    Ok((ask(
        input,
        out,
        "Type BUILD to prepare both images, anything else cancels:",
    )? == "BUILD")
        .then_some((pc, pi)))
}

pub fn run() -> Result<()> {
    let Some((pc, pi)) = plan(&mut io::stdin().lock(), &mut io::stdout().lock())? else {
        println!("Cancelled. No images created.");
        return Ok(());
    };
    let staged;
    let path = |key| std::env::var_os(key).map(std::path::PathBuf::from);
    let pair = match (path("PAIR_INPUT"), path("PC_REBUILT"), path("PI_REBUILT")) {
        (Some(pair), None, None) => pair,
        (None, Some(pc), Some(pi)) => {
            ensure!(
                pc.is_absolute() && pi.is_absolute(),
                "expected absolute rebuild paths"
            );
            staged = super::provision::rebuilt_pair(&pc, &pi)?;
            staged.path().to_owned()
        }
        _ => anyhow::bail!("set either PAIR_INPUT alone or both PC_REBUILT and PI_REBUILT"),
    };
    ensure!(
        std::path::Path::new(&pair).is_absolute(),
        "expected absolute PAIR_INPUT"
    );
    let result = std::process::Command::new(std::env::current_exe()?)
        .args(["qualify", "provision"])
        .env("PAIR_INPUT", pair)
        .env_remove("AOS_EFI_PROVISION")
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .env("PC99_BYTES", pc.to_string())
        .env("PI5B_BYTES", pi.to_string())
        .status()?;
    ensure!(result.success(), "media preparation failed ({result})");
    println!("Verified both images. See boot-disks in the evidence directory above.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_review_only() {
        let run = |s: &str| plan(&mut s.as_bytes(), &mut Vec::new());
        for s in [
            "",
            "2\n",
            "1\n512\n",
            "1\n8000000001\n",
            "1\n8000000000\n16000000000\nBUILD",
            &"1".repeat(80),
        ] {
            assert!(run(s).is_err());
        }
        for s in ["q\n", "\n", "1\n8000000000\n16000000000\nyes\n"] {
            assert_eq!(run(s).unwrap(), None);
        }
        assert_eq!(
            run("1\r\n8000000000\n16000000000\nBUILD\n").unwrap(),
            Some((8000000000, 16000000000))
        );
    }
}

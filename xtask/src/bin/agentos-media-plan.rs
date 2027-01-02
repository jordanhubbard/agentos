// SPDX-License-Identifier: BSD-2-Clause
//! Inventory and full readback. The sibling agentos-readback must come from the same
//! trusted installation. Neither program accepts a write operation.
use anyhow::{ensure, Context, Result};
use std::{env, fs, path::Path, process::Command};
use xtask::media_capacity::{valid_capacity, PC99_MIN, PI5B_MIN, SETUP_MIN};
use xtask::media_inventory::{check_serial, device, Disk, Inventory};

fn checked_serial(line: &str, path: &str, bytes: u64, sequence: u64) -> Result<String> {
    let prefix = format!("  {path}  {bytes} bytes  USB ");
    let suffix = format!("  seq {sequence}\n");
    let serial = line
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_suffix(&suffix))
        .context("unexpected readback response")?;
    check_serial(serial)?;
    Ok(serial.to_owned())
}

fn inspect(tool: &Path, path: &str, minimum: u64, verify: bool) -> Result<Disk> {
    let sys = Path::new("/sys/block").join(device(path)?);
    let number =
        |attr| -> Result<u64> { Ok(fs::read_to_string(sys.join(attr))?.trim_end().parse()?) };
    let sequence = number("diskseq")?;
    let bytes = number("size")?
        .checked_mul(512)
        .context("sector count overflow")?;
    ensure!(
        sequence != 0 && valid_capacity(bytes, minimum),
        "invalid sequence or capacity for {path}"
    );
    let out = Command::new(tool)
        .args(["--inspect", path, &sequence.to_string(), &bytes.to_string()])
        .output()
        .context("cannot run sibling agentos-readback")?;
    let line = std::str::from_utf8(&out.stdout)?;
    let normalized;
    let line = if out.status.code() == Some(2) {
        ensure!(verify, "{path} is read-only");
        normalized = format!(
            "{}\n",
            line.strip_suffix("  read-only\n")
                .context("expected read-only indicator")?
        );
        &normalized
    } else {
        ensure!(out.status.success(), "USB inspection refused for {path}");
        line
    };
    let serial = checked_serial(line, path, bytes, sequence)?;
    Ok(Disk {
        path: path.to_owned(),
        bytes,
        sequence,
        serial,
    })
}

fn plan(paths: &[String], mut read: impl FnMut(&str, u64) -> Result<Disk>) -> Result<Inventory> {
    ensure!(
        paths.len() == 3,
        "usage: agentos-media-plan PC_DEVICE PI_DEVICE SETUP_DEVICE"
    );
    for (i, path) in paths.iter().enumerate() {
        device(path)?;
        ensure!(!paths[..i].contains(path), "duplicate USB path");
    }
    let minima = [PC99_MIN, PI5B_MIN, SETUP_MIN];
    let disks = [
        read(&paths[0], minima[0])?,
        read(&paths[1], minima[1])?,
        read(&paths[2], minima[2])?,
    ];
    let inventory = Inventory::new(disks)?;
    for (i, disk) in [&inventory.pc99, &inventory.pi5b, &inventory.setup]
        .into_iter()
        .enumerate()
    {
        ensure!(
            read(&paths[i], minima[i])? == *disk,
            "USB inventory changed"
        );
    }
    Ok(inventory)
}

fn verify_disk(tool: &Path, disk: &Disk, pin: &str) -> Result<()> {
    let Disk {
        path,
        serial,
        sequence,
        bytes,
    } = disk;
    let out = Command::new(tool)
        .args([path, serial, &sequence.to_string(), &bytes.to_string()])
        .arg(pin)
        .output()
        .context("cannot run sibling agentos-readback")?;
    let expected = format!(
        "Verified read-only {path} USB {serial} seq {sequence} bytes {bytes} SHA-256 {pin}\n"
    );
    ensure!(
        out.status.success() && out.stdout == expected.as_bytes(),
        "full readback refused for {path}"
    );
    Ok(())
}

fn pins(args: &[String]) -> Result<[&str; 3]> {
    let [pc, pi, setup] = args else {
        anyhow::bail!("expected PC, Pi and setup SHA-256 pins")
    };
    for (i, pin) in args.iter().enumerate() {
        ensure!(
            pin.len() == 64
                && pin
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                && !args[..i].contains(pin),
            "expected distinct lowercase SHA-256 pins"
        );
    }
    Ok([pc, pi, setup])
}

fn main() -> Result<()> {
    let tool = env::current_exe()?.with_file_name("agentos-readback");
    let args: Vec<_> = env::args().skip(1).collect();
    if let [op, rest @ ..] = args.as_slice() {
        if op == "--verify" {
            ensure!(
                rest.len() == 6,
                "expected three USB paths then three SHA-256 pins in PC, Pi, setup order"
            );
            let (paths, hashes) = rest.split_at(3);
            let [pc, pi, setup] = pins(hashes)?;
            let scan = || plan(paths, |path, min| inspect(&tool, path, min, true));
            let inventory = scan()?;
            verify_disk(&tool, &inventory.pc99, pc)?;
            verify_disk(&tool, &inventory.pi5b, pi)?;
            verify_disk(&tool, &inventory.setup, setup)?;
            ensure!(
                inventory == scan()?,
                "USB inventory changed during readback"
            );
            println!(
                "{}",
                serde_json::json!({"schema":1,"verified":true,"inventory":inventory,
                "sha256":{"pc99":pc,"pi5b":pi,"setup":setup}})
            );
            return Ok(());
        }
    }
    let inventory = plan(&args, |path, min| inspect(&tool, path, min, false))?;
    println!("{}", serde_json::to_value(inventory)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_role_pins() {
        let mut args = ["a".repeat(64), "b".repeat(64), "0".repeat(64)];
        assert_eq!(pins(&args).unwrap()[1], args[1]);
        assert!(pins(&args[..2]).is_err());
        for bad in [
            "a".repeat(64),
            "C".repeat(64),
            "x".repeat(64),
            "0".repeat(63),
        ] {
            args[2] = bad;
            assert!(pins(&args).is_err());
        }
    }

    #[test]
    fn inspect_reply_is_exact() {
        let check = |s: &str| checked_serial(s, "/dev/sda", 512, 9);
        let line = "  /dev/sda  512 bytes  USB a.B-9_  seq 9\n";
        assert_eq!(check(line).unwrap(), "a.B-9_");
        for wrong in [
            line.replace("sda", "sdb"),
            line.replace("512", "1024"),
            line.replace("seq 9", "seq 10"),
            line.replace("a.B-9_", ""),
            line.replace("a.B-9_", "bad\nserial"),
            line.replace("a.B-9_", "bad serial"),
            line.replace("a.B-9_", &"x".repeat(128)),
            line.repeat(2),
            line.trim_end().into(),
        ] {
            assert!(check(&wrong).is_err());
        }
    }

    #[test]
    fn no_reads_until_paths_are_distinct_whole_disks() {
        for bad in [
            "/dev/sda",
            "/dev/sdc1",
            "/dev/sdC",
            "/dev/../sdc",
            "/dev/sd",
            "/dev/sdλ",
        ] {
            assert!(plan(
                &["/dev/sda".into(), "/dev/sdb".into(), bad.into()],
                |_, _| panic!()
            )
            .is_err());
        }
    }

    #[test]
    fn recheck_all_identities_and_role_minima() {
        let paths = ["/dev/sdc".into(), "/dev/sda".into(), "/dev/sdb".into()];
        for change in 0..=6 {
            let mut i = 0;
            let result = plan(&paths, |path, minimum| {
                let index = i % 3;
                assert_eq!(path, paths[index]);
                assert_eq!(minimum, [66 << 20, 96 << 20, 128 << 20][index]);
                let mut disk = Disk {
                    path: path.into(),
                    sequence: index as u64 + 1,
                    bytes: minimum,
                    serial: format!("id{index}"),
                };
                match (change, i) {
                    (0, 1) => disk.sequence = 1,
                    (1, 2) => disk.serial = "id0".into(),
                    (2, 3) => disk.sequence += 42,
                    (3, 4) => disk.bytes += 512,
                    (4, 5) => disk.serial.push('x'),
                    (5, 5) => anyhow::bail!("detached"),
                    _ => {}
                }
                i += 1;
                Ok(disk)
            });
            assert_eq!(result.is_ok(), change == 6);
            if change == 6 {
                assert_eq!(i, 6);
            }
        }
    }
}

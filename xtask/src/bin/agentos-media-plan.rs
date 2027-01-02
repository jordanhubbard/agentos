// SPDX-License-Identifier: BSD-2-Clause
//! Inventory only. The sibling agentos-readback must come from the same
//! trusted installation. Neither program accepts a write operation.
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::{env, fs, path::Path, process::Command};
use xtask::media_capacity::{valid_capacity, PC99_MIN, PI5B_MIN, SETUP_MIN};

#[derive(Debug, PartialEq, Serialize)]
struct Disk {
    path: String,
    bytes: u64,
    sequence: u64,
    serial: String,
}

fn device(path: &str) -> Result<&str> {
    let name = path.strip_prefix("/dev/").context("expected /dev/sdX")?;
    ensure!(
        matches!(name.as_bytes(), [b's', b'd', b'a'..=b'z']),
        "expected whole /dev/sdX"
    );
    Ok(name)
}

fn checked_serial(line: &str, path: &str, bytes: u64, sequence: u64) -> Result<String> {
    let prefix = format!("  {path}  {bytes} bytes  USB ");
    let suffix = format!("  seq {sequence}\n");
    let serial = line
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_suffix(&suffix))
        .context("unexpected readback response")?;
    ensure!(
        (1..128).contains(&serial.len())
            && serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "unexpected USB serial"
    );
    Ok(serial.to_owned())
}

fn inspect(tool: &Path, path: &str, minimum: u64) -> Result<Disk> {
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
    ensure!(out.status.code() != Some(2), "{path} is read-only");
    ensure!(out.status.success(), "USB inspection refused for {path}");
    let serial = checked_serial(std::str::from_utf8(&out.stdout)?, path, bytes, sequence)?;
    Ok(Disk {
        path: path.to_owned(),
        bytes,
        sequence,
        serial,
    })
}

fn plan(paths: &[String], mut read: impl FnMut(&str, u64) -> Result<Disk>) -> Result<[Disk; 3]> {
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
    for (i, disk) in disks.iter().enumerate() {
        ensure!(
            disks[..i]
                .iter()
                .all(|d| d.sequence != disk.sequence && d.serial != disk.serial),
            "ambiguous USB identity"
        );
        ensure!(
            read(&paths[i], minima[i])? == *disk,
            "USB inventory changed"
        );
    }
    Ok(disks)
}

fn main() -> Result<()> {
    let tool = env::current_exe()?.with_file_name("agentos-readback");
    let paths: Vec<_> = env::args().skip(1).collect();
    let [pc99, pi5b, setup] = plan(&paths, |path, min| inspect(&tool, path, min))?;
    println!(
        "{}",
        serde_json::json!({"schema":1,"inventory_only":true,"pc99":pc99,"pi5b":pi5b,"setup":setup})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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

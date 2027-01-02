// SPDX-License-Identifier: BSD-2-Clause
//! Stage only the reviewed keyboard transfer. Make owns the outer private archive.
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
};
use xtask::media_transfer::{copy_input, private_parent, verified_snapshot};

#[derive(Deserialize)]
struct Menu {
    schema: u32,
    diagnostic_only: bool,
    #[serde(default)]
    pc_local_keys: bool,
    passed: bool,
    physical: bool,
    setup_bytes: u64,
    pc99_bytes: u64,
    pi5b_bytes: u64,
    sha256: String,
    transfer: Transfer,
}

#[derive(Deserialize)]
struct Transfer {
    directory: PathBuf,
    manifest_sha256: String,
}

#[derive(Deserialize)]
struct Written {
    passed: bool,
    physical: bool,
    scratch_removed: bool,
    setup: String,
    pc99: String,
    pi5b: String,
    #[serde(default)]
    targets: serde_json::Value,
}

fn stage(menu: &Path, expected: &str, out: &Path) -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let read = |source: &Path, name: &str| -> Result<Vec<u8>> {
        let saved = tmp.path().join(name);
        copy_input(source, &saved, 16384)?;
        Ok(fs::read(saved)?)
    };
    let bytes = read(&menu.join("result.json"), "menu")?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == expected,
        "different menu receipt"
    );
    let m: Menu = serde_json::from_slice(&bytes)?;
    ensure!(
        m.schema == 1 && m.passed && m.diagnostic_only && !m.physical,
        "expected successful diagnostic menu"
    );
    let w: Written = serde_json::from_slice(&read(&menu.join("written/result.json"), "written")?)?;
    ensure!(
        w.passed && !w.physical && w.scratch_removed && w.setup == m.sha256,
        "incomplete or different rehearsal"
    );
    if m.pc_local_keys {
        xtask::cmd_test::qualification::WrittenProfile::LocalKeys.check_report(&w.targets)?;
    }
    let (setup, pc, pi) = (m.setup_bytes, m.pc99_bytes, m.pi5b_bytes);
    let pin = m.transfer.manifest_sha256;
    let source = m.transfer.directory;
    ensure!(source.is_absolute(), "expected absolute transfer directory");
    let parent = private_parent(out)?;
    let (snapshot, hashes) = verified_snapshot(parent, &source, &pin, (pc, pi), setup)?;
    ensure!(
        hashes == [w.setup, w.pc99, w.pi5b],
        "different rehearsed images"
    );
    let mut guide = String::from(include_str!(
        "../../../docs/qualification/jan02/menu-kit/START.md"
    ));
    if m.pc_local_keys {
        guide.push_str("\n**HP diagnostic startup** — On every boot press F10 then F6 within 12 seconds of the firmware prompt. Wrong or missing keys shut down the diagnostic. This checks local intent only. Anyone controlling the firmware keyboard can start it.\n");
    }
    let mut sums = String::new();
    // Only verified digests, numeric capacities and fixed role names enter commands.
    guide.push_str(&format!("\n```sh\nsha256sum -c SHA256SUMS\n./agentos-media --setup-bytes {setup} verify transfer {pin} {pc} {pi}\n```\n\nOptional extraction into this private directory requires {} free bytes.\n\n```sh\n", setup+pc+pi));
    for (name, hash) in ["setup", "pc99", "pi5b"].into_iter().zip(hashes) {
        guide.push_str(&format!("./agentos-media --setup-bytes {setup} unpack transfer {pin} {pc} {pi} {name} \"$PWD/{name}.raw\"\n"));
        sums.push_str(&format!("{hash}  {name}.raw\n"));
    }
    guide.push_str("sha256sum -c disks.sha256\n```\n");
    fs::create_dir(out)?;
    fs::rename(snapshot.path(), out.join("transfer"))?;
    fs::write(out.join("START.md"), guide)?;
    fs::write(out.join("disks.sha256"), sums)?;
    Ok(())
}

fn main() -> Result<()> {
    let var = |name| std::env::var(name).with_context(|| format!("missing {name}"));
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--ssh")) {
        use xtask::media_transfer::ssh::{export_profile, Profile};
        let profile = match var("SSH_MENU_PROFILE")?.as_str() {
            "diagnostic" => Profile::Diagnostic,
            "uart-control" => Profile::UartControl,
            "local-keys" => Profile::LocalKeys,
            _ => anyhow::bail!("expected diagnostic, uart-control or local-keys"),
        };
        let hash = export_profile(
            Path::new(&var("MENU_DIR")?),
            &var("MENU_SHA256")?,
            profile,
            Path::new(&var("SSH_TRANSFER_OUT")?),
        )?;
        println!("{hash}  ssh-setup.raw.zst");
        return Ok(());
    }
    stage(
        Path::new(&var("MENU_DIR")?),
        &var("MENU_SHA256")?,
        Path::new(&var("KIT_STAGE")?),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn require_matching_receipts_and_keyboard_profile() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let out = dir.join("out");
        let transfer = dir.join("input");
        fs::create_dir(&transfer)?;
        fs::create_dir(dir.join("written"))?;
        let written = dir.join("written/result.json");
        let receipt = include_str!("../../../docs/qualification/jan02/menu-inventory/written.json");
        let mut w: serde_json::Value = serde_json::from_str(receipt)?;
        let mut m: serde_json::Value = serde_json::from_str(include_str!(
            "../../../docs/qualification/jan02/menu-inventory/menu.json"
        ))?;
        let mut manifest: serde_json::Value = serde_json::from_str(include_str!(
            "../../../docs/qualification/jan02/menu-inventory/imported-transfer.json"
        ))?;
        for row in manifest["media"].as_array().unwrap() {
            fs::write(transfer.join(row["name"].as_str().unwrap()), "damaged")?;
        }
        m["transfer"]["directory"] = json!(transfer);
        let reject = |m: &serde_json::Value, reason: &str| -> Result<()> {
            let bytes = serde_json::to_vec(m)?;
            fs::write(dir.join("result.json"), &bytes)?;
            let err = stage(dir, &format!("{:x}", Sha256::digest(bytes)), &out).unwrap_err();
            assert!(err.to_string().contains(reason), "{err}");
            assert!(!out.exists());
            Ok(())
        };
        m["passed"] = json!(false);
        reject(&m, "successful diagnostic menu")?;
        assert!(stage(dir, "wrong", &out)
            .unwrap_err()
            .to_string()
            .contains("different menu receipt"));
        m["passed"] = json!(true);
        w["scratch_removed"] = json!(false);
        fs::write(&written, w.to_string())?;
        reject(&m, "different rehearsal")?;
        fs::write(written, receipt)?;
        m["pc_local_keys"] = json!(true);
        reject(&m, "written targets disagree")?;
        m.as_object_mut().unwrap().remove("pc_local_keys");
        for ssh in [true, false] {
            manifest["ssh_enrollment"] = json!(ssh);
            let data = serde_json::to_vec(&manifest)?;
            fs::write(transfer.join("media.json"), &data)?;
            m["transfer"]["manifest_sha256"] = json!(format!("{:x}", Sha256::digest(&data)));
            reject(
                &m,
                if ssh {
                    "unexpected transfer profile"
                } else {
                    "hash mismatch"
                },
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod ssh_tests {
    use super::*;
    use serde_json::json;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use xtask::{media_capacity::SETUP_MIN, media_transfer::ssh::export};

    #[test]
    fn reject_unreviewed_ssh_setup() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        let disk = dir.join("ssh-setup.raw");
        let out = dir.join("published");
        let receipt = dir.join("result.json");
        let menu = json!({"schema":1,"diagnostic_only":true,"physical":false,
            "passed":true,"installed_ssh":false,"pi_executed":false,"pi_uart_control":true,
            "installer":disk,"setup_bytes":SETUP_MIN,"sha256":"0".repeat(64)});
        let save = |m: &serde_json::Value| -> Result<String> {
            let data = serde_json::to_vec(m)?;
            fs::write(&receipt, &data)?;
            Ok(format!("{:x}", Sha256::digest(data)))
        };
        for (name, bad) in [
            ("schema", json!(2)),
            ("passed", json!(false)),
            ("physical", json!(true)),
            ("installed_ssh", json!(true)),
            ("diagnostic_only", json!(false)),
            ("pi_executed", json!(true)),
            ("pi_uart_control", json!(false)),
            ("pc_local_keys", json!(true)),
            ("installer", json!(dir.join("current/operator"))),
            ("setup_bytes", json!(SETUP_MIN + 1)),
        ] {
            let mut changed = menu.clone();
            changed[name] = bad;
            let err = export(dir, &save(&changed)?, true, &out).unwrap_err();
            ensure!(err.to_string().contains(if name == "setup_bytes" {
                "invalid setup size"
            } else {
                "unexpected SSH menu"
            }));
        }
        let pin = save(&menu)?;
        ensure!(export(dir, "wrong", true, &out)
            .unwrap_err()
            .to_string()
            .contains("different SSH menu"));
        fs::write(&disk, b"short")?;
        ensure!(export(dir, &pin, true, &out)
            .unwrap_err()
            .to_string()
            .contains("wrong setup length"));
        fs::remove_file(&disk)?;
        symlink(&receipt, &disk)?;
        ensure!(
            export(dir, &pin, true, &out)
                .unwrap_err()
                .downcast_ref::<std::io::Error>()
                .unwrap()
                .raw_os_error()
                == Some(libc::ELOOP)
        );
        fs::remove_file(&disk)?;
        fs::File::create_new(&disk)?.set_len(SETUP_MIN)?;
        ensure!(export(dir, &pin, true, &out)
            .unwrap_err()
            .to_string()
            .contains("setup digest mismatch"));
        ensure!(!out.try_exists()? && fs::read_dir(dir)?.count() == 2);
        // SHA-256 of 128 MiB of zeros, independently computed with sha256sum.
        let mut good = menu;
        good["sha256"] = json!("254bcc3fc4f27172636df4bf32de9f107f620d559b20d760197e452b97453917");
        let pin = save(&good)?;
        fs::write(&out, b"preserve")?;
        ensure!(export(dir, &pin, true, &out).is_err() && fs::read(&out)? == b"preserve");
        fs::remove_file(&out)?;
        let packed = export(dir, &pin, true, &out)?;
        ensure!(packed == format!("{:x}", Sha256::digest(fs::read(&out)?)));
        ensure!(out.metadata()?.permissions().mode() & 0o077 == 0);
        Ok(())
    }
}

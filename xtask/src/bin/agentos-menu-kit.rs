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

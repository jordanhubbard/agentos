// SPDX-License-Identifier: BSD-2-Clause
//! Compose the existing qualification and Make interfaces in private storage.
use super::super::{private_dir, provision::provision_record, repo_root, sha256_file};
use super::Plan;
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env,
    fs::{self, File},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

pub(super) fn preflight() -> Result<()> {
    for name in ["MGMT_DEPS", "USB_MODULE"] {
        let path = PathBuf::from(env::var_os(name).with_context(|| format!("set {name}"))?);
        ensure!(
            path.is_absolute()
                && if name == "MGMT_DEPS" {
                    path.is_dir()
                } else {
                    path.is_file()
                },
            "expected absolute {name} input"
        );
    }
    ensure!(
        env::var_os("MGMT_PUB").is_none() && env::var_os("INSTALLER_PRIVATE_EXPORT").is_none(),
        "unset MGMT_PUB and INSTALLER_PRIVATE_EXPORT before using this menu"
    );
    Ok(())
}

pub(super) fn step(work: &Path, name: &str, command: &mut Command) -> Result<PathBuf> {
    let log = work.join(format!("{name}.log"));
    println!("Running {name}");
    let status = command
        .stdin(Stdio::null())
        .stdout(File::create_new(&log)?)
        .stderr(File::create_new(work.join(format!("{name}.stderr")))?)
        .status()?;
    ensure!(
        status.success(),
        "{name} failed ({status}), see {}",
        work.display()
    );
    Ok(log)
}

// Read only the result from this child. Never select an evidence directory
// by modification time or accept paths from an earlier invocation.
fn receipt(
    log: &Path,
    suite: &str,
    field: &str,
    leaf: &str,
    evidence: &Path,
) -> Result<(PathBuf, Value)> {
    let text = fs::read_to_string(log)?;
    let report: Value = serde_json::from_str(text.lines().last().context("missing stage result")?)?;
    ensure!(
        report["schema"] == 1
            && report["passed"] == true
            && report["suite"] == suite
            && report["error"] == Value::Null,
        "unsuccessful {suite} report"
    );
    let path = Path::new(
        report["evidence"][field]
            .as_str()
            .context("missing output")?,
    );
    let dir = path.parent().context("missing run directory")?;
    ensure!(
        path == dir.join(leaf)
            && dir.parent() == Some(evidence)
            && dir
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.starts_with(&format!("{suite}-"))),
        "unexpected {suite} destination"
    );
    let saved = dir.join("result.json");
    ensure!(
        serde_json::from_slice::<Value>(&fs::read(&saved)?)? == report,
        "different {suite} result"
    );
    Ok((saved, report))
}

pub(super) fn build(mut provision: Command, plan: &Plan, size: u64) -> Result<()> {
    let root = repo_root()?;
    let evidence = root.join("_build/evidence");
    fs::create_dir_all(&evidence)?;
    let work = private_dir()
        .prefix("keyboard-")
        .tempdir_in(&evidence)?
        .keep();
    if plan.ssh {
        println!("Provision logs  {}", work.display());
    } else {
        println!("Build logs and result  {}", work.display());
    }
    let log = step(&work, "provision", &mut provision)?;
    let (source, report) = receipt(&log, "provision", "bundle", "boot-disks", &evidence)?;
    let cleanup = &report["cleanup"];
    ensure!(
        cleanup["children_remaining"] == 0
            && cleanup["scratch_removed"] == true
            && cleanup["owner_lost"] == false,
        "incomplete guardian cleanup"
    );
    let (pc_bytes, pc) = provision_record(&report, "pc99")?;
    let (pi_bytes, pi) = provision_record(&report, "pi5b")?;
    ensure!(
        (pc_bytes, pi_bytes) == (plan.pc, plan.pi),
        "provisioned capacities differ from review"
    );
    let setup = work.join("setup");
    let keyboard = work.join("keyboard");
    let make = |target: &str| {
        let mut cmd = Command::new("make");
        cmd.current_dir(&root)
            .args(["--no-print-directory", "GUEST_OS=none", target])
            .env_remove("MAKEFLAGS")
            .env_remove("MFLAGS")
            .env_remove("GNUMAKEFLAGS")
            .env_remove("AOS_EXPORT_TAP")
            .env_remove("SSH_RECHECK_FIT")
            .env_remove("MAKEOVERRIDES")
            .env_remove("USB_ADMISSION_INPUT")
            .env_remove("INSTALLER_SHA256")
            .env("BOOT_RECEIPT", &source)
            .env("BOOT_DISKS", source.with_file_name("boot-disks"))
            .env("INSTALLER_OUT", &setup)
            .env("MGMT_RESULT", &keyboard)
            .env("PC99_SHA256", &pc)
            .env("PI5B_SHA256", &pi)
            .env("PC99_BYTES", pc_bytes.to_string())
            .env("PI5B_BYTES", pi_bytes.to_string());
        cmd
    };
    if plan.ssh {
        return super::ssh::build(make, &source, size, &pc, &pi);
    }
    step(
        &work,
        "installer-usb-local",
        &mut make("installer-usb-local"),
    )?;
    let image = setup.join("installer.raw");
    let pin = sha256_file(&image)?;
    step(
        &work,
        "test-installer-local",
        make("test-installer-local").env("INSTALLER_SHA256", &pin),
    )?;
    let log = step(
        &work,
        "installer-transfer",
        make("installer-transfer").env("INSTALLER_SHA256", &pin),
    )?;
    let (package, kit) = receipt(&log, "installer-local-kit", "kit", "local-kit", &evidence)?;
    let transfer = package.with_file_name("transfer");
    let manifest = &kit["evidence"]["transfer"];
    ensure!(
        manifest["directory"] == json!(transfer),
        "different transfer directory"
    );
    let digest = manifest["manifest_sha256"]
        .as_str()
        .context("missing manifest hash")?;
    step(
        &work,
        "verify-installer-transfer",
        make("verify-installer-transfer")
            .env("TRANSFER_DIR", &transfer)
            .env("TRANSFER_SHA256", digest),
    )?;
    ensure!(sha256_file(&image)? == pin, "setup changed");
    let (image, pin, fit) = if size == super::BASE {
        (image, pin, None)
    } else {
        let fitted = work.join("installer-fitted.raw");
        let proof = work.join("fit");
        step(
            &work,
            "fit-installer-transfer",
            make("fit-installer-transfer")
                .env("TRANSFER_DIR", &transfer)
                .env("TRANSFER_SHA256", digest)
                .env("TRANSFER_RAW", &fitted)
                .env("MGMT_RESULT", &proof)
                .env("SETUP_BYTES", size.to_string()),
        )?;
        let record = proof.join("result.json");
        let result: Value = serde_json::from_slice(&fs::read(&record)?)?;
        let fitted_pin = sha256_file(&fitted)?;
        ensure!(
            result["passed"] == true
                && result["physical"] == false
                && result["source"] == pin
                && result["installer"] == fitted_pin
                && result["bytes"] == size
                && fitted.metadata()?.len() == size,
            "different fitted installer"
        );
        println!("The transfer contains the original 128 MiB image. Use the fitted file below for the reviewed setup capacity.");
        (fitted, fitted_pin, Some(record))
    };
    let summary = json!({"schema":1,"passed":true,"physical":false,"diagnostic_only":true,
        "installer":image,"sha256":pin,"setup_bytes":size,"fit":fit,"provision":source,"keyboard":keyboard.join("result.json"),
        "package":package,"transfer":manifest,"pc99_bytes":pc_bytes,"pi5b_bytes":pi_bytes});
    let pending = work.join("pending.json");
    serde_json::to_writer_pretty(File::create_new(&pending)?, &summary)?;
    fs::rename(pending, work.join("result.json"))?;
    println!("Verified local keyboard installer  {}\nSHA-256  {pin}\nPrivate transfer  {}\nManifest SHA-256  {digest}\nQEMU only. No physical device was written.",image.display(),transfer.display());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_only_matching_stage_results() -> Result<()> {
        let root = tempfile::tempdir()?;
        let dir = root.path().join("provision-current");
        fs::create_dir(&dir)?;
        let saved = dir.join("result.json");
        let log = root.path().join("log");
        let valid = json!({"schema":1,"suite":"provision","passed":true,"error":null,
            "evidence":{"bundle":dir.join("boot-disks")}});
        let check = || receipt(&log, "provision", "bundle", "boot-disks", root.path());
        fs::write(&log, format!("progress\n{valid}\n"))?;
        assert!(check().is_err());
        fs::write(&saved, valid.to_string())?;
        assert_eq!(check()?, (saved.clone(), valid.clone()));
        let mut stale = valid.clone();
        stale["evidence"]["stale"] = json!(true);
        fs::write(&saved, stale.to_string())?;
        assert!(check().is_err());
        for (key, value) in [
            ("passed", json!(false)),
            ("suite", json!("installer-local-kit")),
            ("error", json!("stopped")),
            ("schema", json!(2)),
        ] {
            let mut bad = valid.clone();
            bad[key] = value;
            fs::write(&log, bad.to_string())?;
            fs::write(&saved, bad.to_string())?;
            assert!(check().is_err());
        }
        for name in ["wrong", "nested/provision-current", "provision-current/.."] {
            let mut bad = valid.clone();
            bad["evidence"]["bundle"] = json!(root.path().join(name).join("boot-disks"));
            fs::write(&log, bad.to_string())?;
            assert!(check().unwrap_err().to_string().contains("destination"));
        }
        Ok(())
    }
}

// SPDX-License-Identifier: BSD-2-Clause
//! Private installer credentials stay outside the checkout and transfer kits.
use super::{
    super::{
        private_dir,
        provision::{WrittenPair, WrittenProfile},
        repo_root,
    },
    keyboard::{setup_digest, step},
};
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env,
    fs::{self, File},
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::Command,
};

fn validate(dest: &Path, repo: &Path) -> Result<()> {
    let parent = dest.parent().context("missing SSH output parent")?;
    let meta = fs::symlink_metadata(parent)?;
    ensure!(
        dest.is_absolute() && parent.canonicalize()? == parent && meta.is_dir()
        && meta.mode() & 0o077 == 0 && meta.uid() == unsafe { libc::geteuid() }
        && !parent.starts_with(repo) && !dest.try_exists()? && !dest.is_symlink(),
        "SSH_MENU_OUT must be a new absolute path under a private owned directory outside the checkout");
    Ok(())
}

pub(super) fn destination() -> Result<PathBuf> {
    let path = PathBuf::from(env::var_os("SSH_MENU_OUT").context("set SSH_MENU_OUT")?);
    validate(&path, &repo_root()?.canonicalize()?)?;
    Ok(path)
}

fn passed(path: &Path) -> Result<Value> {
    let result: Value = serde_json::from_slice(&fs::read(path.join("result.json"))?)?;
    ensure!(
        result["passed"] == true && result["physical"] == false,
        "invalid SSH stage result"
    );
    Ok(result)
}

fn digest(sums: &str, file: &str) -> Result<String> {
    let suffix = format!("  {file}");
    let mut entries = sums.lines().filter_map(|l| l.strip_suffix(&suffix));
    let hash = entries.next().context("missing installer pin")?;
    ensure!(
        entries.next().is_none() && hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid installer pin"
    );
    Ok(hash.into())
}

fn check_operator(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("operator.json");
    let access: Value = serde_json::from_slice(&fs::read(&path)?)?;
    let observer: Value = serde_json::from_slice(&fs::read(dir.join("observer.json"))?)?;
    let boot = fs::read_to_string(dir.join("manager.id"))?;
    ensure!(
        boot.len() == 36
            && observer["manager"] == boot
            && observer["root_before_after"] == true
            && observer["released"] == true
            && observer["revoked_new_login"] == true
            && observer["physical"] == false
            && access
                == json!({"boot":boot,"revoked":true,"display_frames":1,"uart_frames":2,"text_frames":2,"stale_denied":true,"physical":false}),
        "wrong operator monitoring session"
    );
    Ok(path)
}

fn check_targets(
    report: &Value,
    profile: WrittenProfile,
    write: &Value,
    targets: &Value,
) -> Result<()> {
    let control = profile == WrittenProfile::PiControl;
    ensure!(
        write["same_inodes_checked"] == true
            && write["pi_executed"] == false
            && write["pi_uart_control"] == control,
        "wrong SSH target rehearsal"
    );
    WrittenPair::check_menu_disks(report, &write["disks"])?;
    WrittenPair::check_installed(report, profile, targets)
}

pub(super) fn build(
    make: impl Fn(&str) -> Command,
    source: &Path,
    size: u64,
    report: &Value,
    reader: &Path,
    profile: WrittenProfile,
) -> Result<()> {
    let control = profile == WrittenProfile::PiControl;
    let keys = profile == WrittenProfile::LocalKeys;
    let pc = report["evidence"]["pc99"]["sha256"]
        .as_str()
        .context("missing PC pin")?;
    let pi = report["evidence"]["pi5b"]["sha256"]
        .as_str()
        .context("missing Pi pin")?;
    let out = destination()?;
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    println!("Private build logs and result  {:?}", out);
    let temporary = private_dir().tempdir_in(&out)?;
    let current = out.join("current");
    let previous = temporary.path().join("previous");
    let enroll = |label: &str, dir: &Path| -> Result<(String, String)> {
        let proof = out.join(label);
        step(
            &out,
            label,
            make(if control {
                "enroll-pi-control"
            } else {
                "test-installer-usb"
            })
            .env("MGMT_RESULT", &proof)
            .env("INSTALLER_PRIVATE_EXPORT", dir),
        )?;
        let report = passed(&proof)?;
        ensure!(
            report["disks"]["pc99"]["sha256"] == pc && report["disks"]["pi5b"]["sha256"] == pi,
            "wrong SSH payloads"
        );
        let sums = fs::read_to_string(proof.join("SHA256SUMS"))?;
        Ok((digest(&sums, "installer.raw")?, digest(&sums, "host.pub")?))
    };
    let (old, old_host) = enroll("previous-check", &previous)?;
    let (base, host) = enroll("current-check", &current)?;
    let raw = out.join("ssh-setup.raw");
    let command = |target: &str, proof: &Path| {
        let mut cmd = make(target);
        cmd.env("INSTALLER_OUT", &current)
            .env("INSTALLER_SHA256", &base)
            .env("INSTALLER_HOST_SHA256", &host)
            .env("SSH_SETUP_RAW", &raw)
            .env("SETUP_BYTES", size.to_string())
            .env("MGMT_RESULT", proof);
        cmd
    };
    let proof = out.join("rotation");
    step(
        &out,
        "rotation",
        command(
            if control {
                "fit-pi-control-ssh"
            } else {
                "fit-installer-ssh"
            },
            &proof,
        )
        .env("PREVIOUS_OUT", &previous)
        .env("PREVIOUS_SHA256", old)
        .env("PREVIOUS_HOST_SHA256", old_host),
    )?;
    temporary.close()?;
    let rotation = passed(&proof)?;
    let pin = setup_digest(&raw, size)?;
    ensure!(
        rotation["installer_sha256"] == pin
            && rotation["source_sha256"] == base
            && rotation["host_pub_sha256"] == host
            && rotation["bytes"] == size
            && rotation["pi_uart_control"] == control
            && raw.metadata()?.len() == size,
        "unexpected SSH setup"
    );
    let proof = out.join("write");
    step(
        &out,
        "write",
        command(
            if keys {
                "test-ssh-local-keys-targets"
            } else if control {
                "test-pi-control-menu-targets"
            } else {
                "test-installer-ssh-menu-targets"
            },
            &proof,
        )
        .env("PI_READER", reader)
        .env_remove("AOS_PC99_DISPLAY")
        .env("SSH_SETUP_SHA256", &pin),
    )?;
    let write = passed(&proof)?;
    check_targets(
        report,
        profile,
        &write,
        &serde_json::from_slice(&fs::read(proof.join("targets.json"))?)?,
    )?;
    let sums = fs::read_to_string(proof.join("SHA256SUMS"))?;
    ensure!(
        write["direct"] == false
            && digest(&sums, "installer.raw")? == pin
            && digest(&sums, "host.pub")? == host,
        "unexpected fitted write"
    );
    let operator = check_operator(&proof)?;
    let observer = proof.join("observer.json");
    let proof = out.join("debug");
    step(
        &out,
        "debug",
        command(
            if control {
                "test-pi-control-debug"
            } else {
                "test-installer-fitted-debug"
            },
            &proof,
        )
        .env("SSH_SETUP_SHA256", &pin),
    )?;
    let debug = passed(&proof)?;
    ensure!(
        debug["installer_sha256"] == pin
            && debug["host_pub_sha256"] == host
            && debug["direct"] == false
            && debug["pi_uart_control"] == control
            && debug["writable_disks"] == 0
            && setup_digest(&raw, size)? == pin,
        "wrong debug session"
    );
    let mut record = json!({"schema":1,"passed":true,"physical":false,"diagnostic_only":true,"installer":raw,
        "setup_bytes":size,"sha256":pin,"host_pub_sha256":host,"provision":source,"base_sha256":base,
        "pc99_sha256":pc,"pi5b_sha256":pi,"pi_uart_control":control,"installed_ssh":false,"pc_observer":observer,"operator_check":operator,"pi_executed":false});
    if keys {
        record["pc_local_keys"] = json!(true);
        println!("HP requires F10 then F6 locally within 12 seconds on each boot.");
    }
    let pending = out.join("pending.json");
    let file = File::create_new(&pending)?;
    serde_json::to_writer_pretty(&file, &record)?;
    file.sync_all()?;
    fs::rename(pending, out.join("result.json"))?;
    println!("Verified private installer  {:?}\nSHA-256  {pin}\nHost public key file SHA-256  {host}\nVerified PC display and Arm virt UART over setup SSH.\nUse agentos-ssh with the current directory and an independently trusted host file pin.\nKeep current/operator separate from the setup disk. Root SSH is on setup only. QEMU only.",raw);
    if control {
        println!("Pi 5B debug UART grants control without login. Keep the cable isolated.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn private_destination_only() -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let root = tmp.path().canonicalize()?;
        let dest = root.join("private");
        let checkout = root.join("checkout");
        validate(&dest, &checkout)?;
        assert!(validate(&dest, &root).is_err());
        assert!(validate(Path::new("private"), &checkout).is_err());
        fs::create_dir(&checkout)?;
        symlink(root.join("missing"), &dest)?;
        assert!(validate(&dest, &checkout).is_err());
        assert!(validate(&checkout, &checkout).is_err());
        let alias = root.join("alias");
        symlink(&root, &alias)?;
        assert!(validate(&alias.join("new"), &checkout).is_err());
        fs::set_permissions(&root, fs::Permissions::from_mode(0o750))?;
        assert!(validate(&root.join("other"), &checkout).is_err());
        Ok(())
    }

    #[test]
    fn operator_must_match_the_observed_boot() -> Result<()> {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/jan01/control-menu/control5");
        let tmp = private_dir().tempdir()?;
        for name in ["observer.json", "manager.id"] {
            fs::copy(dir.join(name), tmp.path().join(name))?;
        }
        let target = tmp.path().join("operator.json");
        assert!(check_operator(tmp.path()).is_err());
        let receipt: Value = serde_json::from_slice(&fs::read(check_operator(&dir)?)?)?;
        let mut incomplete = receipt.clone();
        incomplete.as_object_mut().unwrap().remove("text_frames");
        fs::write(&target, serde_json::to_vec(&incomplete)?)?;
        assert!(check_operator(tmp.path()).is_err());
        for (field, value) in [
            ("boot", json!("00000000-0000-0000-0000-000000000000")),
            ("display_frames", json!(0)),
            ("uart_frames", json!(1)),
            ("text_frames", json!(1)),
            ("unexpected", json!(true)),
            ("revoked", json!(false)),
            ("stale_denied", json!(false)),
            ("physical", json!(true)),
        ] {
            let mut changed = receipt.clone();
            changed[field] = value;
            fs::write(&target, serde_json::to_vec(&changed)?)?;
            assert!(check_operator(tmp.path()).is_err(), "{field}");
        }
        fs::write(&target, serde_json::to_vec(&receipt)?)?;
        assert_eq!(check_operator(tmp.path())?, target);
        Ok(())
    }

    #[test]
    fn installed_receipts_bind_the_selected_ssh_build() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/jan02/ssh-menu-verify");
        let read = |dir: &str, name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(
                root.join(dir).join(name),
            )?)?)
        };
        let profile = |c| {
            if c {
                WrittenProfile::PiControl
            } else {
                WrittenProfile::Diagnostic
            }
        };
        for (name, control, other) in [("diag", false, "control"), ("control", true, "diag")] {
            let provision = read(name, "provision.json")?;
            let write = read(name, "write.json")?;
            let targets = read(name, "targets.json")?;
            check_targets(&provision, profile(control), &write, &targets)?;
            let mut wrong_mode = write.clone();
            wrong_mode["pi_uart_control"] = json!(!control);
            assert!(check_targets(&provision, profile(!control), &wrong_mode, &targets).is_err());
            assert!(check_targets(
                &provision,
                profile(control),
                &write,
                &read(other, "targets.json")?
            )
            .is_err());
            for key in [
                "/same_inodes_checked",
                "/pi_executed",
                "/pi_uart_control",
                "/disks/pc99/sha256",
                "/disks/pi5b/sha256",
                "/disks/pc99/bytes",
                "/disks/pi5b/bytes",
            ] {
                let mut changed = write.clone();
                *changed.pointer_mut(key).unwrap() = Value::Null;
                assert!(
                    check_targets(&provision, profile(control), &changed, &targets).is_err(),
                    "{key}"
                );
            }
            for key in [
                "/pc99/disk_id",
                "/pi5b/disk_id",
                "/pi5b/reader_sha256",
                "/pi5b/payload_sha256",
                "/pi5b/payload_executed",
            ] {
                let mut changed = targets.clone();
                *changed.pointer_mut(key).unwrap() = Value::Null;
                assert!(
                    check_targets(&provision, profile(control), &write, &changed).is_err(),
                    "{key}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn unique_stage_pins() {
        let hash = "1".repeat(64);
        let line = format!("{hash}  installer.raw\n");
        assert_eq!(digest(&line, "installer.raw").unwrap(), hash);
        assert!(digest(&line.repeat(2), "installer.raw").is_err());
        assert!(digest(&line, "host.pub").is_err());
        assert!(digest("bad  installer.raw", "installer.raw").is_err());
    }
}

// SPDX-License-Identifier: BSD-2-Clause
//! Synthetic frames exercise the standalone CLI. Boot evidence uses the actual kit.
#![cfg(target_os = "linux")]
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{symlink, PermissionsExt},
    process::Command,
};

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

#[test]
fn validate_before_publication() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let kit = dir.join("kit");
    let out = dir.join("out");
    fs::create_dir(&kit)?;
    fs::create_dir(&out)?;
    fs::set_permissions(&out, fs::Permissions::from_mode(0o700))?;
    let dst = out.join("setup.raw");
    let mut rows = vec![];
    for (id, (name, size)) in [
        ("setup-x86_64", 128 << 20),
        ("pc99", 66 << 20),
        ("pi5b", 96 << 20),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("agentos-{name}.raw.zst");
        let bytes = vec![id as u8; size];
        let data = zstd::bulk::compress(&bytes, 1)?;
        fs::write(kit.join(&name), &data)?;
        rows.push(
            json!({"name":name,"bytes":size,"packed_sha256":sha(&data),"sha256":sha(&bytes)}),
        );
    }
    let manifest = json!({"schema":1,"media":rows,"keyboard_qemu":true,"physical":false,"ssh_enrollment":false,"diagnostic_only":true});
    let save = |m: &serde_json::Value| {
        let bytes = serde_json::to_vec(m).unwrap();
        fs::write(kit.join("media.json"), &bytes).unwrap();
        sha(&bytes)
    };
    let pin = save(&manifest);
    let run = |digest: &str, pc: &str| {
        Command::new(env!("CARGO_BIN_EXE_agentos-media"))
            .current_dir(dir)
            .env_clear()
            .env("PATH", "/nonexistent")
            .args(["unpack", "kit", digest, pc, "100663296", "setup"])
            .arg(&dst)
            .output()
            .unwrap()
    };
    let deny = |digest: &str, pc: &str| {
        let result = run(digest, pc);
        assert!(!result.status.success() && result.stdout.is_empty());
    };
    let pc = "69206016";
    deny(&"0".repeat(64), pc);
    deny(&pin, "69206528");
    fs::set_permissions(&out, fs::Permissions::from_mode(0o755))?;
    deny(&pin, pc);
    fs::set_permissions(&out, fs::Permissions::from_mode(0o700))?;
    let mut bad = manifest.clone();
    bad["ssh_enrollment"] = json!(true);
    deny(&save(&bad), pc);
    bad = manifest.clone();
    // The candidate has been written before the last target's raw digest fails.
    bad["media"][2]["sha256"] = json!("0".repeat(64));
    deny(&save(&bad), pc);
    let last = kit.join("agentos-pi5b.raw.zst");
    let data = fs::read(&last)?;
    let extra = [&data[..], &data[..]].concat();
    fs::write(&last, &extra)?;
    bad = manifest.clone();
    bad["media"][2]["packed_sha256"] = json!(sha(&extra));
    deny(&save(&bad), pc);
    save(&manifest);
    fs::remove_file(&last)?;
    fs::write(dir.join("outside"), &data)?;
    symlink(dir.join("outside"), &last)?;
    deny(&pin, pc);
    fs::remove_file(&last)?;
    fs::write(last, data)?;
    assert_eq!(fs::read_dir(&out)?.count(), 0);
    symlink(dir.join("missing"), &dst)?;
    deny(&pin, pc);
    assert!(dst.is_symlink() && !dir.join("missing").exists());
    fs::remove_file(&dst)?;
    let accepted = run(&pin, pc);
    assert!(accepted.status.success(), "{:?}", accepted);
    let result: serde_json::Value = serde_json::from_slice(&accepted.stdout)?;
    assert_eq!(result["published"], "setup");
    assert_eq!(result["setup"], rows[0]["sha256"]);
    fs::write(&dst, b"retain")?;
    deny(&pin, pc);
    assert_eq!(fs::read(&dst)?, b"retain");
    fs::remove_file(&dst)?;
    let sized = |digest: &str, size: &str| {
        Command::new(env!("CARGO_BIN_EXE_agentos-media"))
            .current_dir(dir)
            .env_clear()
            .env("PATH", "/nonexistent")
            .args([
                "--setup-bytes",
                size,
                "unpack",
                "kit",
                digest,
                pc,
                "100663296",
                "setup",
            ])
            .arg(&dst)
            .output()
            .unwrap()
    };
    let fitted = "134218240";
    let mut larger = manifest.clone();
    larger["media"][0]["bytes"] = json!(134218240);
    let mut setup = vec![0; 134218240];
    setup[134218239] = 42;
    let data = zstd::bulk::compress(&setup, 1)?;
    fs::write(kit.join("agentos-setup-x86_64.raw.zst"), &data)?;
    larger["media"][0]["sha256"] = json!(sha(&setup));
    larger["media"][0]["packed_sha256"] = json!(sha(&data));
    // Size alone cannot upgrade a base manifest.
    assert!(!sized(&save(&larger), fitted).status.success());
    larger["schema"] = json!(2);
    let pin = save(&larger);
    deny(&pin, pc);
    for wrong in ["134217728", "134218241", "134218752", "137438953984"] {
        assert!(!sized(&pin, wrong).status.success());
    }
    let mut damaged = larger.clone();
    damaged["media"][2]["sha256"] = json!("0".repeat(64));
    assert!(!sized(&save(&damaged), fitted).status.success());
    assert!(!dst.exists());
    save(&larger);
    let accepted = sized(&pin, fitted);
    assert!(accepted.status.success(), "{accepted:?}");
    let report: serde_json::Value = serde_json::from_slice(&accepted.stdout)?;
    assert_eq!(report["setup_bytes"], 134218240);
    assert_eq!(fs::read(&dst)?, setup);
    assert!(!sized(&pin, fitted).status.success());
    Ok(())
}

#[test]
fn transfer_capacity_boundaries() {
    use xtask::media_transfer::{capacities, receive_sized};
    const PC: u64 = 66 << 20;
    const PI: u64 = 96 << 20;
    const MAX: u64 = 128 << 30;
    for (pc, pi) in [(PC, PI), (PC + 512, PI + 512), (MAX, MAX)] {
        assert_eq!(capacities(pc, pi).unwrap(), (pc, pi));
    }
    for bad in [0, PC - 512, PC + 1, MAX + 512, u64::MAX] {
        assert!(capacities(bad, PI).is_err());
    }
    for bad in [0, PC, PI - 512, PI + 1, MAX + 512, u64::MAX] {
        assert!(capacities(PC, bad).is_err());
    }
    // A bad setup size must fail before opening any component.
    for bad in [
        0,
        PI,
        (128 << 20) - 512,
        (128 << 20) + 1,
        MAX + 512,
        u64::MAX,
    ] {
        let err = receive_sized(std::path::Path::new(""), "", (PC, PI), bad, None).unwrap_err();
        assert_eq!(err.to_string(), "invalid setup capacity");
    }
}

#[test]
fn ssh_setup_requires_one_pinned_frame() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let private = dir.join("private");
    fs::create_dir(&private)?;
    let output = private.join("setup.raw");
    let archive = dir.join("source");
    let size = 128 << 20;
    let mut image = vec![0; size];
    image[size - 1] = 77;
    let raw = sha(&image);
    let frame = zstd::bulk::compress(&image, 3)?;
    let packed = sha(&frame);
    let run = |size: usize, digest: &str, expected: &str| {
        Command::new(env!("CARGO_BIN_EXE_agentos-media"))
            .env_clear()
            .args(["--setup-bytes", &size.to_string(), "unpack-ssh"])
            .arg(&archive)
            .args([digest, expected])
            .arg(&output)
            .output()
            .unwrap()
    };
    let deny = |size, digest: &str, expected: &str| {
        let result = run(size, digest, expected);
        assert!(
            !result.status.success() && result.stdout.is_empty(),
            "{result:?}"
        );
        assert_eq!(fs::read_dir(&private).unwrap().count(), 0);
    };
    fs::write(&archive, &frame)?;
    fs::set_permissions(&private, fs::Permissions::from_mode(0o755))?;
    deny(size, &packed, &raw);
    fs::set_permissions(&private, fs::Permissions::from_mode(0o700))?;
    deny(size, &raw, &raw);
    deny(size, &packed, &packed);
    deny(size + 512, &packed, &raw);
    deny(size + 1, &packed, &raw);
    let tail = zstd::bulk::compress(b"", 1)?;
    for data in [
        frame[..frame.len() - 1].to_vec(),
        [frame.as_slice(), tail.as_slice()].concat(),
        [frame.as_slice(), b"junk"].concat(),
    ] {
        fs::write(&archive, &data)?;
        // Even if the new transport digest matches, reject a second empty frame.
        deny(size, &sha(&data), &raw);
    }
    let source = dir.join("regular");
    fs::write(&source, &frame)?;
    fs::remove_file(&archive)?;
    symlink(&source, &archive)?;
    deny(size, &packed, &raw);
    fs::remove_file(&archive)?;
    fs::rename(&source, &archive)?;
    let result = run(size, &packed, &raw);
    assert!(result.status.success(), "{result:?}");
    let report: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(
        report,
        json!({"published":"ssh-setup","setup_bytes":size,"setup":raw,"packed":packed,"physical":false})
    );
    assert_eq!(fs::metadata(&output)?.permissions().mode() & 0o077, 0);
    assert_eq!(fs::read(&output)?, image);
    fs::write(&output, b"keep")?;
    assert!(!run(size, &packed, &raw).status.success());
    assert_eq!(fs::read(&output)?, b"keep");
    Ok(())
}

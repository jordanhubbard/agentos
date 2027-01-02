// SPDX-License-Identifier: BSD-2-Clause
//! Disposable Arm virt media. Never accept a caller-supplied destination.
use super::*;
use std::{
    io::{BufReader, BufWriter, Read},
    os::unix::fs::MetadataExt,
};
pub(super) const SIZE: u64 = 96 * 1024 * 1024;
pub(super) const PC_BYTES: u64 = 66 << 20;

pub(super) fn writer(repo: &Path, dir: &Path, disk: &Path, pin: &str, pc: bool) -> Result<String> {
    let size = if pc { PC_BYTES } else { SIZE };
    ensure!(fs::metadata(disk)?.len() == size);
    check(disk, pin)?;
    let staging = tempfile::tempdir_in(dir)?;
    let build = staging.path();
    let archive = build.join("headers.tar.gz");
    copy_input(Path::new(&env::var("GNU_EFI_SOURCE")?), &archive, 228876)?;
    check(
        &archive,
        "b03f559d7c9f21d2bf5fb1bc6e84da1e98345abe49f062a80d81255e73f280f8",
    )?;
    let run = |tool: &str, args: &[&str]| -> Result<()> {
        ok(Command::new(tool)
            .current_dir(build)
            .env("SOURCE_DATE_EPOCH", "1720396800")
            .env("TZ", "UTC")
            .args(args)
            .output()?)?;
        Ok(())
    };
    run("tar", &["-xzf", "headers.tar.gz", "--strip-components=1"])?;
    {
        let mut raw = BufReader::new(File::open(disk)?);
        let mut payload = BufWriter::new(File::create_new(build.join("payload.bin"))?);
        for offset in (0..size).step_by(4096) {
            let mut block = [0; 4096];
            raw.read_exact(&mut block)?;
            if block != [0; 4096] {
                payload.write_all(&offset.to_le_bytes())?;
                payload.write_all(&block)?;
            }
        }
        payload.flush()?;
    }
    let (target, inc, loader, defs, payload) = if pc {
        (
            "--target=x86_64-windows-gnu",
            "-Iinc/x86_64",
            "BOOTX64.EFI",
            [
                format!("-DPC_SIZE={size}ULL"),
                "-DPI_SIZE=0ULL".into(),
                format!("-DPC_SHA=\"{pin}\""),
                "-DPI_SHA=\"unused\"".into(),
            ],
            "pc:\n.incbin \"payload.bin\"\npc_end:\npi:\npi_end:\n",
        )
    } else {
        (
            "--target=aarch64-windows-gnu",
            "-Iinc/aarch64",
            "BOOTAA64.EFI",
            [
                "-DPC_SIZE=0ULL".into(),
                format!("-DPI_SIZE={size}ULL"),
                "-DPC_SHA=\"unused\"".into(),
                format!("-DPI_SHA=\"{pin}\""),
            ],
            "pc:\npc_end:\npi:\n.incbin \"payload.bin\"\npi_end:\n",
        )
    };
    fs::write(
        build.join("payload.s"),
        format!(".section .rdata,\"dr\"\n.balign 8\n.global pc,pc_end,pi,pi_end\n{payload}"),
    )?;
    let source = repo.join("boards/installer/install.c");
    let mut flags = vec![target];
    if !pc {
        flags.push("-DAOS_ARM_VIRT_ONLY");
    }
    flags.extend(defs.iter().map(String::as_str));
    flags.extend([
        "-ffreestanding",
        "-fshort-wchar",
        "-Wall",
        "-Werror",
        "-O2",
        "-Iinc",
        inc,
        "-c",
        source.to_str().unwrap(),
        "-o",
        "boot.obj",
    ]);
    run("clang", &flags)?;
    run("clang", &[target, "-c", "payload.s", "-o", "data.obj"])?;
    run(
        "lld-link",
        &[
            "/subsystem:efi_application",
            "/entry:efi_main",
            "/nodefaultlib",
            "/timestamp:0",
            &format!("/out:{loader}"),
            "boot.obj",
            "data.obj",
        ],
    )?;
    File::create_new(build.join("writer.img"))?.set_len(64 * 1024 * 1024)?;
    run(
        "mformat",
        &["-i", "writer.img", "-F", "-N", "42424242", "::"],
    )?;
    run("mmd", &["-i", "writer.img", "::EFI", "::EFI/BOOT"])?;
    run("mcopy", &["-i", "writer.img", loader, "::EFI/BOOT/"])?;
    let image = dir.join("writer.img");
    fs::rename(build.join("writer.img"), &image)?;
    staging.close()?;
    fs::remove_file(disk)?;
    digest(&image)
}

pub(super) fn digest(path: &Path) -> Result<String> {
    Ok(ok(Command::new("sha256sum").arg(path).output()?)?
        .split_whitespace()
        .next()
        .unwrap()
        .into())
}

fn refuse_pi_tag(repo: &Path, out: &Path, parent: &Path, writer_hash: &str) -> Result<()> {
    let scratch = tempfile::tempdir_in(parent)?;
    let dir = scratch.path();
    prepare_inputs(dir)?;
    let image = dir.join("writer.img");
    fs::copy(parent.join("writer.img"), &image)?;
    check(&image, writer_hash)?;
    let disk = dir.join("port.raw");
    fs::remove_file(&disk)?;
    let mut held = File::create_new(&disk)?;
    held.set_len(SIZE)?;
    write!(held, "agentOS blank v1 pi5b {PI_PIN}")?;
    held.sync_all()?;
    let before = digest(&disk)?;
    let rejected = out.join("foreign");
    fs::create_dir(&rejected)?;
    run_stage(
        repo,
        &rejected,
        dir,
        "arm-installer",
        "arm-runtime",
        Media::ForeignTag,
    )?;
    verify(&held, &disk, &before)?;
    fs::write(
        rejected.join("unchanged.sha256"),
        format!("{before}  port.raw\n"),
    )?;
    drop(held);
    scratch.close()?;
    Ok(())
}

pub(super) fn verify(held: &File, path: &Path, pin: &str) -> Result<()> {
    let a = held.metadata()?;
    let b = fs::symlink_metadata(path)?;
    ensure!(
        b.is_file() && (a.dev(), a.ino()) == (b.dev(), b.ino()),
        "installed disk replaced"
    );
    check(path, pin)
}

// Diagnostic identifiers within one private run, never persistent disk IDs.
pub(super) fn identity(path: &Path) -> Result<[u64; 2]> {
    let m = fs::symlink_metadata(path)?;
    ensure!(m.is_file());
    Ok([m.dev(), m.ino()])
}

pub(super) fn install(repo: &Path, out: &Path, dir: &Path) -> Result<(File, &'static str, String)> {
    prepare_inputs(dir)?;
    let pin = include_str!("../../../boards/qemu-aarch64/admission.sha256")
        .lines()
        .find_map(|l| l.strip_suffix("  admission/port.raw"))
        .unwrap();
    let disk = dir.join("port.raw");
    let writer_hash = writer(repo, dir, &disk, pin, false)?;
    refuse_pi_tag(repo, out, dir, &writer_hash)?;
    check(&dir.join("writer.img"), &writer_hash)?;
    let mut held = File::create_new(&disk)?;
    held.set_len(SIZE)?;
    write!(held, "agentOS blank v1 arm-virt {pin}")?;
    held.sync_all()?;
    run_stage(
        repo,
        out,
        dir,
        "arm-installer",
        "arm-runtime",
        Media::VirtInstall,
    )?;
    verify(&held, &disk, pin)?;
    fs::remove_file(dir.join("writer.img"))?;
    Ok((held, pin, writer_hash))
}

pub(super) fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("aos-arm-install-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let (held, pin, writer_hash) = install(repo, out, dir)?;
    let disk = dir.join("port.raw");
    run_stage(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
    )?;
    verify(&held, &disk, pin)?;
    drop(held);
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec(
            &json!({"passed":true,"profile":"arm-virt-installed","writer_sha256":writer_hash,"disk_sha256":pin,"bytes":SIZE,"same_inode":true,"foreign_tag_refused_unchanged":true,"physical_boot_tested":false,"pi5b_boot_tested":false,"scratch_removed":true}),
        )?,
    )?;
    Ok(())
}

#[test]
fn disk_identity() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("target");
    let pin = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let held = File::create_new(&path)?;
    verify(&held, &path, pin)?;
    let saved = tmp.path().join("saved");
    fs::rename(&path, &saved)?;
    File::create_new(&path)?;
    assert!(verify(&held, &path, pin).is_err());
    fs::remove_file(&path)?;
    std::os::unix::fs::symlink(&saved, &path)?;
    assert!(verify(&held, &path, pin).is_err());
    fs::write(&saved, b"x")?;
    assert!(verify(&held, &saved, pin).is_err());
    Ok(())
}

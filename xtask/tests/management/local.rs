// SPDX-License-Identifier: BSD-2-Clause
//! Local keyboard only. No SSH, guest agent, or forwarded ports.
use super::*;
use serde_json::Value;
use xtask::cmd_test::qualification::{WrittenPair, WrittenProfile};
use xtask::media_transfer::{private_parent, transfer};
#[path = "inventory.rs"]
mod inventory;
#[path = "pi_notices.rs"]
mod pi_notices;
#[path = "sources.rs"]
mod sources;

fn qualify(out: &Path) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    let image = dir.join("installer.raw");
    let pin = env::var("INSTALLER_SHA256")?;
    copy_input(
        &PathBuf::from(env::var("INSTALLER_OUT")?).join("installer.raw"),
        &image,
        128 << 20,
    )?;
    check(&image, &pin)?;
    let pc = env::var("PC99_SHA256")?;
    let pi = env::var("PI5B_SHA256")?;
    exercise(out, scratch, pin, pc, pi)
}

fn exercise(
    out: &Path,
    scratch: tempfile::TempDir,
    pin: String,
    pc: String,
    pi: String,
) -> Result<()> {
    let boards = diagnostic_targets(usb_boot::expected_usb_sizes()?, &pc, &pi);
    write_by_keyboard(out, scratch.path(), &pin, boards)?;
    scratch.close()?;
    Ok(())
}

type KeyboardTarget<'a> = (&'a str, u64, &'a str, &'a str, &'a str);

fn diagnostic_targets<'a>(sizes: (u64, u64), pc: &'a str, pi: &'a str) -> [KeyboardTarget<'a>; 2] {
    [
        ("pc99", sizes.0, "1", "/dev/sdb", pc),
        ("pi5b", sizes.1, "2", "/dev/sdc", pi),
    ]
}

pub(super) fn write_by_keyboard(
    out: &Path,
    dir: &Path,
    pin: &str,
    boards: [KeyboardTarget<'_>; 2],
) -> Result<Vec<File>> {
    let image = dir.join("installer.raw");
    let [(_, pc_bytes, _, _, pc), (_, pi_bytes, _, _, pi)] = boards;
    for digest in [&pc, &pi] {
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid expected disk digest"
        );
    }
    let mut held = Vec::new();
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(dir).args("-machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on -monitor none -qmp unix:installer.qmp,server=on,wait=off -nic none -serial null".split_whitespace());
    for (board, size, ..) in boards {
        let target = File::create_new(dir.join(board))?;
        target.set_len(size)?;
        held.push(target);
        q.args([
            "-drive",
            &format!("if=none,id={board},file={board},format=raw"),
            "-device",
            &format!("usb-storage,drive={board},serial=AOS-{board},removable=on"),
        ]);
    }
    let mut machine = vm(&mut q, &out.join("qemu.log"))?;
    sleep(Duration::from_secs(20));
    // Keep the original limits for the 8/16 GB pair. Large custom
    // media need additional time for the linear scans and readback.
    let extra = pc_bytes.saturating_sub(8_000_000_000) + pi_bytes.saturating_sub(16_000_000_000);
    let mut session = qmp_session(
        dir,
        false,
        Duration::from_secs(480 + extra.div_ceil(1_000_000_000) * 13),
    )?;
    let mut send = |cmd| session(Some(cmd));
    let captures = out.canonicalize()?;
    let screen = |name: &str| json!({"execute":"screendump","arguments":{"filename":captures.join(format!("{name}.png")),"format":"png"}});
    let stats = |reply: Value, board: &str| -> Result<Value> {
        let row = reply
            .as_array()
            .and_then(|a| a.iter().find(|v| v["device"] == board))
            .ok_or_else(|| anyhow::anyhow!("no stats for {board}"))?;
        Ok(row["stats"].clone())
    };
    let mut rows = vec![];
    send(screen("menu"))?;
    type_keys(&mut send, "i\n")?;
    sleep(Duration::from_secs(3));
    send(screen("inventory"))?;
    for (board, size, key, path, hash) in boards {
        type_keys(&mut send, &format!("{key}\n"))?;
        sleep(Duration::from_secs(1));
        send(screen(&format!("select-{board}")))?;
        type_keys(&mut send, "\n")?;
        sleep(Duration::from_secs(3));
        let before = stats(send(json!({"execute":"query-blockstats"}))?, board)?;
        ensure!(before["wr_bytes"] == 0);
        send(screen(&format!("cancelled-{board}")))?;
        type_keys(&mut send, &format!("{key}\n{path}\n"))?;
        // The writer authenticates the entire decompressed disk and
        // flushes pending terminal input before accepting confirmation.
        sleep(Duration::from_secs(
            (3 * size.div_ceil(1_000_000_000)).max(6),
        ));
        send(screen(&format!("confirm-{board}")))?;
        type_keys(&mut send, &format!("WRITE AOS-{board}\n"))?;
        let start = Instant::now();
        let finished = loop {
            sleep(Duration::from_secs(2));
            let after = stats(send(json!({"execute":"query-blockstats"}))?, board)?;
            // Blank scan, body validation and final full readback.
            if after["rd_bytes"].as_u64().unwrap_or_default() >= 3 * size
                && after["wr_bytes"].as_u64().unwrap_or_default() > 0
            {
                break after;
            }
            let extra_reads = size.saturating_sub(16_000_000_000).div_ceil(1_000_000_000);
            if start.elapsed() > Duration::from_secs(148 + 10 * extra_reads) {
                send(screen("timeout"))?;
                anyhow::bail!("{board} did not finish: {after}");
            }
        };
        sleep(Duration::from_secs(5));
        send(screen(&format!("verified-{board}")))?;
        rows.push(json!({"board":board,"bytes":size,"sha256":hash,"cancel_wr_bytes":before["wr_bytes"],"read":finished["rd_bytes"],"written":finished["wr_bytes"]}));
    }
    type_keys(&mut send, "p\n")?;
    let start = Instant::now();
    while machine.0.try_wait()?.is_none() {
        ensure!(
            start.elapsed() < Duration::from_secs(20),
            "shutdown timeout"
        );
        sleep(Duration::from_millis(100));
    }
    ensure!(machine.0.wait()?.success());
    for (board, _, _, _, hash) in boards {
        check(&dir.join(board), hash)?;
    }
    check(&image, pin)?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"installer":pin,"targets":rows,"physical":false}),
        )?,
    )?;
    Ok(held)
}

fn type_keys(send: &mut impl FnMut(Value) -> Result<Value>, text: &str) -> Result<()> {
    for c in text.chars() {
        let code = match c {
            '\n' => "ret".into(),
            '/' => "slash".into(),
            ' ' => "spc".into(),
            '-' => "minus".into(),
            'A'..='Z' => format!("shift-{}", c.to_ascii_lowercase()),
            _ => c.to_string(),
        };
        ensure!(
            send(
                json!({"execute":"human-monitor-command","arguments":{"command-line":format!("sendkey {code} 40")}})
            )? == ""
        );
        sleep(Duration::from_millis(125));
    }
    Ok(())
}
#[test]
#[ignore]
fn keyboard() -> Result<()> {
    report("MGMT_RESULT", qualify)
}

// Check the complete pinned transfer before starting a VM. Only the setup
// image is materialized. The verifier hashes both targets while streaming.

fn selected_transfer(scratch: &Path, written: Option<&Path>) -> Result<[String; 3]> {
    let size = match env::var("TRANSFER_SETUP_BYTES") {
        Ok(value) => value.parse()?,
        Err(env::VarError::NotPresent) => 128 << 20,
        Err(e) => return Err(e.into()),
    };
    let image = scratch.join("installer.raw");
    let pins = xtask::media_transfer::receive_sized(
        &PathBuf::from(env::var("TRANSFER_DIR")?),
        &env::var("TRANSFER_SHA256")?,
        usb_boot::expected_usb_sizes()?,
        size,
        if written.is_some() {
            None
        } else {
            Some(("setup", &image))
        },
    )?;
    if let Some(path) = written {
        // Boot only a verified snapshot of the disk that survived cold readback.
        copy_input(path, &image, size)?;
        check(&image, &pins[0])?;
    }
    Ok(pins)
}
fn receive(out: Option<&Path>) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let [pin, pc, pi] = selected_transfer(scratch.path(), None)?;
    if let Some(out) = out {
        exercise(out, scratch, pin, pc, pi)
    } else {
        Ok(scratch.close()?)
    }
}

#[test]
#[ignore = "requires private transfer directory and independent manifest pin"]
fn verify_transfer() -> Result<()> {
    receive(None)
}

#[test]
#[ignore = "boots extracted setup on isolated QEMU USB"]
fn boot_transfer() -> Result<()> {
    report("MGMT_RESULT", |out| receive(Some(out)))
}

#[path = "fit_setup.rs"]
pub(super) mod fit_setup;

fn publish_image(source: &Path, pin: &str, output: &Path) -> Result<()> {
    let parent = private_parent(output)?;
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    std::io::copy(&mut File::open(source)?, file.as_file_mut())?;
    file.as_file().sync_all()?;
    check(file.path(), pin)?;
    file.persist_noclobber(output)?;
    File::open(parent)?.sync_all()?;
    println!("verified setup disk {output:?} sha256 {pin}");
    Ok(())
}

#[test]
#[ignore = "publish a fresh regular setup file, never a disk device"]
fn unpack_transfer() -> Result<()> {
    let output = PathBuf::from(env::var("TRANSFER_RAW")?);
    let scratch = tempfile::tempdir()?;
    let [pin, _, _] = selected_transfer(scratch.path(), None)?;
    publish_image(&scratch.path().join("installer.raw"), &pin, &output)?;
    scratch.close()?;
    Ok(())
}

#[test]
fn transfer_publication_is_exclusive() -> Result<()> {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let private = tempfile::tempdir()?;
    let dir = private.path();
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    let src = dir.join("source");
    let dst = dir.join("setup.raw");
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    fs::write(&src, b"changed")?;
    ensure!(publish_image(&src, empty, &dst).is_err() && !dst.try_exists()?);
    fs::write(&src, b"")?;
    symlink(&src, &dst)?;
    ensure!(publish_image(&src, empty, &dst).is_err() && dst.is_symlink());
    fs::remove_file(&dst)?;
    publish_image(&src, empty, &dst)?;
    fs::write(&dst, b"existing")?;
    ensure!(publish_image(&src, empty, &dst).is_err() && fs::read(&dst)? == b"existing");
    fs::remove_file(&dst)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o755))?;
    ensure!(publish_image(&src, empty, &dst).is_err() && !dst.try_exists()?);
    Ok(())
}

#[test]
#[ignore = "private keyboard setup, installed PC boots and Pi firmware read"]
fn written_targets() -> Result<()> {
    rehearse_written(WrittenProfile::Diagnostic.into(), None)
}

#[test]
#[ignore = "fresh keyboard menu transfer and reviewed provision receipt"]
fn menu_targets() -> Result<()> {
    menu_rehearsal(None)
}

#[test]
#[ignore = "requires an independently written QEMU USB setup disk"]
fn usb_targets() -> Result<()> {
    menu_rehearsal(Some(Path::new(&env::var("KEYBOARD_USB_RAW")?)))
}

fn menu_rehearsal(written: Option<&Path>) -> Result<()> {
    ensure!(
        env::var_os("KEYBOARD_ARCHIVE").is_none(),
        "menu requires its own transfer"
    );
    let path = PathBuf::from(env::var("BOOT_RECEIPT")?);
    let pair = match env::var_os("AOS_MENU_KEYS") {
        None => WrittenPair::keyboard_receipt(&path)?,
        Some(m) if m == "0" => WrittenPair::keyboard_receipt(&path)?,
        Some(m) if m == "1" => WrittenPair::menu_receipt(&path, WrittenProfile::LocalKeys)?,
        _ => anyhow::bail!("invalid keyboard startup selection"),
    };
    rehearse_written(pair, written)
}

fn rehearse_written(profile: WrittenPair, written: Option<&Path>) -> Result<()> {
    report("MGMT_RESULT", |out| {
        let scratch = tempfile::tempdir()?;
        let ([setup, pc, pi], sizes) = if let Some(path) = env::var_os("KEYBOARD_ARCHIVE") {
            for key in [
                "TRANSFER_DIR",
                "TRANSFER_SHA256",
                "TRANSFER_SETUP_BYTES",
                "PC99_BYTES",
                "PI5B_BYTES",
            ] {
                ensure!(env::var_os(key).is_none(), "archive conflicts with {key}");
            }
            inventory::archive_transfer(Path::new(&path), scratch.path())?
        } else {
            (
                selected_transfer(scratch.path(), written)?,
                usb_boot::expected_usb_sizes()?,
            )
        };
        exercise_written(profile, out, scratch, [setup, pc, pi], sizes)
    })
}

// Keep verification on the files written by the keyboard session. Its
// successful result is a substep, never the top-level boot verdict.
fn exercise_written(
    profile: WrittenPair,
    out: &Path,
    scratch: tempfile::TempDir,
    [setup, pc, pi]: [String; 3],
    sizes: (u64, u64),
) -> Result<()> {
    let keyboard = out.join("keyboard");
    fs::create_dir(&keyboard)?;
    let boards = diagnostic_targets(sizes, &pc, &pi);
    let held = write_by_keyboard(&keyboard, scratch.path(), &setup, boards)?;
    let targets = verify_written(profile, out, &scratch, &held, sizes, &pc, &pi)?;
    drop(held);
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"physical":false,"setup":setup,"pc99":pc,"pi5b":pi,
            "targets":targets,"scratch_removed":true
        }))?,
    )?;
    Ok(())
}

pub(super) fn verify_written(
    profile: WrittenPair,
    out: &Path,
    scratch: &tempfile::TempDir,
    held: &[File],
    sizes: (u64, u64),
    pc: &str,
    pi: &str,
) -> Result<Value> {
    let verify = || -> Result<()> {
        let boards = diagnostic_targets(sizes, pc, pi);
        ensure!(held.len() == boards.len());
        for (file, (name, size, _, _, pin)) in held.iter().zip(boards) {
            ensure!(file.metadata()?.len() == size);
            installed_arm::verify(file, &scratch.path().join(name), pin)?;
        }
        Ok(())
    };
    verify()?;
    let targets = profile.exercise(out, scratch, Path::new(&env::var("PI_READER")?), sizes)?;
    verify()?;
    Ok(targets)
}

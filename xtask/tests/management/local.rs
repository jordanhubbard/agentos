// SPDX-License-Identifier: BSD-2-Clause
//! Local keyboard only. No SSH, guest agent, or forwarded ports.
use super::*;
use serde_json::Value;
#[path = "inventory.rs"]
mod inventory;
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
    let (pc_bytes, pi_bytes) = usb_boot::expected_usb_sizes()?;
    let boards = [
        ("pc99", pc_bytes, "1", "/dev/sdb", pc.as_str()),
        ("pi5b", pi_bytes, "2", "/dev/sdc", pi.as_str()),
    ];
    write_by_keyboard(out, scratch.path(), &pin, boards)?;
    scratch.close()?;
    Ok(())
}

pub(super) fn write_by_keyboard(
    out: &Path,
    dir: &Path,
    pin: &str,
    boards: [(&str, u64, &str, &str, &str); 2],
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
// image is materialized. The two target streams go directly to sha256sum.
fn transfer(scratch: &Path, root: &Path, pin: &str, capacities: (u64, u64)) -> Result<[String; 3]> {
    use std::io::{copy, Read};
    ensure!(
        root.symlink_metadata()?.is_dir() && fs::read_dir(root)?.count() == 4,
        "expected exactly four transfer files"
    );
    let manifest = scratch.join("media.json");
    copy_input(&root.join("media.json"), &manifest, 16384)?;
    check(&manifest, pin)?;
    let m: Value = serde_json::from_slice(&fs::read(&manifest)?)?;
    ensure!(
        m["schema"] == 1
            && m["physical"] == false
            && m["keyboard_qemu"] == true
            && m["ssh_enrollment"] == false
            && m["diagnostic_only"] == true
            && m["media"].as_array().is_some_and(|list| list.len() == 3),
        "unexpected transfer profile"
    );
    let mut pins = [String::new(), String::new(), String::new()];
    let inputs = [
        ("agentos-setup-x86_64.raw.zst", 128 << 20, 128 << 20),
        ("agentos-pc99.raw.zst", capacities.0, 16 << 20),
        ("agentos-pi5b.raw.zst", capacities.1, 16 << 20),
    ];
    for (index, (name, size, limit)) in inputs.into_iter().enumerate() {
        let row = &m["media"][index];
        ensure!(
            row["name"] == name && row["bytes"] == size,
            "wrong media name or capacity for {name}"
        );
        let hash = |field: &str| -> Result<String> {
            let digest = row[field].as_str().unwrap_or_default();
            ensure!(
                digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid digest"
            );
            Ok(digest.to_owned())
        };
        let archive = scratch.join(name);
        copy_input(&root.join(name), &archive, limit)?;
        check(&archive, &hash("packed_sha256")?)?;
        pins[index] = hash("sha256")?;
    }
    for (index, (name, size, _)) in inputs.into_iter().enumerate() {
        let packed = fs::read(scratch.join(name))?;
        ensure!(
            zstd::zstd_safe::find_frame_compressed_size(&packed) == Ok(packed.len())
                && matches!(zstd::zstd_safe::get_frame_content_size(&packed),Ok(Some(n)) if n==size),
            "invalid transfer frame {name}"
        );
        let mut decoder = zstd::Decoder::new(&packed[..])?;
        decoder.window_log_max(23)?;
        let mut stream = decoder.take(size + 1);
        if index == 0 {
            let image = scratch.join("installer.raw");
            ensure!(copy(&mut stream, &mut File::create_new(&image)?)? == size);
            check(&image, &pins[index])?;
        } else {
            let mut sha = Command::new("sha256sum")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()?;
            let decoded = copy(&mut stream, &mut sha.stdin.take().unwrap());
            let digest = ok(sha.wait_with_output()?)?;
            ensure!(
                decoded? == size && digest.split_whitespace().next() == Some(&pins[index]),
                "decoded transfer mismatch for {name}"
            );
        }
        println!("verified {name} {size} {}", pins[index]);
    }
    Ok(pins)
}

fn receive(out: Option<&Path>) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = PathBuf::from(env::var("TRANSFER_DIR")?);
    let [pin, pc, pi] = transfer(
        scratch.path(),
        &root,
        &env::var("TRANSFER_SHA256")?,
        usb_boot::expected_usb_sizes()?,
    )?;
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

pub(super) fn private_parent(output: &Path) -> Result<&Path> {
    use std::os::unix::fs::MetadataExt;
    let parent = output
        .parent()
        .ok_or_else(|| anyhow::anyhow!("missing parent directory"))?;
    let meta = parent.symlink_metadata()?;
    // SAFETY: geteuid takes no arguments.
    ensure!(
        output.is_absolute()
            && meta.is_dir()
            && meta.mode() & 0o077 == 0
            && meta.uid() == unsafe { libc::geteuid() },
        "absolute destination in private directory required"
    );
    Ok(parent)
}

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
    let root = PathBuf::from(env::var("TRANSFER_DIR")?);
    let [pin, _, _] = transfer(
        scratch.path(),
        &root,
        &env::var("TRANSFER_SHA256")?,
        usb_boot::expected_usb_sizes()?,
    )?;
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

// SPDX-License-Identifier: BSD-2-Clause
//! Local keyboard only. No SSH, guest agent, or forwarded ports.
use super::*;
use serde_json::Value;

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
    for digest in [&pc, &pi] {
        ensure!(
            digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid expected disk digest"
        );
    }
    let (pc_bytes, pi_bytes) = usb_boot::expected_usb_sizes()?;
    let boards = [
        ("pc99", pc_bytes, "1", "/dev/sdb", pc.as_str()),
        ("pi5b", pi_bytes, "2", "/dev/sdc", pi.as_str()),
    ];
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(dir).args("-machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on -monitor none -qmp unix:installer.qmp,server=on,wait=off -nic none -serial null".split_whitespace());
    for (board, size, ..) in boards {
        File::create_new(dir.join(board))?.set_len(size)?;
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
    check(&image, &pin)?;
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"installer":pin,"targets":rows,"physical":false}),
        )?,
    )?;
    Ok(())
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

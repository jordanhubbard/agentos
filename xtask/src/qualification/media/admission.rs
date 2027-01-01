// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::io::Read;
use std::os::unix::net::UnixListener;

const CHALLENGE: &str = "[rt] PC99 admission challenge=";
const GRANTED: &str = "[rt] PC99 admission granted";
const REFUSED: &str = "[rt] PC99 admission refused";
const EXPIRED: &str = "[rt] PC99 admission expired";
const PARK: &str = "[rt] parking on fault_ep";

fn trial(run: &Run, disk: &Path, name: &str) -> Result<u64> {
    let sockets = private_dir().tempdir()?;
    let qmp = sockets.path().join("monitor");
    let uart = sockets.path().join("uart");
    let listener = UnixListener::bind(&uart)?;
    listener.set_nonblocking(true)?;
    let mut cmd = Command::new("qemu-system-x86_64");
    cmd.args([
        "-machine",
        "q35,accel=tcg",
        "-cpu",
        "EPYC-Milan-v2",
        "-m",
        "1024",
        "-display",
        "none",
        "-monitor",
        "none",
        "-no-reboot",
        "-nic",
        "none",
        "-serial",
        &format!("unix:{}", uart.display()),
        "-qmp",
        &format!("unix:{},server=on,wait=off", qmp.display()),
        "-drive",
        "if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd",
        "-drive",
        "if=pflash,format=raw,snapshot=on,file=/usr/share/OVMF/OVMF_VARS_4M.fd",
        "-drive",
        &format!("if=ide,format=raw,snapshot=on,file={}", disk.display()),
    ]);
    let start = Instant::now();
    let mut child = run.launch(&mut cmd, name)?;
    let mut monitor = Monitor::open(&qmp, &mut child)?;
    let mut stream = listener.accept()?.0;
    stream.set_read_timeout(Some(Duration::from_millis(150)))?;
    stream.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut log = File::create_new(run.dir.join(format!("{name}.serial")))?;
    let mut bytes = Vec::new();
    let mut tick = None;
    let mut duplicate = false;
    let mut refusal_probe: Option<Instant> = None;
    let allowed = name == "grant";
    let mut buf = [0; 4096];
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(60) && child.0.try_wait()?.is_none(),
            "lost PC99 {name}"
        );
        match stream.read(&mut buf) {
            Ok(0) => bail!("closed UART"),
            Ok(n) => {
                log.write_all(&buf[..n])?;
                bytes.extend_from_slice(&buf[..n]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                if refusal_probe.is_none() {
                    continue;
                }
            }
            Err(e) => return Err(e.into()),
        }
        ensure!(bytes.len() < 1024 * 1024);
        if !bytes.ends_with(b"\n") && !bytes.ends_with(b"\r") {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes).replace('\r', "");
        if tick.is_none() && text.contains(CHALLENGE) && text.ends_with('\n') {
            let id = reading(&text, CHALLENGE)?;
            ensure!(
                id != 0
                    && text.matches("[rt] pd started ok").count() == 5
                    && !text.contains(GRANTED)
            );
            tick = Some(id);
            let mut frame = b"AOS1".to_vec();
            frame.extend_from_slice(&id.to_le_bytes());
            match name {
                "grant" | "skip" => {}
                "opcode" => frame[3] = b'2',
                "mismatch" => frame[11] ^= 1,
                "partial" => frame.truncate(11),
                "silent" => frame.clear(),
                _ => bail!("unknown probe"),
            }
            stream.write_all(&frame)?;
        }
        if allowed && text.contains(GRANTED) && !duplicate {
            stream.write_all(b"AOS1")?;
            stream.write_all(&tick.context("missing prompt")?.to_le_bytes())?;
            duplicate = true;
        }
        if name == "skip" && text.contains("[rt] PC99 incomplete prefix") {
            ensure!(
                text.matches(CHALLENGE).count() == 1
                    && text.matches(GRANTED).count() == 1
                    && text.contains("[rt] pd vspace_create fail err=")
                    && text.matches("[rt] pd started ok").count() == 5
                    && !text.contains("] pc99_survivor: vspace...")
                    && !text.contains(DONE)
                    && !text.contains(PARK)
            );
            break;
        }
        if text.contains(PARK) || text.contains(REFUSED) {
            ensure!(
                text.matches(CHALLENGE).count() == 1
                    && text.contains(FIRMWARE)
                    && text.contains("[rt] boot manifest OK: signature verified")
            );
            if allowed {
                ensure!(
                    duplicate
                        && text.matches(GRANTED).count() == 1
                        && !text.contains(REFUSED)
                        && !text.contains(EXPIRED)
                );
                check_root(&text, None, PcMedia::Survive)?;
            } else {
                ensure!(
                    text.matches(REFUSED).count() == 1
                        && !text.contains(GRANTED)
                        && text.matches("[rt] pd started ok").count() == 5
                        && !text.contains(READY)
                        && !text.contains(DONE)
                        && !text.contains("[rt] boot complete")
                        && !text.contains("[rt] display marker written")
                        && text.matches(EXPIRED).count()
                            == usize::from(matches!(name, "partial" | "silent")),
                    "bad refusal"
                );
                ensure!(!text.contains(PARK));
                if let Some(at) = refusal_probe {
                    if at.elapsed() < Duration::from_millis(500) {
                        continue;
                    }
                } else {
                    stream.write_all(b"AOS1")?;
                    stream.write_all(&tick.context("missing prompt")?.to_le_bytes())?;
                    refusal_probe = Some(Instant::now());
                    continue;
                }
            }
            break;
        }
    }
    monitor.quit(&mut child)?;
    let id = tick.context("no prompt")?;
    run.event(json!({"case":name,"challenge":id,"granted":allowed || name=="skip","completed":allowed,"elapsed_ms":start.elapsed().as_millis(),"shutdown":"QMP quit"}))?;
    Ok(id)
}

pub(super) fn exercise(run: &Run, disk: &Path, skip: bool) -> Result<Value> {
    let pin = sha256_file(disk)?;
    let mut ids = std::collections::BTreeSet::new();
    let cases: &[&str] = if skip {
        &["skip"]
    } else {
        &["grant", "mismatch", "opcode", "partial", "silent"]
    };
    for &name in cases {
        ensure!(ids.insert(trial(run, disk, name)?), "repeated challenge");
        ensure!(sha256_file(disk)? == pin);
    }
    Ok(json!({"disk":disk,"disk_sha256":pin,"trials":ids.len(),"physical_boot":false}))
}

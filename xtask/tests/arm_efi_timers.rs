// SPDX-License-Identifier: BSD-2-Clause
//! Linux host syscall timing stress on disposable AAVMF starts.
//! This never observes a full installation. See the management test for that.
#![cfg(target_os = "linux")]
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    env,
    fs::{self, File},
    io::{BufRead, BufReader, Write},
    os::unix::{fs::DirBuilderExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

fn verify(file: &Path, digest: &str) -> Result<()> {
    let result = Command::new("sha256sum").arg(file).output()?;
    ensure!(
        result.status.success()
            && std::str::from_utf8(&result.stdout)?
                .split_whitespace()
                .next()
                == Some(digest),
        "wrong input {}",
        file.display()
    );
    Ok(())
}

fn inputs(dir: &Path) -> Result<()> {
    let writer = PathBuf::from(env::var("MGMT_WRITER")?);
    let deps = PathBuf::from(env::var("MGMT_DEPS")?);
    let compressed = dir.join("writer.zst");
    fs::copy(writer, &compressed)?;
    verify(
        &compressed,
        "4bb3ccc3b79688654cae4f96073cda44dab5b06ed37d5200b53d99d098494039",
    )?;
    ensure!(
        Command::new("zstd")
            .current_dir(dir)
            .args(["-dq", "writer.zst", "-o", "writer.img"])
            .status()?
            .success(),
        "decompression"
    );
    for line in include_str!("../../docs/qualification/dec21/installer/firmware.sha256").lines() {
        let (digest, path) = line.split_once("  ").context("firmware pins")?;
        if let Some(rel) = path.strip_prefix("dep/") {
            let dest = dir.join(Path::new(rel).file_name().context("firmware")?);
            fs::copy(deps.join(rel), &dest)?;
            verify(&dest, digest)?;
        }
    }
    fs::write(
        dir.join("events"),
        "arm_gt_*\ngic_acknowledge_irq\nusb_xhci_slot_address\n",
    )?;
    Ok(())
}

fn probe(root: &Path, round: usize, lane: usize) -> Result<Value> {
    let fallback = (round + lane) % 2 == 0;
    let dir = root.join(format!("{round}-{lane}"));
    fs::create_dir(&dir)?;
    let mut disk = File::create_new(dir.join("pi.raw"))?;
    disk.set_len(16_000_000_000)?;
    write!(
        disk,
        "agentOS blank v1 pi5b 492a97559791ea31be34d00caaf527cb798153193de69c83c4028788858b9516"
    )?;
    disk.sync_all()?;
    drop(disk);
    let mut cmd = Command::new("strace");
    // Kill the traced process if the tracer dies, including a lost test parent.
    cmd.current_dir(&dir)
        .args([
            "--kill-on-exit",
            "-qq",
            "-ttt",
            "-T",
            "-e",
            "ppoll,io_uring_setup",
            "-o",
            "waits",
            "qemu-system-aarch64",
            "-machine",
            "virt",
            "-accel",
            "tcg",
            "-trace",
            "events=../events,file=irq",
            "-cpu",
            "cortex-a57",
            "-m",
            "1024",
            "-display",
            "none",
            "-nic",
            "none",
            "-monitor",
            "none",
            "-no-reboot",
            "-drive",
            "if=pflash,format=raw,readonly=on,file=../AAVMF_CODE.fd",
            "-drive",
            "if=pflash,format=raw,snapshot=on,file=../AAVMF_VARS.fd",
            "-serial",
            "file:serial",
            "-device",
            "qemu-xhci,id=xhci",
            "-drive",
            "if=none,id=boot,format=raw,readonly=on,file=../writer.img",
            "-device",
            "usb-storage,bus=xhci.0,drive=boot,bootindex=1",
            "-drive",
            "if=none,id=disk,format=raw,file=pi.raw",
            "-device",
            "usb-storage,bus=xhci.0,drive=disk,bootindex=2",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create_new(dir.join("err"))?);
    let parent = std::process::id();
    // SAFETY: only prctl and getppid run between fork and exec.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(std::io::Error::from_raw_os_error(libc::ECHILD));
            }
            Ok(())
        });
    }
    if fallback {
        xtask::arm_efi::select_poll_backend(&mut cmd);
    }
    let start = Instant::now();
    let mut child = cmd.spawn()?;
    thread::sleep(Duration::from_secs(11).saturating_sub(start.elapsed()));
    let serial = fs::read(dir.join("serial"));
    let elapsed_ms = start.elapsed().as_millis();
    let early = child.try_wait()?.is_some();
    if !early {
        child.kill()?;
    }
    child.wait()?;
    let serial = serial?;
    let text = String::from_utf8_lossy(&serial);
    let mut setup = None;
    let mut last = String::new();
    for row in BufReader::new(File::open(dir.join("waits"))?).lines() {
        let row = row?;
        if row.contains(" io_uring_setup(") && setup.is_none() {
            setup = Some(row);
        } else if row.contains(" ppoll(") {
            last = row;
        }
    }
    let setup = setup.context("missing io_uring_setup probe")?;
    let backend = if fallback {
        setup.contains(" = -1 ENOSYS ")
    } else {
        setup
            .split_once(" = ")
            .and_then(|(_, s)| s.split_whitespace().next()?.parse::<u32>().ok())
            .is_some()
    };
    let ok = backend
        && !early
        && text.contains("BdsDxe: starting")
        && text.contains("AOS scanning enrolled disk");
    let timers = fs::metadata(dir.join("irq"))?.len();
    Ok(
        json!({"round":round,"lane":lane,"fallback":fallback,"setup_matched":backend,"elapsed_ms":elapsed_ms,
        "early_exit":early,"serial_bytes":serial.len(),"trace_bytes":timers,"scanned":ok,"last_poll":last}),
    )
}

// This dedicated integration-test process owns no other children.
// Wait until all four tracers have exited before collecting their QEMUs.
fn reap() -> Result<usize> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut count = 0;
    loop {
        let mut status = 0;
        let pid = unsafe { libc::waitpid(-1, &mut status, libc::WNOHANG) };
        if pid < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::ECHILD) {
                return Ok(count);
            }
            if err.kind() != std::io::ErrorKind::Interrupted {
                return Err(err.into());
            }
        } else if pid > 0 {
            ensure!(
                libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL,
                "unexpected emulator exit"
            );
            count += 1;
        } else {
            thread::sleep(Duration::from_millis(10));
        }
        ensure!(Instant::now() < deadline, "lingering emulator");
    }
}

#[test]
#[ignore = "40 fresh disposable QEMU AAVMF starts with strace"]
fn arm_efi_timers() -> Result<()> {
    let out = PathBuf::from(env::var("MGMT_RESULT")?);
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    let result = out.join("result.json");
    fs::write(&result, br#"{"passed":false,"error":"incomplete"}"#)?;
    let mut log = File::create_new(out.join("starts.jsonl"))?;
    let scratch = tempfile::tempdir_in("/var/tmp")?;
    inputs(scratch.path())?;
    ensure!(
        unsafe { libc::prctl(libc::PR_SET_CHILD_SUBREAPER, 1, 0, 0, 0) } == 0,
        "subreaper setup failed"
    );
    let mut scanned = [0; 2];
    for round in 0..10 {
        let outcome = thread::scope(|scope| -> Result<()> {
            let root = scratch.path();
            let handles: Vec<_> = (0..4)
                .map(|lane| scope.spawn(move || probe(root, round, lane)))
                .collect();
            for h in handles {
                let row = h.join().map_err(|_| anyhow::anyhow!("probe panicked"))??;
                writeln!(log, "{row}")?;
                ensure!(
                    row["setup_matched"] == true && row["early_exit"] == false,
                    "invalid timing control"
                );
                if row["scanned"] == true {
                    scanned[usize::from(row["fallback"] == true)] += 1;
                }
            }
            Ok(())
        });
        let count = reap()?;
        outcome?;
        ensure!(count == 4, "expected four retired emulators, found {count}");
        for lane in 0..4 {
            fs::remove_dir_all(scratch.path().join(format!("{round}-{lane}")))?;
        }
    }
    scratch.close()?;
    let pass = scanned[1] == 20;
    fs::write(
        result,
        serde_json::to_vec(
            &json!({"passed":pass,"per_mode":20,"default_scans":scanned[0],"fallback_scans":scanned[1],"emulators_reaped":40}),
        )?,
    )?;
    ensure!(pass, "missing fallback scans");
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Only the stopped Arm QEMU child of the requesting integration test.
use super::*;
use anyhow::Context;
use std::os::fd::{AsRawFd, FromRawFd};

fn owned(rc: libc::c_long) -> std::io::Result<OwnedFd> {
    if rc < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: each successful pidfd syscall returns a fresh descriptor.
    Ok(unsafe { OwnedFd::from_raw_fd(rc as i32) })
}

pub(super) const STATUS: &[u8] = &[1, 14, 3, 0, 0, 0, 0, 12];

pub(super) struct Probe {
    socket: UnixStream,
    fd: i32,
    pid: u32,
}

impl Probe {
    pub(super) fn attach(child: &mut Vm) -> Result<Option<Self>> {
        if env::var_os("AOS_QUEUE_AUDIT").is_none() {
            return Ok(None);
        }
        ensure!(env::var_os("AOS_PORT_AUDIT").is_some());
        ensure!(child.0.try_wait()?.is_none());
        let pid = child.0.id();
        // SAFETY: the only PID comes from the unreaped VM handle.
        let handle = owned(unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) })?;
        let mut found = None;
        for entry in fs::read_dir(format!("/proc/{pid}/fd"))? {
            let entry = entry?;
            if !fs::read_link(entry.path())?
                .as_os_str()
                .as_encoded_bytes()
                .starts_with(b"socket:[")
            {
                continue;
            }
            let fd = entry.file_name().to_string_lossy().parse::<i32>()?;
            // SAFETY: the source process is stopped and the handle pins it.
            let dup =
                owned(unsafe { libc::syscall(libc::SYS_pidfd_getfd, handle.as_raw_fd(), fd, 0) })?;
            let socket = UnixStream::from(dup);
            let peer = match socket.peer_addr() {
                Err(error)
                    if error.raw_os_error() == Some(libc::ENOTCONN)
                        && env::var_os("AOS_LATE_FLAGS").is_some()
                        && socket.local_addr()?.as_pathname() == Some(Path::new("late.qmp")) =>
                {
                    continue
                }
                other => other?,
            };
            if peer.as_pathname() != Some(Path::new("control")) {
                continue;
            }
            ensure!(found.is_none(), "ambiguous control peer");
            found = Some(Self { socket, fd, pid });
        }
        Ok(Some(found.context("no control peer")?))
    }

    pub(super) fn sample(&self, phase: &str, out: &Path, expected: &[u8]) -> Result<()> {
        let mut data = [0u8; 9];
        let mut n = 0;
        let fd = self.socket.as_raw_fd();
        // SAFETY: pointers are writable for the requested sizes. Neither
        // operation consumes input or changes the shared descriptor flags.
        ensure!(
            unsafe { libc::ioctl(fd, libc::FIONREAD, &mut n) } == 0,
            "FIONREAD failed"
        );
        let count = unsafe {
            libc::recv(
                fd,
                data.as_mut_ptr().cast(),
                data.len(),
                libc::MSG_PEEK | libc::MSG_DONTWAIT,
            )
        };
        let size = if count < 0 {
            let err = std::io::Error::last_os_error();
            ensure!(err.kind() == std::io::ErrorKind::WouldBlock, "peek: {err}");
            0
        } else {
            ensure!(count > 0, "closed control peer");
            count as usize
        };
        let bytes = &data[..size];
        fs::write(
            out.join(format!("queue-{phase}.json")),
            serde_json::to_vec(
                &json!({"pid":self.pid,"fd":self.fd,"phase":phase,"queued":n,"bytes":bytes}),
            )?,
        )?;
        ensure!(
            bytes == expected && n == size as i32,
            "{phase}: expected {expected:?}, found {n} bytes {bytes:?}"
        );
        Ok(())
    }
}

fn check_phase(
    value: &serde_json::Value,
    pid: u32,
    fd: i32,
    phase: &str,
    bytes: &[u8],
) -> Result<()> {
    ensure!(
        pid > 0
            && fd >= 0
            && *value
                == json!({"pid":pid,"fd":fd,"phase":phase,"queued":bytes.len(),"bytes":bytes})
    );
    Ok(())
}

fn read(path: &Path) -> Result<serde_json::Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn verify(dir: &Path, held: bool, logged: bool) -> Result<String> {
    let lines = fs::read_to_string(dir.join("events.jsonl"))?;
    let events = lines
        .lines()
        .map(serde_json::from_str)
        .collect::<std::result::Result<Vec<serde_json::Value>, _>>()?;
    ensure!(events.len() == 2 && events[0]["boot_id"] == events[1]["boot_id"]);
    let pid = serde_json::from_value::<u32>(events[1]["pid"].clone())?;
    ensure!(events[0]["prior_pid"] != pid);
    let before = read(&dir.join("queue-before.json"))?;
    let fd = serde_json::from_value::<i32>(before["fd"].clone())?;
    check_phase(&before, pid, fd, "before", &[])?;
    let mut alarm = read(&dir.join("queue-alarm.json"))?;
    check_phase(&alarm, pid, fd, "alarm", STATUS)?;
    alarm["bytes"][1] = json!(13);
    alarm["bytes"][7] = json!(15);
    ensure!(check_phase(&alarm, pid, fd, "alarm", STATUS).is_err());
    let (phase, other, expected) = if held {
        ("fenced", "after", STATUS)
    } else {
        ("after", "fenced", &[][..])
    };
    ensure!(!dir.join(format!("queue-{other}.json")).try_exists()?);
    let last = read(&dir.join(format!("queue-{phase}.json")))?;
    check_phase(&last, pid, fd, phase, expected)?;
    ensure!(check_phase(&last, pid, fd, other, expected).is_err());
    if held {
        ensure!(read(&dir.join("target.exit"))? == json!({"pid":pid,"signal":libc::SIGKILL}));
        ensure!(
            read(&dir.join("control-loss.json"))?
                == json!({"timeout":142,"retry":1,"stdout":"","stderr":"aos-node: previous exchange uncertain, fence target before recovery\n"})
        );
        verify_read(dir, 143, &[])?;
        counters::verify_pending(dir)?;
        ensure!(counters::verify_dir(dir).is_err() && !dir.join("late.bin").try_exists()?);
    } else {
        ensure!(!dir.join("target.exit").try_exists()?);
        counters::verify_dir(dir)?;
        replay_late(dir)?;
        verify_read(dir, 0, &fs::read(dir.join("late.bin"))?)?;
    }
    if logged {
        ensure!(tx::compare(dir, &fs::read(dir.join("control.tx"))?)? == 39);
    }
    Ok(events[1]["boot_id"]
        .as_str()
        .context("no manager")?
        .to_owned())
}

#[test]
fn replay() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/arm-control-queue");
    let mut boots = std::collections::BTreeSet::new();
    for name in ["pilot", "set1", "set2", "set3", "set4"] {
        ensure!(boots.insert(verify(&base.join(name), false, false)?));
    }
    for name in ["log1", "log2", "log3"] {
        ensure!(boots.insert(verify(&base.join(name), false, true)?));
    }
    ensure!(boots.insert(missing(&base.join("log4"))?));
    ensure!(boots.insert(missing(
        &base.join("../usb-direct/recheck/arm-runtime-restart")
    )?));
    for i in 1..=8 {
        use std::io::Read;
        let dir = base.join(format!("uart{i}"));
        ensure!(boots.insert(verify(&dir, false, false)?));
        let mut trace = String::new();
        flate2::read::GzDecoder::new(File::open(dir.join("target.qemu.gz"))?)
            .take(1 << 20)
            .read_to_string(&mut trace)?;
        ensure!(trace.len() < 1 << 20);
        uart::compare(&dir, &trace)?;
    }
    let root = base.join("fence");
    for (run, held) in [(root.clone(), true), (root.join("restart"), false)] {
        let boot = verify(&run.join("arm-runtime-restart"), held, false)?;
        ensure!(read(&run.join("arm-reconciled.json"))?["manager"] == boot && boots.insert(boot));
    }
    let report = read(&root.join("result.json"))?;
    ensure!(
        report["passed"] == true
            && report["cold_restart"] == true
            && report["fenced_pending_status"] == true
            && report["physical"] == false
    );
    Ok(())
}

// This launch failed before the normal restart footer. Preserve the
// empty receive queue and absent reply without accepting it as a pass.
fn missing(dir: &Path) -> Result<String> {
    let before = read(&dir.join("queue-before.json"))?;
    let pid = serde_json::from_value(before["pid"].clone())?;
    let fd = serde_json::from_value(before["fd"].clone())?;
    check_phase(&before, pid, fd, "before", &[])?;
    check_phase(
        &read(&dir.join("queue-alarm.json"))?,
        pid,
        fd,
        "alarm",
        STATUS,
    )?;
    check_phase(&read(&dir.join("queue-after.json"))?, pid, fd, "after", &[])?;
    let event: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(dir.join("events.jsonl"))?)?;
    ensure!(event["prior_pid"] != pid && !dir.join("target.exit").try_exists()?);
    ensure!(
        read(&dir.join("result.json"))?
            == json!({"passed":false,"error":"incomplete STATUS transmit log"})
    );
    ensure!(tx::compare(dir, &fs::read(dir.join("control.tx"))?)? == 0);
    ensure!(
        read(&dir.join("control-loss.json"))?
            == json!({"timeout":142,"retry":1,"stdout":"","stderr":"aos-node: previous exchange uncertain, fence target before recovery\n"})
    );
    counters::verify_pending(dir)?;
    ensure!(counters::verify_dir(dir).is_err() && !dir.join("late.bin").try_exists()?);
    verify_read(dir, 143, &[])?;
    Ok(event["boot_id"].as_str().context("no boot id")?.to_owned())
}

#[test]
fn post_verdict() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/arm-uart-flags");
    let mut boots = std::collections::BTreeSet::new();
    for (name, empty, idle) in [
        ("check", false, 11),
        ("set1", true, 12),
        ("set2", true, 11),
        ("set3", true, 11),
        ("set4", true, 10),
        ("pair", true, 10),
    ] {
        let dir = base.join(name);
        let boot = if empty {
            verify(&dir, false, true)?
        } else {
            missing(&dir)?
        };
        ensure!(boots.insert(boot));
        let mut samples = read(&dir.join("flags.json"))?;
        ensure!(flags::verify(&samples, empty)? == idle);
        ensure!(flags::verify(&samples, !empty).is_err());
        samples[11]["flags"] = json!(if empty { 128 } else { 144 });
        ensure!(flags::verify(&samples, empty).is_err());
        samples.as_array_mut().unwrap().pop();
        ensure!(flags::verify(&samples, empty).is_err());
    }
    Ok(())
}

#[test]
fn suspension_receipts() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/arm-clock");
    let mut boots = std::collections::BTreeSet::new();
    for name in ["a1", "a2", "a3", "a4", "c1", "c2", "c3", "c4", "paired"] {
        let dir = base.join(name);
        let coordinated = !name.starts_with('a');
        let incomplete = matches!(name, "a1" | "a3");
        let expected = if incomplete { 0 } else { 39 };
        let mut row = read(&dir.join("pause.json"))?;
        pause::check(&row, coordinated, expected)?;
        ensure!(pause::check(&row, !coordinated, expected).is_err());
        ensure!(pause::check(&row, coordinated, 39 - expected).is_err());
        let boot = if incomplete {
            let boot = missing(&dir)?;
            let mut delayed = fs::read(dir.join("delayed.tx"))?;
            ensure!(tx::compare(&dir, &delayed)? == 39);
            delayed[585 + 6] ^= 1;
            delayed[585 + 38] ^= 1;
            ensure!(tx::compare(&dir, &delayed).is_err());
            row["complete_by_us"] = row["last_incomplete_us"].clone();
            boot
        } else {
            ensure!(
                read(&dir.join("result.json"))?["passed"] == true
                    && !dir.join("delayed.tx").try_exists()?
            );
            if coordinated {
                row["states"][2]["running"] = json!(true);
            } else {
                row["held_us"] = json!(0);
            }
            verify(&dir, false, true)?
        };
        ensure!(pause::check(&row, coordinated, expected).is_err());
        ensure!(boots.insert(boot));
    }
    Ok(())
}

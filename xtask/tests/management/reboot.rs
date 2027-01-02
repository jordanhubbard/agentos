// SPDX-License-Identifier: BSD-2-Clause
//! A target reboot must not require re-enrolling the management VM.
use super::*;
use std::io::{BufRead, BufReader};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::ExitStatusExt;

#[path = "reboot/counters.rs"]
mod counters;
#[path = "reboot/flags.rs"]
pub(super) mod flags;
#[path = "reboot/pause.rs"]
mod pause;
#[path = "reboot/queue.rs"]
mod queue;
pub(super) use queue::STATUS;
#[path = "reboot/tx.rs"]
mod tx;
#[path = "reboot/uart.rs"]
mod uart;

// One direct OpenSSH child, one remote shell, no reconnection. Never
// interpolate target output into the privileged command stream.
struct Shell {
    process: Vm,
    remote_pid: Option<u32>,
    channel: BufReader<UnixStream>,
}

impl Shell {
    fn open(client: &Client, out: &Path) -> Result<Self> {
        let (local, remote) = UnixStream::pair()?;
        local.set_read_timeout(Some(Duration::from_secs(8)))?;
        local.set_write_timeout(Some(Duration::from_secs(8)))?;
        let mut cmd = Command::new("ssh");
        client.pinned(&mut cmd, &client.key, &[]);
        let process = Vm(cmd
            .arg("exec sh -s")
            .stdin(OwnedFd::from(remote.try_clone()?))
            .stdout(OwnedFd::from(remote))
            .stderr(File::create_new(out.join("shell.log"))?)
            .spawn()?);
        Ok(Self {
            process,
            remote_pid: None,
            channel: BufReader::new(local),
        })
    }
    fn check(&mut self, phase: &'static str, boot: &str, role: &str) -> Result<()> {
        ensure!(self.process.0.try_wait()?.is_none(), "SSH session exited");
        writeln!(
            self.channel.get_mut(),
            "echo {phase}; id -u; cat /etc/stage; cat /proc/sys/kernel/random/boot_id; echo $$"
        )?;
        for expected in [phase, "0", role, boot] {
            let mut line = String::new();
            self.channel.read_line(&mut line)?;
            ensure!(
                line == format!("{expected}\n"),
                "unexpected SSH response {phase} {line:?}"
            );
        }
        let mut pid = String::new();
        self.channel.read_line(&mut pid)?;
        let pid = pid.trim().parse::<u32>()?;
        ensure!(
            pid > 1 && *self.remote_pid.get_or_insert(pid) == pid,
            "remote shell changed"
        );
        Ok(())
    }
}

// A marker from boot one is never evidence of boot two.
fn suffix<'a>(all: &'a [u8], prefix: &[u8]) -> Result<&'a [u8]> {
    let fresh = all
        .strip_prefix(prefix)
        .ok_or_else(|| anyhow::anyhow!("lost console prefix"))?;
    Ok(fresh)
}

#[test]
fn restart_boundary() -> Result<()> {
    let old = b"ready\n";
    assert_eq!(suffix(old, old)?, b"");
    assert_eq!(suffix(b"ready\nnew", old)?, b"new");
    assert!(suffix(b"stale\nnew", old).is_err());
    assert!(suffix(b"ready", old).is_err());
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum LateStatus {
    Resume,
    SavedResume,
    Short,
    Fence,
}

impl LateStatus {
    // Saved boots must reject conflicting probes before dispatch. Recheck here
    // for callers that exercise a restart without going through saved::session.
    pub(super) fn validate_observation(self) -> Result<bool> {
        let flags = env::var_os("AOS_LATE_FLAGS").is_some();
        let port = env::var_os("AOS_PORT_AUDIT").is_some();
        let queue = env::var_os("AOS_QUEUE_AUDIT").is_some();
        if self == Self::Fence {
            ensure!(
                !flags,
                "AOS_LATE_FLAGS is incompatible with fence injection"
            );
            ensure!(
                port && queue,
                "fence requires AOS_PORT_AUDIT and AOS_QUEUE_AUDIT"
            );
        }
        ensure!(!queue || port, "queue audit requires AOS_PORT_AUDIT");
        ensure!(
            !flags || (port && queue && env::var_os("AOS_LATE_TX").is_some()),
            "late flags require AOS_LATE_TX, AOS_PORT_AUDIT and AOS_QUEUE_AUDIT"
        );
        pause::Trial::mode(flags)?;
        Ok(flags)
    }
}

pub(super) fn exercise(
    client: &Client,
    cmd: &mut Command,
    target: &mut Vm,
    out: &Path,
    arm: bool,
    archive: &Path,
    initial: &[u8],
    late: LateStatus,
) -> Result<()> {
    let observe = arm && late.validate_observation()?;
    fs::create_dir(out)?;
    let mut events = File::create_new(out.join("events.jsonl"))?;
    let boot = management_boot(client)?;
    let mut shell = Shell::open(client, out)?;
    let role = if arm { "arm-runtime" } else { "runtime" };
    shell.check("before", &boot, role)?;
    let prior = target.0.id();
    let t = Instant::now();
    target.0.kill()?;
    ensure!(
        target.0.wait()?.signal() == Some(libc::SIGKILL),
        "target was not killed"
    );
    let reaped = t.elapsed().as_micros();
    shell.check("absent", &boot, role)?;
    let absent = t.elapsed().as_micros();
    let snapshot = capture_status(client)?;
    ensure!(snapshot == json!({"rotations":0,"target_start":0,"discarded_bytes":0}));
    ensure!(
        console_snapshot(client, &snapshot)? == initial,
        "unexpected console during outage"
    );
    use std::os::unix::fs::DirBuilderExt;
    let frames = out.join("frames");
    fs::DirBuilder::new().mode(0o700).create(&frames)?;
    fs::copy(archive.join("first"), frames.join("000"))?;
    fs::copy(archive.join("second"), frames.join("001"))?;
    let gap = frames.join("002");
    ensure!(
        archive_read(client, Some(&frames.join("001")), &gap)?.is_empty(),
        "unexpected bytes in outage"
    );
    writeln!(
        events,
        "{}",
        json!({"prior_pid":prior,"reaped_us":reaped,"absent_shell_us":absent,"ssh_pid":shell.process.0.id(),"remote_shell_pid":shell.remote_pid,"boot_id":boot,"prefix":initial.len()})
    )?;
    let launched = t.elapsed().as_micros();
    if observe {
        cmd.args(["-qmp", "unix:late.qmp,server=on,wait=off"]);
    }
    if arm && env::var_os("AOS_LATE_UART").is_some() {
        for event in ["pl011_fifo_rx_put", "pl011_read_fifo", "pl011_write"] {
            cmd.args(["-trace", event]);
        }
    }
    *target = vm(cmd, &out.join("target.qemu"))?;
    let marker = if arm {
        "AOS node management UART ready"
    } else {
        "[rt] parking on fault_ep"
    };
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        ensure!(
            Instant::now() < deadline && target.0.try_wait()?.is_none(),
            "no new target boot"
        );
        let all = console_snapshot(client, &snapshot)?;
        fs::write(out.join("console"), &all)?;
        let fresh = suffix(&all, initial)?;
        if fresh.windows(marker.len()).any(|w| w == marker.as_bytes()) {
            let fresh = std::str::from_utf8(fresh)?;
            if arm {
                ensure!(
                    fresh.contains("AOS payload matched")
                        && fresh.contains("AOS node admission ready")
                        && !fresh.contains("AOS node resumed="),
                    "unexpected admission at restart"
                );
            } else {
                ensure!(
                    fresh.contains("[rt] root_task_main:")
                        && fresh.contains("[rt] display marker written")
                        && fresh.contains("PC99 survivor calls=32 page intact"),
                    "missing PC99 lifecycle"
                );
            }
            break;
        }
        sleep(Duration::from_millis(250));
    }
    let observed = t.elapsed().as_micros();
    shell.check("after", &boot, role)?;
    if arm {
        // The old session ended at sequence 13. A fresh boot must reject
        // its continuation before any new lifecycle command is sent.
        let stale = client.ssh(&client.key, "aos-node 14 status")?;
        fs::write(out.join("stale.json"), &stale.stdout)?;
        ensure!(
            stale.status.code() == Some(3)
                && serde_json::from_slice::<serde_json::Value>(&stale.stdout)?
                    == json!({"seq":14,"result":129,"active":0,"epoch":0,"retired":0,"counters":[0,0,0,0]}),
            "prior sequence continued across restart"
        );
        exercise_arm(client, out)?;
    }
    let all = console_snapshot(client, &snapshot)?;
    let fresh = suffix(&all, initial)?;
    fs::write(out.join("console"), &all)?;
    let fresh = std::str::from_utf8(fresh)?;
    ensure!(fresh.matches(marker).count() == 1 && !fresh.contains("FAILED"));
    if arm {
        for event in [
            "AOS node resumed=1",
            "AOS node eviction complete",
            "AOS node resumed=2",
            "AOS node cross-write fault retired=2",
        ] {
            ensure!(
                fresh.matches(event).count() == 1,
                "missing or duplicate {event}"
            );
        }
    }
    let second = archive_read(client, Some(&gap), &frames.join("003"))?;
    ensure!(
        second == fresh.as_bytes(),
        "archive disagrees with restart snapshot"
    );
    // Independently bind the four raw records before offline cursor audit.
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new_with_prefix(b"agentos-watch-v1\0");
    digest.update(0u64.to_be_bytes());
    for index in 0..4 {
        let bytes = fs::read(frames.join(format!("{index:03}")))?;
        digest.update((bytes.len() as u64).to_be_bytes());
        digest.update(bytes);
    }
    let pin = format!("{:x}", digest.finalize());
    let report = audit_watch(&frames, None, 4, &pin, true)?;
    ensure!(
        report["start"] == 0
            && report["next"] == all.len()
            && report["captured"] == all.len()
            && report["skipped"] == 0
            && report["boot_id"] == boot
    );
    fs::write(out.join("audit.json"), serde_json::to_vec_pretty(&report)?)?;
    ensure!(management_boot(client)? == boot && target.0.try_wait()?.is_none());
    shell.check("verified", &boot, role)?;
    if arm {
        let tx = if env::var_os("AOS_LATE_TX").is_some() {
            Some(
                cmd.get_current_dir()
                    .ok_or_else(|| anyhow::anyhow!("missing target directory"))?
                    .join("control.tx"),
            )
        } else {
            None
        };
        let mut pause = pause::Trial::new(cmd, observe)?;
        let result = interrupted_status(client, target, out, &mut shell, tx, late, pause.as_mut());
        if observe && out.join("control.tx").is_file() {
            let sample = flags::record(cmd, out);
            if let Err(e) = &sample {
                eprintln!("post-verdict observation: {e}");
            }
            if let Some(p) = &pause {
                let observation = p.finish(out);
                if let Err(e) = &observation {
                    eprintln!("clock observation: {e}");
                }
                if result.is_ok() {
                    observation?;
                }
            }
            result?;
            sample?;
        } else {
            result?;
        }
    }
    writeln!(
        events,
        "{}",
        json!({"pid":target.0.id(),"spawn_start_us":launched,"ready_observed_us":observed,"ssh_pid":shell.process.0.id(),"remote_shell_pid":shell.remote_pid,"boot_id":boot,"suffix":second.len(),"skipped":0})
    )?;
    println!(
        "restart {role} held SSH intact, {}+{} bytes, observed at {observed} us",
        initial.len(),
        second.len()
    );
    Ok(())
}

// Replay checks recorded console continuity only. An offline archive
// cannot establish that an SSH session or the recorded processes lived.
#[test]
fn replay() -> Result<()> {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/managed-reboot");
    replay_profiles(&evidence, &["pc99", "arm", "installed"])
}

pub(super) fn replay_profiles(evidence: &Path, profiles: &[&str]) -> Result<()> {
    use std::io::Read;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    for profile in profiles {
        let case = evidence.join(profile);
        let expected: serde_json::Value =
            serde_json::from_slice(&fs::read(case.join("audit.json"))?)?;
        let pin = expected["archive_sha256"].as_str().unwrap();
        let events = fs::read_to_string(case.join("events.jsonl"))?
            .lines()
            .map(serde_json::from_str::<serde_json::Value>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(events.len() == 2);
        let [before, after] = [&events[0], &events[1]];
        ensure!(
            before["boot_id"] == expected["boot_id"] && after["boot_id"] == expected["boot_id"]
        );
        for field in ["ssh_pid", "remote_shell_pid"] {
            ensure!(before[field].as_u64().is_some_and(|p| p > 1) && before[field] == after[field]);
        }
        let times = [
            before["reaped_us"].as_u64().unwrap(),
            before["absent_shell_us"].as_u64().unwrap(),
            after["spawn_start_us"].as_u64().unwrap(),
            after["ready_observed_us"].as_u64().unwrap(),
        ];
        ensure!(times.windows(2).all(|t| t[0] <= t[1]));
        let tmp = tempfile::tempdir()?;
        let frames = tmp.path();
        fs::set_permissions(frames, fs::Permissions::from_mode(0o700))?;
        for index in 0..4 {
            let name = format!("{index:03}");
            let raw = fs::read(case.join(format!("{name}.gz")))?;
            let mut stream = flate2::bufread::GzDecoder::new(raw.as_slice());
            let mut frame = Vec::new();
            (&mut stream).take(3 << 20).read_to_end(&mut frame)?;
            ensure!(stream.get_ref().is_empty() && frame.len() < (3 << 20));
            let payload = frame.splitn(2, |b| *b == b'\n').nth(1).unwrap();
            match index {
                0 => ensure!(!payload.is_empty() && before["prefix"] == payload.len()),
                3 => ensure!(!payload.is_empty() && after["suffix"] == payload.len()),
                _ => ensure!(payload.is_empty()),
            }
            File::options()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(frames.join(name))?
                .write_all(&frame)?;
        }
        ensure!(audit_watch(frames, None, 4, pin, true)? == expected && expected["skipped"] == 0);
        let last = frames.join("003");
        let mut altered = fs::read(&last)?;
        *altered.last_mut().unwrap() ^= 1;
        fs::write(&last, altered)?;
        audit_watch(frames, None, 4, pin, false)?;
        fs::copy(frames.join("000"), &last)?;
        audit_watch(frames, None, 4, pin, false)?;
        println!(
            "{profile} pinned four-frame audit passed, changed byte and stale first frame refused"
        );
    }
    Ok(())
}

// Terminal fault injection only, on a disposable target after both
// workers have retired. Never resend commands in the operational path.
fn interrupted_status(
    client: &Client,
    target: &mut Vm,
    out: &Path,
    shell: &mut Shell,
    tx: Option<PathBuf>,
    late: LateStatus,
    mut pause: Option<&mut pause::Trial>,
) -> Result<()> {
    let pid = target.0.id() as libc::pid_t;
    ensure!(target.0.try_wait()?.is_none());
    if let Some(p) = pause.as_deref_mut() {
        p.before_stop()?;
    }
    // SAFETY: an owned, unreaped child. Vm also kills stopped children on error.
    unsafe {
        ensure!(libc::kill(pid, libc::SIGSTOP) == 0);
        let mut status = 0;
        ensure!(libc::waitpid(pid, &mut status, libc::WUNTRACED) == pid);
        ensure!(libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP);
        if let Some(p) = pause.as_deref_mut() {
            p.stopped = Some(Instant::now());
        }
    }
    counters::snapshot(client, out, 0)?;
    let probe = queue::Probe::attach(target)?;
    if let Some(p) = &probe {
        p.sample("before", out, &[])?;
    }
    let lost = client.noninteractive(
        &client.key,
        "aos-node 14 status; rc=$?; echo exit=$rc; exit $rc",
        &[],
    )?;
    fs::write(
        out.join("timeout.txt"),
        [&lost.stdout[..], &lost.stderr].concat(),
    )?;
    ensure!(
        lost.status.code() == Some(142) && lost.stdout == b"exit=142\n",
        "{lost:?}"
    );
    counters::snapshot(client, out, 1)?;
    if let Some(p) = &probe {
        p.sample("alarm", out, queue::STATUS)?;
    }
    // The timed-out helper closed its port. Arm the independent reader
    // before the target can send a late frame into an unopened channel.
    // Do not consume bytes until the guard has refused the second helper.
    open_late(shell)?;
    if late != LateStatus::Fence {
        if let Some(p) = pause.as_deref_mut() {
            p.resume = Some(Instant::now());
        }
        ensure!(unsafe { libc::kill(pid, libc::SIGCONT) } == 0);
        if let Some(p) = pause {
            p.after_resume()?;
        }
    }
    sleep(Duration::from_millis(400));
    let retry = client.noninteractive(&client.key, "aos-node 14 status", &[])?;
    let report = json!({"timeout":lost.status.code(),"retry":retry.status.code(),
        "stdout":String::from_utf8_lossy(&retry.stdout),"stderr":String::from_utf8_lossy(&retry.stderr)});
    fs::write(
        out.join("control-loss.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    ensure!(
        retry.status.code() == Some(1)
            && retry.stdout.is_empty()
            && String::from_utf8_lossy(&retry.stderr).contains("previous exchange uncertain"),
        "{report}"
    );
    // Independent root inspection of the abandoned frame, never clear the lock.
    let raw = capture_late(shell, out);
    if late == LateStatus::Fence {
        ensure!(raw.is_err());
        verify_read(out, 143, &[])?;
        counters::snapshot(client, out, 2)?;
        counters::verify_pending(out)?;
        let p = probe.ok_or_else(|| anyhow::anyhow!("missing queue observer"))?;
        p.sample("fenced", out, queue::STATUS)?;
        drop(p);
        history::kill_manager(target, out, "target")?;
        println!("fenced stopped target {pid} with unanswered STATUS");
        return Ok(());
    }
    let drained = probe.map(|p| p.sample("after", out, &[])).transpose();
    counters::snapshot(client, out, 2)?;
    if let Some(path) = tx {
        use std::io::Read;
        // First boot reused this command. QEMU must truncate its old log.
        // Keep one extra byte to make a stale or overlong stream fail.
        let mut sent = Vec::new();
        File::open(path)?.take(16 * 39 + 1).read_to_end(&mut sent)?;
        fs::write(out.join("control.tx"), &sent)?;
        let count = tx::compare(out, &sent)?;
        println!("STATUS 14 chardev log {count}/39 bytes after 15 matched replies");
        ensure!(count == 39, "incomplete STATUS transmit log");
    }
    if late == LateStatus::SavedResume && raw.is_err() && verify_read(out, 143, &[]).is_ok() {
        return Err(raw.unwrap_err().context(saved::NoReply));
    }
    let raw = raw?;
    drained?;
    check_late(out, &raw)?;
    if env::var_os("AOS_PORT_AUDIT").is_some() {
        counters::verify_dir(out)?;
    }
    fs::write(out.join("late.bin"), raw)?;
    println!("late STATUS 14 matched terminal counters after guarded refusal");
    Ok(())
}

fn check_late(out: &Path, raw: &[u8]) -> Result<()> {
    ensure!(
        raw == expected_late(out)?,
        "late response differs from STATUS 13"
    );
    Ok(())
}

fn expected_late(out: &Path) -> Result<Vec<u8>> {
    let rows = fs::read_to_string(out.join("node.jsonl"))?;
    let last: serde_json::Value = serde_json::from_str(rows.lines().last().unwrap_or(""))?;
    let reply = &last["reply"];
    ensure!(
        last["request"] == "13 status"
            && reply["seq"] == 13
            && reply["result"] == 4
            && reply["epoch"] == 3
            && reply["active"] == 0
            && reply["retired"] == 3
    );
    let counts: [u64; 4] = serde_json::from_value(reply["counters"].clone())?;
    let mut expected = vec![1, 14, 4, 0, 3, 3];
    for n in counts {
        expected.extend(n.to_le_bytes());
    }
    expected.push(expected.iter().fold(0, |a, b| a ^ b));
    Ok(expected)
}

pub(super) fn replay_late(out: &Path) -> Result<()> {
    let event: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("control-loss.json"))?)?;
    ensure!(
        event
            == json!({"timeout":142,"retry":1,"stdout":"",
        "stderr":"aos-node: previous exchange uncertain, fence target before recovery\n"})
    );
    let mut bytes = fs::read(out.join("late.bin"))?;
    check_late(out, &bytes)?;
    ensure!(check_late(out, &bytes[..38]).is_err());
    // A different terminal count with its checksum repaired must fail.
    bytes[6] ^= 1;
    bytes[38] ^= 1;
    ensure!(check_late(out, &bytes).is_err());
    Ok(())
}

// The two workers are retired. A delayed STATUS must still carry
// exactly the counters last seen on this link, even with a valid XOR.
#[test]
fn delayed_status_archive() -> Result<()> {
    let evidence =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/control-loss");
    for case in ["before", "installed", "full"] {
        let last: serde_json::Value =
            serde_json::from_slice(&fs::read(evidence.join(format!("{case}-last.json")))?)?;
        let event: serde_json::Value =
            serde_json::from_slice(&fs::read(evidence.join(format!("{case}.json")))?)?;
        let mut reply = last["reply"].clone();
        ensure!(
            last["request"] == "13 status"
                && reply["seq"] == 13
                && reply["active"] == 0
                && reply["retired"] == 3
                && reply["epoch"] == 3
                && reply["result"] == 4
        );
        ensure!(event["timeout"] == 142);
        reply["seq"] = json!(14);
        if case == "before" {
            ensure!(
                event["retry"] == 0
                    && event["stderr"] == ""
                    && serde_json::from_str::<serde_json::Value>(
                        event["stdout"].as_str().unwrap()
                    )? == reply
            );
            continue;
        }
        ensure!(
            event["retry"] == 1
                && event["stdout"] == ""
                && event["stderr"]
                    == "aos-node: previous exchange uncertain, fence target before recovery\n"
        );
        let mut expected = vec![1u8, 14, 4, 0, 3, 3];
        for n in reply["counters"].as_array().unwrap() {
            expected.extend(n.as_u64().unwrap().to_le_bytes());
        }
        expected.push(expected.iter().fold(0, |a, b| a ^ b));
        ensure!(
            expected.len() == 39 && expected == fs::read(evidence.join(format!("{case}.bin")))?
        );
    }
    Ok(())
}
fn open_late(shell: &mut Shell) -> Result<()> {
    writeln!(
        shell.channel.get_mut(),
        "exec 3</dev/aos-control && echo reader-ready"
    )?;
    let mut line = String::new();
    shell.channel.read_line(&mut line)?;
    ensure!(
        line == "reader-ready\n",
        "late reader unavailable: {line:?}"
    );
    Ok(())
}

#[test]
#[ignore = "real SSH manager with injected binary fragments on its private control socket"]
fn fragments() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let scratch = tempfile::Builder::new()
            .prefix("aos-late-")
            .tempdir_in("/var/tmp")?;
        let dir = scratch.path();
        prepare_manager_inputs(dir)?;
        let (manager, client, _, _) = start_manager(repo, out, dir, "arm-runtime", "installer")?;
        let boot = management_boot(&client)?;
        let mut shell = Shell::open(&client, out)?;
        let mut port = UnixStream::connect(dir.join("arm-runtime/control"))?;
        port.set_write_timeout(Some(Duration::from_secs(3)))?;
        let mut payload = [0xa5; 39];
        payload[..10].copy_from_slice(b"\0\ndone=0\n\xff");
        for count in [10, 0, 38, 39] {
            let case = out.join(count.to_string());
            fs::create_dir(&case)?;
            shell.check("before", &boot, "arm-runtime")?;
            open_late(&mut shell)?;
            port.write_all(&payload[..count])?;
            let result = capture_late(&mut shell, &case);
            println!("injected {count}: {result:?}");
            verify_read(&case, if count == 39 { 0 } else { 143 }, &payload[..count])?;
            ensure!(!case.join("late.bin").try_exists()?);
            if count == 39 {
                ensure!(result? == payload);
            } else {
                ensure!(result.is_err());
                ensure!(fs::read(case.join("late.partial"))? == payload[..count]);
            }
            shell.check("after", &boot, "arm-runtime")?;
        }
        drop((port, shell, manager));
        scratch.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "boot":boot,"passed":true,"lengths":[10,0,38,39],"target_attached":false,"scratch_removed":true
            }))?,
        )?;
        Ok(())
    })
}
// Preserve the reader's exit status even when no bytes arrive. Only the
// trusted manager constructs the header. Never interpolate target bytes.
fn capture_late(shell: &mut Shell, out: &Path) -> Result<[u8; 39]> {
    shell.channel.get_mut().write_all(
        br#"f=$(mktemp /run/late.XXXXXX) || exit 1; timeout 3 dd bs=1 count=39 <&3 >"$f" 2>/dev/null; rc=$?; exec 3<&-; n=$(wc -c <"$f") && echo "late $rc $n" && cat "$f" && rm "$f" && echo done || exit 1
"#,
    )?;
    read_late(&mut shell.channel, out)
}

fn read_late(input: &mut impl BufRead, out: &Path) -> Result<[u8; 39]> {
    use std::io::Read;
    let mut header = Vec::new();
    let mut payload = Vec::new();
    let mut trailer = Vec::new();
    let mut remote = None;
    let mut declared = None;
    let result = (|| -> Result<[u8; 39]> {
        input.by_ref().take(32).read_until(b'\n', &mut header)?;
        let line = std::str::from_utf8(&header)?;
        let mut fields = line.split_ascii_whitespace();
        ensure!(fields.next() == Some("late"), "invalid late header");
        let rc = fields
            .next()
            .ok_or_else(|| anyhow::anyhow!("missing status"))?
            .parse::<u8>()?;
        let size = fields
            .next()
            .ok_or_else(|| anyhow::anyhow!("missing length"))?
            .parse::<u8>()?;
        ensure!(
            size <= 39 && line == format!("late {rc} {size}\n"),
            "invalid late frame length or header"
        );
        remote = Some(rc);
        declared = Some(size);
        input
            .by_ref()
            .take(u64::from(size))
            .read_to_end(&mut payload)?;
        ensure!(payload.len() == usize::from(size), "truncated late payload");
        input.by_ref().take(5).read_to_end(&mut trailer)?;
        ensure!(trailer == b"done\n", "missing late trailer");
        ensure!(
            rc == 0 && size == 39,
            "late STATUS incomplete: remote exit {rc}, {size}/39 bytes"
        );
        Ok(payload.as_slice().try_into().unwrap())
    })();
    fs::write(
        out.join("late-read.json"),
        serde_json::to_vec_pretty(&json!({
            "header":header,"remote_status":remote,"declared":declared,
            "received":payload.len(),"trailer":trailer,
            "error":result.as_ref().err().map(ToString::to_string)
        }))?,
    )?;
    if result.is_err() {
        fs::write(out.join("late.partial"), &payload)?;
    } else {
        fs::write(out.join("late.received"), &payload)?;
    }
    result
}

pub(super) fn verify_read(out: &Path, code: u8, bytes: &[u8]) -> Result<()> {
    let size = bytes.len();
    let complete = code == 0 && size == 39;
    let error =
        (!complete).then(|| format!("late STATUS incomplete: remote exit {code}, {size}/39 bytes"));
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(out.join("late-read.json"))?)?;
    ensure!(
        saved
            == json!({
                "header":format!("late {code} {size}\n").as_bytes(),
                "remote_status":code, "declared":size, "received":size,
                "trailer":b"done\n","error":error
            })
    );
    let (name, other) = if complete {
        ("late.received", "late.partial")
    } else {
        ("late.partial", "late.received")
    };
    ensure!(fs::read(out.join(name))? == bytes && !out.join(other).try_exists()?);
    Ok(())
}

#[test]
fn late_framing() -> Result<()> {
    let mut good = b"late 0 39\n".to_vec();
    let payload = [0x0a; 39];
    good.extend(payload);
    good.extend(b"done\n");
    for size in 0..good.len() {
        let tmp = tempfile::tempdir()?;
        ensure!(read_late(&mut &good[..size], tmp.path()).is_err());
        let received = fs::read(tmp.path().join("late.partial"))?;
        ensure!(received == payload[..size.saturating_sub(10).min(39)]);
    }
    let tmp = tempfile::tempdir()?;
    ensure!(read_late(&mut &good[..], tmp.path())? == payload);
    verify_read(tmp.path(), 0, &payload)?;
    for header in [
        "late 0 40\n",
        "late 0 039\n",
        "late 0 39 extra\n",
        "late 256 39\n",
        "late 1 39\n",
        "late 0 38\n",
        "late 0 39                       \n",
    ] {
        let tmp = tempfile::tempdir()?;
        let wire = [header.as_bytes(), &payload[..], b"done\n"].concat();
        ensure!(read_late(&mut &wire[..], tmp.path()).is_err());
        ensure!(!tmp.path().join("late.received").try_exists()?);
    }
    // A local read deadline with a live peer must retain the observed
    // prefix without treating that prefix as a complete remote read.
    let tmp = tempfile::tempdir()?;
    let (local, mut peer) = UnixStream::pair()?;
    local.set_read_timeout(Some(Duration::from_millis(80)))?;
    peer.write_all(b"late 0 39\npart")?;
    let err = read_late(&mut BufReader::new(local), tmp.path()).unwrap_err();
    let kind = err.downcast_ref::<std::io::Error>().unwrap().kind();
    ensure!(matches!(
        kind,
        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
    ));
    ensure!(fs::read(tmp.path().join("late.partial"))? == b"part");
    let event: serde_json::Value =
        serde_json::from_slice(&fs::read(tmp.path().join("late-read.json"))?)?;
    ensure!(
        event["received"] == 4
            && event["declared"] == 39
            && event["remote_status"] == 0
            && !event["error"].is_null()
    );
    Ok(())
}

#[test]
fn fragment_archive() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/arm-late/final");
    let result: serde_json::Value = serde_json::from_slice(&fs::read(root.join("result.json"))?)?;
    ensure!(
        result["passed"] == true
            && result["scratch_removed"] == true
            && result["target_attached"] == false
            && result["lengths"] == json!([10, 0, 38, 39])
    );
    let mut bytes = [0xa5; 39];
    bytes[..10].copy_from_slice(b"\0\ndone=0\n\xff");
    for count in [0, 10, 38, 39] {
        let dir = root.join(count.to_string());
        verify_read(&dir, if count == 39 { 0 } else { 143 }, &bytes[..count])?;
        ensure!(!dir.join("late.bin").try_exists()?);
    }
    Ok(())
}

#[test]
#[ignore = "private Arm virt management audit with debugfs counters"]
fn port_audit() -> Result<()> {
    ensure!(env::var_os("AOS_PORT_AUDIT").is_some());
    report("MGMT_RESULT", |out| {
        let tmp = tempfile::tempdir()?;
        prepare_inputs(tmp.path())?;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        run_stage(
            repo,
            out,
            tmp.path(),
            "arm-runtime",
            "arm-installer",
            Media::Standard,
        )?;
        tmp.close()?;
        fs::write(out.join("result.json"), b"{\"passed\":true}")?;
        Ok(())
    })
}

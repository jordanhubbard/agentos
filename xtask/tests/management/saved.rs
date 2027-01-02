// SPDX-License-Identifier: BSD-2-Clause
//! A new process must rely only on installed media and private operator history.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

#[path = "saved/progress.rs"]
pub(super) mod progress;

fn private(path: &Path) -> Result<()> {
    let m = path.symlink_metadata()?;
    // SAFETY: geteuid takes no arguments.
    ensure!(
        m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "private directory required: {path:?}"
    );
    Ok(())
}
pub(super) fn regular(path: &Path) -> Result<File> {
    ensure!(
        path.symlink_metadata()?.is_file(),
        "expected regular file {path:?}"
    );
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    ensure!(file.metadata()?.is_file());
    Ok(file)
}
pub(super) fn text(path: &Path) -> Result<String> {
    let mut s = String::new();
    regular(path)?.take(1048577).read_to_string(&mut s)?;
    ensure!(s.len() <= 1048576);
    Ok(s)
}
fn data(root: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_str(&text(&root.join(name))?)?)
}
fn inventory(root: &Path) -> Result<Value> {
    let cmd = restart::place(root, &Value::Null, "journal-list")
        .env_remove("MGMT_POOL")
        .output()?;
    Ok(serde_json::from_str(&ok(cmd)?)?)
}

fn history(root: &Path, generation: usize) -> Result<Value> {
    let rows = inventory(root)?;
    let list = rows.as_array().context("missing inventory")?;
    ensure!(list.len() == 4 + 2 * generation, "unexpected journal count");
    let mut expected = Vec::new();
    let mut boots = std::collections::BTreeSet::new();
    for n in 0..=generation {
        let dir = if n == 0 {
            root.to_owned()
        } else {
            root.join(format!("boot-{n}"))
        };
        for (job, name, pending) in [
            ("arm-progress", "arm-reconciled.json", "a"),
            ("pc99-survivor", "reconciled.json", "b"),
        ] {
            let entry = restart::witness(&dir, name)?;
            let boot = entry.manager;
            ensure!(boots.insert(boot.clone()), "reused manager boot");
            let intent = json!({"version":1,"job":job,"manager":boot,"request":entry.request});
            expected.push(match entry.receipt {
                Some(receipt) => json!({"historical":true,"intent":intent,"receipt":receipt}),
                None => {
                    ensure!(n > 0);
                    json!({"unconfirmed":true,"intent":intent})
                }
            });
            if n == 0 {
                expected.push(json!({
                    "unconfirmed":true,
                    "intent":{"version":1,"job":job,"manager":boot,"request":pending.repeat(32)}
                }));
            }
        }
        // Earlier snapshots must describe exactly their prefix of this journal.
        if n < generation {
            let archived = data(&dir, "inventory.json")?;
            let snapshot = archived.as_array().context("missing prior inventory")?;
            ensure!(
                snapshot.len() == expected.len() && expected.iter().all(|r| snapshot.contains(r)),
                "changed inventory at generation {n}"
            );
        }
    }
    ensure!(
        expected.iter().all(|r| list.contains(r)),
        "lost journal item"
    );
    Ok(rows)
}

#[derive(Debug)]
pub(super) struct NoReply;
impl std::fmt::Display for NoReply {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("no Arm STATUS reply after guard rejection")
    }
}

fn fence_receipt(dir: &Path, injected: bool) -> Result<Value> {
    ensure!(!progress::present(dir)?);
    let restart = dir.join("arm-runtime-restart");
    private(&restart)?;
    let control = data(&restart, "control-loss.json")?;
    ensure!(
        control
            == json!({"retry":1,"stderr":"aos-node: previous exchange uncertain, fence target before recovery\n","stdout":"","timeout":142})
    );
    ensure!(text(&restart.join("timeout.txt"))?.lines().next() == Some("exit=142"));
    let read = data(&restart, "late-read.json")?;
    ensure!(
        read == json!({"header":b"late 143 0\n","remote_status":143,"declared":0,"received":0,"trailer":b"done\n","error":"late STATUS incomplete: remote exit 143, 0/39 bytes"})
    );
    ensure!(
        text(&restart.join("late.partial"))?.is_empty()
            && !restart.join("late.received").try_exists()?
    );
    let pc = data(dir, "pc.json")?;
    let events = text(&restart.join("events.jsonl"))?;
    let event: Value = serde_json::from_str(events.lines().next().context("missing reap")?)?;
    ensure!(event["prior_pid"] == pc["arm_pid"] && event["reaped_us"].is_u64());
    ensure!(
        pc["arm_manager"] == event["boot_id"]
            && pc["arm_manager"] == data(dir, "arm-reconciled.json")?["manager"]
            && pc["placement"]["manager"] == data(dir, "reconciled.json")?["manager"]
    );
    let mut pids = std::collections::BTreeSet::new();
    let mut exits = Vec::new();
    for (path, name) in [
        (dir, "pc-target.exit"),
        (dir, "pc-runtime.exit"),
        (dir, "arm-runtime.exit"),
        (&restart, "target.exit"),
    ] {
        let exit = data(path, name)?;
        let pid = exit["pid"].as_u64().context("missing PID")?;
        ensure!(pid > 1 && exit["signal"] == 9 && pids.insert(pid));
        exits.push(exit);
    }
    ensure!(exits[0]["pid"] == pc["pc_pid"] && pc["revoked"] == true);
    ensure!(pc["arm_pid"]
        .as_u64()
        .is_some_and(|pid| pid > 1 && pids.insert(pid)));
    // The stopped-target experiment completes exercise(), whereas a real
    // timeout returns before the successful restart event can be emitted.
    let mut lines = events.lines().skip(1);
    if injected {
        let queue = data(&restart, "queue-fenced.json")?;
        ensure!(
            queue["phase"] == "fenced"
                && queue["pid"] == exits[3]["pid"]
                && queue["queued"] == reboot::STATUS.len()
                && queue["bytes"] == json!(reboot::STATUS)
        );
        let after: Value = serde_json::from_str(lines.next().context("missing stopped target")?)?;
        ensure!(after["pid"] == exits[3]["pid"] && after["boot_id"] == event["boot_id"]);
    }
    ensure!(lines.next().is_none());
    Ok(json!({"exits":exits,"prior":event,"control":control,"read":read}))
}

fn inspect(root: &Path) -> Result<(usize, PathBuf)> {
    inspect_for(root, false)
}

fn inspect_for(root: &Path, recovery: bool) -> Result<(usize, PathBuf)> {
    inspect_mode(root, recovery, false)
}

const INCOMPLETE: &str = r#"{"passed":false,"error":"incomplete"}"#;
const READY: &str = "verified.json";

// Absence checks must include dangling links without following them.
fn entry_present(path: &Path) -> Result<bool> {
    match path.symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e).with_context(|| format!("checking {path:?}")),
    }
}

fn require_no_target_exit(dir: &Path) -> Result<()> {
    ensure!(!progress::present(dir)?);
    let restart = dir.join("arm-runtime-restart");
    // Historical snapshots can omit the restart directory. Never
    // follow a replacement directory to decide that a marker is absent.
    if entry_present(&restart)? {
        private(&restart)?;
        ensure!(
            !entry_present(&restart.join("target.exit"))?,
            "target.exit conflicts with successful boot at {dir:?}"
        );
    }
    Ok(())
}

fn verified(root: &Path, dir: &Path, n: usize, previous: Option<usize>) -> Result<Value> {
    use sha2::{Digest, Sha256};
    let mut hash = Sha256::new();
    for path in [
        root.join("disk-identity.jsonl"),
        dir.join("challenges.jsonl"),
        dir.join("inventory.json"),
    ] {
        let bytes = text(&path)?;
        hash.update((bytes.len() as u64).to_be_bytes());
        hash.update(bytes.as_bytes());
    }
    let mut value = json!({"passed":true,"generation":n,"same_inodes_checked":true,
        "physical":false,"pi_executed":false,"records":4+2*n,
        "evidence_sha256":format!("{:x}",hash.finalize())});
    if let Some(parent) = previous {
        value["recovery_of"] = json!(parent);
    }
    Ok(value)
}

fn inspect_mode(root: &Path, recovery: bool, finish: bool) -> Result<(usize, PathBuf)> {
    private(root)?;
    private(&root.join("journal"))?;
    let result = data(root, "result.json")?;
    ensure!(
        result["passed"] == true
            && result["persistent_pair"] == true
            && result["offline_history"] == true
            && result["placement"] == true,
        "incomplete installation"
    );
    let mut count = 0;
    for entry in fs::read_dir(root)? {
        if entry?.file_name().as_encoded_bytes().starts_with(b"boot-") {
            count += 1;
        }
    }
    ensure!(!finish || count > 0, "no boot to finish");
    let mut last = root.to_path_buf();
    let mut pending = None;
    for n in 1..=count {
        let dir = root.join(format!("boot-{n}"));
        private(&dir)?;
        // An unfinished launch is neither a verified publication nor a fence.
        // Count even a dangling link as pending, never as permission to boot.
        let prepared = entry_present(&dir.join(READY))?;
        let finishing = finish && n == count;
        ensure!(
            !prepared || finishing,
            "pending boot publication at boot {n}"
        );
        let marker = text(&dir.join("result.json")).context("incomplete previous boot")?;
        ensure!(
            prepared || marker != INCOMPLETE,
            "boot {n} is incomplete without {READY}. Inspect the boot evidence before proceeding"
        );
        let state = if finishing {
            ensure!(marker == INCOMPLETE, "no interrupted publication");
            let result = verified(root, &dir, n, pending)?;
            ensure!(
                text(&dir.join(READY))?.as_bytes() == serde_json::to_vec_pretty(&result)?,
                "wrong prepared result"
            );
            result
        } else {
            let result: Value =
                serde_json::from_str(&marker).context("incomplete previous boot")?;
            if result.get("evidence_sha256").is_some() {
                ensure!(
                    result == verified(root, &dir, n, pending)?,
                    "boot evidence changed"
                );
            }
            result
        };
        ensure!(
            state["recovery_of"] == json!(pending),
            "invalid recovery link"
        );
        pending = None;
        if state["passed"] == false {
            let injected = state["injected"].as_bool().context("missing fence mode")?;
            let fence = match state["error"].as_str() {
                Some("unanswered STATUS") => fence_receipt(&dir, injected)?,
                Some("short Arm progress") => {
                    let proof = progress::receipt(&dir)?;
                    ensure!(injected == proof["pause_us"].is_u64());
                    proof
                }
                _ => anyhow::bail!("invalid fence"),
            };
            ensure!(state["fence"] == fence, "invalid fence");
            pending = Some(n);
        } else {
            ensure!(
                state["passed"] == true
                    && state.get("fence").is_none()
                    && state.get("error").is_none()
            );
            require_no_target_exit(&dir)?;
        }
        ensure!(
            state["generation"] == n
                && state["records"] == 4 + 2 * n
                && state["same_inodes_checked"] == true
                && state["physical"] == false,
            "incomplete previous boot"
        );
        // A recorded success also needs the matching challenge history.
        let events = challenges(&dir)?;
        restart::verify_challenges(&last, &dir, &events)?;
        last = dir;
    }
    ensure!(
        data(&last, "inventory.json")? == history(root, count)?,
        "journal changed since previous boot"
    );
    ensure!(
        pending.is_some() == recovery,
        "recovery requires exactly one terminal fenced boot; ordinary boot requires none"
    );
    Ok((count + 1, last))
}

fn challenges(dir: &Path) -> Result<Vec<Value>> {
    text(&dir.join("challenges.jsonl"))?
        .lines()
        .map(|line| Ok(serde_json::from_str(line)?))
        .collect()
}

fn media(root: &Path, dir: &Path) -> Result<Vec<(File, PathBuf, String)>> {
    let src = root.join("media");
    private(&src)?;
    ensure!(fs::read_dir(&src)?.count() == 3, "unexpected media files");
    let saved = text(&root.join("disk-identity.jsonl"))?;
    usb_boot::check_disk_phases(&saved, &["before", "after", "saved"])?;
    let mut disks = vec![];
    for (name, row) in ["installed.raw", "port.raw"].into_iter().zip(saved.lines()) {
        let row: Value = serde_json::from_str(row)?;
        let source = src.join(name);
        let held = regular(&source)?;
        let meta = held.metadata()?;
        ensure!(
            row["dev"] == meta.dev() && row["ino"] == meta.ino() && row["bytes"] == meta.len(),
            "installed disk replaced"
        );
        let pin = row["sha256"].as_str().context("missing pin")?;
        let target = dir.join(name);
        fs::hard_link(&source, &target)?;
        installed_arm::verify(&held, &target, pin)?;
        disks.push((held, target, pin.to_owned()));
    }
    let firmware = dir.join("port-boot.bin");
    let hash = include_str!("../../../boards/qemu-aarch64/admission.sha256")
        .lines()
        .find_map(|l| l.strip_suffix("  admission/port-boot.bin"))
        .unwrap();
    copy_input(&src.join("port-boot.bin"), &firmware, 96 << 20)?;
    check(&firmware, hash)?;
    Ok(disks)
}

#[test]
#[ignore = "boot previously installed QEMU PC99 and Arm virt disks"]
fn boot() -> Result<()> {
    session(Action::Boot)
}

#[test]
#[ignore = "foreground QEMU pair runtime"]
fn serve() -> Result<()> {
    session(Action::Serve)
}

fn runtime_duration(raw: &str) -> Result<Duration> {
    let seconds = raw.parse::<u64>()?;
    ensure!(
        seconds.to_string() == raw && (1..=86400).contains(&seconds),
        "runtime must be 1..86400 seconds"
    );
    Ok(Duration::from_secs(seconds))
}

#[test]
fn runtime_bounds() -> Result<()> {
    for raw in ["", "0", "01", "+1", "1 ", "86401", "18446744073709551616"] {
        ensure!(runtime_duration(raw).is_err());
    }
    for raw in ["1", "3600", "86400"] {
        ensure!(runtime_duration(raw)?.as_secs().to_string() == raw);
    }
    Ok(())
}

#[test]
#[ignore = "offline installed pair preflight"]
fn preflight() -> Result<()> {
    session(Action::Check)
}

#[test]
#[ignore = "hold Arm stopped and prove guard and reaping"]
fn fence() -> Result<()> {
    session(Action::Fence)
}
#[test]
#[ignore = "pause the disposable Arm worker during placement"]
fn short_progress() -> Result<()> {
    session(Action::Short)
}

#[test]
#[ignore = "cold recovery after verified failure"]
fn recover() -> Result<()> {
    session(Action::Recover)
}

#[test]
#[ignore = "finish publication after verified boot only"]
fn finish() -> Result<()> {
    session(Action::Finish)
}

#[test]
#[ignore = "terminate the disposable harness after staging a verified boot"]
fn interrupt() -> Result<()> {
    session(Action::Interrupt)
}

#[derive(PartialEq)]
enum Action {
    Serve,
    Finish,
    Interrupt,
    Check,
    Boot,
    Fence,
    Short,
    Recover,
}

// Check the directory entry itself, including a dangling link. A stale
// manifest can indicate an interrupted privileged session. Never repair
// or replace it as a side effect of preflight.
fn require_inactive(root: &Path) -> Result<()> {
    for name in ["session.json", ".session.pending"] {
        ensure!(
            !entry_present(&root.join(name))?,
            "stale SSH session requires inspection: {name}"
        );
    }
    Ok(())
}

#[test]
fn invalid_observation_precedes_pair_access() -> Result<()> {
    // Exercise the real entry points without mutating the test runner's environment.
    let scratch = tempfile::tempdir()?;
    for (target, settings, reason) in [
        (
            "saved::fence",
            "AOS_PORT_AUDIT AOS_QUEUE_AUDIT AOS_LATE_TX AOS_LATE_FLAGS",
            "incompatible with fence",
        ),
        ("saved::fence", "AOS_PORT_AUDIT", "fence requires"),
        ("saved::boot", "AOS_QUEUE_AUDIT", "queue audit requires"),
        ("saved::recover", "AOS_LATE_FLAGS", "late flags require"),
        ("saved::interrupt", "AOS_PAUSE_TRIAL", "requires Arm flags"),
    ] {
        let mut cmd = Command::new(env::current_exe()?);
        cmd.args(["--exact", target, "--ignored", "--nocapture"])
            .env_clear()
            .env("PAIR_STATE", scratch.path());
        for name in settings.split_whitespace() {
            cmd.env(name, "1");
        }
        let run = cmd.output()?;
        ensure!(
            !run.status.success() && String::from_utf8_lossy(&run.stderr).contains(reason),
            "{target}: expected {reason}, got {run:?}"
        );
        ensure!(fs::read_dir(scratch.path())?.next().is_none());
    }
    Ok(())
}

#[test]
fn refuse_stale_operator_files() -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    for name in ["session.json", ".session.pending"] {
        let path = root.join(name);
        fs::write(&path, "stale")?;
        ensure!(require_inactive(root).is_err());
        ensure!(text(&path)? == "stale");
        fs::remove_file(&path)?;
        std::os::unix::fs::symlink("absent", &path)?;
        ensure!(require_inactive(root).is_err());
        fs::remove_file(&path)?;
    }
    require_inactive(root)
}

fn session(action: Action) -> Result<()> {
    let runtime = if action == Action::Serve {
        ensure!(
            debug_duration()?.is_none(),
            "cannot combine runtime and debug"
        );
        Some(runtime_duration(&env::var("PAIR_RUNTIME_SECONDS")?)?)
    } else {
        None
    };
    let finish = action == Action::Finish;
    let launch = action != Action::Check && !finish;
    let inject = action == Action::Fence;
    let recovery = action == Action::Recover;
    let late = if action == Action::Short {
        ensure!(env::var_os("AOS_LATE_TX").is_some());
        reboot::LateStatus::Short
    } else if inject {
        reboot::LateStatus::Fence
    } else {
        reboot::LateStatus::SavedResume
    };
    if launch {
        late.validate_observation()?;
        debug_duration()?;
    }
    ensure!(env::var_os("AOS_TEST_ADDRESS").is_none() && env::var_os("AOS_PC99_DISPLAY").is_none());
    let root = PathBuf::from(env::var("PAIR_STATE")?);
    private(&root)?;
    let lock = File::open(&root)?;
    lock.try_lock().context("pair already active")?;
    require_inactive(&root)?;
    let (generation, last) = if finish {
        inspect_mode(&root, false, true)?
    } else if recovery {
        inspect_for(&root, true)?
    } else {
        inspect(&root)?
    };
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    let disks = media(&root, dir)?;
    if !launch {
        drop(disks);
        scratch.close()?;
        if finish {
            publish_result(&last)?;
            println!("Published boot {} without replay.", generation - 1);
            return Ok(());
        }
        println!("Pair preflight passed. Next boot {generation}.");
        return Ok(());
    }
    prepare_manager_inputs(dir)?;
    let out = root.join(format!("boot-{generation}"));
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    fs::write(out.join("result.json"), INCOMPLETE)?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let prior = restart::Prior {
        root: &root,
        source: restart::Previous::Saved {
            last: &last,
            output: &out,
            runtime,
        },
    };
    let outcome = run_with_tcg(
        repo,
        &out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
        Tcg::Default,
        late,
        |arm, vm| {
            let mut run = || {
                installed_pc::run_pc(
                    repo,
                    &out,
                    dir,
                    arm,
                    vm,
                    installed_pc::Scenario::Both,
                    None,
                    Some(&prior),
                )
            };
            if action == Action::Short {
                progress::pause(dir, &out, run)?;
                anyhow::bail!("short injection did not fail");
            }
            Ok(Some(run()?))
        },
    );
    let failure = match outcome {
        Err(err) if err.is::<NoReply>() || err.is::<progress::Short>() => Some(err),
        other => {
            other?;
            None
        }
    };
    let fenced = inject || failure.is_some();
    for (file, path, pin) in disks {
        installed_arm::verify(&file, &path, &pin)?;
        installed_arm::verify(
            &file,
            &root.join("media").join(path.file_name().unwrap()),
            &pin,
        )?;
    }
    scratch.close()?;
    let events = challenges(&out)?;
    restart::verify_challenges(&last, &out, &events)?;
    let rows = history(&root, generation)?;
    fs::write(
        out.join("inventory.json"),
        serde_json::to_vec_pretty(&rows)?,
    )?;
    let mut result = json!({"passed":!fenced,"generation":generation,"same_inodes_checked":true,"physical":false,"pi_executed":false,"records":rows.as_array().unwrap().len()});
    if recovery {
        result["recovery_of"] = json!(generation - 1);
    }
    if failure
        .as_ref()
        .is_some_and(|err| err.is::<progress::Short>())
    {
        result["fence"] = progress::receipt(&out)?;
        result["error"] = json!("short Arm progress");
        result["injected"] = json!(action == Action::Short);
    } else if fenced {
        result["fence"] = fence_receipt(&out, inject)?;
        result["error"] = json!("unanswered STATUS");
        result["injected"] = json!(inject);
    }
    if !fenced {
        require_no_target_exit(&out)?;
        result = verified(&root, &out, generation, recovery.then_some(generation - 1))?;
    }
    let mut stage = tempfile::NamedTempFile::new_in(&out)?;
    serde_json::to_writer_pretty(&mut stage, &result)?;
    stage.as_file().sync_all()?;
    if fenced {
        stage.persist(out.join("result.json"))?;
    } else {
        stage.persist_noclobber(out.join(READY))?;
        if action == Action::Interrupt {
            eprintln!("Interrupted after verification before publication");
            std::process::exit(86);
        }
        publish_result(&out)?;
    }
    if let Some(err) = failure {
        return Err(err);
    }
    if inject {
        println!("Fence injection verified. Boot failed as intended. Explicit recovery required.");
        return Ok(());
    }
    println!("Pair boot {out:?} {result}");
    Ok(())
}

fn publish_result(out: &Path) -> Result<()> {
    fs::rename(out.join(READY), out.join("result.json"))?;
    Ok(())
}

#[test]
fn replay_saved_history() -> Result<()> {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/usb-persist/repeated");
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    let journal = root.join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    history::copy_records(&fixture, &journal)?;
    for name in [".", "boot-1", "boot-2"] {
        let dest = root.join(name);
        if name != "." {
            fs::DirBuilder::new().mode(0o700).create(&dest)?;
            fs::copy(
                fixture.join(name).join("challenges.jsonl"),
                dest.join("challenges.jsonl"),
            )?;
        }
        for file in [
            "result.json",
            "inventory.json",
            "reconciled.json",
            "arm-reconciled.json",
        ] {
            fs::copy(fixture.join(name).join(file), dest.join(file))?;
        }
    }
    ensure!(inspect(root)?.0 == 3);
    for (name, bytes) in [
        ("boot-2/result.json", r#"{"passed":false}"#),
        ("boot-2/challenges.jsonl", ""),
        ("boot-1/inventory.json", "[]"),
        ("boot-1/arm-reconciled.json", "{}"),
        ("journal/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.intent", "{}"),
    ] {
        let path = root.join(name);
        let original = fs::read(&path)?;
        fs::write(&path, bytes)?;
        ensure!(inspect(root).is_err(), "accepted altered {name}");
        fs::write(&path, original)?;
    }
    let result = root.join("boot-2/result.json");
    fs::remove_file(&result)?;
    symlink(fixture.join("boot-2/result.json"), &result)?;
    ensure!(inspect(root).is_err());
    fs::remove_file(&result)?;
    ensure!(Command::new("mkfifo").arg(&result).status()?.success());
    ensure!(inspect(root).is_err());
    fs::remove_file(&result)?;
    fs::copy(fixture.join("boot-2/result.json"), result)?;
    ensure!(inspect(root)?.0 == 3);

    // The history fixture omits disks. Exercise the publication checks
    // separately from the descriptor and digest checks in session().
    fs::write(root.join("disk-identity.jsonl"), "fixture")?;
    let last = root.join("boot-2");
    let prepared = last.join(READY);
    let result = last.join("result.json");
    let finish = || inspect_mode(root, false, true);
    ensure!(finish().is_err());
    fs::write(&result, INCOMPLETE)?;
    for attempt in [inspect(root), inspect_for(root, true), finish()] {
        ensure!(attempt
            .unwrap_err()
            .to_string()
            .contains("boot 2 is incomplete"));
    }
    ensure!(text(&result)? == INCOMPLETE && !prepared.exists());
    symlink("absent", &prepared)?;
    ensure!(inspect(root)
        .unwrap_err()
        .to_string()
        .contains("pending boot publication"));
    ensure!(finish().is_err() && prepared.is_symlink());
    fs::remove_file(&prepared)?;
    let bytes = serde_json::to_vec_pretty(&verified(root, &last, 2, None)?)?;
    for bad in [b"{}".as_slice(), &bytes[..bytes.len() - 1]] {
        fs::write(&prepared, bad)?;
        ensure!(finish().is_err());
    }
    fs::write(&prepared, &bytes)?;
    for attempt in [inspect(root), inspect_for(root, true)] {
        ensure!(attempt
            .unwrap_err()
            .to_string()
            .contains("pending boot publication"));
    }
    ensure!(finish()?.0 == 3);
    // The legacy fixture has no restart directory. When present, a
    // redirected directory or even a dangling exit marker conflicts
    // with a successful result. Do not consume the pending receipt.
    let restart = last.join("arm-runtime-restart");
    let exit = restart.join("target.exit");
    fs::DirBuilder::new().mode(0o700).create(&restart)?;
    symlink("absent", &exit)?;
    ensure!(finish().is_err(), "accepted dangling target.exit");
    ensure!(exit.is_symlink() && fs::read(&prepared)? == bytes && text(&result)? == INCOMPLETE);
    fs::remove_file(&exit)?;
    fs::write(&exit, "{}")?;
    ensure!(finish().is_err(), "accepted target.exit");
    fs::remove_file(&exit)?;
    fs::remove_dir(&restart)?;
    symlink(root, &restart)?;
    ensure!(finish().is_err(), "accepted redirected restart directory");
    fs::remove_file(&restart)?;
    symlink("absent", &restart)?;
    ensure!(finish().is_err(), "accepted dangling restart directory");
    fs::remove_file(&restart)?;
    for path in [
        root.join("disk-identity.jsonl"),
        last.join("inventory.json"),
        last.join("challenges.jsonl"),
    ] {
        let old = fs::read(&path)?;
        let mut altered = old.clone();
        altered.push(b' ');
        fs::write(&path, altered)?;
        ensure!(finish().is_err());
        fs::write(&path, old)?;
    }
    fs::write(&result, "{}")?;
    ensure!(finish().is_err());
    fs::write(&result, INCOMPLETE)?;
    ensure!(finish()?.1 == last);
    publish_result(&last)?;
    ensure!(fs::read(result)? == bytes && !prepared.exists());
    ensure!(inspect(root)?.0 == 3 && finish().is_err());
    fs::DirBuilder::new().mode(0o700).create(&restart)?;
    symlink("absent", &exit)?;
    ensure!(
        inspect(root).is_err(),
        "accepted contradictory boot history"
    );
    fs::remove_file(&exit)?;
    ensure!(inspect(root)?.0 == 3);
    fs::write(root.join("disk-identity.jsonl"), "other")?;
    ensure!(inspect(root).is_err());
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Before,
    AfterPc,
    AfterJobs,
}

pub(super) fn debug_phase() -> Result<Phase> {
    let Some(value) = env::var_os("PAIR_DEBUG_PHASE") else {
        return Ok(Phase::AfterJobs);
    };
    ensure!(
        env::var_os("PAIR_DEBUG_SECONDS").is_some(),
        "inspection requires a debug interval"
    );
    match value.to_str() {
        Some("before") => Ok(Phase::Before),
        Some("after-pc") => Ok(Phase::AfterPc),
        _ => anyhow::bail!("expected PAIR_DEBUG_PHASE=before or after-pc"),
    }
}

pub(super) fn debug_duration() -> Result<Option<Duration>> {
    debug_phase()?;
    match env::var("PAIR_DEBUG_SECONDS") {
        Ok(s) => {
            let seconds = s.parse::<u64>()?;
            ensure!(
                (1..=300).contains(&seconds),
                "debug interval must be 1..300 seconds"
            );
            Ok(Some(Duration::from_secs(seconds)))
        }
        Err(env::VarError::NotPresent) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

// No comments, options or shell metacharacters in the remotely installed line.
// ssh-keygen creates the key. The manager's SSH server validates the blob.
fn operator_line(public: &str) -> Result<&str> {
    let line = public.strip_suffix('\n').context("missing key newline")?;
    // OpenSSH writes a separator even when the comment is empty.
    let line = line.strip_suffix(' ').unwrap_or(line);
    let blob = line.strip_prefix("ssh-ed25519 ").context("key type")?;
    ensure!(
        blob.len() == 68
            && blob
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/'),
        "invalid operator identity"
    );
    Ok(line)
}

struct Operator<'a> {
    manager: &'a Client,
    role: &'static str,
    key: PathBuf,
    pin: PathBuf,
    public: String,
    boot: String,
}

impl<'a> Operator<'a> {
    fn new(manager: &'a Client, role: &'static str, dir: &Path) -> Result<Self> {
        let key = dir.join(role);
        let pin = key.with_extension("pin");
        copy_input(&manager.pin, &pin, 4096)?;
        ok(Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-C", "", "-f"])
            .arg(&key)
            .output()?)?;
        let public = operator_line(&text(&key.with_extension("pub"))?)?.to_owned();
        Ok(Self {
            manager,
            role,
            key,
            pin,
            public,
            boot: management_boot(manager)?,
        })
    }

    fn authorize(&self) -> Result<()> {
        self.manager.deny(&self.key, "Permission denied")?;
        self.manager.command(&format!(
            "cd /root/.ssh && umask 077 && set -C && cat authorized_keys >.grant && printf '%s\\n' '{}' >>.grant && mv .grant authorized_keys",
            self.public
        ))?;
        let identity = ok(self.manager.ssh(
            &self.key,
            r#"test -t 0 && test "$(id -u)" = 0 && printf '\nroot %s %s\n' "$(cat /etc/stage)" "$(cat /proc/sys/kernel/random/boot_id)""#,
        )?)?;
        let expected = format!("root {} {}", self.role, self.boot);
        ensure!(
            identity.lines().any(|s| s.trim() == expected),
            "unexpected operator role {identity:?}"
        );
        Ok(())
    }

    fn revoke(&self) -> Result<()> {
        self.manager.command(&format!(
            "cd /root/.ssh && umask 077 && set -C && grep -Fvx '{}' authorized_keys >.revoke && mv .revoke authorized_keys",
            self.public
        ))?;
        Ok(())
    }

    fn check_revoked(&self) -> Result<()> {
        self.manager.deny(&self.key, "Permission denied")?;
        ensure!(
            management_boot(self.manager)? == self.boot,
            "manager changed during revocation"
        );
        Ok(())
    }

    fn entry(&self) -> Value {
        json!({"boot":self.boot,"identity":self.key,"port":self.manager.port,"known_hosts":self.pin})
    }
}

#[test]
fn strict_operator_line() -> Result<()> {
    let valid = format!("ssh-ed25519 {}+/\n", "a".repeat(66));
    ensure!(operator_line(&valid)? == valid.trim_end());
    ensure!(operator_line(&valid.replace('\n', " \n"))? == valid.trim_end());
    for invalid in [
        valid.replace("ssh-ed25519", "ssh-rsa"),
        valid.replace('+', "'"),
        valid.replace('/', "\n"),
        valid.replace('+', ""),
        valid.repeat(2),
        valid.replace('\n', " comment\n"),
    ] {
        ensure!(operator_line(&invalid).is_err());
    }
    Ok(())
}

pub(super) fn window(
    root: &Path,
    out: &Path,
    arm_client: &Client,
    pc_client: &Client,
    pc: &mut Vm,
    arm: &mut Vm,
    runtime: Option<Duration>,
) -> Result<()> {
    let Some(duration) = runtime.or(debug_duration()?) else {
        return Ok(());
    };
    let secrets = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()?;
    let a = Operator::new(arm_client, "arm-runtime", secrets.path())?;
    let b = Operator::new(pc_client, "pc-runtime", secrets.path())?;
    ensure!(a.public != b.public && a.boot != b.boot);
    // Always try both removals, including a lost grant acknowledgement or
    // publication failure. A failed window tears down the disposable VMs.
    let socket = if runtime.is_some() {
        let socket = std::os::unix::net::UnixDatagram::bind(secrets.path().join("stop.sock"))?;
        socket.set_nonblocking(true)?;
        Some(socket)
    } else {
        None
    };
    let result = (|| {
        a.authorize()?;
        b.authorize()?;
        arm_client.deny(&b.key, "Permission denied")?;
        pc_client.deny(&a.key, "Permission denied")?;
        publish(root, [&a, &b], duration, pc, arm, socket.as_ref())
    })();
    let end = Instant::now();
    let arm_removed = a.revoke();
    let pc_removed = b.revoke();
    arm_removed?;
    pc_removed?;
    let removed_ms = end.elapsed().as_millis();
    a.check_revoked()?;
    b.check_revoked()?;
    drop(socket);
    secrets.close()?;
    if let Some(receipt) = result? {
        fs::write(
            out.join("runtime.json"),
            serde_json::to_vec_pretty(&receipt)?,
        )?;
    }
    fs::write(
        out.join(match debug_phase()? {
            Phase::Before => "operator-before.json",
            Phase::AfterPc => "operator-after-pc.json",
            Phase::AfterJobs => "operator.json",
        }),
        serde_json::to_vec_pretty(&json!({
            "seconds":duration.as_secs(),"removal_ms":removed_ms,"checked_ms":end.elapsed().as_millis(),
            "arm":a.boot,"pc":b.boot,"cross_role_denied":true,"new_login_denied":true,
            "retained_management":true,"existing_shells_terminated":false
        }))?,
    )?;
    Ok(())
}

fn stop_index(
    socket: &std::os::unix::net::UnixDatagram,
    boots: [&str; 2],
) -> Result<Option<usize>> {
    // One extra byte rejects datagrams carrying a valid prefix plus a suffix.
    let mut bytes = [0u8; 37];
    match socket.recv(&mut bytes) {
        Ok(36) => Ok(boots.iter().position(|id| id.as_bytes() == &bytes[..36])),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
        Err(e) => Err(e.into()),
    }
}

#[test]
fn exact_stop() -> Result<()> {
    let (tx, rx) = std::os::unix::net::UnixDatagram::pair()?;
    rx.set_nonblocking(true)?;
    let boots = [
        "a1234567-1234-1234-1234-123456789012",
        "b1234567-1234-1234-1234-123456789012",
    ];
    ensure!(stop_index(&rx, boots)?.is_none());
    for msg in [
        &boots[0][..35],
        &format!("{}suffix", boots[0]),
        "c1234567-1234-1234-1234-123456789012",
    ] {
        tx.send(msg.as_bytes())?;
        ensure!(stop_index(&rx, boots)?.is_none());
    }
    for (i, id) in boots.iter().enumerate() {
        tx.send(id.as_bytes())?;
        ensure!(stop_index(&rx, boots)? == Some(i));
    }
    Ok(())
}

fn publish(
    root: &Path,
    operators: [&Operator<'_>; 2],
    duration: Duration,
    pc: &mut Vm,
    arm: &mut Vm,
    socket: Option<&std::os::unix::net::UnixDatagram>,
) -> Result<Option<Value>> {
    let pool = operators.map(Operator::entry);
    struct Window(PathBuf);
    impl Drop for Window {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }
    let pending = root.join(".session.pending");
    let published = root.join("session.json");
    let mut file = File::options()
        .create_new(true)
        .write(true)
        .mode(0o600)
        .open(&pending)?;
    file.write_all(&serde_json::to_vec(&pool)?)?;
    drop(file);
    fs::hard_link(&pending, &published)?;
    let guard = Window(published);
    fs::remove_file(pending)?;
    let start = Instant::now();
    let mut next = start + Duration::from_secs(10);
    let mut checks = 0u64;
    let mut stopped = None;
    while start.elapsed() < duration {
        ensure!(
            pc.0.try_wait()?.is_none() && arm.0.try_wait()?.is_none(),
            "target stopped during inspection"
        );
        if let Some(socket) = socket {
            if let Some(index) = stop_index(socket, operators.map(|op| op.boot.as_str()))? {
                stopped = Some(operators[index].role);
                break;
            }
            if Instant::now() >= next {
                for op in operators {
                    ensure!(
                        management_boot(op.manager)? == op.boot,
                        "runtime manager restarted"
                    );
                }
                checks += 1;
                next = Instant::now() + Duration::from_secs(10);
            }
        }
        sleep(Duration::from_millis(100).min(duration.saturating_sub(start.elapsed())));
    }
    drop(guard);
    require_inactive(root)?;
    Ok(socket.map(|_| {
        json!({"seconds":duration.as_secs(),"elapsed_ms":start.elapsed().as_millis(),
        "end":if stopped.is_some() {"operator"} else {"expired"},"role":stopped,
        "checks":checks,"physical":false})
    }))
}

fn copy_recovery(fixture: &Path, root: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    for name in [
        ".",
        "journal",
        "boot-1",
        "boot-1/arm-runtime-restart",
        "boot-2",
    ] {
        let source = fixture.join(name);
        if !source.try_exists()? {
            continue;
        }
        let dest = root.join(name);
        if name != "." {
            fs::DirBuilder::new().mode(0o700).create(&dest)?;
        }
        if name == "journal" {
            history::copy_records(fixture, &dest)?;
            continue;
        }
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(entry.path(), dest.join(entry.file_name()))?;
            }
        }
    }
    ensure!(inspect(root)?.0 == 3 && inspect_for(root, true).is_err());
    Ok(())
}

#[test]
fn replay_recovery() -> Result<()> {
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/usb-recover/pair");
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    copy_recovery(&fixture, root)?;
    for (name, bytes) in [
        ("boot-1/arm-runtime-restart/control-loss.json", "{}"),
        ("boot-1/arm-runtime-restart/queue-fenced.json", "{}"),
        ("boot-1/arm-runtime-restart/late.partial", "x"),
        ("boot-1/arm-runtime-restart/events.jsonl", ""),
        ("boot-1/pc-runtime.exit", r#"{"pid":100,"signal":9}"#),
        ("boot-1/arm-runtime.exit", r#"{"pid":100,"signal":0}"#),
        ("boot-1/arm-runtime-restart/target.exit", "{}"),
        (
            "boot-1/result.json",
            r#"{"passed":false,"error":"incomplete"}"#,
        ),
    ] {
        let path = root.join(name);
        fs::write(&path, bytes)?;
        ensure!(inspect(root).is_err(), "accepted altered {name}");
        fs::copy(fixture.join(name), path)?;
    }
    let mut result = data(&root.join("boot-2"), "result.json")?;
    result["recovery_of"] = json!(0);
    fs::write(
        root.join("boot-2/result.json"),
        serde_json::to_vec(&result)?,
    )?;
    ensure!(inspect(root).is_err());
    for file in ["reconciled.json", "arm-reconciled.json"] {
        let row = data(&root.join("boot-2"), file)?;
        let id = row["receipt"]["request"].as_str().unwrap();
        for ext in ["intent", "done"] {
            fs::remove_file(root.join(format!("journal/{id}.{ext}")))?;
        }
    }
    fs::rename(root.join("boot-2"), root.join("later"))?;
    ensure!(inspect(root).is_err() && inspect_for(root, true)?.0 == 2);
    Ok(())
}

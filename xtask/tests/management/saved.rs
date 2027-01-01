// SPDX-License-Identifier: BSD-2-Clause
//! A new process must rely only on installed media and private operator history.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

fn private(path: &Path) -> Result<()> {
    let m = path.symlink_metadata()?;
    // SAFETY: geteuid takes no arguments.
    ensure!(
        m.is_dir() && m.uid() == unsafe { libc::geteuid() } && m.mode() & 0o077 == 0,
        "private directory required: {path:?}"
    );
    Ok(())
}
fn regular(path: &Path) -> Result<File> {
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
            let entry = data(&dir, name)?;
            let boot = entry["manager"].as_str().context("missing manager")?;
            ensure!(boots.insert(boot.to_owned()), "reused manager boot");
            let id = entry["receipt"]["request"]
                .as_str()
                .context("missing request")?;
            expected.push(json!({
                "historical":true,
                "intent":{"version":1,"job":job,"manager":boot,"request":id},
                "receipt":entry["receipt"]
            }));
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
    let mut last = root.to_path_buf();
    let mut pending = None;
    for n in 1..=count {
        let dir = root.join(format!("boot-{n}"));
        private(&dir)?;
        let state = data(&dir, "result.json").context("incomplete previous boot")?;
        ensure!(
            state["recovery_of"] == json!(pending),
            "invalid recovery link"
        );
        pending = None;
        if state["passed"] == false {
            ensure!(
                state["fence"]
                    == fence_receipt(
                        &dir,
                        state["injected"].as_bool().context("missing fence mode")?
                    )?
                    && state["error"] == "unanswered STATUS",
                "invalid fence"
            );
            pending = Some(n);
        } else {
            ensure!(
                state["passed"] == true
                    && state.get("fence").is_none()
                    && state.get("error").is_none()
                    && !dir.join("arm-runtime-restart/target.exit").try_exists()?
            );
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
#[ignore = "cold recovery after verified STATUS failure"]
fn recover() -> Result<()> {
    session(Action::Recover)
}

#[derive(PartialEq)]
enum Action {
    Check,
    Boot,
    Fence,
    Recover,
}
fn session(action: Action) -> Result<()> {
    let launch = action != Action::Check;
    let inject = action == Action::Fence;
    let recovery = action == Action::Recover;
    ensure!(env::var_os("AOS_TEST_ADDRESS").is_none() && env::var_os("AOS_PC99_DISPLAY").is_none());
    let root = PathBuf::from(env::var("PAIR_STATE")?);
    private(&root)?;
    let lock = File::open(&root)?;
    lock.try_lock().context("pair already active")?;
    let (generation, last) = if recovery {
        inspect_for(&root, true)?
    } else {
        inspect(&root)?
    };
    if launch {
        debug_duration()?;
        ensure!(
            !root.join("session.json").try_exists()?
                && !root.join(".session.pending").try_exists()?,
            "stale SSH session requires inspection"
        );
    }
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    let disks = media(&root, dir)?;
    if !launch {
        drop(disks);
        scratch.close()?;
        println!("Pair preflight passed. Next boot {generation}.");
        return Ok(());
    }
    prepare_manager_inputs(dir)?;
    let out = root.join(format!("boot-{generation}"));
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    fs::write(
        out.join("result.json"),
        br#"{"passed":false,"error":"incomplete"}"#,
    )?;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let prior = restart::Prior {
        root: &root,
        source: restart::Previous::Saved {
            last: &last,
            output: &out,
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
        if inject {
            reboot::LateStatus::Fence
        } else {
            reboot::LateStatus::SavedResume
        },
        |arm, vm| {
            Ok(Some(installed_pc::run_pc(
                repo,
                &out,
                dir,
                arm,
                vm,
                installed_pc::Scenario::Both,
                None,
                Some(&prior),
            )?))
        },
    );
    let failure = match outcome {
        Err(err) if err.is::<NoReply>() => Some(err),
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
    if fenced {
        result["fence"] = fence_receipt(&out, inject)?;
        result["error"] = json!("unanswered STATUS");
        result["injected"] = json!(inject);
    }
    fs::write(out.join("result.json"), serde_json::to_vec_pretty(&result)?)?;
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
    Ok(())
}

fn debug_duration() -> Result<Option<Duration>> {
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

pub(super) fn window(root: &Path, pool: &Value, pc: &mut Vm, arm: &mut Vm) -> Result<()> {
    let Some(duration) = debug_duration()? else {
        return Ok(());
    };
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
    file.write_all(&serde_json::to_vec(pool)?)?;
    drop(file);
    fs::hard_link(&pending, &published)?;
    let guard = Window(published);
    fs::remove_file(pending)?;
    let end = Instant::now() + duration;
    while Instant::now() < end {
        ensure!(
            pc.0.try_wait()?.is_none() && arm.0.try_wait()?.is_none(),
            "target stopped during inspection"
        );
        sleep(Duration::from_millis(100));
    }
    drop(guard);
    ensure!(!root.join("session.json").try_exists()?);
    Ok(())
}

#[test]
fn replay_recovery() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/usb-recover/pair");
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    for name in ["journal", "boot-1", "boot-1/arm-runtime-restart", "boot-2"] {
        let dest = root.join(name);
        fs::DirBuilder::new().mode(0o700).create(&dest)?;
    }
    for name in [".", "boot-1", "boot-1/arm-runtime-restart", "boot-2"] {
        for entry in fs::read_dir(fixture.join(name))? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(entry.path(), root.join(name).join(entry.file_name()))?;
            }
        }
    }
    history::copy_records(&fixture, &root.join("journal"))?;
    ensure!(inspect(root)?.0 == 3 && inspect_for(root, true).is_err());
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

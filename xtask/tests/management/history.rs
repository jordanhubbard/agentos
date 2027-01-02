// SPDX-License-Identifier: BSD-2-Clause
//! Loss of the operator output stream, followed by loss of both managers.
use super::*;
use anyhow::Context;
use std::os::unix::process::ExitStatusExt;

pub(super) fn kill_manager(manager: &mut Vm, out: &Path, stage: &str) -> Result<()> {
    let child = &mut manager.0;
    ensure!(child.try_wait()?.is_none());
    child.kill()?;
    let status = child.wait()?;
    ensure!(status.signal() == Some(libc::SIGKILL));
    fs::write(
        out.join(format!("{stage}.exit")),
        serde_json::to_vec(&json!({
            "pid":child.id(),"signal":status.signal()
        }))?,
    )?;
    Ok(())
}

pub(super) fn pending_request(job: &str) -> String {
    if job == "arm-progress" {
        "a".repeat(32)
    } else {
        "b".repeat(32)
    }
}

pub(super) fn submit(
    out: &Path,
    pool: &serde_json::Value,
    job: &str,
    manager: &str,
    id: &str,
    first_attempt: impl FnOnce(&dyn Fn() -> Result<Output>) -> Result<Output>,
) -> Result<()> {
    let run = || -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg(job)
            .env("MGMT_JOURNAL", out.join("journal"))
            .env("MGMT_REQUEST", id)
            .env("MGMT_POOL", pool.to_string())
            .stdout(fs::OpenOptions::new().write(true).open("/dev/full")?)
            .output()?)
    };
    let first = first_attempt(&run)?;
    ensure!(
        first.status.code() == Some(1)
            && String::from_utf8_lossy(&first.stderr)
                .contains("receipt output failed, do not resubmit")
            && first.stdout.is_empty()
            && String::from_utf8_lossy(&first.stderr)
                .contains(&format!("MGMT_MANAGER={manager} MGMT_REQUEST={id}")),
        "submission: {first:?}"
    );
    let repeat = run()?;
    ensure!(
        repeat.status.code() == Some(1)
            && repeat.stdout.is_empty()
            && String::from_utf8_lossy(&repeat.stderr).contains("request already completed"),
        "duplicate: {repeat:?}"
    );
    println!("journaled {job} with stdout failure and duplicate rejected");
    // A fresh ID reaches the already claimed manager. It must never be
    // converted to a successful completion, even on a later process.
    let pending = pending_request(job);
    for expected in ["admission unavailable", "request reservation unavailable"] {
        let refused = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg(job)
            .env("MGMT_JOURNAL", out.join("journal"))
            .env("MGMT_REQUEST", &pending)
            .env("MGMT_POOL", pool.to_string())
            .output()?;
        ensure!(
            refused.status.code() == Some(1)
                && refused.stdout.is_empty()
                && String::from_utf8_lossy(&refused.stderr).contains(expected),
            "expected {expected}: {refused:?}"
        );
    }
    Ok(())
}

pub(super) fn offline(out: &Path) -> Result<()> {
    offline_check(out, None)
}
pub(super) fn offline_interrupted(out: &Path, interrupted: &serde_json::Value) -> Result<()> {
    offline_check(out, Some(interrupted))
}
fn offline_check(out: &Path, interrupted: Option<&serde_json::Value>) -> Result<()> {
    let output = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
        .arg("journal-list")
        .env_remove("MGMT_POOL")
        .env_remove("MGMT_REQUEST")
        .env_remove("MGMT_MANAGER")
        .env("MGMT_JOURNAL", out.join("journal"))
        .output()?;
    let rows: Vec<serde_json::Value> = serde_json::from_str(&ok(output)?)?;
    ensure!(rows.len() == 4 + usize::from(interrupted.is_some()));
    if let Some(intent) = interrupted {
        ensure!(intent["unconfirmed"] == true && rows.contains(intent));
        let query = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg("arm-history")
            .env_remove("MGMT_POOL")
            .env("MGMT_JOURNAL", out.join("journal"))
            .env(
                "MGMT_MANAGER",
                intent["intent"]["manager"].as_str().context("lost boot")?,
            )
            .env(
                "MGMT_REQUEST",
                intent["intent"]["request"]
                    .as_str()
                    .context("lost request")?,
            )
            .output()?;
        ensure!(
            query.status.code() == Some(1)
                && query.stdout.is_empty()
                && String::from_utf8_lossy(&query.stderr).contains("completion unconfirmed")
        );
    }
    fs::write(
        out.join("inventory.json"),
        serde_json::to_vec_pretty(&rows)?,
    )?;
    for (stage, cmd, job, witness) in [
        (
            "pc-runtime",
            "pc99-history",
            "pc99-survivor",
            "reconciled.json",
        ),
        (
            "arm-runtime",
            "arm-history",
            "arm-progress",
            "arm-reconciled.json",
        ),
    ] {
        let read = |path: &str| -> Result<serde_json::Value> {
            Ok(serde_json::from_slice(&fs::read(out.join(path))?)?)
        };
        ensure!(read(&format!("{stage}.exit"))?["signal"] == libc::SIGKILL);
        let live = read(witness)?;
        let boot = live["manager"].as_str().unwrap();
        let id = live["receipt"]["request"].as_str().unwrap();
        let query = |boot: &str, id: &str| -> Result<Output> {
            Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
                .arg(cmd)
                .env_remove("MGMT_POOL")
                .env("MGMT_JOURNAL", out.join("journal"))
                .env("MGMT_REQUEST", id)
                .env("MGMT_MANAGER", boot)
                .output()?)
        };
        let stale = query("00000000-0000-0000-0000-000000000000", id)?;
        ensure!(
            stale.status.code() == Some(1)
                && stale.stdout.is_empty()
                && String::from_utf8_lossy(&stale.stderr)
                    .contains("manager, request or job mismatch")
        );
        let pending = pending_request(job);
        let missing = query(boot, &pending)?;
        ensure!(
            missing.status.code() == Some(1)
                && missing.stdout.is_empty()
                && String::from_utf8_lossy(&missing.stderr).contains("completion unconfirmed")
        );
        let result: serde_json::Value = serde_json::from_str(&ok(query(boot, id)?)?)?;
        ensure!(rows.contains(&result));
        ensure!(rows.contains(&json!({"intent":{"version":1,"job":job,"manager":boot,"request":pending},"unconfirmed":true})));
        ensure!(
            result
                == json!({"historical":true,"intent":{"version":1,"job":job,"manager":boot,"request":id},"receipt":live["receipt"]})
        );
        fs::write(
            out.join(format!("{cmd}.json")),
            serde_json::to_vec_pretty(&result)?,
        )?;
        println!("{cmd} matched live witness after manager SIGKILL");
    }
    Ok(())
}

// Recreate private permissions without ever changing committed evidence.
pub(super) fn replay(dir: &Path, inventory: bool) -> Result<()> {
    replay_checked(dir, inventory, None)
}
pub(super) fn replay_checked(
    dir: &Path,
    inventory: bool,
    interrupted: Option<&serde_json::Value>,
) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let temp = tempfile::tempdir()?;
    let out = temp.path();
    let journal = out.join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    for name in [
        "pc-runtime.exit",
        "arm-runtime.exit",
        "reconciled.json",
        "arm-reconciled.json",
    ] {
        fs::copy(dir.join(name), out.join(name))?;
    }
    let mut pids = std::collections::BTreeSet::new();
    for stage in ["pc-runtime", "arm-runtime"] {
        let exit: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join(format!("{stage}.exit")))?)?;
        let pid = exit["pid"].as_u64().context("missing pid")?;
        ensure!(pid > 0 && pids.insert(pid));
    }
    copy_records(dir, &journal)?;
    offline_check(out, interrupted)?;
    if inventory {
        ensure!(fs::read(out.join("inventory.json"))? == fs::read(dir.join("inventory.json"))?);
    }
    for name in ["pc99-history.json", "arm-history.json"] {
        ensure!(fs::read(out.join(name))? == fs::read(dir.join(name))?);
    }
    // Damage the last completed entry so an incremental printer would
    // have already leaked a plausible prefix before detecting the error.
    let mut done = fs::read_dir(&journal)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<std::io::Result<Vec<_>>>()?;
    done.retain(|path| path.extension().is_some_and(|ext| ext == "done"));
    done.sort();
    ensure!(done.len() == 2);
    let last = &done[1];
    let intent = last.with_extension("intent");
    let saved = out.join("saved");
    let reject = |why: &str| -> Result<()> {
        let result = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg("journal-list")
            .env_clear()
            .env("MGMT_JOURNAL", &journal)
            .output()?;
        ensure!(
            result.status.code() == Some(1)
                && result.stdout.is_empty()
                && String::from_utf8_lossy(&result.stderr).contains(why),
            "{result:?}"
        );
        Ok(())
    };
    fs::rename(&intent, &saved)?;
    reject("orphan completion")?;
    fs::rename(&saved, &intent)?;
    fs::rename(last, &saved)?;
    std::os::unix::fs::symlink(&saved, last)?;
    reject("Too many levels of symbolic links")?;
    fs::remove_file(last)?;
    fs::rename(&saved, last)?;
    fs::write(last, fs::read(&done[0])?)?;
    reject("unknown field")?;
    let mut bytes = fs::read(last)?;
    let offset = bytes.len() - 3;
    bytes[offset] ^= 1;
    fs::write(last, bytes)?;
    reject("damaged journal entry")?;
    println!(
        "inventory rejected orphan, symlink, swapped receipt and damaged digest without output"
    );
    Ok(())
}

// The rejected Arm submission must stay unresolved even when the PC
// submission from the same deployment has a complete, valid record.
pub(super) fn replay_unconfirmed(dir: &Path) -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let temp = tempfile::tempdir()?;
    let journal = temp.path().join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    let id = "139451ae37076e6225743166e90128b5";
    let manager = "3cd7d902-05b8-4853-b2ca-6f7b84d25ef6";
    let result: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
    let error = result["error"].as_str().context("expected rejection")?;
    ensure!(
        result["passed"] == false
            && error.contains(&format!("MGMT_MANAGER={manager} MGMT_REQUEST={id}"))
            && error.contains("invalid progress evidence, fence target")
    );
    copy_records(dir, &journal)?;
    let missing = Command::new(env!("CARGO_BIN_EXE_agentos-place"))
        .arg("arm-history")
        .env_remove("MGMT_POOL")
        .env("MGMT_JOURNAL", &journal)
        .env("MGMT_REQUEST", id)
        .env("MGMT_MANAGER", manager)
        .output()?;
    ensure!(
        missing.status.code() == Some(1)
            && missing.stdout.is_empty()
            && String::from_utf8_lossy(&missing.stderr).contains("completion unconfirmed")
    );
    Ok(())
}
pub(super) fn copy_records(dir: &Path, journal: &Path) -> Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    for entry in fs::read_dir(dir.join("journal"))? {
        let entry = entry?;
        ensure!(entry.file_type()?.is_file());
        fs::OpenOptions::new()
            .mode(0o600)
            .create_new(true)
            .write(true)
            .open(journal.join(entry.file_name()))?
            .write_all(&fs::read(entry.path())?)?;
    }
    Ok(())
}

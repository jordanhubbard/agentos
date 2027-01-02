// SPDX-License-Identifier: BSD-2-Clause
//! Narrow recovery evidence for a failed pair placement, before any restart.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub(crate) enum Short {
    Initial,
    Saved,
}
impl std::fmt::Display for Short {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Initial => "short Arm progress during pair placement",
            Self::Saved => "short Arm progress during saved placement",
        })
    }
}

pub(crate) fn present(dir: &Path) -> Result<bool> {
    for name in [
        "arm-refusal.json",
        "short.tx",
        "arm-target.exit",
        "short-peers.json",
        "pause-us",
    ] {
        if entry_present(&dir.join(name))? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn wire(path: &Path) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    regular(path)?.take(235).read_to_end(&mut bytes)?;
    ensure!(bytes.len() == 234);
    Ok(bytes)
}
pub(crate) fn capture(
    dir: &Path,
    out: &Path,
    pc: &str,
    arm: &str,
    arm_pid: u32,
    pc_pid: u32,
) -> Result<()> {
    let bytes = wire(&dir.join("control.tx"))?;
    short::counts(&bytes)?;
    fs::write(out.join("short.tx"), bytes)?;
    fs::write(
        out.join("short-peers.json"),
        serde_json::to_vec(&json!({
            "pc":pc,"arm":arm,"arm_pid":arm_pid,"pc_pid":pc_pid
        }))?,
    )?;
    Ok(())
}

pub(crate) fn stopped(dir: &Path, out: &Path) -> Result<()> {
    ensure!(wire(&dir.join("control.tx"))? == wire(&out.join("short.tx"))?);
    Ok(())
}

pub(crate) fn receipt(dir: &Path) -> Result<Value> {
    for name in [
        "arm-reconciled.json",
        "arm-runtime-restart",
        "pc.json",
        "placement.json",
    ] {
        ensure!(!entry_present(&dir.join(name))?, "conflicting {name}");
    }
    let bytes = wire(&dir.join("short.tx"))?;
    let counts = short::counts(&bytes)?;
    let job = data(dir, "arm-submission.json")?;
    let refusal = data(dir, "arm-refusal.json")?;
    let peers = data(dir, "short-peers.json")?;
    let pc = data(dir, "reconciled.json")?;
    let boot = job["boot"].as_str().context("manager")?;
    let id = refusal["request"].as_str().context("request")?;
    ensure!(id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()));
    ensure!(
        boot == refusal["boot"]
            && peers["arm"] == boot
            && peers["pc"] == pc["manager"]
            && pc["job"] == "pc99-reconcile"
            && pc["members"] == 2
            && pc["receipt"]["calls"] == 32
            && pc["receipt"]["retired"] == true
            && pc["manager"] != boot
    );
    let prefix=format!("Arm submission MGMT_MANAGER={boot} MGMT_REQUEST={id}\naos-node: invalid progress evidence, fence target ");
    let reason = format!(
        "(short before={} after={}) interval_ns=",
        counts[2], counts[3]
    );
    let interval = job["diagnostic"]
        .as_str()
        .context("diagnostic")?
        .strip_prefix(&prefix)
        .and_then(|s| s.strip_prefix(&reason))
        .and_then(|s| s.lines().next())
        .context("short counters")?
        .parse::<u64>()?;
    ensure!((500_000_000..10_000_000_000).contains(&interval));
    let suffix=format!("{reason}{interval}\nError: placement unconfirmed, fence and reconcile before reuse\n\nCaused by:\n    management SSH failed\n");
    for (record, start) in [
        (&job, prefix.as_str()),
        (
            &refusal,
            "aos-node: previous exchange uncertain, fence target before recovery ",
        ),
    ] {
        ensure!(
            record["status"] == 1
                && record["stdout_bytes"] == 0
                && record["diagnostic"] == format!("{start}{suffix}")
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut exits = Vec::new();
    for name in [
        "arm-target.exit",
        "pc-target.exit",
        "arm-runtime.exit",
        "pc-runtime.exit",
    ] {
        let exit = data(dir, name)?;
        let pid = exit["pid"].as_u64().context("PID")?;
        ensure!(pid > 1 && seen.insert(pid) && exit["signal"] == 9);
        exits.push(exit);
    }
    ensure!(
        peers["arm_pid"] == exits[0]["pid"]
            && job["arm_pid"] == peers["arm_pid"]
            && peers["pc_pid"] == exits[1]["pid"]
    );
    let pause = dir.join("pause-us");
    let pause_us = if entry_present(&pause)? {
        let us = text(&pause)?.parse::<u64>()?;
        ensure!(us >= 480000);
        Some(us)
    } else {
        None
    };
    Ok(
        json!({"exits":exits,"peers":peers,"pc":pc,"submission":job,"refusal":refusal,
        "counts":counts,"wire_sha256":format!("{:x}",Sha256::digest(bytes)),"pause_us":pause_us}),
    )
}

pub(crate) fn pause<T>(dir: &Path, out: &Path, run: impl FnOnce() -> Result<T>) -> Result<T> {
    use std::sync::atomic::{AtomicBool, Ordering};
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        let observer = scope.spawn(|| -> Result<()> {
            let tx = dir.join("control.tx");
            let start = Instant::now();
            while fs::metadata(&tx)?.len() < 117 {
                ensure!(!done.load(Ordering::Acquire) && start.elapsed().as_secs() < 90);
                sleep(Duration::from_millis(2));
            }
            let elapsed = short::pause_after_third(dir, &tx)?;
            fs::write(out.join("pause-us"), elapsed.to_string())?;
            Ok(())
        });
        let result = run();
        done.store(true, Ordering::Release);
        observer.join().unwrap()?;
        result
    })
}

#[test]
fn replay_short_fence() -> Result<()> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/saved-short-fence/pair");
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    copy_recovery(&fixture, root)?;
    let failed = root.join("boot-1");
    let next = root.join("boot-2");
    let events = challenges(&next)?;
    ensure!(
        events.len() == 7 && events[3]["request"] == data(&failed, "arm-refusal.json")?["request"]
    );
    let mut missing = events.clone();
    missing.remove(3);
    ensure!(restart::verify_challenges(&failed, &next, &missing).is_err());
    let mut swapped = events;
    swapped.swap(2, 3);
    ensure!(restart::verify_challenges(&failed, &next, &swapped).is_err());
    for (name, key) in [
        ("arm-refusal.json", "request"),
        ("arm-submission.json", "diagnostic"),
        ("arm-runtime.exit", "signal"),
        ("pc-runtime.exit", "pid"),
        ("short-peers.json", "arm_pid"),
        ("reconciled.json", "members"),
    ] {
        let mut v = data(&failed, name)?;
        v[key] = Value::Null;
        fs::write(failed.join(name), serde_json::to_vec(&v)?)?;
        ensure!(receipt(&failed).is_err(), "accepted altered {name}");
        fs::copy(fixture.join("boot-1").join(name), failed.join(name))?;
    }
    for name in [
        "arm-target.exit",
        "pc-target.exit",
        "short.tx",
        "pause-us",
        "result.json",
    ] {
        let path = failed.join(name);
        fs::write(&path, INCOMPLETE)?;
        ensure!(inspect(root).is_err(), "accepted damaged {name}");
        fs::copy(fixture.join("boot-1").join(name), path)?;
    }
    fs::copy(
        next.join("arm-reconciled.json"),
        failed.join("arm-reconciled.json"),
    )?;
    ensure!(inspect(root).is_err());
    fs::remove_file(failed.join("arm-reconciled.json"))?;
    std::os::unix::fs::symlink("missing", next.join("arm-target.exit"))?;
    ensure!(inspect(root).is_err());
    fs::remove_file(next.join("arm-target.exit"))?;
    ensure!(inspect(root)?.0 == 3);
    Ok(())
}

// A failed first installation has no previous boot to recover. Bind the
// stopped exchange to the initial journal before reporting a diagnosis.
fn install_refusal(dir: &Path) -> Result<Value> {
    private(&dir.join("journal"))?;
    private(dir)?;
    for name in ["media", "pending-media"] {
        ensure!(!entry_present(&dir.join(name))?, "conflicting {name}");
    }
    let evidence = receipt(dir)?;
    let journal = inventory(dir)?;
    let rows = journal.as_array().context("journal")?;
    let pc = &evidence["pc"];
    let arm = &evidence["refusal"];
    let intent = |job: &str, manager: &Value, request: &Value| json!({"job":job,"manager":manager,"request":request,"version":1});
    let pending = json!(history::pending_request("pc99-survivor"));
    let expected = [
        json!({"intent":intent("arm-progress",&arm["boot"],&arm["request"]), "unconfirmed":true}),
        json!({"intent":intent("pc99-survivor",&pc["manager"],&pc["receipt"]["request"]),
               "historical":true,"receipt":pc["receipt"]}),
        json!({"intent":intent("pc99-survivor",&pc["manager"],&pending),"unconfirmed":true}),
    ];
    ensure!(
        rows.len() == expected.len() && expected.iter().all(|row| rows.contains(row)),
        "unexpected first admission journal"
    );
    Ok(
        json!({"passed":false,"physical":false,"resumable":false,"fence_required":true,
        "reason":"short-arm-progress","request":arm["request"],"manager":arm["boot"],
        "before":evidence["counts"][2],"after":evidence["counts"][3],
        "wire_sha256":evidence["wire_sha256"],"exits":evidence["exits"],
        "pause_us":evidence["pause_us"]}),
    )
}

pub(crate) fn record_install(dir: &Path) -> Result<()> {
    let diagnosis = install_refusal(dir)?;
    fs::write(
        dir.join("install-refusal.json"),
        serde_json::to_vec_pretty(&diagnosis)?,
    )?;
    eprintln!("Arm admission unconfirmed. Keep fenced. Preserve this directory and use a new state for a fresh install.");
    Ok(())
}

fn verify_install(dir: &Path) -> Result<Value> {
    private(dir)?;
    let lock = File::open(dir)?;
    lock.try_lock().context("pair already active")?;
    // Release explicitly even on rejection. A concurrent fork can keep
    // the open file description alive until the child execs.
    let verdict = verify_locked(dir);
    lock.unlock()?;
    verdict
}

fn verify_locked(dir: &Path) -> Result<Value> {
    require_inactive(dir)?;
    ensure!(
        data(dir, "result.json")? == json!({"passed":false,"error":Short::Initial.to_string()}),
        "expected terminal short installation failure"
    );
    let diagnosis = install_refusal(dir)?;
    ensure!(
        diagnosis == data(dir, "install-refusal.json")?,
        "diagnosis mismatch"
    );
    Ok(diagnosis)
}

#[test]
#[ignore = "read a private terminal installation refusal"]
fn inspect_install() -> Result<()> {
    let dir = PathBuf::from(env::var("PAIR_STATE")?);
    println!("INSTALL_REFUSAL {}", verify_install(&dir)?);
    Ok(())
}

#[test]
fn replay_first_refusal() -> Result<()> {
    replay_install("first-arm-refusal", true)
}

#[test]
fn replay_unpaused_install_refusal() -> Result<()> {
    replay_install("pair-display", false)
}

fn replay_install(case: &str, injected: bool) -> Result<()> {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02")
        .join(case)
        .join("refused");
    let scratch = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir()?;
    let root = scratch.path();
    let journal = root.join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    history::copy_records(&fixture, &journal)?;
    for entry in fs::read_dir(&fixture)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            fs::copy(entry.path(), root.join(entry.file_name()))?;
        }
    }
    let diagnosis = verify_install(root)?;
    ensure!(diagnosis["pause_us"].is_null() == !injected);
    if !injected {
        ensure!(diagnosis["before"] == 83 && diagnosis["after"] == 2544);
        fs::write(root.join("pause-us"), b"480000")?;
        ensure!(verify_install(root).is_err());
        fs::remove_file(root.join("pause-us"))?;
    }
    ensure!(diagnosis["resumable"] == false && diagnosis["fence_required"] == true);
    ensure!(inspect(root).is_err() && inspect_for(root, true).is_err());
    let lock = File::open(root)?;
    lock.try_lock()?;
    ensure!(verify_install(root).is_err());
    lock.unlock()?;
    for name in ["media", "pending-media", "session.json"] {
        std::os::unix::fs::symlink("missing", root.join(name))?;
        ensure!(verify_install(root).is_err());
        fs::remove_file(root.join(name))?;
    }
    for name in [
        "result.json",
        "install-refusal.json",
        "arm-target.exit",
        "short.tx",
        "arm-refusal.json",
    ] {
        let path = root.join(name);
        let original = fs::read(&path)?;
        fs::write(&path, b"{}")?;
        ensure!(verify_install(root).is_err());
        fs::write(&path, original)?;
    }
    verify_install(root)?;
    fs::remove_file(journal.join(format!(
        "{}.intent",
        diagnosis["request"].as_str().context("request")?
    )))?;
    ensure!(verify_install(root).is_err());
    Ok(())
}

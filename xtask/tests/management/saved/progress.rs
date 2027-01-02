// SPDX-License-Identifier: BSD-2-Clause
//! Narrow recovery evidence for a failed saved placement, before any restart.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub(crate) struct Short;
impl std::fmt::Display for Short {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("short Arm progress during saved placement")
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

pub(super) fn pause<T>(dir: &Path, out: &Path, run: impl FnOnce() -> Result<T>) -> Result<T> {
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

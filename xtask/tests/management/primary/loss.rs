// SPDX-License-Identifier: BSD-2-Clause
//! Only SIGKILL private children still owned by this exercise.
use super::*;
use serde_json::Value;
use std::os::unix::fs::DirBuilderExt;

const INTERRUPTED: &str = "cccccccccccccccccccccccccccccccc";

pub(crate) fn validate_cut(wire: &[u8], console: &[u8]) -> Result<()> {
    ensure!(
        console.ends_with(READY)
            && wire.starts_with(console)
            && wire.len() == console.len() + 3 * 39,
        "missed active admission window"
    );
    let mut last = [0; 4];
    for (i, r) in wire[console.len()..].chunks_exact(39).enumerate() {
        ensure!(
            r[..6] == [1, i as u8 + 1, 4, u8::from(i > 0), 1, 0]
                && r.iter().fold(0, |a, b| a ^ b) == 0,
            "unexpected admission frame"
        );
        let words: [u64; 4] = std::array::from_fn(|j| {
            u64::from_le_bytes(r[6 + 8 * j..14 + 8 * j].try_into().unwrap())
        });
        ensure!(
            (i != 0 || words == [0; 4])
                && words[1] == 0
                && words[3] == 0
                && words[0] >= last[0]
                && words[2] >= last[2]
        );
        last = words;
    }
    Ok(())
}

fn survival(before: &[u8], console: &[u8], replies: &[u8]) -> Result<[[u64; 4]; 2]> {
    validate_cut(before, console)?;
    ensure!(replies.len() == 78);
    let words = |r: &[u8]| -> [u64; 4] {
        std::array::from_fn(|i| u64::from_le_bytes(r[6 + 8 * i..14 + 8 * i].try_into().unwrap()))
    };
    let mut last = words(&before[before.len() - 39..]);
    let mut samples = [[0; 4]; 2];
    for (i, r) in replies.chunks_exact(39).enumerate() {
        ensure!(
            r[..6] == [1, 4 + i as u8, 4, 1, 1, 0] && r.iter().fold(0, |a, b| a ^ b) == 0,
            "unexpected post-loss reply"
        );
        let now = words(r);
        ensure!(now[1] == 0 && now[3] == 0 && now[0] >= last[0] && now[2] >= last[2]);
        if i == 1 {
            ensure!(
                now[0] > last[0] && now[2] > last[2],
                "no post-loss progress: {last:?} -> {now:?}"
            );
        }
        samples[i] = now;
        last = now;
    }
    Ok(samples)
}

pub(super) fn verify_survival(out: &Path, wire: &[u8], console: &[u8]) -> Result<()> {
    let before = fs::read(out.join("observed.tx"))?;
    let replies = fs::read(out.join("post.rx"))?;
    let samples = survival(&before, console, &replies)?;
    ensure!(wire.strip_prefix(before.as_slice()) == Some(replies.as_slice()));
    ensure!(
        serde_json::from_slice::<Value>(&fs::read(out.join("progress.json"))?)? == json!(samples)
    );
    Ok(())
}

fn pending(root: &Path, boot: &str) -> Result<Value> {
    let rows: Vec<Value> =
        serde_json::from_str(&ok(restart::place(root, &Value::Null, "journal-list")
            .env_remove("MGMT_POOL")
            .output()?)?)?;
    let intent = json!({"intent":{"version":1,"job":"arm-progress","manager":boot,"request":INTERRUPTED},"unconfirmed":true});
    ensure!(rows == [intent.clone()], "expected only interrupted intent");
    Ok(intent)
}

pub(super) fn cut(
    root: &Path,
    out: &Path,
    dir: &Path,
    client: &Client,
    admin: &mut Vm,
    target: &mut Vm,
    mut bridge: Vm,
    console: &[u8],
    mut port: File,
    watchdog: Option<std::thread::JoinHandle<Result<Option<Instant>>>>,
    bridge_loss: bool,
) -> Result<()> {
    let boot = management_boot(client)?;
    let pool = json!([addressed::member(None, client, &boot)]);
    let mut cmd = restart::place(root, &pool, "arm-progress");
    cmd.env("MGMT_REQUEST", INTERRUPTED);
    let wire = dir.join("wire.tx");
    let start = Instant::now();
    let (reply, injected) = std::thread::scope(|scope| -> Result<_> {
        let job = scope.spawn(move || cmd.output());
        while fs::metadata(&wire)?.len() < (console.len() + 3 * 39) as u64 {
            ensure!(
                !job.is_finished() && start.elapsed().as_secs() < 15,
                "no third Arm frame"
            );
            sleep(Duration::from_millis(2));
        }
        let bytes = fs::read(&wire)?;
        validate_cut(&bytes, console)?;
        fs::write(out.join("observed.tx"), &bytes)?;
        let injected = Instant::now();
        if bridge_loss {
            history::kill_manager(&mut bridge, out, "bridge")?;
        } else {
            history::kill_manager(admin, out, "arm-runtime")?;
        }
        let reply = job
            .join()
            .map_err(|_| anyhow::anyhow!("submission panicked"))??;
        Ok((reply, injected))
    })?;
    let cut_us = injected.duration_since(start).as_micros();
    fs::write(out.join("submission.stderr"), &reply.stderr)?;
    ensure!(
        reply.status.code() == Some(1)
            && reply.stdout.is_empty()
            && String::from_utf8_lossy(&reply.stderr)
                .contains("placement unconfirmed, fence and reconcile before reuse"),
        "unexpected submission: {reply:?}"
    );
    if let Some(handle) = watchdog {
        use std::os::unix::process::ExitStatusExt;
        while !handle.is_finished() {
            ensure!(
                injected.elapsed() < Duration::from_secs(2),
                "automatic fence timeout"
            );
            sleep(Duration::from_millis(2));
        }
        let death = handle
            .join()
            .map_err(|_| anyhow::anyhow!("watchdog panicked"))??
            .ok_or_else(|| anyhow::anyhow!("target exited independently"))?;
        let limit = death
            .checked_duration_since(injected)
            .ok_or_else(|| anyhow::anyhow!("early target exit"))?;
        ensure!(limit < Duration::from_secs(2));
        ensure!(target.0.wait()?.signal() == Some(libc::SIGKILL));
        if bridge_loss {
            ensure!(admin.0.try_wait()?.is_none());
            let live = management_boot(client)?;
            ensure!(live == boot);
            fs::write(out.join("manager-after-reap"), live)?;
            history::kill_manager(admin, out, "arm-runtime")?;
        } else {
            refused(bridge, &out.join("bridge.log"), "disconnected")?;
        }
        let bytes = fs::read(&wire)?;
        fs::write(out.join("wire.tx"), &bytes)?;
        validate_cut(&bytes, console)?;
        ensure!(bytes == fs::read(out.join("observed.tx"))?);
        let intent = pending(root, &boot)?;
        fs::write(
            out.join("cut.json"),
            serde_json::to_vec_pretty(&json!({
                "manager":boot,"intent":intent,"status":reply.status.code(),
                "stdout":reply.stdout.len(),"before_kill_us":cut_us,"target_pid":target.0.id()
            }))?,
        )?;
        fs::write(
            out.join("fence.json"),
            serde_json::to_vec_pretty(&json!({
                "pid":target.0.id(),"manager_pid":admin.0.id(),"qmp_quit":false,
                "pidfd":true,"signal":libc::SIGKILL,"exit_observed_us":limit.as_micros()
            }))?,
        )?;
        return Ok(());
    }
    refused(bridge, &out.join("bridge.log"), "input disconnected")?;
    ensure!(target.0.try_wait()?.is_none());
    let state = qmp_reader(dir, true)?(Some(json!({"execute":"query-status"})))?;
    ensure!(state["running"] == true && state["status"] == "running");
    // Both processes are reaped. No command from the manager may cross
    // this boundary. STATUS consumes a sequence but grants no admission.
    ensure!(fs::read(&wire)? == fs::read(out.join("observed.tx"))?);
    let mut replies = [0u8; 78];
    for (index, reply) in replies.chunks_exact_mut(39).enumerate() {
        if index != 0 {
            sleep(Duration::from_millis(300));
        }
        let seq = 4 + index as u8;
        let request = [1, seq, 3, 0, 0, 0, 0, 1 ^ seq ^ 3];
        ensure!(std::io::Write::write(&mut port, &request)? == request.len());
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut got = 0;
        while got < reply.len() {
            ensure!(
                Instant::now() < deadline,
                "post-loss STATUS {seq} timed out"
            );
            match std::io::Read::read(&mut port, &mut reply[got..]) {
                Ok(0) => anyhow::bail!("post-loss port closed"),
                Ok(n) => got += n,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    sleep(Duration::from_millis(2))
                }
                Err(e) => return Err(e.into()),
            }
        }
    }
    fs::write(out.join("post.rx"), replies)?;
    let samples = survival(&fs::read(out.join("observed.tx"))?, console, &replies)?;
    fs::write(
        out.join("progress.json"),
        serde_json::to_vec_pretty(&samples)?,
    )?;
    let intent = pending(root, &boot)?;
    fs::write(
        out.join("cut.json"),
        serde_json::to_vec_pretty(
            &json!({"manager":boot,"intent":intent,"status":reply.status.code(),"stdout":reply.stdout.len(),"before_kill_us":cut_us,"target_pid":target.0.id(),"target":state}),
        )?,
    )?;
    Ok(())
}

fn seed(journal: &Path, current: &str, count: usize) -> Result<()> {
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::OpenOptionsExt;
    for i in 0..count {
        let id = format!("{i:032x}");
        let record = json!({"version":1,"job":"arm-progress","manager":current,"request":id});
        let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&record)?));
        fs::OpenOptions::new()
            .write(true)
            .mode(0o600)
            .create_new(true)
            .open(journal.join(format!("{id}.intent")))?
            .write_all(&serde_json::to_vec(
                &json!({"record":record,"sha256":hash}),
            )?)?;
    }
    Ok(())
}

// Fill a separate private inventory with valid test intents. A real eligible
// manager must still accept the subsequent job at sequence one.
fn full_inventory(out: &Path, client: &Client, current: &str) -> Result<()> {
    let scratch = tempfile::tempdir_in("/var/tmp")?;
    let journal = scratch.path().join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    seed(&journal, current, 4096)?;
    let pool = json!([addressed::member(None, client, current)]);
    let reply = restart::place(scratch.path(), &pool, "arm-progress")
        .env("MGMT_REQUEST", INTERRUPTED)
        .output()?;
    fs::write(out.join("full.stderr"), &reply.stderr)?;
    ensure!(
        reply.status.code() == Some(1)
            && reply.stdout.is_empty()
            && String::from_utf8_lossy(&reply.stderr).contains("journal at 4096 requests")
    );
    let inventory = ok(restart::place(scratch.path(), &Value::Null, "journal-list")
        .env_remove("MGMT_POOL")
        .output()?)?;
    let rows: Vec<Value> = serde_json::from_str(&inventory)?;
    ensure!(rows.len() == 4096 && rows.iter().all(|r| r["unconfirmed"] == true));
    println!(
        "full journal rejected dispatch and retained {} intents",
        rows.len()
    );
    Ok(())
}

pub(super) fn challenge(out: &Path, keys: &Path, client: &Client) -> Result<()> {
    let trace: Value = serde_json::from_slice(&fs::read(out.join("cut/cut.json"))?)?;
    let old = trace["manager"].as_str().unwrap();
    let current = management_boot(client)?;
    ensure!(old != current);
    client.deny(&keys.join("arm-runtime.key"), "Permission denied")?;
    full_inventory(out, client, &current)?;
    for (boot, reason) in [
        (old, "stale manager boot"),
        (&current, "request reservation unavailable"),
    ] {
        let pool = json!([addressed::member(None, client, boot)]);
        let reply = restart::place(out, &pool, "arm-progress")
            .env("MGMT_REQUEST", INTERRUPTED)
            .output()?;
        ensure!(
            reply.status.code() == Some(1)
                && reply.stdout.is_empty()
                && String::from_utf8_lossy(&reply.stderr).contains(reason),
            "expected {reason}: {reply:?}"
        );
        println!("prior Arm request refused: {reason}");
    }
    ensure!(pending(out, old)? == trace["intent"]);
    Ok(())
}

pub(super) fn run(out: &Path, dir: &Path, held: &[File], policy: Policy) -> Result<usize> {
    fs::DirBuilder::new()
        .mode(0o700)
        .create(out.join("journal"))?;
    let old = tempfile::tempdir_in(dir)?;
    let cutout = out.join("cut");
    fs::create_dir(&cutout)?;
    let disk = dir.join("disk.raw");
    let first = old.path().join("disk.raw");
    fs::rename(&disk, &first)?;
    boot(
        &cutout,
        old.path(),
        false,
        Some(&held[1]),
        None,
        Loss::Cut(out, policy),
    )?;
    installed_arm::verify(&held[1], &first, pin("qemu_virt_aarch64.raw"))?;
    fs::rename(&first, &disk)?;
    installed_arm::verify(&held[0], &dir.join("installed.raw"), installed_pc::DISK)?;
    let bytes = boot(
        out,
        dir,
        false,
        Some(&held[1]),
        Some(installed_pc::Scenario::Journal),
        Loss::Replace(old.path()),
    )?;
    let trace: Value = serde_json::from_slice(&fs::read(cutout.join("cut.json"))?)?;
    history::offline_interrupted(out, &trace["intent"])?;
    Ok(bytes)
}

// Validate a saved run without using the original hosts or modifying the journal.
#[test]
fn replay_cut() -> Result<()> {
    replay_archive("primary-loss", None)
}

#[test]
fn replay_survival() -> Result<()> {
    replay_archive("primary-orphan", Some(Policy::Observe))
}

#[test]
fn replay_auto_fence() -> Result<()> {
    replay_archive("primary-fence", Some(Policy::Fence))
}

#[test]
fn replay_bridge_loss() -> Result<()> {
    replay_archive("primary-bridge", Some(Policy::Bridge))
}

fn bridge_exit(cut: &Value, manager: &Value, bridge: &Value, after: &str) -> Result<()> {
    let pid = bridge["pid"].as_u64().unwrap_or(0);
    ensure!(
        pid > 0
            && bridge == &json!({"pid":pid,"signal":libc::SIGKILL})
            && manager["pid"] != pid
            && cut["target_pid"] != pid
            && cut["manager"] == after
    );
    Ok(())
}

fn automatic_exit(cut: &Value, exit: &Value, fence: &Value) -> Result<()> {
    let micros = fence["exit_observed_us"]
        .as_u64()
        .ok_or_else(|| anyhow::anyhow!("missing exit interval"))?;
    ensure!(
        micros < 2_000_000
            && exit["pid"].as_u64().unwrap_or(0) > 0
            && cut["target_pid"].as_u64().unwrap_or(0) > 0
            && exit["pid"] != cut["target_pid"]
            && exit["signal"] == libc::SIGKILL
            && fence
                == &json!({"pid":cut["target_pid"],"manager_pid":exit["pid"],"qmp_quit":false,
            "pidfd":true,"signal":libc::SIGKILL,"exit_observed_us":micros})
    );
    Ok(())
}

fn replay_archive(case: &str, policy: Option<Policy>) -> Result<()> {
    use std::io::Read;
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01")
        .join(case)
        .join("runtime");
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(root.join(name))?)?) };
    let unpack = |name: &str| -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(File::open(root.join(name))?)
            .take(16385)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= 16384);
        Ok(bytes)
    };
    let observed = fs::read(root.join("cut/observed.tx"))?;
    let wire = fs::read(root.join("cut/wire.tx"))?;
    let console = unpack("cut/console.gz")?;
    if policy == Some(Policy::Observe) {
        let dir = root.join("cut");
        verify_survival(&dir, &wire, &console)?;
        ensure!(verify_survival(&dir, &wire[..wire.len() - 1], &console).is_err());
        let replies = fs::read(dir.join("post.rx"))?;
        // Preserve the XOR while falsifying sequence, state or peer counters.
        for field in [1, 2, 3, 4, 5, 14, 30] {
            let mut altered = replies.clone();
            altered[39 + field] ^= 1;
            altered[77] ^= 1;
            ensure!(survival(&observed, &console, &altered).is_err());
        }
        // An active but stalled worker is insufficient even with fresh sequences.
        for field in [6, 22] {
            let mut stalled = replies.clone();
            stalled.copy_within(field..field + 8, 39 + field);
            stalled[77] = stalled[39..77].iter().fold(0, |a, b| a ^ b);
            ensure!(survival(&observed, &console, &stalled).is_err());
        }
    } else {
        ensure!(observed == wire);
    }
    let wire = observed;
    validate_cut(&wire, &console)?;
    ensure!(validate_cut(&wire[..wire.len() - 39], &console).is_err());
    let mut changed = wire.clone();
    changed.extend_from_slice(&wire[wire.len() - 39..]);
    ensure!(validate_cut(&changed, &console).is_err());
    let mut changed = wire.clone();
    // A correctly checksummed but inactive final status does not prove the cut.
    let n = changed.len();
    changed[n - 36] ^= 1;
    changed[n - 1] ^= 1;
    ensure!(validate_cut(&changed, &console).is_err());
    let cut = read("cut/cut.json")?;
    let exit = read("cut/arm-runtime.exit")?;
    let fence = read("cut/fence.json")?;
    ensure!(
        exit["signal"] == libc::SIGKILL
            && cut["status"] == 1
            && cut["stdout"] == 0
            && cut["target_pid"] == fence["pid"]
            && exit["pid"] != fence["pid"]
    );
    if matches!(policy, Some(Policy::Fence | Policy::Bridge)) {
        automatic_exit(&cut, &exit, &fence)?;
        let result = read("result.json")?;
        ensure!(
            result["automatic_fence"] == true
                && result["manager_loss"] == (policy == Some(Policy::Fence))
        );
        if policy == Some(Policy::Bridge) {
            let bridge = read("cut/bridge.exit")?;
            let after = fs::read_to_string(root.join("cut/manager-after-reap"))?;
            bridge_exit(&cut, &exit, &bridge, &after)?;
            ensure!(bridge_exit(&cut, &exit, &bridge, "different boot").is_err());
            for bad in [exit["pid"].clone(), cut["target_pid"].clone(), json!(0)] {
                let mut altered = bridge.clone();
                altered["pid"] = bad;
                ensure!(bridge_exit(&cut, &exit, &altered, &after).is_err());
            }
            let mut altered = bridge.clone();
            altered["signal"] = json!(15);
            ensure!(bridge_exit(&cut, &exit, &altered, &after).is_err());
        }
        for (key, bad) in [
            ("exit_observed_us", json!(2_000_000)),
            ("pidfd", json!(false)),
            ("signal", json!(15)),
            ("qmp_quit", json!(true)),
            ("pid", exit["pid"].clone()),
            ("manager_pid", cut["target_pid"].clone()),
        ] {
            let mut changed = fence.clone();
            changed[key] = bad;
            ensure!(automatic_exit(&cut, &exit, &changed).is_err());
        }
    } else {
        ensure!(
            cut["target"]["running"] == true
                && cut["target"]["status"] == "running"
                && fence["exit"] == 0
                && fence["qmp_quit"] == true
        );
    }
    let boot = cut["manager"].as_str().unwrap();
    ensure!(
        boot.len() == 36
            && cut["intent"]
                == json!({"unconfirmed":true,"intent":{"job":"arm-progress","manager":boot,"version":1,"request":INTERRUPTED}})
    );
    let arm = read("arm-reconciled.json")?;
    let pc = read("reconciled.json")?;
    ensure!(arm["manager"] != boot && pc["manager"] != boot && arm["manager"] != pc["manager"]);
    let tx = fs::read(root.join("wire.tx"))?;
    let prefix = unpack("console.gz")?;
    ensure!(prefix.ends_with(READY) && tx.starts_with(&prefix));
    verify_wire(&root, &tx[prefix.len()..], true)?;
    ensure!(
        read("placement.json")? == arm
            && pc["receipt"]["calls"] == 32
            && pc["receipt"]["retired"] == true
    );
    history::replay_checked(&root, true, Some(&cut["intent"]))
}

#[test]
fn full_history_cli() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/primary-loss/runtime");
    let scratch = tempfile::tempdir()?;
    let journal = scratch.path().join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    history::copy_records(&root, &journal)?;
    let actual: Vec<Value> = serde_json::from_slice(&fs::read(root.join("inventory.json"))?)?;
    ensure!(actual.len() == 5);
    seed(
        &journal,
        "12345678-1234-1234-1234-123456789abc",
        4096 - actual.len(),
    )?;
    let output = ok(restart::place(scratch.path(), &Value::Null, "journal-list")
        .env_remove("MGMT_POOL")
        .output()?)?;
    let rows: Vec<Value> = serde_json::from_str(&output)?;
    ensure!(rows.len() == 4096 && actual.iter().all(|r| rows.contains(r)));
    Ok(())
}

// The PC job completed before the replacement Arm worker missed its floor.
// Preserve the PC receipt and leave both Arm attempts unresolved.
#[test]
fn short_run_is_not_a_completion() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/primary-loss/short");
    let scratch = tempfile::tempdir()?;
    let journal = scratch.path().join("journal");
    fs::DirBuilder::new().mode(0o700).create(&journal)?;
    history::copy_records(&root, &journal)?;
    let list = ok(restart::place(scratch.path(), &Value::Null, "journal-list")
        .env_remove("MGMT_POOL")
        .output()?)?;
    let rows: Vec<Value> = serde_json::from_str(&list)?;
    let saved: Vec<Value> = serde_json::from_slice(&fs::read(root.join("inventory.json"))?)?;
    let failure: Value = serde_json::from_slice(&fs::read(root.join("result.json"))?)?;
    let pc: Value = serde_json::from_slice(&fs::read(root.join("reconciled.json"))?)?;
    ensure!(
        failure["passed"] == false
            && failure["error"]
                .as_str()
                .unwrap()
                .contains("short before=80 after=2436")
    );
    ensure!(saved == rows && rows.len() == 4);
    let mut arm_boots = std::collections::BTreeSet::new();
    let mut completions = 0;
    for row in rows {
        let intent = &row["intent"];
        if row["historical"] == true {
            ensure!(
                intent["job"] == "pc99-survivor"
                    && intent["manager"] == pc["manager"]
                    && row["receipt"] == pc["receipt"]
            );
            completions += 1;
        } else {
            ensure!(row["unconfirmed"] == true);
            if intent["job"] == "arm-progress" {
                let boot = intent["manager"].as_str().unwrap();
                arm_boots.insert(boot.to_string());
                let reply = restart::place(scratch.path(), &Value::Null, "arm-history")
                    .env_remove("MGMT_POOL")
                    .env("MGMT_MANAGER", boot)
                    .env("MGMT_REQUEST", intent["request"].as_str().unwrap())
                    .output()?;
                ensure!(
                    reply.status.code() == Some(1)
                        && reply.stdout.is_empty()
                        && String::from_utf8_lossy(&reply.stderr)
                            .contains("completion unconfirmed")
                );
            }
        }
    }
    ensure!(arm_boots.len() == 2 && completions == 1);
    Ok(())
}

// The ordinary pair has no manager-loss journal. The short Arm exchange
// must stay failed even though the PC independently completed.
#[test]
fn paired_short_refusal() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/primary-orphan/short");
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(root.join(name))?)?) };
    let pc = read("reconciled.json")?;
    let job = read("arm-submission.json")?;
    let inspect = read("arm-refusal.json")?;
    let result = read("result.json")?;
    let boot = inspect["boot"].as_str().unwrap().to_owned();
    let request = inspect["request"].as_str().unwrap();
    ensure!(
        boot.len() == 36 && request.len() == 32 && request.bytes().all(|c| c.is_ascii_hexdigit())
    );
    ensure!(
        pc["manager"] != boot && pc["receipt"]["calls"] == 32 && pc["receipt"]["retired"] == true
    );
    let reason = "(short before=84 after=1559) interval_ns=500161134\nError: placement unconfirmed, fence and reconcile before reuse\n\nCaused by:\n    management SSH failed\n";
    let submission = format!("Arm submission MGMT_MANAGER={boot} MGMT_REQUEST={request}\naos-node: invalid progress evidence, fence target {reason}");
    ensure!(
        job["diagnostic"] == submission
            && result["passed"] == false
            && result["error"] == format!("exit status: 1 {submission}")
    );
    ensure!(
        inspect["diagnostic"]
            == format!(
                "aos-node: previous exchange uncertain, fence target before recovery {reason}"
            )
    );
    for row in [job, inspect] {
        ensure!(row["boot"] == boot && row["status"] == 1 && row["stdout_bytes"] == 0);
    }
    Ok(())
}

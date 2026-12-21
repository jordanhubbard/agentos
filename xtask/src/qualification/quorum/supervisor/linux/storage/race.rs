// The supervisor never asks the controller to pause. Trigger files
// select a fault window only. Quorum reads and CAS determine authority.
use super::*;
use std::collections::BTreeMap;

pub(super) fn enabled(mode: &str) -> bool {
    matches!(
        mode,
        "race-writer"
            | "race-publish"
            | "race-dispatch"
            | "race-activate"
            | "race-retire"
            | "writer-reply"
            | "dispatch-reply"
    )
}

pub(super) fn wait_for<T>(
    controller: &mut Process,
    mut check: impl FnMut() -> Result<Option<T>>,
    limit: u64,
) -> Result<T> {
    let start = Instant::now();
    loop {
        ensure!(
            controller.0.try_wait()?.is_none(),
            "controller exited before injection"
        );
        if let Some(v) = check()? {
            return Ok(v);
        }
        ensure!(
            start.elapsed() < Duration::from_secs(limit),
            "unannounced loss deadline"
        );
        sleep(Duration::from_millis(if limit > 60 { 25 } else { 1 }));
    }
}

pub(super) fn sealed(controller: &mut Process, tmp: &Path) -> Result<PathBuf> {
    wait_for(
        controller,
        || {
            for entry in fs::read_dir(tmp)? {
                let path = entry?.path();
                if path.join("sealed/manifest.json").is_file() {
                    ensure!(path.canonicalize()? == path, "invalid seal directory");
                    return Ok(Some(path));
                }
            }
            Ok(None)
        },
        600,
    )
}

pub(super) fn transaction(worker: &Path, key: &str, reply: bool) -> Result<bool> {
    for file in fs::read_dir(worker)? {
        let path = file?.path();
        if path.extension().is_some_and(|e| e == "in")
            && path
                .file_name()
                .is_some_and(|n| n.as_encoded_bytes().starts_with(b"txn-"))
            && fs::read_to_string(&path)?
                .lines()
                .any(|l| l.starts_with(key))
        {
            if !reply {
                return Ok(true);
            }
            let log = path.with_extension("log");
            if log.try_exists()? && fs::read(log)?.starts_with(b"SUCCESS\n") {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

#[derive(Clone, Copy)]
pub(super) struct Observers {
    pub gateway: Option<i32>,
    pub spare: Option<[i32; 2]>,
}

pub(super) struct Pins {
    pub(super) controller: jail::Handle,
    pub(super) registered: Vec<jail::Handle>,
    pub(super) existing: Vec<i32>,
}

impl Pins {
    pub(super) fn register(
        run: &Run,
        controller: &Process,
        roles: &BTreeMap<String, i32>,
        store: &mut Cluster,
        cut: &str,
        slot: u64,
        observers: Observers,
    ) -> Result<Self> {
        let registered = roles
            .values()
            .map(|pid| jail::Handle::open(*pid as u32))
            .collect::<Result<Vec<_>>>()?;
        let handle = jail::Handle::open(controller.0.id())?;
        let (existing, voters) =
            observer_children(store, Some(controller.0.id() as i32), observers)?;
        let id = &store.instance;
        let guard = format!(
            r#"value("owner") = "{id}-staged-1"
value("slots/3") = "{id}"
mod("slots/3") = "{slot}"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
version("audit/{id}/target-2") = "0""#
        );
        store.transition(
            run,
            Some("staged-1"),
            Some("registration"),
            true,
            &guard,
            "get owner",
        )?;
        for pin in &registered {
            pin.signal(0)?;
        }
        run.event(json!({"phase":"registered","cut":cut,"slot_revision":slot,"pinned":registered.len()+1,"voters":voters,"gateway":observers.gateway,"spare":observers.spare}))?;
        Ok(Self {
            controller: handle,
            registered,
            existing,
        })
    }

    pub(super) fn inject(
        &self,
        run: &Run,
        controller: &mut Process,
        worker: &Path,
        dir: &Path,
        mode: &str,
        id: &str,
    ) -> Result<Instant> {
        let key = match mode {
            "race-writer" | "writer-reply" => format!("put fence/{id}/destination-2 "),
            "race-dispatch" | "dispatch-reply" => format!("put activation/{id}/target-2 "),
            _ => String::new(),
        };
        let max = match mode {
            "race-writer" | "race-dispatch" => 90_000,
            "race-publish" => 50_000,
            "race-retire" => 25_000,
            _ => 150_000,
        };
        let mut random = [0; 4];
        openssl::rand::rand_bytes(&mut random)?;
        let reply = mode.ends_with("-reply");
        let delay = if reply {
            0
        } else {
            u32::from_ne_bytes(random) % max
        };
        wait_for(
            controller,
            || {
                let hit = match mode {
                    "race-publish" => dir.join("destination/writer").try_exists()?,
                    "race-retire" => worker.join("destination-final.log").try_exists()?,
                    "race-activate" => fs::read_to_string(worker.join("events.jsonl"))?
                        .contains("\"phase\":\"dispatch-intent\""),
                    _ => transaction(worker, &key, reply)?,
                };
                Ok(hit.then_some(()))
            },
            60,
        )?;
        let trigger = Instant::now();
        sleep(Duration::from_micros(delay.into()));
        ensure!(
            !worker.join("paused.json").try_exists()?,
            "cooperative pause in unannounced trial"
        );
        let start = Instant::now();
        self.controller.signal(libc::SIGKILL)?;
        run.event(json!({"phase":"unannounced-loss","mode":mode,"delay_us":delay,"actual_us":start.duration_since(trigger).as_micros()}))?;
        Ok(start)
    }

    pub(super) fn check(self, run: &Run) -> Result<()> {
        self.controller.exited()?;
        for pin in self.registered {
            pin.exited()?;
        }
        // The controller may have spawned a short-lived etcdctl or
        // libnbd helper after registration. Only wait on adopted children.
        for pid in children(std::process::id())? {
            if !self.existing.contains(&pid) {
                let status = wait_adopted(pid)?;
                run.event(json!({"helper_reaped":pid,"wait_status":status}))?;
            }
        }
        let mut survivors = children(std::process::id())?;
        survivors.sort_unstable();
        ensure!(survivors == self.existing, "incomplete process custody");
        Ok(())
    }
}

pub(super) fn recorded(store: &Cluster, key: &str, pid: i32, cut: &str) -> Result<bool> {
    let value = output(store.ctl("controller").args([
        "get",
        key,
        "--consistency=l",
        "--print-value-only",
    ]))?;
    ensure!(
        value.is_empty() || value == format!("{pid}-{cut}"),
        "foreign quorum decision"
    );
    Ok(!value.is_empty())
}

pub(super) fn complete(bytes: &[u8]) -> Result<Vec<Value>> {
    let mut rows = Vec::new();
    for line in bytes.split_inclusive(|b| *b == b'\n') {
        if line.ends_with(b"\n") {
            let row: Value = serde_json::from_slice(line)?;
            ensure!(row["event"].is_object(), "bad event");
            rows.push(row["event"].clone());
        }
    }
    Ok(rows)
}

#[test]
fn interrupted_append_does_not_hide_completed_errors() -> Result<()> {
    assert_eq!(complete(b"{\"event\":{}}\n{\"e")?, vec![json!({})]);
    assert!(complete(b"{\"event\":{}}\n{bad}\n{").is_err());
    assert!(complete(b"{}\n").is_err());
    Ok(())
}

#[test]
fn reaped_pidfd_cannot_signal_a_new_process() -> Result<()> {
    let mut child = Command::new(std::env::current_exe()?)
        .arg("--list")
        .stdout(Stdio::null())
        .spawn()?;
    let handle = jail::Handle::open(child.id())?;
    ensure!(child.wait()?.success(), "test child failed");
    handle.exited()?;
    assert!(handle.signal(0).is_err());
    Ok(())
}

// Admission reaps one leader. Compare exact PIDs before each loss,
// including only this run’s retained gateway and reserved spare.
pub(super) fn observer_children(
    store: &mut Cluster,
    controller: Option<i32>,
    observers: Observers,
) -> Result<(Vec<i32>, Vec<i32>)> {
    let mut existing = children(std::process::id())?;
    existing.retain(|p| Some(*p) != controller);
    existing.sort_unstable();
    let mut voters = Vec::new();
    for voter in &mut store.members {
        if voter.0.try_wait()?.is_none() {
            voters.push(voter.0.id() as i32);
        }
    }
    voters.sort_unstable();
    let mut expected = voters.clone();
    expected.extend(observers.gateway);
    if let Some(pair) = observers.spare {
        expected.extend(pair);
    }
    expected.sort_unstable();
    ensure!(
        existing == expected && store.members.len() == 3 && voters.len() == 2,
        "unknown supervisor children"
    );
    Ok((existing, voters))
}

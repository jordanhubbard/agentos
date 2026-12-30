//! Functional checks belong to each guarded transfer. This suite
//! evaluates the callback deadline across fresh executions of both paths.
use super::*;
use std::collections::BTreeSet;

mod context;
mod fence;
pub(super) use fence::live_campaign;
pub(crate) use fence::record_resource_inputs;
mod job;
mod loss;
mod ownership;
mod probes;
mod stages;
mod tcg;
pub use loss::check_fp_loss;
mod transactions;
const LIMIT_US: u64 = 5_000_000;

fn timings(e: &Value) -> Result<Value> {
    let callback = e["application_us"].as_u64().context("missing callback")?;
    let execution = &e["execution"];
    let dispatch = execution["dispatch_ms"]
        .as_u64()
        .context("missing dispatch")?;
    let shell = execution["awake_ms"]
        .as_u64()
        .context("missing shell probe")?;
    let challenge = execution["challenge_ms"]
        .as_u64()
        .context("missing challenge")?;
    ensure!(
        dispatch <= callback / 1000 && callback / 1000 <= shell && shell <= challenge,
        "inconsistent transfer ordering"
    );
    let gap = e["records"]["visibility_gap"]["max_ns"]
        .as_u64()
        .context("missing disk gap")?;
    Ok(
        json!({"dispatch_ms":dispatch,"application_us":callback,"disk_gap_max_ns":gap,
        "shell_ms":shell,"challenge_ms":challenge,"under_limit":callback<LIMIT_US}),
    )
}

fn trial(run: &Run, binary: &Path, index: usize, spare: bool) -> Result<Value> {
    let suite = if spare {
        "checkpoint-warm-writes-spare"
    } else {
        "checkpoint-warm-writes"
    };
    let name = format!("trial-{index}");
    let mut cmd = Command::new(binary);
    cmd.args(["qualify", suite])
        .env("AOS_RECEIVER_PERIOD", "seven")
        .env("AOS_RECEIVER_IPC", "1");
    run.step(&name, &mut cmd, 540)?;
    let log = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    let path = log
        .lines()
        .find_map(|line| line.strip_prefix("Qualification evidence: "))
        .context("missing trial directory")?;
    let path = Path::new(path).canonicalize()?;
    ensure!(
        path.parent() == run.dir.canonicalize()?.parent(),
        "foreign evidence"
    );
    let id = path
        .file_name()
        .and_then(|s| s.to_str())
        .context("invalid run id")?;
    let receipt: Value = serde_json::from_reader(File::open(path.join("result.json"))?)?;
    let e = &receipt["evidence"];
    ensure!(
        receipt["passed"] == true
            && receipt["suite"] == suite
            && receipt["cleanup"]["scratch_removed"] == true
            && receipt["cleanup"]["children_remaining"] == 0
            && e["activated"] == true
            && e["released"] == true
            && (e["prebooted_spare"] == true) == spare,
        "incomplete transfer {id}"
    );
    let mut profile = false;
    for line in BufReader::new(File::open(path.join("events.jsonl"))?).lines() {
        let row: Value = serde_json::from_str(&line?)?;
        if let Some(value) = row["event"].get("receiver_period") {
            ensure!(!profile && value == "seven", "unexpected receiver bindings");
            profile = true;
        }
    }
    ensure!(profile, "missing receiver bindings");
    let ipc = &e["native_ipc"];
    check_pressure(ipc)?;
    let mut row = timings(e)?;
    row["run"] = json!(id);
    row["spare"] = json!(spare);
    row["instance"] = e["instance"].clone();
    row["ipc"] = ipc.clone();
    Ok(row)
}

fn check_pressure(ipc: &Value) -> Result<()> {
    let rounds = ipc["complete_rounds_min"]
        .as_u64()
        .context("no pressure evidence")?;
    ensure!(
        rounds >= 16
            && rounds <= u32::MAX as u64
            && ipc["malformed_denials_min"] == 4 * rounds
            && ipc["network_refusals_min"] == rounds,
        "invalid pressure evidence"
    );
    Ok(())
}

pub(super) fn test(run: &Run) -> Result<Value> {
    // Nested builds can relink cargo's xtask between runs. Keep a private
    // executable path for this image and for all its self-reexec children.
    let pin = private_dir().tempdir_in(&run.dir)?;
    let binary = pin.path().join("xtask");
    fs::copy("/proc/self/exe", &binary)?;
    let mut instances = BTreeSet::new();
    let mut trials = Vec::new();
    for index in 0..6 {
        let row = trial(run, &binary, index, index % 2 == 1)?;
        let id = row["instance"]
            .as_str()
            .context("missing workload identity")?;
        ensure!(
            !id.is_empty() && instances.insert(id.to_owned()),
            "duplicate workload"
        );
        run.event(row.clone())?;
        trials.push(row);
    }
    let met = trials.iter().all(|v| v["under_limit"] == true);
    let report = json!({"functional":true,"all_callbacks_under_limit":met,
        "limit_us_exclusive":LIMIT_US,"trials":trials});
    fs::write(
        run.dir.join("series.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    ensure!(met, "callback deadline missed, see series.json");
    Ok(report)
}

#[test]
fn deadline_is_strict_and_uses_guest_callback() {
    let mut e = json!({"application_us":4999999,"execution":{"dispatch_ms":1000,"awake_ms":7000,
        "challenge_ms":12000},"records":{"visibility_gap":{"max_ns":5500000000u64}}});
    assert_eq!(timings(&e).unwrap()["under_limit"], true);
    e["application_us"] = json!(5000000);
    assert_eq!(timings(&e).unwrap()["under_limit"], false);
    e["application_us"] = json!(9000000);
    assert!(timings(&e).is_err());
    e["application_us"] = Value::Null;
    assert!(timings(&e).is_err());
}

// Track direct busy trials and deliberate live holds. Ordinary v7 records do not
// contain the injected hold. A complete busy transfer must resume
// each refused cut before it may revoke storage.
#[derive(Default)]
struct BusyTrace {
    contextual: bool,
    live_hold: bool,
    verified: Option<u64>,
    frozen_writes: Option<u64>,
    injected: bool,
    accepted: bool,
    held: bool,
    released: bool,
    refused: bool,
    resumed: bool,
    revoked: bool,
    attempts: u64,
    writes: u64,
    policy: Option<bool>,
    earliest_us: u64,
    waits_ms: u64,
    holds_us: u64,
}

// The retained probe runs after rotation, followed by the paused source
// QEMU write. No successful write may follow either denial.
fn verify_held_sync(log: &str, pid: u64, writes: u64) -> Result<()> {
    let mut lines = log.lines();
    let denial = format!("fenced peer={pid} offset=1048576 count=4096");
    ensure!(
        lines.next_back() == Some(denial.as_str()),
        "missing terminal source denial"
    );
    let probe = lines
        .next_back()
        .and_then(|s| s.strip_prefix("fenced peer="))
        .and_then(|s| s.strip_suffix(" offset=1048576 count=512"))
        .and_then(|s| s.parse::<u32>().ok())
        .context("missing retained denial")?;
    ensure!(
        probe > 0 && u64::from(probe) != pid,
        "invalid retained peer"
    );
    let prefix = format!("synced peer={pid} offset=");
    let mut count = 0u64;
    let mut initial = false;
    let mut journal = false;
    let mut prior = "";
    let mut found = false;
    for line in lines {
        if let Some(fields) = line.strip_prefix("held-sync ") {
            let offset = fields
                .strip_prefix(&format!("peer={pid} offset="))
                .and_then(|s| s.strip_suffix(" count=4096"))
                .and_then(|s| s.parse::<u64>().ok())
                .context("wrong held write identity or size")?;
            ensure!(
                !found
                    && pid > 0
                    && (8388608..8421376).contains(&offset)
                    && offset % 4096 == 0
                    && prior.strip_prefix("synced ") == Some(fields),
                "invalid durable held write"
            );
            found = true;
        } else {
            let offset = line
                .strip_prefix(&prefix)
                .and_then(|s| s.strip_suffix(" count=4096"))
                .and_then(|s| s.parse::<u64>().ok())
                .context("unexpected source provider record")?;
            ensure!(
                offset == 1048576 || ((8388608..8421376).contains(&offset) && offset % 4096 == 0),
                "unexpected source write offset"
            );
            initial |= offset == 1048576;
            journal |= offset == 8388608;
            count += 1;
        }
        prior = line;
    }
    ensure!(found, "missing durable held write");
    ensure!(
        initial && journal && count == writes,
        "source write history differs from freeze"
    );
    Ok(())
}

// Reconstruct the held transfer's write window from the same provider
// records as live admission. Older archives sometimes omit this log.
fn verify_destination_log(log: &str, revoked: &Value, proof: Option<&Value>) -> Result<()> {
    use sha2::{Digest, Sha256};
    let pid: u32 = serde_json::from_value(revoked["pid"].clone())?;
    ensure!(pid > 1, "invalid receiver PID");
    let mut lines = log.lines();
    let denied = |line: Option<&str>, kind: &str| -> Result<u32> {
        let peer = line
            .and_then(|s| s.strip_prefix(kind))
            .and_then(|s| s.strip_suffix(" offset=1048576 count=512"))
            .context("missing destination probe")?
            .parse::<u32>()?;
        ensure!(peer > 1 && peer != pid, "invalid destination probe");
        Ok(peer)
    };
    let terminal = format!("fenced peer={pid} offset=1048576 count=4096");
    ensure!(
        lines.next_back() == Some(terminal.as_str()),
        "missing terminal destination denial"
    );
    let probe = denied(lines.next_back(), "fenced peer=")?;
    if let Some(pin) = proof {
        ensure!(
            pin["probe"] == probe
                && pin["sha256"] == format!("{:x}", Sha256::digest(log.as_bytes())),
            "destination provider pin mismatch"
        );
    }
    // Paused readback, early QEMU denial, committed and granted readbacks.
    denied(lines.next(), "withheld peer=")?;
    let early = format!("withheld peer={pid} offset=1048576 count=4096");
    ensure!(
        lines.next() == Some(early.as_str()),
        "missing early destination denial"
    );
    denied(lines.next(), "withheld peer=")?;
    denied(lines.next(), "withheld peer=")?;
    denied(lines.next_back(), "withheld peer=")?;
    ensure!(
        lines.all(|l| l.starts_with("synced ")),
        "unexpected destination record"
    );
    let writes = handoff::volume::verify_destination_writes(
        log,
        pid,
        serde_json::from_value(revoked["first"].clone())?,
        serde_json::from_value(revoked["total"].clone())?,
    )?;
    ensure!(revoked["writes"] == writes, "wrong destination write count");
    Ok(())
}

#[test]
fn destination_history_requires_one_writer_and_both_denials() -> Result<()> {
    use sha2::{Digest, Sha256};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/guest-period/b1/guest");
    let log = fs::read_to_string(dir.join("provider-destination.log"))?;
    let revoked = json!({"pid":2150921,"first":13,"total":35,"writes":55});
    let pin = json!({"probe":2216363,"sha256":format!("{:x}",Sha256::digest(log.as_bytes()))});
    verify_destination_log(&log, &revoked, None)?;
    verify_destination_log(&log, &revoked, Some(&pin))?;
    let write = log.lines().find(|s| s.starts_with("synced ")).unwrap();
    for altered in [
        format!("{log}{write}\n"),
        log.trim_end().rsplit_once('\n').unwrap().0.to_owned(),
        log.replacen("synced peer=2150921", "synced peer=2150922", 1),
        log.replace("fenced peer=2216363", "fenced peer=2150921"),
        log.replace("withheld peer=2150921", "withheld peer=2150922"),
        log.replace("offset=2097152", "offset=2097664"),
    ] {
        assert!(verify_destination_log(&altered, &revoked, None).is_err());
    }
    let mut wrong = revoked.clone();
    wrong["writes"] = json!(54);
    assert!(verify_destination_log(&log, &wrong, None).is_err());
    // Preserve the write count and range coverage but change a probe.
    let other = log.replace("withheld peer=2215377", "withheld peer=2215378");
    assert_ne!(other, log);
    verify_destination_log(&other, &revoked, None)?;
    assert!(verify_destination_log(&other, &revoked, Some(&pin)).is_err());
    let mut wrong = pin.clone();
    wrong["probe"] = json!(1);
    assert!(verify_destination_log(&log, &revoked, Some(&wrong)).is_err());
    Ok(())
}

#[test]
fn live_hold_requires_one_matching_sync() -> Result<()> {
    let log = "synced peer=19 offset=1048576 count=4096\n\
        synced peer=19 offset=8388608 count=4096\nheld-sync peer=19 offset=8388608 count=4096\n\
        fenced peer=18 offset=1048576 count=512\nfenced peer=19 offset=1048576 count=4096\n";
    verify_held_sync(log, 19, 2)?;
    assert!(verify_held_sync(log, 18, 2).is_err());
    assert!(verify_held_sync(log, 19, 1).is_err());
    for bad in [
        log.replace("peer=18", "peer=19"),
        log.replacen("peer=19", "peer=20", 1),
        log.replace("fenced peer=18 offset=1048576 count=512\n", ""),
        format!("{log}synced peer=19 offset=8388608 count=4096\n"),
        log.trim_end().rsplit_once('\n').unwrap().0.to_owned(),
        log.repeat(2),
        log.replace("8388608", "8421376"),
        log.replace("4096", "512"),
        log.replacen("8388608", "8392704", 1),
        log.lines().next().unwrap().to_owned(),
    ] {
        assert!(verify_held_sync(&bad, 19, 2).is_err());
    }
    Ok(())
}

#[test]
fn held_transfer_binds_provider_tail_and_frozen_count() -> Result<()> {
    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/guest-period/b1/guest");
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    for file in fs::read_dir(source)? {
        let file = file?;
        fs::copy(file.path(), dir.join(file.file_name()))?;
    }
    fp_trial(dir, false)?;
    let log = dir.join("provider-fp.log");
    let original = fs::read_to_string(&log)?;
    let first = original.lines().next().context("missing first write")?;
    for bad in [
        format!("{original}{first}\n"),
        original.trim_end().rsplit_once('\n').unwrap().0.to_owned(),
    ] {
        fs::write(&log, bad)?;
        assert_eq!(
            fp_trial(dir, false).unwrap_err().to_string(),
            "missing terminal source denial"
        );
    }
    fs::write(log, original)?;
    let events = dir.join("events.jsonl");
    let raw = fs::read_to_string(&events)?;
    // Keep the reserved event file length and all timestamps intact.
    let altered = raw.replace("\"writes\":14}", "\"writes\":13}");
    assert_ne!(raw, altered);
    fs::write(events, altered)?;
    assert_eq!(
        fp_trial(dir, false).unwrap_err().to_string(),
        "source write history differs from freeze"
    );
    Ok(())
}

impl BusyTrace {
    fn observe(&mut self, phase: &str, v: &Value) -> Result<()> {
        let next = self.attempts + 1;
        match phase {
            "source-storage" if v["mode"] == "busy" || v.get("live_hold").is_some() => {
                if v.get("live_hold").is_some() {
                    ensure!(
                        self.contextual && v["mode"] == "transfer" && v["live_hold"] == true,
                        "invalid live hold"
                    );
                    self.live_hold = true;
                }
                ensure!(
                    !self.injected && !self.revoked,
                    "duplicate or late busy profile"
                );
                self.injected = true;
            }
            "fp-cut" if self.held => {
                ensure!(
                    !self.refused && !self.accepted && !self.revoked && v["attempt"] == next,
                    "unexpected cut attempt"
                );
                self.accepted = v["state"] == 1 && v["eligible"] == true && v["occupied"] == 0;
            }
            "source-write-held" => {
                ensure!(
                    self.injected && !self.held && !self.revoked,
                    "duplicate or late hold"
                );
                self.held = true;
            }
            "export-refusal" if self.held && v["reason"] == "block-busy" => {
                ensure!(
                    !self.revoked && !self.accepted && !self.refused && v["attempt"] == next,
                    "unexpected busy refusal"
                );
                self.refused = true;
            }
            "source-write-released" => {
                ensure!(
                    self.refused && next == 1 && !self.released,
                    "unmatched release"
                );
                self.released = true;
            }
            "busy-source-resumed" if self.held => {
                ensure!(
                    self.refused && self.released && !self.resumed && v["attempt"] == next,
                    "unmatched busy resume"
                );
                self.resumed = true;
            }
            "fp-retry" if self.held => {
                if self.live_hold && next == 1 {
                    ensure!(
                        self.refused && v["busy"] == true && v["drain"]["seen"] == 2,
                        "held first cut did not drain"
                    );
                }
                let legacy = v.get("busy_only").is_none() && v.get("busy").is_none();
                let io = if legacy {
                    false
                } else {
                    v["busy_only"].as_bool().context("missing busy policy")?
                };
                ensure!(
                    !self.revoked
                        && next < 12
                        && v["attempt"] == next
                        && !self.accepted
                        && (legacy || v["busy"] == self.refused)
                        && self.resumed == self.refused
                        && self.released
                        && v["eligible"] == false
                        && v["short"] == false
                        && self.policy.is_none_or(|p| p == io),
                    "inconsistent busy retry"
                );
                // For the combined profile context::Trace independently
                // reconstructs each wait from the cause sequence.
                let delay = if self.contextual {
                    v["delay_ms"]
                        .as_u64()
                        .filter(|d| *d <= 411)
                        .context("invalid combined wait")?
                } else if io && self.refused {
                    (69 * next).min(411)
                } else {
                    137 * next.min(3)
                };
                let time = |k: &str| v[k].as_u64().context("missing retry clock");
                let request = time("request_us")?;
                let suspended = time("suspended_us")?;
                let resume = time("resume_us")?;
                let running = time("running_us")?;
                ensure!(
                    request >= self.earliest_us
                        && request <= suspended
                        && suspended <= resume
                        && resume <= running
                        && v["delay_ms"] == delay,
                    "invalid retry timing"
                );
                self.earliest_us = running
                    .checked_add(1000 * delay)
                    .context("retry overflow")?;
                self.holds_us += running - request;
                self.waits_ms += delay;
                self.policy = Some(io);
                self.attempts = next;
                self.writes += u64::from(self.refused);
                self.refused = false;
                self.resumed = false;
            }
            "held-write-verified" if self.contextual => {
                ensure!(
                    self.held && self.accepted && self.verified.is_none() && !self.revoked,
                    "unexpected held write completion"
                );
                self.verified = Some(v["pid"].as_u64().context("missing held writer")?);
            }
            "storage-revoked" => {
                if self.contextual && self.held {
                    ensure!(
                        self.verified.is_some() && self.verified == v["source_pid"].as_u64(),
                        "unverified held write"
                    );
                    self.frozen_writes = v["writes"].as_u64();
                }
                self.revoked = true;
            }
            _ => {}
        }
        Ok(())
    }

    fn finish(self, row: &mut Value, e: &Value) -> Result<()> {
        ensure!(
            self.injected == self.held && self.accepted == self.held,
            "missing hold or successful cut"
        );
        if self.held {
            let request = e["final_stop"]["request_us"]
                .as_u64()
                .context("missing final stop")?;
            ensure!(
                self.revoked && self.writes > 0 && !self.refused && request >= self.earliest_us,
                "incomplete busy cut"
            );
            row["busy_retry"] = json!({"io":self.policy,"attempts":self.attempts,"busy":self.writes,
                "scheduled_wait_ms":self.waits_ms,"retry_window_us":self.holds_us});
        }
        Ok(())
    }
}

fn check_stop(stop: &Value, dispatch_ms: u64) -> Result<Value> {
    let time = |key: &str| stop[key].as_u64().with_context(|| format!("missing {key}"));
    let request = time("request_us")?;
    let suspended = time("suspended_us")?;
    let activation = time("activation_us")?;
    let activated = time("activated_us")?;
    // The final QMP cont follows state 10. Dispatch is truncated to ms.
    let latest = dispatch_ms
        .checked_mul(1000)
        .and_then(|t| t.checked_add(999))
        .context("dispatch overflow")?;
    ensure!(
        request <= suspended
            && suspended <= activation
            && activation <= activated
            && activated <= latest
            && time("min_us")? == activation - suspended
            && time("max_us")? == activated - request,
        "invalid final stop bounds"
    );
    Ok(
        json!({"min_us":activation-suspended,"max_us":activated-request,
        "through_dispatch_max_us":latest-request}),
    )
}

#[test]
fn stop_bounds_include_dispatch_rounding() {
    let mut stop = json!({"request_us":50,"suspended_us":110,"activation_us":500,
        "activated_us":1999,"min_us":390,"max_us":1949});
    assert_eq!(
        check_stop(&stop, 1).unwrap()["through_dispatch_max_us"],
        1949
    );
    assert!(check_stop(&stop, 0).is_err());
    assert!(check_stop(&stop, u64::MAX).is_err());
    stop["max_us"] = json!(1950);
    assert!(check_stop(&stop, 1).is_err());
    stop["suspended_us"] = json!(501);
    assert!(check_stop(&stop, 1).is_err());
}

fn seed_times(event: &Value, parallel: bool) -> Result<Value> {
    stage_times(event, parallel, "disk_us")
}

fn stage_times(event: &Value, parallel: bool, field: &str) -> Result<Value> {
    paired_times(event, parallel, field, "ram_us")
}
fn paired_times(event: &Value, parallel: bool, field: &str, second: &str) -> Result<Value> {
    let time = |key: &str| {
        event[key]
            .as_u64()
            .filter(|t| *t > 0)
            .with_context(|| format!("invalid {key}"))
    };
    let disk = time(field)?;
    let ram = time(second)?;
    let total = time("total_us")?;
    let work = disk.checked_add(ram).context("stage duration overflow")?;
    ensure!(
        total >= disk.max(ram) && (parallel || total >= work),
        "inconsistent seed staging durations"
    );
    // The outer interval includes join and scheduling overhead. Both
    // inner measurements round down, while total may lose a fraction.
    Ok(json!({(field):disk,(second):ram,"total_us":total,
        "overlap_min_us":work.saturating_sub(total).saturating_sub(1)}))
}

#[test]
fn seed_overlap_requires_consistent_windows() {
    let fence = json!({"stage_us":200,"ram_us":400,"total_us":430});
    let times = stage_times(&fence, true, "stage_us").unwrap();
    assert_eq!(times["stage_us"], 200);
    assert_eq!(times["overlap_min_us"], 169);
    assert!(seed_times(&fence, true).is_err());
    let stop = json!({"stop_us":180,"ram_us":220,"total_us":240});
    assert_eq!(
        stage_times(&stop, true, "stop_us").unwrap()["overlap_min_us"],
        159
    );
    assert!(stage_times(&stop, true, "stage_us").is_err());
    let mut event = json!({"disk_us":200,"ram_us":400,"total_us":430});
    assert_eq!(seed_times(&event, true).unwrap()["overlap_min_us"], 169);
    assert!(seed_times(&event, false).is_err());
    event["total_us"] = json!(605);
    assert_eq!(seed_times(&event, false).unwrap()["overlap_min_us"], 0);
    event["total_us"] = json!(399);
    assert!(seed_times(&event, true).is_err());
    event["ram_us"] = json!(u64::MAX);
    assert!(seed_times(&event, true).is_err());
}

fn stock_digest(id: &str) -> Result<String> {
    use sha2::{Digest, Sha256};
    ensure!(
        id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid stream instance"
    );
    let mut message = id.as_bytes().to_vec();
    message.resize(524304, 0);
    message.extend_from_slice(format!("finish-{id}").as_bytes());
    Ok(format!("{:x}", Sha256::digest(message)))
}

#[test]
fn stream_reference_includes_both_sides_of_cut() -> Result<()> {
    // sha256sum of the literal ID, 524288 zero bytes and finish- plus ID.
    assert_eq!(
        stock_digest("0123456789abcdef")?,
        "3529749dc86f94010c29d345eac9eb48d885985da99094a78e4be58949b506f7"
    );
    assert!(stock_digest("too-short").is_err());
    assert!(stock_digest("0123456789abcdeg").is_err());
    Ok(())
}

fn stock_identity(v: &Value) -> Result<(u64, u64)> {
    let pid = v["pid"].as_u64().context("missing process")?;
    let born = v["start_ticks"].as_u64().context("missing process start")?;
    ensure!(
        (2..=u32::MAX as u64).contains(&pid) && born > 0,
        "invalid stock identity"
    );
    Ok((pid, born))
}

fn sweep_metrics(row: &mut Value, v: &Value, round: usize) -> Result<()> {
    let buffers = match v.get("source_hash_buffers") {
        None => Value::Null, // Earlier traces had no worker count.
        Some(n) if n == 2 => n.clone(),
        _ => bail!("invalid source hash buffer count"),
    };
    ensure!(
        round == 1 || row["source_hash_buffers"] == buffers,
        "mixed RAM hash profiles"
    );
    let pages = v["pages_written"]
        .as_u64()
        .filter(|n| *n <= 131072)
        .context("invalid sweep coverage")?;
    ensure!(v["bytes_written"] == pages * 4096, "invalid sweep bytes");
    let us = v["elapsed_us"]
        .as_u64()
        .filter(|n| *n > 0)
        .context("invalid sweep duration")?;
    row["source_hash_buffers"] = buffers;
    if round == 3 {
        row["frozen_sweep_us"] = json!(us);
        row["frozen_pages"] = json!(pages);
    }
    Ok(())
}

#[test]
fn sweep_reports_reject_inconsistent_or_mixed_profiles() -> Result<()> {
    let mut row = json!({});
    let mut pass = json!({"pages_written":2,"bytes_written":8192,"elapsed_us":10});
    sweep_metrics(&mut row, &pass, 1)?;
    pass["source_hash_buffers"] = json!(2);
    assert!(sweep_metrics(&mut row, &pass, 2).is_err());
    sweep_metrics(&mut row, &pass, 1)?;
    sweep_metrics(&mut row, &pass, 3)?;
    assert_eq!(row["frozen_sweep_us"], 10);
    assert_eq!(row["frozen_pages"], 2);
    for (field, value) in [
        ("pages_written", u64::MAX),
        ("bytes_written", 1),
        ("elapsed_us", 0),
        ("source_hash_buffers", 3),
    ] {
        let mut invalid = pass.clone();
        invalid[field] = json!(value);
        assert!(sweep_metrics(&mut row, &invalid, 1).is_err());
    }
    Ok(())
}

// Re-evaluate trusted local receipts without starting another board. The
// transcript is evidence from the controller, not an authenticated log.
fn live_accelerator(events: &[Value], role: &str) -> Result<&'static str> {
    let mut launches = events.iter().filter(|v| v["launch"] == role);
    let command = launches
        .next()
        .and_then(|v| v["command"].as_str())
        .with_context(|| format!("missing {role} launch"))?;
    ensure!(
        launches.next().is_none() && command.matches("\"-accel\"").count() == 1,
        "ambiguous {role} accelerator"
    );
    for accel in ["tcg", "tcg,thread=single"] {
        let prefix = format!(
            r#""qemu-system-aarch64" "-nodefaults" "-machine" "virt-10.2,virtualization=on,highmem=off,secure=off" "-accel" "{accel}" "-cpu" "cortex-a57" "-smp" "1" "#
        );
        if command.starts_with(&prefix) {
            return Ok(accel);
        }
    }
    bail!("unexpected {role} accelerator or board")
}

// The VMM clock starts at activation. Never subtract its samples from
// host relay timestamps or interpret them as a guest Linux CPU budget.
fn live_queues(trace: &Value, hz: &Value) -> Result<Value> {
    let rows: Vec<[u64; 7]> = serde_json::from_value(trace["events"].clone())?;
    ensure!(
        (1..=255).contains(&rows.len())
            && trace["lost"] == 0
            && trace["hz"] == *hz
            && hz.as_u64().is_some_and(|v| v > 0),
        "incomplete receiver queue trace"
    );
    let mut previous = 0;
    let mut wakes = 0;
    let mut maintenance = 0;
    for (i, &[time, rx, tx, status, slots, pending, reason]) in rows.iter().enumerate() {
        ensure!(
            time >= previous
                && (i > 0 || time == 0)
                && rx <= 65535
                && tx <= 65535
                && status <= 3
                && slots < 16
                && slots.count_ones() <= 1
                && pending <= 1
                && reason <= 3
                && (reason == 1) == (i == 0),
            "invalid live queue sample {i}"
        );
        previous = time;
        wakes += u64::from(reason == 2);
        maintenance += u64::from(reason == 3);
    }
    ensure!(
        wakes > 0
            && maintenance > 0
            && trace["wake"] == wakes
            && trace["maintenance"] == maintenance
            && trace["multi_slot_samples"] == 0
            && trace["rx_progress"] == true
            && trace["tx_progress"] == true,
        "inconsistent live queue summary"
    );
    let first = |column: usize| {
        rows.iter()
            .find(|r| r[column] != rows[0][column])
            .map(|r| r[0])
            .context("no live queue progress")
    };
    Ok(json!({"first_rx_us":first(1)?,"first_tx_us":first(2)?,"samples":rows.len()}))
}

#[test]
fn live_queue_replay_checks_wrap_loss_and_irq_slots() -> Result<()> {
    let hz = json!(62500000);
    let trace = json!({"hz":hz,"lost":0,"wake":1,"maintenance":1,"multi_slot_samples":0,
        "rx_progress":true,"tx_progress":true,
        "events":[[0,65535,9,0,0,0,1],[35,0,9,1,2,0,2],[49,0,10,0,0,0,3]]});
    assert_eq!(
        live_queues(&trace, &hz)?,
        json!({"first_rx_us":35,"first_tx_us":49,"samples":3})
    );
    for (path, value) in [
        ("/lost", 1),
        ("/events/2/0", 34),
        ("/events/2/2", 9),
        ("/events/1/4", 3),
        ("/wake", 2),
        ("/hz", 1),
        ("/events/2/6", 1),
    ] {
        let mut changed = trace.clone();
        *changed.pointer_mut(path).unwrap() = json!(value);
        assert!(live_queues(&changed, &hz).is_err(), "{path}");
    }
    Ok(())
}

fn check_placement(entries: &[Value], e: &Value) -> Result<()> {
    let records = entries
        .iter()
        .map(|v| &v["event"])
        .filter(|v| v["phase"] == "vcpu-placement")
        .collect::<Vec<_>>();
    let Some(mode) = e.get("vcpu_pair") else {
        ensure!(records.is_empty(), "unbound vCPU placement");
        return Ok(());
    };
    let plan = super::vcpu_placement::Plan::parse(mode.as_str().context("missing vCPU mode")?)?;
    let [src, dst] = records.as_slice() else {
        bail!("missing or duplicate vCPU placement")
    };
    for (record, board) in [(*src, "source"), (*dst, "target")] {
        plan.verify_pool(record)?;
        let mask = plan
            .core(board)?
            .map_or_else(|| "0-15".to_owned(), |v| v.to_string());
        ensure!(
            record["board"] == board
                && record["mode"] == *mode
                && record["after"] == mask
                && record["pid"].as_u64().unwrap_or(0) > 0
                && record["tid"].as_u64().unwrap_or(0) > 0
                && record["pid"] != record["tid"],
            "wrong vCPU placement"
        );
    }
    let cpu = &e["receiver_cpu"];
    ensure!(
        src["pid"] != dst["pid"]
            && src["tid"] != dst["tid"]
            && cpu["pid"] == dst["pid"]
            && cpu["tid"] == dst["tid"]
            && cpu["allowed_at_start"] == dst["after"],
        "receiver vCPU sample differs from placement"
    );
    Ok(())
}

fn live_report(dir: &Path, entries: &[Value], e: &Value, row: &Value) -> Result<Value> {
    let events: Vec<_> = entries.iter().map(|v| v["event"].clone()).collect();
    let source = live_accelerator(&events, "source")?;
    let accelerator = live_accelerator(&events, "target")?;
    ensure!(
        match e.get("source_tcg") {
            None => source == "tcg",
            Some(mode) =>
                mode == "single"
                    && source == "tcg,thread=single"
                    && accelerator == "tcg"
                    && e["vcpu_pair"] == "8,10"
                    && events.iter().any(|v| v["phase"] == "remote-grant")
                    && events.iter().any(|v| v["phase"] == "held-write-verified"),
        },
        "unexpected source TCG mode"
    );
    if events.iter().any(|v| v["phase"] == "remote-grant") {
        probes::verify(&events, e)?;
    }
    let times: Vec<_> = entries
        .iter()
        .map(|v| v["us"].as_u64().context("missing live time"))
        .collect::<Result<_>>()?;
    ensure!(
        times.windows(2).all(|p| p[0] <= p[1]),
        "live event time regressed"
    );
    let unique = |phase: &str| -> Result<usize> {
        let mut found = events
            .iter()
            .enumerate()
            .filter(|(_, v)| v["phase"] == phase);
        let (i, _) = found.next().with_context(|| format!("missing {phase}"))?;
        ensure!(found.next().is_none(), "duplicate {phase}");
        Ok(i)
    };
    let setup = unique("live-prepare")?;
    let boot = if let Some(mode) = e.get("initramfs_async") {
        let index = unique("source-bootargs")?;
        ensure!(
            mode == false
                && index < setup
                && events[index]["value"] == "console=hvc0 panic=-1 initramfs_async=0",
            "unexpected live Buildroot startup"
        );
        Some(false)
    } else {
        ensure!(
            events.iter().all(|v| v["phase"] != "source-bootargs"),
            "undeclared Buildroot startup"
        );
        None
    };
    let copy = unique("live-start")?;
    let reply = unique("application-receipt")?;
    let relay = &events[unique("relay")?];
    let rx = &events[unique("receiver-rx")?]["trace"];
    ensure!(
        relay == &e["relay"] && rx == &e["receiver_rx"],
        "live network evidence changed"
    );
    let network = loss::relay(e, relay)?;
    let queues = live_queues(rx, &e["export"]["counter_hz"])?;
    let disk: Vec<_> = events
        .iter()
        .enumerate()
        .filter_map(|(i, v)| (v["phase"] == "replica-update").then_some(i))
        .collect();
    ensure!(
        disk.len() == 3,
        "expected two online disk passes and a seal"
    );
    for (seq, &i) in disk.iter().enumerate() {
        let v = &events[i];
        ensure!(
            v["seq"] == seq + 1
                && v["epoch"] == 1
                && v["sealed"] == (seq == 2)
                && v["reply_lost"] == false
                && v["sent"] == v["changed"]
                && v["sent"].as_u64().is_some_and(|n| n > 0)
                && v["pid"].as_u64().is_some_and(|n| n > 1)
                && v["pid"] == events[disk[0]]["pid"],
            "invalid live disk pass"
        );
    }
    ensure!(
        events[setup]["instance"] == e["instance"]
            && events[copy]["instance"] == e["instance"]
            && [
                setup,
                unique("standby-paused")?,
                copy,
                disk[0],
                disk[1],
                unique("timer-start")?,
                unique("ram-layout")?,
                unique("guest-page-pressure")?,
                unique("storage-revoked")?,
                disk[2],
                unique("source-reaped")?,
                unique("commit")?,
                unique("dispatched")?,
                reply,
                unique("timer-progress")?,
                unique("timer-reaped")?
            ]
            .windows(2)
            .all(|p| p[0] < p[1]),
        "live handoff order"
    );
    let timer = recovery_integrity::timer_pressure(&events[..reply], &events[reply..], true)?;
    ensure!(
        timer["pages"]["fp_nice"] == 10
            && timer["pages"]["timer_nice"].is_null()
            && timer["clock"]["delay_loops"] == 65536,
        "wrong live load"
    );
    for phase in ["start", "finish"] {
        let raw = std::fs::read_to_string(dir.join(format!("clock-{phase}.console")))?;
        ensure!(
            guest_clock::parse(&raw)? == timer["clock"][phase],
            "different raw clock sample"
        );
    }
    let transfer = times[reply] - times[copy];
    let stop = row["final_stop"]["through_dispatch_max_us"]
        .as_u64()
        .context("missing final stop")?;
    ensure!(
        transfer >= stop && transfer >= e["application_us"].as_u64().context("missing callback")?,
        "short transfer interval"
    );
    Ok(
        json!({"receiver_accel":accelerator,"initramfs_async":boot,"network":network,"vmm_queues":queues,
            "setup_us":times[copy]-times[setup],"transfer_us":transfer,"including_setup_us":times[reply]-times[setup],"timer":timer,"under_limit":transfer<60_000_000 && stop<LIMIT_US}),
    )
}

// These are board-counter observations, never host clock timestamps.
pub(super) fn receiver_path(output: &str, trace: &Value) -> Result<Value> {
    let read = |prefix: &str| -> Result<u64> {
        let mut lines = output.lines().filter_map(|s| s.strip_prefix(prefix));
        let hex = lines.next().context("missing receiver clock sample")?;
        ensure!(
            lines.next().is_none() && hex.len() == 16 && hex.bytes().all(|b| b.is_ascii_hexdigit()),
            "ambiguous receiver clock sample"
        );
        Ok(u64::from_str_radix(hex, 16)?)
    };
    let driver = read("\x1b[36m[net_pd]\x1b[0m rx-clock=")?;
    let queue = read("\x1b[36m[net_virt]\x1b[0m [net_virt] rx-clock=")?;
    let origin = trace["origin_ticks"]
        .as_u64()
        .context("missing activation counter")?;
    let hz = trace["hz"]
        .as_u64()
        .filter(|&v| v > 0)
        .context("missing frequency")?;
    let progress = live_queues(trace, &trace["hz"])?;
    let end = progress["first_rx_us"]
        .as_u64()
        .context("missing RX time")?;
    ensure!(origin <= driver && driver <= queue, "receiver clock order");
    let elapsed = |ticks: u64| u128::from(ticks - origin) * 1_000_000 / u128::from(hz);
    let first = elapsed(driver);
    let publish = elapsed(queue);
    ensure!(publish <= u128::from(end), "late receiver queue sample");
    Ok(
        json!({"driver_ticks":driver,"enqueue_ticks":queue,"activation_to_driver_us":first,
        "driver_to_queue_us":publish-first,"queue_to_vmm_us":u128::from(end)-publish}),
    )
}

#[test]
fn first_receive_times_are_bounded_and_attributed() -> Result<()> {
    let trace = json!({"origin_ticks":16,"hz":2000000,"lost":0,"wake":1,"maintenance":1,"multi_slot_samples":0,
        "rx_progress":true,"tx_progress":true,"events":[[0,0,0,0,0,0,1],[40,1,0,1,2,0,2],[50,1,1,0,0,0,3]]});
    let lines="\x1b[36m[net_pd]\x1b[0m rx-clock=0000000000000020\n\x1b[36m[net_virt]\x1b[0m [net_virt] rx-clock=0000000000000030\n";
    assert_eq!(
        receiver_path(lines, &trace)?,
        json!({"driver_ticks":32,"enqueue_ticks":48,
        "activation_to_driver_us":8,"driver_to_queue_us":8,"queue_to_vmm_us":24})
    );
    for bad in [
        lines.repeat(2),
        lines.replace("net_pd", "net_virt"),
        lines.replace("0020", "00xz"),
        lines.replace("0020", "000f"),
        lines.replace("0030", "0011"),
        lines.replace("0030", "ffff"),
    ] {
        assert!(receiver_path(&bad, &trace).is_err());
    }
    Ok(())
}

// Both counters come from the same receiver. The interval includes
// log delivery, SC binding, device servicing and TCB resume.
pub(super) fn resume_log(output: &str, trace: &Value, mode: &str) -> Result<Value> {
    const TAG: &str = "\x1b[36m[guest_vmm_primary]\x1b[0m ";
    let mut lines = output
        .lines()
        .enumerate()
        .filter(|(_, s)| s.contains("phase=resuming"));
    let (index, raw) = lines.next().context("missing resume log")?;
    let line = match mode {
        "serial" => raw,
        "ring" => raw.strip_prefix(TAG).context("unattributed resume log")?,
        _ => bail!("unknown resume log mode"),
    };
    ensure!(
        lines.next().is_none()
            && output
                .lines()
                .take(index)
                .all(|s| !s.contains("independent guest activation dispatched")),
        "duplicate or late resume log"
    );
    let mut words = line
        .strip_prefix("[guest lifecycle] profile=1 phase=resuming ")
        .context("wrong resume identity")?
        .split_ascii_whitespace();
    let mut hex = |name: &str| -> Result<u64> {
        let digits = words
            .next()
            .and_then(|s| s.strip_prefix(name))
            .context("missing resume field")?;
        ensure!(
            digits.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid resume field"
        );
        Ok(u64::from_str_radix(digits, 16)?)
    };
    let ctl = hex("ctl=0x")?;
    let cval = hex("cval=0x")?;
    let offset = hex("offset=0x")?;
    let physical = hex("physical=0x")?;
    let mut flags = Vec::new();
    for key in [
        "timer_pending=",
        "timer_inflight=",
        "net_pending=",
        "net_inflight=",
    ] {
        let flag = words
            .next()
            .and_then(|s| s.strip_prefix(key))
            .context("missing resume flag")?;
        ensure!(matches!(flag, "0" | "1"), "invalid resume flag");
        flags.push(flag == "1");
    }
    let origin = trace["origin_ticks"]
        .as_u64()
        .context("no first receiver sample")?;
    let hz = trace["hz"]
        .as_u64()
        .filter(|h| *h > 0)
        .context("invalid counter frequency")?;
    ensure!(
        words.next().is_none() && physical > 0 && physical <= origin,
        "invalid resume counter or suffix"
    );
    let us = u64::try_from(u128::from(origin - physical) * 1_000_000 / u128::from(hz))?;
    Ok(
        json!({"mode":mode,"physical":physical,"ctl":ctl,"cval":cval,"offset":offset,"flags":flags,"to_rx_origin_us":us}),
    )
}

pub(super) fn check_ring_output(output: &str) -> Result<()> {
    let mut lines = output
        .lines()
        .filter_map(|line| line.strip_prefix("\x1b[36m[guest_vmm_primary]\x1b[0m "));
    ensure!(
        lines
            .clone()
            .filter(|s| *s == "[import] independent guest activation dispatched")
            .count()
            == 1
            && lines.any(|s| s.starts_with("guest_vmm|INFO: emulated virtio-net: pumped "))
            && !output.contains("producer reports incomplete writes=")
            && !output.contains("[log_drain] unconfirmed serial messages="),
        "missing receiver ring delivery or reported log loss"
    );
    Ok(())
}

#[test]
fn ring_requires_attributed_activation_network_and_no_loss() {
    let tag = "\x1b[36m[guest_vmm_primary]\x1b[0m ";
    let ok = format!("{tag}[import] independent guest activation dispatched\n{tag}guest_vmm|INFO: emulated virtio-net: pumped 1 frame(s)\n");
    assert!(check_ring_output(&ok).is_ok());
    for wrong in [
        ok.replace(tag, ""),
        ok.repeat(2),
        ok.replace("pumped", "other"),
        format!("{ok}producer reports incomplete writes=1"),
        format!("{ok}[log_drain] unconfirmed serial messages=1"),
    ] {
        assert!(check_ring_output(&wrong).is_err());
    }
}

pub(super) fn fp_trial(dir: &Path, dirty: bool) -> Result<Value> {
    trial_and_events(dir, dirty).map(|(row, _)| row)
}

fn trial_and_events(dir: &Path, dirty: bool) -> Result<(Value, Vec<Value>)> {
    let result: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let e = &result["evidence"];
    let live = match e.get("live_migration") {
        None => false,
        Some(v) if v == "pages" => true,
        _ => bail!("unknown live workload"),
    };
    let mut entries = Vec::new();
    let hash = e["export"]["ram_sha256"]
        .as_str()
        .context("missing RAM digest")?;
    let cut = e["cut"].as_str().context("missing cut")?;
    ensure!(
        result["suite"] == "checkpoint-fp-move"
            && result["passed"] == true
            && result["cleanup"]["scratch_removed"] == true
            && result["cleanup"]["children_remaining"] == 0
            && e["activated"] == true
            && e["released"] == true
            && e["switch_connected"] == true
            && e["export"]["format"] == "arm64-le-v7-el0"
            && hash.len() == 64
            && cut.len() == 64
            && e["readback"]["ram_sha256"] == hash
            && e["records"]["http_retry_seen"] == false,
        "incomplete v7 transfer"
    );
    let mut row = timings(e)?;
    if live {
        // The relay and raw schedstat samples must reconstruct every
        // reported window. Never accept an orphaned observer file.
        #[cfg(target_os = "linux")]
        {
            let cpu = handoff::replay_cpu(dir, e).context("receiver CPU replay")?;
            if !cpu.is_null() {
                row["receiver_cpu"] = cpu;
            }
        }
        #[cfg(not(target_os = "linux"))]
        ensure!(
            e["receiver_cpu"].is_null() && !dir.join("receiver-cpu.json").try_exists()?,
            "receiver CPU replay requires Linux"
        );
    }
    let seed = e
        .get("parallel_seed")
        .map(|v| v.as_bool().context("invalid seed mode"))
        .transpose()?;
    row["parallel_seed"] = json!(seed);
    let stream = e["stock_stream"] == true;
    let fence = match e.get("fence_read") {
        None => false,
        Some(Value::Bool(true)) => true,
        _ => bail!("invalid fence mode"),
    };
    ensure!(
        !fence || (seed.is_none() && !stream && !dirty),
        "mixed fence read"
    );
    row["fence_read"] = json!(fence);
    let stop_read = match e.get("stop_read") {
        None => false,
        Some(Value::Bool(true)) if fence => true,
        _ => bail!("invalid stop read mode"),
    };
    row["stop_read"] = json!(stop_read);
    let recovery = match e.get("ram_rebuilt") {
        None => None,
        Some(Value::Bool(v)) if stop_read => Some(*v),
        _ => bail!("invalid rebuild mode"),
    };
    let rebuilt = recovery == Some(true);
    let witness = match e.get("witness_used") {
        None => None,
        Some(Value::Bool(v)) if recovery.is_some() => Some(*v),
        _ => bail!("invalid witness mode"),
    };
    let used = witness == Some(true);
    ensure!(
        (!used || rebuilt) && (e["export"]["source_witness"] == true) == used,
        "inconsistent witness outcome"
    );
    row["witness_used"] = json!(witness);
    let seal_required = match e.get("seal_required") {
        None => false,
        Some(Value::Bool(true)) if witness.is_some() => true,
        _ => bail!("invalid RAM seal policy"),
    };
    row["seal_required"] = json!(seal_required);
    let mut source_pid = None;
    let mut original = Value::Null;
    row["ram_rebuilt"] = json!(recovery);
    let mut observed_digest = None;
    let mut prior_digest = None;
    let context_mode = e.get("context_attempts").is_some();
    ensure!(
        context_mode
            || (e.get("context_paced").is_none()
                && e.get("context_split").is_none()
                && e.get("context_drain").is_none()),
        "undeclared pacing"
    );
    ensure!(!context_mode || fence, "context policy outside fence");
    let mut retry = context::Trace::default();
    row["context_mode"] = json!(context_mode);
    let clock = e
        .get("clock_sampled")
        .map(|v| v.as_bool().context("invalid clock mode"))
        .transpose()?
        .unwrap_or(false);
    ensure!(
        !clock || (!stream && !dirty && seed.is_none()),
        "mixed clock profile"
    );
    row["clock_sampled"] = json!(clock);
    let scan = e["readback"].get("receiver_scan");
    let repair = e["readback"].get("repair");
    let replacement = e.get("replacement");
    let replacing = replacement.is_some();
    let reserved = replacement.is_some_and(|r| r["reserved"] == true);
    let parallel_spare = scan.is_some_and(|s| s["mode"] == "compare-parallel");
    let planned =
        scan.is_some_and(|s| s["mode"] == "planned-parallel" || (live && s["mode"] == "protected"));
    ensure!(
        !planned || (!replacing && (repair.is_none() || live)),
        "planned scan with replacement"
    );
    ensure!(
        !parallel_spare || reserved,
        "parallel scan requires a reserved receiver"
    );
    let storage_first = replacement.is_some_and(|r| r.get("storage_first").is_some());
    let concurrent = replacement.is_some_and(|r| r.get("concurrent_rescue").is_some());
    ensure!(
        !concurrent || (storage_first && e["replacement"]["concurrent_rescue"] == true),
        "invalid concurrent rescue profile"
    );
    let mode_name = if storage_first {
        ensure!(
            parallel_spare && e["replacement"]["storage_first"] == true,
            "storage loss requires reserved parallel recovery"
        );
        if concurrent {
            "replace-storage-overlap"
        } else {
            "replace-storage"
        }
    } else if parallel_spare {
        "replace-parallel"
    } else if reserved {
        "replace-ready"
    } else {
        "replace"
    };
    let protected = replacing || repair.is_some() || scan.is_some_and(|s| s["mode"] == "protected");
    if let Some(r) = replacement {
        let mut ids = std::collections::HashSet::new();
        ensure!(
            repair.is_none()
                && (parallel_spare || scan.is_some_and(|s| s["mode"] == "compare"))
                && r["cut"] == cut
                && (if reserved {
                    r.get("boot_us").is_none() && r["handoff_us"].as_u64().is_some_and(|n| n > 0)
                } else {
                    r.get("reserved").is_none()
                        && r.get("handoff_us").is_none()
                        && r["boot_us"].as_u64().is_some_and(|n| n > 0)
                })
                && ["old_pid", "old_provider", "pid", "provider"]
                    .iter()
                    .all(|k| r[*k]
                        .as_u64()
                        .is_some_and(|n| (2..=i32::MAX as u64).contains(&n) && ids.insert(n))),
            "invalid receiver replacement"
        );
        row["replacement"] = r.clone();
    }
    if let Some(r) = repair {
        ensure!(
            scan.is_some_and(|s| if live {
                s["mode"] == "planned-parallel"
            } else {
                s["mode"] == "compare"
            }) && matches!(r["mode"].as_str(), Some("protected" | "repair"))
                && r["cut"] == cut
                && r["sha256"] == hash
                && r["bytes"] == 512 << 20
                && r["pid"].as_u64().is_some_and(|p| p > 1)
                && r["repair_us"].as_u64().is_some_and(|us| us > 0),
            "invalid receiver repair"
        );
        row["repair"] = r.clone();
    }
    if let Some(v) = scan {
        ensure!(
            clock
                && stop_read
                && context_mode
                && fence
                && v["phase"] == "receiver-scan"
                && v["frames"] == 256
                && v["sha256"] == hash
                && v["expected"] == hash
                && e["readback"]["ram_sha256"] == hash
                && v["scan_us"].as_u64().is_some_and(|n| n > 0)
                && match v["mode"].as_str() {
                    Some("file" | "protected") if !live => v.get("qmp_us") == Some(&Value::Null),
                    Some("compare-parallel" | "planned-parallel" | "protected") => {
                        let times = paired_times(v, true, "qmp_us", "scan_us")?;
                        let overlap = times["overlap_min_us"].as_u64().unwrap_or_default();
                        row[if planned {
                            "planned_scan"
                        } else {
                            "spare_scan"
                        }] = times;
                        overlap > 0
                    }
                    Some("compare") => v["qmp_us"].as_u64().is_some_and(|n| n > 0),
                    _ => false,
                },
            "invalid receiver scan receipt"
        );
        row["receiver_scan"] = v.clone();
    }
    ensure!(
        (e["context_split"] != true && e["context_drain"] != true) || (clock && stop_read),
        "split retries outside direct clock transfer"
    );
    let counters = e.get("guest_job").is_some();
    let mode = job::mode(e)?;
    ensure!(
        mode.is_none() || (clock && context_mode && stop_read && e["context_paced"] == false),
        "invalid direct job profile"
    );
    row["job_profile"] = json!(mode);
    if mode == Some("background-plain") {
        row["guest_job"] = job::timing(e)?;
    }
    row["fp_nice"] = e["fp_nice"].clone();
    row["stock_stream"] = json!(stream);
    let mut cpu = None;
    let mut reader = None;
    if stream {
        ensure!(
            !dirty
                && seed.is_none()
                && e["export"]["fp_sha256"]
                    .as_str()
                    .is_some_and(|s| s.len() == 64)
                && e["readback"]["fp_sha256"] == e["export"]["fp_sha256"],
            "invalid stock FP readback"
        );
    }
    let mut expected = vec![
        "stock-network",
        "fp-stock",
        "stream-open",
        "fp-armed",
        "clock-start",
        "ram-pass",
        "ram-pass",
        "ram-online-progress",
        "context-backoff",
        "storage-revoked",
        "qemu-write-denied",
        "stop-read",
        "reseed-required",
        "ram-pass",
        "rescue-ready",
        "source-exit-confirmed",
        "witness-verified",
        "reseed-reference",
        "source-reaped",
        "storage-ack",
        "staged",
        "fence-read",
        "standby-checks",
        "standby-populated",
        "seed-stage",
        "direct-ram-verified",
        "receiver-mismatch",
        "fp-fence-verified",
        "receiver-scan",
        "fp-fence-verified",
        "receiver-repaired",
        "verified-before-activation",
        "qemu-write-denied",
        "commit",
        "committed-disk-verified",
        "destination-writer",
        "dispatched",
        "application-receipt",
        "fp-stock",
        "stream-close",
        "clock-finish",
        "fp-result",
        "guest-job",
        "destination-revoked",
        "qemu-write-denied",
    ];
    if replacing {
        let i = expected
            .iter()
            .position(|s| *s == "receiver-mismatch")
            .unwrap();
        expected.splice(
            i..i + 2,
            [
                "fp-verified",
                "qemu-write-denied",
                "receiver-lost",
                "fp-fence-verified",
                "standby-paused",
                "receiver-replaced",
                "standby-populated",
                "fp-verified",
            ],
        );
        if parallel_spare {
            expected.insert(i + 7, "fp-stage");
        }
        if storage_first {
            expected.insert(i + 2, "receiver-storage-lost");
        }
    }
    let selected = |phase: &str| {
        if phase == "standby-checks" {
            return e.get("standby_checks").is_some();
        }
        if phase == "standby-paused" && reserved {
            return false;
        }
        if replacing && phase == "fp-fence-verified" {
            return true;
        }
        if phase == "rescue-ready" {
            return protected;
        }
        if matches!(
            phase,
            "receiver-mismatch" | "fp-fence-verified" | "receiver-repaired"
        ) {
            return repair.is_some();
        }
        if phase == "receiver-scan" {
            return scan.is_some();
        }
        if phase == "guest-job" {
            return counters;
        }
        if matches!(phase, "source-exit-confirmed" | "witness-verified") {
            return used;
        }
        if matches!(phase, "reseed-required" | "reseed-reference") {
            return rebuilt;
        }
        if phase == "stop-read" {
            return stop_read;
        }
        if phase == "context-backoff" {
            return context_mode;
        }
        if matches!(phase, "source-reaped" | "fence-read") {
            return fence;
        }
        if fence && matches!(phase, "standby-populated" | "direct-ram-verified") {
            return true;
        }
        if matches!(phase, "clock-start" | "clock-finish") {
            return clock;
        }
        if matches!(
            phase,
            "stock-network" | "fp-stock" | "stream-open" | "stream-close"
        ) {
            return stream;
        }
        if matches!(phase, "fp-armed" | "fp-result") {
            return !stream;
        }
        seed.is_some()
            || !matches!(
                phase,
                "standby-populated" | "seed-stage" | "direct-ram-verified"
            )
    };
    let mut sequence = expected.iter().copied().filter(|p| selected(p));
    let mut profile = None;
    let mut repeated = false;
    let mut denials = [
        "source-revoked",
        "target-lost",
        "target-early",
        "target-revoked",
    ]
    .into_iter()
    .filter(|stage| replacing || *stage != "target-lost");
    let mut old_reaped = false;
    let mut timeline = loss::Timeline::default();
    let mut network = None;
    let mut providers = ownership::Providers::default();
    let mut rounds = 0;
    let mut txns = transactions::Window::new(reserved);
    let mut slot = transactions::Reservation::default();
    let mut busy = BusyTrace {
        contextual: context_mode,
        ..Default::default()
    };
    let mut source = None;
    let mut ownership = ownership::Ownership::default();
    let mut planned_denied = false;
    let mut readback_us = None;
    for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
        let entry: Value = serde_json::from_str(&line?)?;
        let v = &entry["event"];
        if live {
            entries.push(entry.clone());
        } else {
            ensure!(
                !matches!(
                    v["phase"].as_str(),
                    Some(
                        "live-prepare"
                            | "live-start"
                            | "timer-start"
                            | "timer-progress"
                            | "timer-reaped"
                    )
                ),
                "undeclared live events"
            );
        }
        if reserved {
            slot.observe(v, e)?;
        }
        if clock {
            ownership.observe(v, e)?;
        }
        if let Some(record) = v.get("compiled_schedule") {
            ensure!(
                v["receiver_image"].is_string()
                    && v["execute"] == true
                    && row.get("compiled_schedule").is_none(),
                "invalid compiled receiver schedule"
            );
            row["compiled_schedule"] = record.clone();
            ensure!(
                v.get("resume_log") == e.get("resume_log").and_then(|s| s.get("mode")),
                "resume log build mismatch"
            );
            if let Some(flag) = v.get("standby_read") {
                ensure!(
                    flag == true && live && v["resume_log"].is_string(),
                    "invalid standby read build"
                );
                row["standby_read"] = json!(true);
            }
        }
        if context_mode {
            txns.observe(&entry, &e["instance"])?;
        }
        if v["phase"] == "destination-pair" {
            ensure!(
                live && !planned_denied
                    && row.get("destination_pair").is_none()
                    && v["disk"] == e["disk_sha256"]
                    && e.get("destination_pair") == v.get("times")
                    && entries.iter().rev().nth(1).is_some_and(|entry| {
                        let probe = &entry["event"];
                        probe["phase"] == "destination-readback"
                            && probe["point"] == "early"
                            && probe["disk"] == v["disk"]
                            && probe["probe_write_denied"] == true
                    }),
                "invalid paired destination readback"
            );
            row["destination_pair"] = paired_times(&v["times"], true, "nbd_us", "attached_us")?;
        }
        if planned {
            if v["phase"] == "qemu-write-denied" && v["stage"] == "target-early" {
                planned_denied = true;
            }
            if v.get("commit_revision").is_some() || v.get("commit_snapshot").is_some() {
                ensure!(
                    planned_denied
                        && readback_us.is_none()
                        && v.get("phase").is_none()
                        && v.get("transaction").is_none(),
                    "misplaced planned readback"
                );
                row["atomic_readback"] = json!(txns.check_readback(&entry, repair.is_some())?);
                readback_us = entry["us"].as_u64();
            }
            if v["phase"] == "commit" {
                ensure!(
                    readback_us
                        .zip(entry["us"].as_u64())
                        .is_some_and(|(r, c)| r <= c),
                    "missing or late planned readback"
                );
            }
        }
        ensure!(
            !stream || v["launch"] != "fp-build",
            "unexpected probe build"
        );
        if v.get("source_period").is_some()
            || v.get("source_services").is_some()
            || v.get("source_schedule").is_some()
        {
            let period = v["source_period"]
                .as_str()
                .context("missing source period")?;
            let expected = match period {
                "default" => json!([]),
                "block" => json!(["blk_virt", "block_pd", "virtio_blk"]),
                "live-50" | "live-100" | "live-250" | "live-100-refill" | "live-100-share45"
                | "live-100-split35" | "live-100-vcpu50" => {
                    ensure!(
                        live && e["context_drain"] == true && fence::reserved(dir)?,
                        "wrong live source profile"
                    );
                    let serial = fs::read_to_string(dir.join("source.serial"))?;
                    json!(handoff::source_services(&serial, period)?)
                }
                _ => bail!("unknown source period"),
            };
            ensure!(
                source.is_none() && v["source_services"] == expected,
                "invalid source bindings"
            );
            if matches!(
                period,
                "live-100-refill" | "live-100-share45" | "live-100-split35" | "live-100-vcpu50"
            ) {
                ensure!(
                    v["source_schedule"] == handoff::source_records(dir, period)?,
                    "wrong compiled source schedule"
                );
                row["source_schedule"] = v["source_schedule"].clone();
            } else {
                ensure!(
                    v.get("source_schedule").is_none(),
                    "unexpected source schedule"
                );
            }
            source = Some(period.to_owned());
        }
        if let Some(period) = v.get("receiver_period") {
            let net20 = matches!(
                period.as_str(),
                Some(
                    "seven-net20"
                        | "seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36"
                )
            );
            // Require both guest and monitor markers for the split reservation.
            // Check other profiles too when the original serial log is available.
            let serial = dir.join("target.serial");
            if live
                && (period == "seven-guest40"
                    || period == "seven-io10"
                    || period == "seven-ring"
                    || period == "seven-path"
                    || net20
                    || serial.try_exists()?)
            {
                let output = fs::read_to_string(serial).context("missing receiver serial")?;
                let actual = handoff::check_period(
                    &output,
                    period.as_str().context("invalid receiver period")?,
                )?;
                ensure!(
                    actual.get("standby_read") == row.get("standby_read"),
                    "standby read differs from build"
                );
                ensure!(
                    actual == *v,
                    "receiver serial disagrees with scheduling receipt"
                );
                if period == "seven-ring" || period == "seven-path" || net20 {
                    check_ring_output(&output)?;
                }
                if period == "seven-path" || net20 {
                    let path = receiver_path(&output, &e["receiver_rx"])?;
                    ensure!(e["receiver_path"] == path, "receiver path changed");
                    row["receiver_path"] = path;
                    if let Some(record) = e.get("resume_log") {
                        let measured = resume_log(
                            &output,
                            &e["receiver_rx"],
                            record["mode"].as_str().context("missing resume mode")?,
                        )?;
                        ensure!(measured == *record, "changed resume log");
                        row["resume_log"] = measured;
                    }
                } else {
                    ensure!(
                        e.get("receiver_path").is_none() && !output.contains("rx-clock="),
                        "unexpected receiver path evidence"
                    );
                }
            }
            ensure!(
                if live {
                    let fast = period == "seven-refill-10ms";
                    (period == "seven-refill"
                        || period == "seven-guest40"
                        || period == "seven-io10"
                        || period == "seven-ring"
                        || period == "seven-path"
                        || net20
                        || fast)
                        && v["short_vcpu"] == fast
                        && v["short_monitor_only"] == !fast
                        && v["short_services"]
                            == json!([
                                "blk_virt",
                                "block_pd",
                                "net_pd",
                                "net_virt",
                                "serial_pd",
                                "serial_virt",
                                "virtio_blk"
                            ])
                        && v["guest_extra_refills"] == 56
                        && v["extra_sc_bytes"] == 8064
                } else {
                    period == "seven"
                },
                "wrong period profile"
            );
            if let Some(first) = &profile {
                ensure!(
                    replacing && old_reaped && !repeated && first == v,
                    "changed replacement services"
                );
                repeated = true;
            } else {
                ensure!(!old_reaped, "missing original receiver profile");
                profile = Some(v.clone());
            }
        }
        if let Some(r) = replacement {
            providers.observe(v, r, &e["disk_sha256"])?;
            if v.get("storage_provider_reaped") == Some(&r["old_provider"]) {
                ensure!(!old_reaped, "duplicate provider exit");
                old_reaped = true;
            }
            if v["phase"] == "standby-paused" && !old_reaped {
                continue;
            }
        }
        let Some(phase) = v["phase"].as_str() else {
            continue;
        };
        busy.observe(phase, v)?;
        if storage_first {
            timeline.observe(phase, &entry)?;
            if phase == "relay" {
                ensure!(network.is_none(), "duplicate recovery relay");
                network = Some(loss::relay(e, v)?);
            }
        }
        if matches!(
            phase,
            "rescue-ready"
                | "receiver-storage-lost"
                | "receiver-lost"
                | "receiver-replaced"
                | "replacement-refused"
                | "receiver-mismatch"
                | "fp-fence-verified"
                | "receiver-repaired"
                | "receiver-scan-rejected"
                | "rescue-invalid"
        ) {
            ensure!(
                expected.contains(&phase) && selected(phase),
                "unexpected repair phase"
            );
        }
        ensure!(
            phase != "receiver-scan" || scan == Some(v),
            "unmatched receiver scan"
        );
        ensure!(
            used || !matches!(
                phase,
                "source-exit-confirmed" | "witness-verified" | "reseed-source-lost"
            ),
            "undeclared source loss"
        );
        ensure!(
            rebuilt
                || !matches!(
                    phase,
                    "reseed-required" | "reseed-reference" | "stop-seed-damaged"
                ),
            "undeclared RAM rebuild"
        );
        ensure!(
            phase != "stop-read" || stop_read,
            "undeclared stop readback"
        );
        if context_mode {
            retry.observe(phase, v)?;
        } else {
            ensure!(phase != "context-backoff", "undeclared context policy");
        }
        if matches!(
            phase,
            "stock-network"
                | "fp-stock"
                | "stream-open"
                | "stream-close"
                | "fp-armed"
                | "clock-start"
                | "clock-finish"
                | "fp-result"
                | "guest-job"
        ) {
            ensure!(selected(phase), "mixed guest workloads");
        }
        ensure!(
            dirty
                || (live && phase == "guest-page-pressure")
                || !matches!(phase, "guest-page-pressure" | "ram-convergence"),
            "use the RAM pressure checker for convergence trials"
        );
        ensure!(
            !matches!(phase, "spare-damaged" | "planned-damaged")
                && (phase != "fp-stage" || parallel_spare),
            "undeclared spare stage"
        );
        ensure!(
            (phase != "seed-stage" || seed.is_some()) && (phase != "fence-read" || fence),
            "undeclared seed stage"
        );
        ensure!(
            phase != "standby-checks" || (live && fence && selected(phase)),
            "undeclared standby checks"
        );
        if !expected.contains(&phase) || !selected(phase) {
            ensure!(
                phase != "ram-delta-reference",
                "comparison run in timing series"
            );
            continue;
        }
        ensure!(
            sequence.next() == Some(phase),
            "unexpected transfer event {phase}"
        );
        let ok = match phase {
            "fp-stage" => {
                let times = seed_times(v, true)?;
                let overlap = times["overlap_min_us"].as_u64().unwrap_or_default();
                row["spare_stage"] = times;
                overlap > 0
                    && v["pid"] == e["replacement"]["pid"]
                    && v["parallel"] == true
                    && v["recovery_readback"] == false
                    && v["ready_us"].as_u64().is_some_and(|t| t > 0)
            }
            "receiver-storage-lost" => {
                let r = replacement.context("missing storage replacement")?;
                old_reaped
                    && v["pid"] == r["old_pid"]
                    && v["provider"] == r["old_provider"]
                    && v["disk"] == e["disk_sha256"]
                    && v["cut"] == cut
                    && v["paused"] == true
                    && v["read_errno"] == "EIO"
                    && v["offset"] == 1048576
                    && v["bytes"] == 4096
            }
            "receiver-lost" => {
                txns.begin_fence()?;
                let r = replacement.context("missing replacement")?;
                old_reaped
                    && v["pid"] == r["old_pid"]
                    && v["provider"] == r["old_provider"]
                    && v["mode"] == mode_name
                    && v["cut"] == cut
                    && v["reaped"] == true
            }
            "receiver-replaced" => (repeated != reserved) && replacement == Some(v),
            "standby-paused" => {
                v["switch_connected"] == false && v["driver_wake_before_link"] == true
            }
            "fp-verified" => v["accepted"] == true,
            "rescue-ready" => {
                if concurrent || (live && protected) {
                    let times = paired_times(v, true, "capture_us", "sweep_us")?;
                    ensure!(
                        times["overlap_min_us"].as_u64().unwrap_or_default() > 0
                            && times["sweep_us"].as_u64()
                                >= Some(
                                    row["frozen_sweep_us"]
                                        .as_u64()
                                        .context("missing frozen sweep")?
                                ),
                        "invalid rescue overlap"
                    );
                    row["rescue_times"] = times;
                } else {
                    ensure!(
                        v.get("sweep_us").is_none() && v.get("total_us").is_none(),
                        "undeclared concurrent rescue"
                    );
                }
                row["rescue_us"] = v["capture_us"].clone();
                (if replacing {
                    v["mode"] == mode_name
                } else {
                    v["mode"] == repair.or(scan).unwrap()["mode"]
                }) && v["sha256"] == hash
                    && v["bytes"] == 512 << 20
                    && v["capture_us"].as_u64().is_some_and(|n| n > 0)
            }
            "receiver-mismatch" => {
                txns.begin_fence()?;
                v["expected"] == hash
                    && v["mode"] == repair.unwrap()["mode"]
                    && v["frames"] == 256
                    && v["sha256"] != hash
                    && v["sha256"]
                        .as_str()
                        .is_some_and(|h| h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit()))
            }
            "fp-fence-verified" => {
                txns.end_fence()?;
                v["cut"] == cut && v["spare_reserved"] == reserved
            }
            "receiver-repaired" => repair == Some(v),
            "stock-network" => v["probe_forward"] == false,
            "fp-stock" => {
                let identity = stock_identity(v)?;
                let ticks = v["user_ticks"].as_u64().context("missing stock progress")?;
                if let Some((first, prior)) = cpu {
                    row["stock_ticks"] = json!([prior, ticks]);
                    v["sample"] == "finish" && identity == first && ticks > prior
                } else {
                    cpu = Some((identity, ticks));
                    v["sample"] == "start" && ticks > 0
                }
            }
            "stream-open" => {
                let identity = stock_identity(v)?;
                reader = Some(identity);
                v["instance"] == e["instance"]
                    && v["prefix_bytes"] == 524304
                    && cpu.is_some_and(|((pid, _), _)| pid != identity.0)
            }
            "stream-close" => {
                let digest = stock_digest(e["instance"].as_str().context("missing instance")?)?;
                reader == Some(stock_identity(v)?)
                    && v["site"] == "destination"
                    && v["instance"] == e["instance"]
                    && v["sha256"] == digest
            }
            "stop-read" => {
                let times = stage_times(v, true, "stop_us")?;
                ensure!(
                    times["overlap_min_us"].as_u64().unwrap_or(0) > 0,
                    "no source stop overlap"
                );
                row["stop_times"] = times;
                if recovery.is_some() || v.get("observed").is_some() {
                    let actual = v["observed"]
                        .as_str()
                        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                        .context("invalid stop readback hash")?;
                    ensure!(
                        (v["sha256"] != actual) == rebuilt,
                        "rebuild decision contradicts previous readback"
                    );
                    observed_digest = Some(actual.to_owned());
                }
                v["sha256"]
                    == prior_digest
                        .as_deref()
                        .context("missing prior pass digest")?
            }
            "reseed-required" => {
                v["expected"] == prior_digest.as_deref().context("missing previous digest")?
                    && v["observed"]
                        == observed_digest
                            .as_deref()
                            .context("missing observed digest")?
            }
            "source-exit-confirmed" => {
                original = v["original"].clone();
                v["signal"] == 9 && v["pid"].as_u64() == source_pid
            }
            "witness-verified" => {
                ensure!(
                    v.get("sealed")
                        .map_or(!seal_required, |s| *s == seal_required),
                    "inconsistent RAM seal evidence"
                );
                let count = check_witness(
                    v,
                    &original,
                    source_pid.context("missing source pid")?,
                    hash,
                )?;
                row["original_spans"] = json!(count);
                true
            }
            "reseed-reference" => v["qmp_sha256"] == hash && v["bytes"] == 536870912,
            "source-reaped" => v["board_stream"] == false,
            "fence-read" => {
                let times = stage_times(v, true, "stage_us")?;
                ensure!(
                    times["overlap_min_us"].as_u64().unwrap_or(0) > 0,
                    "no observed quorum overlap"
                );
                row["fence_times"] = times;
                v["sha256"] == hash && v["cut"] == cut
            }
            "standby-checks" => {
                let times = &v["times"];
                let parallel = times["parallel"]
                    .as_bool()
                    .context("missing standby check mode")?;
                let mut images = entries
                    .iter()
                    .filter_map(|r| r["event"].get("receiver_image"));
                ensure!(
                    images
                        .next()
                        .is_some_and(|pin| pin.is_string() && *pin == v["image_pin"])
                        && images.next().is_none()
                        && *times == e["standby_checks"],
                    "standby check receipt mismatch"
                );
                row["standby_checks"] = paired_times(times, parallel, "disk_us", "image_us")?;
                row["standby_checks"]["parallel"] = json!(parallel);
                true
            }
            "standby-populated" => v["disk_sha256"] == e["disk_sha256"],
            "seed-stage" => {
                row["seed_stage"] = seed_times(v, seed.context("missing seed mode")?)?;
                v["parallel"] == e["parallel_seed"]
                    && v["sha256"] == hash
                    && v["disk_sha256"] == e["disk_sha256"]
            }
            "direct-ram-verified" => v["sha256"] == hash && v["ram_file"] == false,
            "ram-pass" => {
                rounds += 1;
                sweep_metrics(&mut row, v, rounds)?;
                if stop_read && rounds == 2 {
                    prior_digest = Some(
                        v["sha256"]
                            .as_str()
                            .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                            .context("invalid prior digest")?
                            .to_owned(),
                    );
                }
                if rounds == 3 && recovery.is_some() {
                    let pages = v["pages_written"]
                        .as_u64()
                        .filter(|n| (1..=131072).contains(n))
                        .context("invalid final page count")?;
                    ensure!(
                        (pages == 131072) == rebuilt && v["bytes_written"] == pages * 4096,
                        "incorrect final copy coverage"
                    );
                }
                v["round"] == rounds
                    && v["frozen"] == (rounds == 3)
                    && v["direct"] == true
                    && v["source_bytes"] == 536870912
                    && v["spans"] == 256
                    && (rounds != 1 || v["pages_written"] == 131072)
                    && (rounds != 3 || v["sha256"] == hash)
            }
            "ram-online-progress" => {
                v["after"].as_u64().context("no progress count")?
                    > v["before"].as_u64().context("no initial count")?
            }
            "storage-revoked" => {
                source_pid = v["source_pid"].as_u64().filter(|p| *p > 1);
                v["disk"].is_string() && v["disk"] == e["disk_sha256"]
            }
            "committed-disk-verified" => {
                v["disk_sha256"] == e["disk_sha256"]
                    && repair.or(replacement).is_none_or(|r| r["pid"] == v["pid"])
            }
            "qemu-write-denied" => v["stage"].as_str() == denials.next(),
            "receiver-scan" => {
                if repair.is_some() || replacing {
                    txns.begin_fence()?;
                }
                true
            }
            "verified-before-activation" => v["parallel_verify"] == true,
            "storage-ack" | "staged" | "commit" | "destination-writer" => v["cut"] == cut,
            "dispatched" => v["elapsed_ms"] == row["dispatch_ms"],
            "application-receipt" => {
                v["elapsed_ms"]
                    == row["application_us"].as_u64().context("missing callback")? / 1000
            }
            "clock-start" => {
                row["clock_start"] = v["stats"].clone();
                true
            }
            "clock-finish" => {
                guest_clock::validate(&row["clock_start"], &v["stats"])?;
                row["clock_finish"] = v["stats"].clone();
                true
            }
            "fp-armed" => v["nice"] == e["fp_nice"] && job::matches_mode(v, mode),
            "fp-result" => {
                v["nice"] == e["fp_nice"]
                    && job::matches_mode(v, mode)
                    && v["matched"] == true
                    && v["expected"].is_string()
                    && v["expected"] == v["observed"]
            }
            "guest-job" => {
                row["guest_job"] = job::verify(e, &v["counters"])?;
                true
            }
            "destination-revoked" => {
                v["total"].is_u64() && v["total"] == e["records"]["acknowledged"]
            }
            _ => true,
        };
        ensure!(ok, "invalid transfer event {phase}");
    }
    if storage_first {
        row["recovery_timing"] = timeline.report()?;
        row["recovery_network"] = network.context("missing recovery relay")?;
    }
    ensure!(!reserved || slot.finished(), "missing spare release");
    ensure!(
        profile.is_some() && sequence.next().is_none() && (!replacing || providers.finished()),
        "incomplete transfer events"
    );
    if clock {
        row["ownership_replayed"] = json!(ownership.finish(e)?);
    }
    if busy.live_hold {
        stages::stops(&entries, &e["final_stop"])?;
        ensure!(
            live && matches!(
                source.as_deref(),
                Some(
                    "live-100"
                        | "live-250"
                        | "live-50"
                        | "live-100-refill"
                        | "live-100-share45"
                        | "live-100-split35"
                        | "live-100-vcpu50"
                )
            ),
            "invalid held source profile"
        );
        let pid = busy.verified.context("missing held source")?;
        let log = fs::read_to_string(dir.join("provider-fp.log"))?;
        verify_held_sync(
            &log,
            pid,
            busy.frozen_writes.context("missing frozen write count")?,
        )?;
        row["live_hold"] = json!(true);
        let path = dir.join("provider-destination.log");
        let proof = e.get("destination_log");
        if proof.is_some() || path.try_exists()? {
            let revoked = entries
                .iter()
                .map(|entry| &entry["event"])
                .find(|v| v["phase"] == "destination-revoked")
                .context("missing destination revocation")?;
            ensure!(
                revoked["first"] == e["records"]["source"],
                "wrong resumed journal position"
            );
            let log =
                fs::read_to_string(path).context("missing destination provider transcript")?;
            verify_destination_log(&log, revoked, proof)?;
            if let Some(pin) = proof {
                row["destination_log"] = pin.clone();
            }
        }
    } else {
        ensure!(
            e.get("destination_log").is_none(),
            "unexpected destination proof"
        );
    }
    busy.finish(&mut row, e)?;
    if e.get("context_step_ms").is_some() {
        ensure!(
            context_mode
                && live
                && row["live_hold"] == true
                && source.as_deref() == Some("live-100"),
            "context step requires a held live-100 transfer"
        );
    }
    if e.get("first_busy_wait_ms").is_some() {
        ensure!(
            context_mode
                && live
                && source.as_deref() == Some("default")
                && profile
                    .as_ref()
                    .is_some_and(|p| p["receiver_period"] == "seven-net20"),
            "deferred drain requires a default-source seven-net20 transfer"
        );
    }
    if context_mode {
        row["context_retry"] = retry.finish(e)?;
        row["transactions"] = txns.finish()?;
    }
    if source.is_some() || !e["final_stop"].is_null() {
        row["final_stop"] = check_stop(
            &e["final_stop"],
            row["dispatch_ms"].as_u64().context("missing dispatch")?,
        )?;
    }
    let pressure = !e["native_ipc"].is_null();
    if pressure {
        check_pressure(&e["native_ipc"])?;
    }
    if live {
        ensure!(
            !dirty
                && pressure
                && clock
                && planned
                && context_mode
                && stop_read
                && e["fp_nice"] == 10,
            "wrong live profile"
        );
        row["receiver_period"] =
            profile.context("missing receiver period")?["receiver_period"].clone();
        check_placement(&entries, e)?;
        if let Some(mode) = e.get("vcpu_pair") {
            row["vcpu_pair"] = mode.clone();
        }
        row["live"] = live_report(dir, &entries, e, &row)?;
        if let Some(stats) = probes::reject_poll(&entries, e)? {
            row["reject_poll"] = stats;
        }
        if let Some(sample) = e.get("volume_rejection") {
            row["volume_rejection"] = sample.clone();
            row["volume_accepted_ticks"] = e["volume_accepted_ticks"].clone();
        }
        if let Some(mode) = e.get("source_tcg") {
            row["source_tcg"] = mode.clone();
        }
    }
    row["pressure"] = json!(pressure);
    ensure!(
        row.get("destination_pair").is_some() == e.get("destination_pair").is_some(),
        "missing paired destination readback"
    );
    let schedule = row.get("compiled_schedule").is_some();
    if schedule {
        ensure!(
            row["compiled_schedule"]
                == handoff::receiver_records(
                    dir,
                    row["receiver_period"]
                        .as_str()
                        .context("missing schedule profile")?
                )?,
            "invalid compiled receiver schedule"
        );
    }
    ensure!(
        schedule
            || !matches!(
                row["receiver_period"].as_str(),
                Some(
                    "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36"
                )
            ),
        "missing receiver compiled guest schedule"
    );
    ensure!(
        !schedule
            || matches!(
                row["receiver_period"].as_str(),
                Some(
                    "seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36"
                )
            ),
        "wrong profile for compiled receiver schedule"
    );
    for name in [
        "rt_main.o",
        "vm_manager.o",
        "root_task.elf",
        "vm_manager.elf",
    ] {
        ensure!(
            dir.join(format!("{name}.schedule")).try_exists()? == schedule,
            "orphaned compiled receiver schedule"
        );
        ensure!(
            dir.join(format!("source-{name}.schedule")).try_exists()?
                == matches!(
                    source.as_deref(),
                    Some(
                        "live-100-refill"
                            | "live-100-share45"
                            | "live-100-split35"
                            | "live-100-vcpu50"
                    )
                ),
            "orphaned compiled source schedule"
        );
    }
    let source_log = dir.join("source.serial");
    if live && source_log.try_exists()? && matches!(source.as_deref(), None | Some("default")) {
        handoff::source_services(&fs::read_to_string(source_log)?, "default")?;
    }
    if matches!(
        source.as_deref(),
        Some(
            "live-50"
                | "live-100"
                | "live-250"
                | "live-100-refill"
                | "live-100-share45"
                | "live-100-split35"
                | "live-100-vcpu50"
        )
    ) {
        ensure!(
            matches!(
                row["receiver_period"].as_str(),
                Some(
                    "seven-net20"
                        | "seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36"
                )
            ),
            "incompatible target period"
        );
    }
    if source.as_deref() == Some("block") {
        ensure!(
            pressure && row["busy_retry"]["io"] == false,
            "missing IPC pressure or normal busy retries"
        );
    }
    row["source_period"] = json!(source.as_deref().unwrap_or("unrecorded"));
    row["instance"] = e["instance"].clone();
    row["cut"] = json!(cut);
    Ok((row, entries))
}

pub fn check_fp_series(runs: &[PathBuf], fenced: bool) -> Result<()> {
    let rows = replay_series(runs, fenced, None)?;
    verdict(&rows, fenced)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    Tcg,
    Block50,
}

pub fn compare_live(pairs: &[PathBuf], mode: Comparison) -> Result<()> {
    ensure!(pairs.len() == 12, "need two sets of three fenced transfers");
    let rows = replay_series(pairs, true, Some(mode))?;
    let (control, candidate) = rows.split_at(3);
    let report = tcg::comparison(control, candidate, mode)?;
    println!("{report}");
    // Evaluate both independent retry and deadline gates, even on a miss.
    let baseline = verdict(control, true);
    let changed = verdict(candidate, true);
    baseline.and(changed)
}

fn replay_series(
    runs: &[PathBuf],
    fenced: bool,
    compare: Option<Comparison>,
) -> Result<Vec<Value>> {
    let stride = if fenced { 2 } else { 1 };
    ensure!(
        runs.len() >= 3 * stride && runs.len() % stride == 0,
        "need three or more complete runs"
    );
    let mut resources = BTreeSet::new();
    let inputs = if fenced {
        fence::same_profile(runs)?
    } else {
        None
    };
    let mut orders = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut cuts = BTreeSet::new();
    let mut rows: Vec<Value> = Vec::new();
    let mut machines = [None, None];
    for pair in runs.chunks_exact(stride) {
        let dir = &pair[stride - 1];
        let (mut row, entries) =
            trial_and_events(dir, false).with_context(|| dir.display().to_string())?;
        let reserved = fence::reserved(dir)?;
        ensure!(
            rows.first()
                .is_none_or(|r| r["reserved_events"] == reserved),
            "mixed event file modes"
        );
        if fenced {
            let (id, order) =
                fence::check(&pair[0], dir, &row).with_context(|| pair[0].display().to_string())?;
            ensure!(resources.insert(id.clone()), "reused resource instance");
            orders.insert(order.clone());
            row["resources"] = json!({"instance":id,"first":order,"reserved":reserved});
            row["callback_budget_us"] = fence::callback_budget(&row)?;
            tcg::check_launches(&entries)?;
            if compare.is_some() {
                ensure!(
                    inputs.is_some()
                        && row["live_hold"] == true
                        && row["receiver_cpu"]["allowed_at_start"].is_string()
                        && row["compiled_schedule"].is_object(),
                    "comparison needs bound held-write inputs"
                );
            }
            if let Some(hash) = &inputs {
                row["resources"]["inputs_sha256"] = json!(hash);
                // Older guest36 archives predate schedule recording.
                // Bound resource manifests were added after the records.
                ensure!(
                    row["receiver_period"] != "seven-net20-guest36"
                        || row["compiled_schedule"].is_object(),
                    "missing bound guest36 compiled schedule"
                );
                if row["live_hold"] == true {
                    let current = tcg::machine(&entries, &row)?;
                    // A block-period change recompiles the receiver only.
                    // Require one fixed image per trio, then check the
                    // remaining machine fields across both groups.
                    let group =
                        usize::from(compare == Some(Comparison::Block50) && rows.len() >= 3);
                    ensure!(
                        machines[group].get_or_insert_with(|| current.clone()) == &current,
                        "mixed execution images or QEMU builds"
                    );
                    if compare.is_some() {
                        row["machine"] = current;
                    }
                    row["dispatch_stages_us"] =
                        stages::dispatch(&entries, &row["callback_budget_us"])?;
                }
            }
        }
        // The remote service saves fp_trial's exact output. Only enrich
        // the series row after the independent copy has been compared.
        row["reserved_events"] = json!(reserved);
        ensure!(
            std::env::var_os("AOS_REQUIRE_LIVE").is_none() || row["live"].is_object(),
            "expected live migration"
        );
        ensure!(
            rows.first()
                .is_none_or(|r| r["live"].is_object() == row["live"].is_object()),
            "mixed live profiles"
        );
        let id = row["instance"].as_str().context("missing instance")?;
        ensure!(
            !id.is_empty()
                && ids.insert(id.to_owned())
                && cuts.insert(row["cut"].as_str().context("missing cut")?.to_owned()),
            "duplicate workload or cut"
        );
        if let Some(first) = rows.first() {
            ensure!(
                first["standby_checks"]["parallel"] == row["standby_checks"]["parallel"],
                "mixed standby check modes"
            );
            ensure!(
                first.get("destination_pair").is_some() == row.get("destination_pair").is_some(),
                "mixed destination readback modes"
            );
            ensure!(
                first.get("source_tcg") == row.get("source_tcg"),
                "mixed live source accelerators"
            );
            ensure!(
                compare == Some(Comparison::Tcg)
                    || first["live"]["receiver_accel"] == row["live"]["receiver_accel"],
                "mixed live receiver accelerators"
            );
            ensure!(
                first["live"]["initramfs_async"] == row["live"]["initramfs_async"],
                "mixed live Buildroot startup modes"
            );
            ensure!(
                first["receiver_cpu"].is_object() == row["receiver_cpu"].is_object(),
                "mixed receiver CPU sampling"
            );
            ensure!(
                first["resume_log"]["mode"] == row["resume_log"]["mode"],
                "mixed resume log modes"
            );
            ensure!(
                first.get("standby_read") == row.get("standby_read"),
                "mixed standby reads"
            );
            ensure!(
                first.get("vcpu_pair") == row.get("vcpu_pair"),
                "mixed vCPU placement"
            );
            ensure!(
                first["receiver_cpu"]["allowed_at_start"]
                    == row["receiver_cpu"]["allowed_at_start"],
                "mixed receiver CPU affinity"
            );
            ensure!(
                first["transactions"]["wait"] == row["transactions"]["wait"],
                "mixed transaction wait methods"
            );
            ensure!(
                first["source_hash_buffers"] == row["source_hash_buffers"],
                "mixed RAM hash profiles"
            );
            ensure!(
                first["stock_stream"] == row["stock_stream"]
                    && first["fence_read"] == row["fence_read"]
                    && first["stop_read"] == row["stop_read"]
                    && first["ram_rebuilt"] == row["ram_rebuilt"]
                    && first["witness_used"] == row["witness_used"]
                    && first["seal_required"] == row["seal_required"]
                    && first["context_mode"] == row["context_mode"]
                    && first["context_retry"]["paced"] == row["context_retry"]["paced"]
                    && first["context_retry"]["split"] == row["context_retry"]["split"]
                    && first["context_retry"]["drain"] == row["context_retry"]["drain"]
                    && first["context_retry"].get("context_step_ms")
                        == row["context_retry"].get("context_step_ms")
                    && first["context_retry"].get("first_busy_wait_ms")
                        == row["context_retry"].get("first_busy_wait_ms")
                    && first["clock_sampled"] == row["clock_sampled"],
                "mixed workload series"
            );
            ensure!(
                first["fp_nice"] == row["fp_nice"],
                "mixed FP job priorities"
            );
            ensure!(
                first["receiver_scan"]["mode"] == row["receiver_scan"]["mode"]
                    && first["atomic_readback"] == row["atomic_readback"]
                    && first.get("replacement").is_some() == row.get("replacement").is_some()
                    && first["replacement"]["reserved"] == row["replacement"]["reserved"]
                    && first["replacement"]["storage_first"] == row["replacement"]["storage_first"]
                    && first["replacement"]["concurrent_rescue"]
                        == row["replacement"]["concurrent_rescue"]
                    && first["repair"]["mode"] == row["repair"]["mode"],
                "mixed receiver scan modes"
            );
            ensure!(
                first["job_profile"] == row["job_profile"],
                "mixed FP shell sampling"
            );
            ensure!(
                first["ownership_replayed"] == row["ownership_replayed"],
                "mixed ownership evidence"
            );
            ensure!(
                first["parallel_seed"] == row["parallel_seed"],
                "mixed seed staging"
            );
            ensure!(
                first["source_period"] == row["source_period"]
                    && (compare == Some(Comparison::Block50)
                        || first["receiver_period"] == row["receiver_period"]),
                "mixed scheduling periods"
            );
            ensure!(first["pressure"] == row["pressure"], "mixed IPC pressure");
            ensure!(
                first["reject_poll"]["bounded"] == row["reject_poll"]["bounded"],
                "mixed receiver rejection polling"
            );
            ensure!(
                first["live_hold"] == row["live_hold"]
                    && first["busy_retry"]["io"] == row["busy_retry"]["io"],
                "mixed retry policy"
            );
            ensure!(
                first.get("destination_log").is_some() == row.get("destination_log").is_some(),
                "mixed destination provider evidence"
            );
            ensure!(
                first["compiled_schedule"] == row["compiled_schedule"],
                "mixed compiled receiver schedules"
            );
        }
        rows.push(row);
    }
    ensure!(
        !fenced || orders.len() == 2,
        "both withdrawal orders required"
    );
    Ok(rows)
}

#[test]
fn replay_standby_checks() -> Result<()> {
    let archives =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec26/live-image");
    let tmp = tempfile::tempdir()?;
    let mut pairs = Vec::new();
    for (name, parallel) in [("control", false), ("candidate", true)] {
        let dir = tmp.path().join(name);
        fs::create_dir(&dir)?;
        let archive = archives.join(name);
        ensure!(
            Command::new("tar")
                .arg("-xzf")
                .arg(archive.join("receipts.tar.gz"))
                .arg("-C")
                .arg(&dir)
                .status()?
                .success(),
            "extract standby receipts"
        );
        let start = pairs.len();
        for n in 1..=3 {
            let path = dir.join(format!("proof/t{n}"));
            pairs.extend([path.clone(), path.join("guest")]);
        }
        let rows = replay_series(&pairs[start..], true, None)?;
        let saved: Value = serde_json::from_reader(File::open(archive.join("series.json"))?)?;
        assert_eq!(saved["trials"], json!(rows));
        for row in rows {
            let times = &row["standby_checks"];
            assert_eq!(times["parallel"], parallel);
            assert_eq!(times["overlap_min_us"].as_u64().unwrap() > 0, parallel);
            assert_eq!(row["live"]["under_limit"], true);
            assert_eq!(row["under_limit"], false);
        }
    }
    assert_eq!(
        replay_series(&pairs, true, None).unwrap_err().to_string(),
        "mixed standby check modes"
    );
    let log = pairs[1].join("events.jsonl");
    let original = fs::read_to_string(&log)?;
    let changed = original.replace("\"parallel\":false", "\"parallel\":true ");
    assert_ne!(changed, original);
    fs::write(log, changed)?;
    assert_eq!(
        trial_and_events(&pairs[1], false).unwrap_err().to_string(),
        "standby check receipt mismatch"
    );
    Ok(())
}

fn verdict(rows: &[Value], fenced: bool) -> Result<()> {
    let shortened = rows[0]["context_mode"] != true
        // Drain coverage requires a completed signal below. Polling may
        // take longer than the corresponding fixed sleep.
        || (!fenced && rows[0]["context_retry"]["drain"] == true)
        || rows
            .iter()
            .any(|r| r["context_retry"]["shortened"].as_u64().unwrap_or(0) > 0);
    let changed = ((!fenced || rows[0]["context_retry"]["drain"] != true)
        && rows[0]["context_retry"]["paced"] != true
        && rows[0]["context_retry"]["split"] != true)
        || rows
            .iter()
            .any(|r| r["context_retry"]["changed_waits"].as_u64().unwrap_or(0) > 0);
    let drained = rows[0]["context_retry"]["drain"] != true
        || rows.iter().any(|row| {
            row["context_retry"]["polls"]["completed"]
                .as_u64()
                .unwrap_or(0)
                > 0
        });
    let exercised = rows[0]["context_retry"].get("context_step_ms").is_none()
        || rows.iter().any(|r| {
            r["context_retry"]["context_count"]
                .as_u64()
                .is_some_and(|n| n > 0)
        });
    let met = rows.iter().all(|row| row["under_limit"] == true);
    println!(
        "{}",
        json!({"functional":true,"limit_us_exclusive":LIMIT_US,
        "retry_coverage":shortened && changed && drained && exercised,
        "all_callbacks_under_limit":met,"trials":rows})
    );
    // Report every failed gate. A coverage failure must not mask a missed
    // deadline, and a shortened block wait is not an FP refusal.
    let mut failures = Vec::new();
    if !shortened {
        failures.push("no shortened context retry exercised".to_owned());
    }
    if !changed {
        failures.push("no changed retry wait exercised".to_owned());
    }
    if !drained {
        failures.push("no completed drain observed".to_owned());
    }
    if !exercised {
        failures.push("no stepped context wait exercised".to_owned());
    }
    for (i, row) in rows.iter().enumerate() {
        let trial = i + 1;
        if row["under_limit"] != true {
            failures.push(format!(
                "trial {trial} application deadline missed ({} us, requires < {LIMIT_US})",
                row["application_us"]
            ));
        }
        if !row["live"].is_null() && row["live"]["under_limit"] != true {
            failures.push(format!(
                "trial {trial} live deadline missed (stop through dispatch {} us, transfer {} us)",
                row["final_stop"]["through_dispatch_max_us"], row["live"]["transfer_us"]
            ));
        }
    }
    if !failures.is_empty() {
        for (i, row) in rows.iter().enumerate() {
            let retry = &row["context_retry"];
            if retry.is_object() {
                eprintln!(
                    "trial {} retries (block-busy {}, fp-context {}, shortened {}, changed {})",
                    i + 1,
                    retry["busy_count"],
                    retry["context_count"],
                    retry["shortened"],
                    retry["changed_waits"]
                );
            }
        }
        bail!("{}", failures.join("\n"));
    }
    Ok(())
}

#[test]
fn replay_matches_saved_transfer_before_series_annotations() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/guest-period");
    let pairs: Vec<_> = ["b1", "b2", "b3"]
        .into_iter()
        .flat_map(|name| {
            let outer = root.join(name);
            [outer.clone(), outer.join("guest")]
        })
        .collect();
    check_fp_series(&pairs, true)?;
    // Change both copies so each pair is internally consistent. The
    // cross-trial check must still reject the second receiver's mask.
    let temp = tempfile::tempdir()?;
    let mut mixed = pairs.clone();
    for i in [2, 3] {
        let dir = temp.path().join(i.to_string());
        fs::create_dir(&dir)?;
        for entry in fs::read_dir(&pairs[i])? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                fs::copy(entry.path(), dir.join(entry.file_name()))?;
            }
        }
        mixed[i] = dir;
    }
    let transfer = mixed[2].join("transfer.json");
    let result = mixed[3].join("result.json");
    let mut copy: Value = serde_json::from_slice(&fs::read(&transfer)?)?;
    let mut guest: Value = serde_json::from_slice(&fs::read(&result)?)?;
    copy["receiver_cpu"]["allowed_at_start"] = json!("0-15");
    guest["evidence"]["receiver_cpu"]["allowed_at_start"] = json!("0-15");
    fs::write(transfer, serde_json::to_vec(&copy)?)?;
    fs::write(result, serde_json::to_vec(&guest)?)?;
    assert_eq!(
        check_fp_series(&mixed, true).unwrap_err().to_string(),
        "mixed receiver CPU affinity"
    );
    let mut changed = fp_trial(&pairs[1], false)?;
    assert_eq!(
        fence::callback_budget(&changed)?,
        json!({"cut_to_submit":3487424,"submit_to_fin":113628,
            "fin_to_syn":585564,"syn_to_callback":121248,"margin":692136})
    );
    let mut late = changed.clone();
    late["application_us"] = json!(LIMIT_US + 1);
    assert_eq!(fence::callback_budget(&late)?["margin"], -1);
    late["live"]["network"]["submit_to_callback_us"] = json!(0);
    assert!(fence::callback_budget(&late).is_err());
    changed["application_us"] = json!(changed["application_us"].as_u64().unwrap() + 1);
    assert_eq!(
        fence::check(&pairs[0], &pairs[1], &changed)
            .unwrap_err()
            .to_string(),
        "resource copy differs from replay"
    );
    Ok(())
}

#[test]
fn held_write_requires_resume_and_full_delay() -> Result<()> {
    let mut b = BusyTrace::default();
    let first = json!({"attempt":1,"reason":"block-busy"});
    b.observe("source-storage", &json!({"mode":"busy"}))?;
    b.observe("source-write-held", &Value::Null)?;
    b.observe("export-refusal", &first)?;
    b.observe("source-write-released", &Value::Null)?;
    let mut retry = json!({"attempt":1,"busy_only":true,"busy":true,"eligible":false,"short":false,
        "request_us":10,"suspended_us":11,"resume_us":14,"running_us":15,"delay_ms":69});
    assert!(b.observe("fp-retry", &retry).is_err());
    b.observe("busy-source-resumed", &first)?;
    retry["delay_ms"] = json!(68);
    assert!(b.observe("fp-retry", &retry).is_err());
    retry["delay_ms"] = json!(69);
    b.observe("fp-retry", &retry)?;
    b.observe(
        "fp-cut",
        &json!({"attempt":2,"state":1,"eligible":true,"occupied":0}),
    )?;
    b.observe("storage-revoked", &Value::Null)?;
    let mut row = json!({});
    assert!(b
        .finish(&mut row, &json!({"final_stop":{"request_us":69014}}))
        .is_err());
    Ok(())
}

fn check_witness(v: &Value, original: &Value, source: u64, hash: &str) -> Result<usize> {
    let prefix = original.as_array().context("missing live QMP prefix")?;
    ensure!(
        !prefix.is_empty()
            && prefix.iter().all(|p| p
                .as_str()
                .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())))
            && v["original"] == *original
            && v["spans"]
                .as_u64()
                .is_some_and(|n| (16..=256).contains(&n) && n > prefix.len() as u64)
            && v["bytes"] == 536870912
            && v["sha256"] == hash
            && v["pid"].as_u64().is_some_and(|p| p > 1 && p != source)
            && v["mapping"] == "r--p"
            && v["prelaunch"] == true
            && v["exited"] == true,
        "invalid retained RAM verification"
    );
    Ok(prefix.len())
}

#[test]
fn witness_requires_a_complete_independent_read() {
    let prefix = json!(["a".repeat(64)]);
    let v = json!({"original":prefix,"spans":16,"bytes":536870912,"sha256":"test","pid":99,"mapping":"r--p","prelaunch":true,"exited":true});
    assert_eq!(check_witness(&v, &prefix, 98, "test").unwrap(), 1);
    for (k, value) in [
        ("spans", json!(1)),
        ("pid", json!(98)),
        ("mapping", json!("rw-p")),
        ("prelaunch", json!(false)),
        ("exited", json!(false)),
        ("bytes", json!(123)),
    ] {
        let mut broken = v.clone();
        broken[k] = value;
        assert!(check_witness(&broken, &prefix, 98, "test").is_err());
    }
    assert!(check_witness(&v, &json!([]), 98, "test").is_err());
}

#[test]
fn spare_reads_need_two_measurably_overlapping_intervals() -> Result<()> {
    let mut v = json!({"scan_us":300,"qmp_us":400,"total_us":500});
    let read = |v: &Value| paired_times(v, true, "qmp_us", "scan_us");
    let valid = read(&v)?;
    assert_eq!(valid["overlap_min_us"], 199);
    assert_eq!(valid["scan_us"], 300);
    assert_eq!(valid["qmp_us"], 400);
    v["total_us"] = json!(699);
    assert_eq!(read(&v)?["overlap_min_us"], 0);
    for invalid in [json!(399), Value::Null, json!(0)] {
        v["total_us"] = invalid;
        assert!(read(&v).is_err());
    }
    v["total_us"] = json!(500);
    v["scan_us"] = Value::Null;
    v["ram_us"] = json!(300);
    assert!(read(&v).is_err());
    Ok(())
}

#[test]
fn replay_vcpu_placement() -> Result<()> {
    let archives =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec26/live-affinity");
    let tmp = tempfile::tempdir()?;
    let mut pairs = Vec::new();
    for (name, mode) in [("control", "inherit"), ("candidate", "8,10")] {
        let archive = archives.join(name);
        let dir = tmp.path().join(name);
        fs::create_dir(&dir)?;
        ensure!(
            Command::new("tar")
                .arg("-xzf")
                .arg(archive.join("receipts.tar.gz"))
                .arg("-C")
                .arg(&dir)
                .status()?
                .success(),
            "extract vCPU receipts"
        );
        let start = pairs.len();
        for n in 1..=3 {
            let path = dir.join(format!("proof/t{n}"));
            pairs.extend([path.clone(), path.join("guest")]);
        }
        let rows = replay_series(&pairs[start..], true, None)?;
        let saved: Value = serde_json::from_reader(File::open(archive.join("series.json"))?)?;
        assert_eq!(saved["trials"], json!(rows));
        assert!(rows.iter().all(|r| r["vcpu_pair"] == mode));
    }
    let mut mixed = pairs[..6].to_vec();
    mixed[4..].clone_from_slice(&pairs[10..]);
    assert!(replay_series(&mixed, true, None).is_err());
    let dir = &pairs[7];
    let report: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let evidence = &report["evidence"];
    let records = fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?
        .into_iter()
        .filter(|v| v["event"]["phase"] == "vcpu-placement")
        .collect::<Vec<_>>();
    check_placement(&records, evidence)?;
    assert!(check_placement(&records[1..], evidence).is_err());
    assert!(check_placement(&[records.clone(), records.clone()].concat(), evidence).is_err());
    for (index, key, value) in [
        (0, "after", json!("10")),
        (0, "before", json!("8")),
        (1, "tid", json!(0)),
        (1, "board", json!("source")),
        (1, "mode", json!("inherit")),
    ] {
        let mut altered = records.clone();
        altered[index]["event"][key] = value;
        assert!(check_placement(&altered, evidence).is_err());
    }
    let mut changed = evidence.clone();
    changed["receiver_cpu"]["allowed_at_start"] = json!("0-15");
    assert!(check_placement(&records, &changed).is_err());
    changed.as_object_mut().unwrap().remove("vcpu_pair");
    assert!(check_placement(&records, &changed).is_err());
    Ok(())
}

#[test]
fn replay_resume_delivery() -> Result<()> {
    let archives =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec26/resume-ring");
    let tmp = tempfile::tempdir()?;
    let mut pairs = Vec::new();
    for (name, mode) in [("control", "serial"), ("candidate", "ring")] {
        let archive = archives.join(name);
        let dir = tmp.path().join(name);
        fs::create_dir(&dir)?;
        ensure!(
            Command::new("tar")
                .arg("-xzf")
                .arg(archive.join("receipts.tar.gz"))
                .arg("-C")
                .arg(&dir)
                .status()?
                .success(),
            "extract resume receipts"
        );
        let start = pairs.len();
        for n in 1..=3 {
            let path = dir.join(format!("proof/t{n}"));
            pairs.extend([path.clone(), path.join("guest")]);
        }
        let rows = replay_series(&pairs[start..], true, None)?;
        let saved: Value = serde_json::from_reader(File::open(archive.join("series.json"))?)?;
        assert_eq!(saved["trials"], json!(rows));
        assert!(rows.iter().all(|r| r["resume_log"]["mode"] == mode));
    }
    let mut mixed = pairs[..6].to_vec();
    mixed[4..].clone_from_slice(&pairs[10..]);
    assert!(replay_series(&mixed, true, None).is_err());
    let dir = &pairs[7];
    let path = dir.join("target.serial");
    let output = fs::read_to_string(&path)?;
    let record = output
        .lines()
        .find(|s| s.contains("phase=resuming"))
        .context("resume line")?;
    let missing = output.replace(record, "");
    for bad in [
        missing.clone(),
        format!("{missing}\n{record}\n"),
        format!("{record}\n{output}"),
        output.replace(
            record,
            record.trim_start_matches("\x1b[36m[guest_vmm_primary]\x1b[0m "),
        ),
        output.replace("phase=resuming ctl=", "phase=resuming status="),
        output.replace(" physical=0x", " physical=0xffffffffffffffff"),
        output.replace(" timer_pending=", " timer_pending=9"),
        output.replace("phase=resuming", "phase=resuming extra"),
        output.replace(" ctl=0x", " ctl=0x1"),
        format!("{output}\nproducer reports incomplete writes=1\n"),
    ] {
        fs::write(&path, bad)?;
        assert!(fp_trial(dir, false).is_err());
    }
    fs::write(&path, output)?;
    fp_trial(dir, false)?;
    let events = dir.join("events.jsonl");
    let text = fs::read_to_string(&events)?;
    let altered = text.replace("\"resume_log\":\"ring\"", "\"resume_log\":\"serial\"");
    assert_ne!(text, altered);
    fs::write(events, altered)?;
    assert!(fp_trial(dir, false).is_err());
    Ok(())
}

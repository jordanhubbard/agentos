//! Functional checks belong to each guarded transfer. This suite
//! evaluates the callback deadline across fresh executions of both paths.
use super::*;
use std::collections::BTreeSet;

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
    let ipc = &e["native_ipc"];
    let rounds = ipc["complete_rounds_min"]
        .as_u64()
        .context("no pressure evidence")?;
    ensure!(
        profile
            && rounds >= 16
            && rounds <= u32::MAX as u64
            && ipc["malformed_denials_min"] == 4 * rounds
            && ipc["network_refusals_min"] == rounds,
        "invalid pressure evidence {id}"
    );
    let mut row = timings(e)?;
    row["run"] = json!(id);
    row["spare"] = json!(spare);
    row["instance"] = e["instance"].clone();
    row["ipc"] = ipc.clone();
    Ok(row)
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

// Re-evaluate trusted local receipts without starting another board. The
// transcript is evidence from the controller, not an authenticated log.
fn fp_trial(dir: &Path) -> Result<Value> {
    let result: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let e = &result["evidence"];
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
    let expected = [
        "fp-armed",
        "ram-pass",
        "ram-pass",
        "ram-online-progress",
        "storage-revoked",
        "qemu-write-denied",
        "ram-pass",
        "storage-ack",
        "staged",
        "verified-before-activation",
        "qemu-write-denied",
        "commit",
        "committed-disk-verified",
        "destination-writer",
        "dispatched",
        "application-receipt",
        "fp-result",
        "destination-revoked",
        "qemu-write-denied",
    ];
    let mut sequence = expected.into_iter();
    let mut profile = false;
    let mut denials = ["source-revoked", "target-early", "target-revoked"].into_iter();
    let mut rounds = 0;
    for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
        let entry: Value = serde_json::from_str(&line?)?;
        let v = &entry["event"];
        if let Some(period) = v.get("receiver_period") {
            ensure!(!profile && period == "seven", "wrong period profile");
            profile = true;
        }
        let Some(phase) = v["phase"].as_str() else {
            continue;
        };
        if !expected.contains(&phase) {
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
            "ram-pass" => {
                rounds += 1;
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
            "storage-revoked" => v["disk"].is_string() && v["disk"] == e["disk_sha256"],
            "committed-disk-verified" => v["disk_sha256"] == e["disk_sha256"],
            "qemu-write-denied" => v["stage"].as_str() == denials.next(),
            "verified-before-activation" => v["parallel_verify"] == true,
            "storage-ack" | "staged" | "commit" | "destination-writer" => v["cut"] == cut,
            "dispatched" => v["elapsed_ms"] == row["dispatch_ms"],
            "application-receipt" => {
                v["elapsed_ms"]
                    == row["application_us"].as_u64().context("missing callback")? / 1000
            }
            "fp-result" => {
                v["matched"] == true && v["expected"].is_string() && v["expected"] == v["observed"]
            }
            "destination-revoked" => {
                v["total"].is_u64() && v["total"] == e["records"]["acknowledged"]
            }
            _ => true,
        };
        ensure!(ok, "invalid transfer event {phase}");
    }
    ensure!(
        profile && sequence.next().is_none(),
        "incomplete transfer events"
    );
    row["instance"] = e["instance"].clone();
    row["cut"] = json!(cut);
    Ok(row)
}

pub fn check_fp_series(runs: &[PathBuf]) -> Result<()> {
    ensure!(runs.len() >= 3, "need three or more runs");
    let mut ids = BTreeSet::new();
    let mut cuts = BTreeSet::new();
    let mut rows = Vec::new();
    for dir in runs {
        let row = fp_trial(dir).with_context(|| dir.display().to_string())?;
        let id = row["instance"].as_str().context("missing instance")?;
        ensure!(
            !id.is_empty()
                && ids.insert(id.to_owned())
                && cuts.insert(row["cut"].as_str().context("missing cut")?.to_owned()),
            "duplicate workload or cut"
        );
        rows.push(row);
    }
    let met = rows.iter().all(|row| row["under_limit"] == true);
    println!(
        "{}",
        json!({"functional":true,"limit_us_exclusive":LIMIT_US,
        "all_callbacks_under_limit":met,"trials":rows})
    );
    ensure!(met, "application deadline missed");
    Ok(())
}

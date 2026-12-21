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

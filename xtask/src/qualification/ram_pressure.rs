// Trusted local receipts. A replay checks the controller's observations,
// including negative paths that intentionally never produce a cut.
use super::*;

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Cap,
    Persistent,
    Move,
}

fn trial(path: &Path, case: Case) -> Result<Value> {
    let r: Value = serde_json::from_reader(File::open(path.join("result.json"))?)?;
    ensure!(
        r["passed"] == true
            && r["suite"] == "checkpoint-fp-move"
            && r["cleanup"]["children_remaining"] == 0
            && r["cleanup"]["scratch_removed"] == true,
        "incomplete pressure trial"
    );
    let e = &r["evidence"];
    let mut events = Vec::new();
    for line in BufReader::new(File::open(path.join("events.jsonl"))?).lines() {
        let mut record: Value = serde_json::from_str(&line?)?;
        let event = record["event"].take();
        if event.get("phase").is_some() || event["actor"] == "controller" {
            events.push(event);
        }
    }
    let mut sequence = events.iter().filter(|v| {
        matches!(
            v["phase"].as_str(),
            Some(
                "fp-armed"
                    | "ram-pass"
                    | "guest-page-pressure"
                    | "ram-convergence"
                    | "refresh-limit"
                    | "ram-online-progress"
                    | "replica-cancelled"
                    | "fp-source-resumed"
                    | "fp-result"
                    | "writer-stopped"
                    | "storage-revoked"
                    | "cancelled-storage-revoked"
            )
        )
    });
    let mut next = |phase: &str| -> Result<&Value> {
        let v = sequence
            .next()
            .with_context(|| format!("missing {phase}"))?;
        ensure!(v["phase"] == phase, "expected {phase}, got {}", v["phase"]);
        Ok(v)
    };
    let package = next("fp-armed")?["package_sha256"]
        .as_str()
        .context("missing probe")?;
    ensure!(package.len() == 64, "invalid probe digest");
    let pass = |v: &Value, round: usize| -> Result<u64> {
        let n = v["pages_written"].as_u64().context("missing delta")?;
        ensure!(
            v["direct"] == true
                && v["round"] == round
                && v["frozen"] == false
                && v["spans"] == 256
                && v["source_bytes"] == 536870912
                && n <= 131072
                && v["bytes_written"] == n * 4096,
            "invalid running sweep"
        );
        Ok(n)
    };
    ensure!(pass(next("ram-pass")?, 1)? == 131072, "short seed");
    let mut samples = Vec::new();
    let capped = case == Case::Cap;
    for attempt in 1..=if case == Case::Persistent { 3 } else { 1 } {
        let sample = next("guest-page-pressure")?;
        let count = sample["advancing_indices"]
            .as_u64()
            .context("missing tag count")?;
        ensure!(
            sample["round"] == attempt + 1
                && sample["limited"] == capped
                && sample["min_generation_delta"]
                    .as_u64()
                    .is_some_and(|v| v > 0),
            "no generation progress"
        );
        samples.push(sample);
        if capped {
            let v = next("refresh-limit")?;
            ensure!(
                sample["budget"] == 2048
                    && (1024..=4096).contains(&count)
                    && v["pages_written"] == 2048
                    && v["first_refused"] == 2049,
                "wrong page limit"
            );
        } else {
            let pages = pass(next("ram-pass")?, attempt + 1)?;
            let decision = next("ram-convergence")?;
            let goal = if case == Case::Move { 6144 } else { 2048 };
            ensure!(
                count == 4096
                    && sample["budget"] == 8192
                    && (4096..=8192).contains(&pages)
                    && decision["attempt"] == attempt
                    && decision["pages"] == pages
                    && decision["goal"] == goal
                    && decision["met"] == (pages <= goal)
                    && (pages <= goal) == (case == Case::Move),
                "inconsistent convergence decision"
            );
        }
    }
    let progress = next("ram-online-progress")?;
    ensure!(
        progress["after"].as_u64().context("missing progress")?
            > progress["before"].as_u64().context("missing baseline")?,
        "stalled disk writer"
    );
    if case == Case::Move {
        let mut row = receiver_series::fp_trial(path, true)?;
        row["samples"] = json!(samples);
        row["package"] = json!(package);
        return Ok(row);
    }
    ensure!(
        e["attempts"] == 0
            && e["source_survived"] == true
            && e["fp_cancelled"] == true
            && e["switch_connected"] == false
            && e["refresh_limit_exceeded"] == capped
            && e["ram_nonconvergent"] == !capped
            && e["nonconvergent"] == !capped
            && next("replica-cancelled")?["sealed"] == false
            && next("fp-source-resumed")?["attempts"] == 0,
        "unsafe cancellation"
    );
    let fp = next("fp-result")?;
    ensure!(
        fp["matched"] == true
            && fp["damage"] == false
            && fp["expected"].is_string()
            && fp["expected"] == fp["observed"]
            && e["source_records"].as_u64().is_some_and(|n| n > 0)
            && next("writer-stopped")?["total"] == e["source_records"],
        "source failed after cancellation"
    );
    next("storage-revoked")?;
    ensure!(
        next("cancelled-storage-revoked")?["after_source_exit"] == true
            && sequence.next().is_none(),
        "unexpected cancellation tail"
    );
    let mut transitions = events.iter().filter(|v| {
        v["actor"] == "controller"
            && v["result"] == "SUCCESS"
            && (v["to"] == "cancelled-1" || v["from"] == "cancelled-1")
    });
    let cancel = transitions.next().context("missing cancellation")?;
    let release = transitions.next().context("missing release")?;
    ensure!(
        cancel["from"] == "reserved-1"
            && cancel["to"] == "cancelled-1"
            && release["from"] == "cancelled-1"
            && release.get("to") == Some(&Value::Null)
            && cancel["instance"].is_string()
            && cancel["instance"] == release["instance"]
            && transitions.next().is_none()
            && !events.iter().any(|v| matches!(
                v["phase"].as_str(),
                Some(
                    "fp-cut"
                        | "fp-retry"
                        | "staged"
                        | "commit"
                        | "destination-writer"
                        | "dispatched"
                )
            ) || (v["result"] == "SUCCESS"
                && matches!(v["to"].as_str(), Some("staged-1" | "target-2")))),
        "invalid release or authority transfer"
    );
    Ok(
        json!({"instance":cancel["instance"],"package":package,"samples":samples,
        "source_records":e["source_records"],"released":true}),
    )
}

pub fn check_ram_pressure(runs: &[PathBuf]) -> Result<()> {
    ensure!(
        runs.len() == 3,
        "expected cap, persistent and move receipts"
    );
    let mut rows = Vec::new();
    for (path, case) in runs.iter().zip([Case::Cap, Case::Persistent, Case::Move]) {
        let row = trial(path, case).with_context(|| path.display().to_string())?;
        ensure!(
            row["instance"].as_str().is_some_and(|s| !s.is_empty())
                && rows
                    .iter()
                    .all(|prior: &Value| prior["instance"] != row["instance"]
                        && prior["package"] != row["package"]),
            "reused pressure workload"
        );
        rows.push(row);
    }
    println!(
        "{}",
        json!({"functional":true,"cap":rows[0],"persistent":rows[1],"move":rows[2]})
    );
    ensure!(
        rows[2]["under_limit"] == true,
        "application deadline missed"
    );
    Ok(())
}

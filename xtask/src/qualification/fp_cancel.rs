// Replay the Linux v7 held-write rollback. Never treat cancellation
// as a transfer sample or infer that a destination was activated.
use super::*;

fn verify(result: &Value, events: impl Iterator<Item = Result<Value>>) -> Result<Value> {
    let e = &result["evidence"];
    ensure!(
        result["suite"] == "checkpoint-fp-move"
            && result["passed"] == true
            && result["cleanup"]["scratch_removed"] == true
            && result["cleanup"]["children_remaining"] == 0
            && e["source_survived"] == true
            && e["fp_cancelled"] == true
            && e["attempts"] == 12
            && e["switch_connected"] == false
            && e.get("activated").is_none()
            && e["source_records"].as_u64().unwrap_or(0) > 0
            && e["uptime"][0]
                .as_f64()
                .zip(e["uptime"][1].as_f64())
                .is_some_and(|(a, b)| a >= 0. && b > a),
        "incomplete held cancellation"
    );
    let mut steps = Vec::new();
    let mut instance = None;
    let mut txn = 0;
    for item in events {
        let entry = item?;
        let v = &entry["event"];
        ensure!(v.is_object(), "bad event");
        if v.get("transaction").is_some() {
            txn += 1;
            let id = v["instance"]
                .as_str()
                .filter(|s| s.len() == 16)
                .context("missing instance")?;
            ensure!(
                instance.get_or_insert_with(|| id.to_owned()) == id
                    && v["actor"] == "controller"
                    && v["transaction"] == format!("txn-{txn}"),
                "wrong transaction identity"
            );
            steps.push(json!([v["from"], v["to"], v["result"]]));
        } else if let Some(p) = v["phase"].as_str() {
            ensure!(
                !matches!(
                    p,
                    "commit"
                        | "destination-writer"
                        | "staged"
                        | "storage-ack"
                        | "dispatch-intent"
                        | "dispatched"
                        | "standby-linked"
                        | "application-receipt"
                        | "fp-cut"
                ),
                "activation or accepted cut in cancelled history"
            );
            if matches!(
                p,
                "source-storage"
                    | "context-backoff"
                    | "source-write-held"
                    | "replica-cancelled"
                    | "writer-stopped"
                    | "export-refusal"
                    | "busy-source-resumed"
                    | "fp-retry"
                    | "fp-source-resumed"
                    | "source-write-released"
                    | "fp-result"
                    | "held-write-verified"
                    | "storage-revoked"
                    | "cancelled-storage-revoked"
            ) {
                steps.push(v.clone());
            }
        }
        ensure!(steps.len() <= 64, "excess cancellation events");
    }
    let mut steps = steps.into_iter();
    let mut next = || steps.next().context("missing cancellation event");
    for expected in [
        json!([null, "source-1", "SUCCESS"]),
        json!([null, "duplicate", "FAILURE"]),
        json!(["source-1", "running-1", "SUCCESS"]),
        json!(["running-1", "admitted-1", "SUCCESS"]),
    ] {
        ensure!(
            next()? == expected,
            "missing reservation or negative control"
        );
    }
    let storage = next()?;
    ensure!(
        storage["phase"] == "source-storage" && storage["mode"] == "busy-cancel",
        "wrong hold mode"
    );
    ensure!(
        next()? == json!(["admitted-1", "reserved-1", "SUCCESS"])
            && next()? == json!(["admitted-1", "reserved-1", "FAILURE"]),
        "missing standby reservation"
    );
    let policy = next()?;
    let drain = policy
        .get("drain")
        .map(|x| x.as_bool().context("bad drain policy"))
        .transpose()?
        .unwrap_or(false);
    let mut polls = drain::Polls::default();
    ensure!(
        policy["phase"] == "context-backoff"
            && policy["split"] == !drain
            && policy["paced"] == false
            && policy["limit"] == 12
            && next()?["phase"] == "source-write-held",
        "wrong hold policy"
    );
    let mut earliest = 0;
    let mut total = 0;
    for n in 1u64..=12 {
        let refusal = next()?;
        let resume = next()?;
        let retry = next()?;
        ensure!(
            refusal["phase"] == "export-refusal"
                && refusal["reason"] == "block-busy"
                && resume["phase"] == "busy-source-resumed"
                && retry["phase"] == "fp-retry"
                && [&refusal, &resume, &retry]
                    .iter()
                    .all(|v| v["attempt"] == n)
                && retry["busy"] == true
                && retry["eligible"] == false
                && retry["withheld"] == false
                && retry["short"] == false
                && retry["busy_only"] == false,
            "bad refusal sequence {n}"
        );
        let delay = if drain || n == 12 {
            0
        } else {
            [69u64, 138, 207, 276, 345, 411][n.min(6) as usize - 1]
        };
        ensure!(retry["delay_ms"] == delay, "wrong delay at attempt {n}");
        for field in ["request_us", "suspended_us", "resume_us", "running_us"] {
            let at = retry[field].as_u64().context("missing retry timestamp")?;
            ensure!(at >= earliest, "short wait or disordered resume");
            earliest = at;
        }
        earliest = if drain && n < 12 {
            polls.observe(&retry["drain"], earliest, true)?
        } else {
            ensure!(retry["drain"].is_null(), "unexpected cancellation poll");
            earliest
                .checked_add(delay * 1000)
                .context("wait overflow")?
        };
        total += delay;
    }
    let cancelled = next()?;
    ensure!(
        cancelled["phase"] == "replica-cancelled" && cancelled["sealed"] == false,
        "replica survived cancellation"
    );
    let running = next()?;
    ensure!(
        running["phase"] == "fp-source-resumed"
            && running["attempts"] == 12
            && next()?["phase"] == "source-write-released",
        "early release"
    );
    ensure!(
        next()? == json!(["reserved-1", "cancelled-1", "SUCCESS"])
            && next()? == json!(["reserved-1", "target-2", "FAILURE"]),
        "incorrect cancellation grant"
    );
    let fp = next()?;
    ensure!(
        fp["phase"] == "fp-result"
            && fp["matched"] == true
            && fp["damage"] == false
            && fp["observed"].is_string()
            && fp["observed"] == fp["expected"],
        "missing FP survival"
    );
    let stopped = next()?;
    ensure!(
        stopped["phase"] == "writer-stopped" && stopped["total"] == e["source_records"],
        "source records changed"
    );
    let held = next()?;
    let revoked = next()?;
    let closed = next()?;
    ensure!(
        held["phase"] == "held-write-verified"
            && held["pid"].as_u64().unwrap_or(0) > 1
            && revoked["phase"] == "storage-revoked"
            && revoked["source_pid"] == held["pid"]
            && revoked["retained_denied"] == json!(["write", "flush", "read", "reconnect"])
            && closed["phase"] == "cancelled-storage-revoked"
            && closed["after_source_exit"] == true,
        "incorrect storage revocation"
    );
    ensure!(
        next()? == json!(["cancelled-1", null, "SUCCESS"]) && steps.next().is_none(),
        "missing final release"
    );
    Ok(
        json!({"instance":instance,"attempts":12,"wait_ms":total,"polls":polls.report(),"cancelled":true,
        "source_records":e["source_records"],"source_pid":held["pid"]}),
    )
}

pub fn check_fp_cancel(dir: &Path) -> Result<()> {
    let receipt = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let events = BufReader::new(File::open(dir.join("events.jsonl"))?)
        .lines()
        .map(|line| Ok(serde_json::from_str(&line?)?));
    println!("{}", verify(&receipt, events)?);
    Ok(())
}

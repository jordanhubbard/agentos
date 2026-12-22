//! Recovery integrity at epoch 3. A failed child alone is never a passing fault test.
use super::*;

const CASES: [&str; 5] = [
    "direct",
    "file",
    "commit-timer",
    "commit-damage",
    "commit-map",
];

fn verify(case: &str, result: &Value, events: &[Value]) -> Result<Value> {
    let ok = matches!(case, "direct" | "file");
    let cleanup = &result["cleanup"];
    ensure!(
        result["suite"] == "checkpoint-supervisor"
            && result["passed"] == ok
            && cleanup["scratch_removed"] == true
            && cleanup["children_remaining"] == 0
            && cleanup["owner_lost"] == false,
        "incomplete trial or wrong outcome"
    );
    let mut cursor = 0;
    let mut next = |name: &str| -> Result<&Value> {
        let mut matches = events
            .iter()
            .enumerate()
            .filter(|(_, e)| e["phase"] == name);
        let (index, e) = matches.next().with_context(|| format!("missing {name}"))?;
        ensure!(
            index >= cursor && matches.next().is_none(),
            "duplicate or reordered {name}"
        );
        cursor = index + 1;
        Ok(e)
    };
    let seal = next("supervised-precopy")?;
    let cut = seal["cut"].as_str().context("missing cut")?;
    let stage = next("fp-stage")?;
    let pid = stage["pid"].as_u64().context("missing pid")?;
    ensure!(
        cut.len() == 64
            && pid > 0
            && stage["recovery_readback"] == (case != "file")
            && next("fp-submit")?["pid"] == pid,
        "different recovery board or staging path"
    );
    let commit = next("commit")?;
    let disk = next("committed-disk-verified")?;
    ensure!(
        commit["cut"] == cut
            && commit["epoch"] == 3
            && commit["activated"] == false
            && disk["pid"] == pid
            && disk["disk_sha256"].is_string(),
        "wrong ownership boundary"
    );
    let bound = |e: &Value| e["cut"] == cut && e["pid"] == pid;
    let mut summary = json!({"case":case,"cut":cut,"pid":pid});
    if case != "commit-timer" {
        let check = next("committed-state-verified")?;
        ensure!(
            bound(check) && check["words"] == 505 && check["distributor_bytes"] == 4096,
            "wrong state witness"
        );
        summary["resample_us"] = check["elapsed_us"].clone();
    }
    if ok {
        let ram = next("committed-ram-verified")?;
        ensure!(
            bound(ram)
                && ram["bytes"] == 536870912
                && ram["frames"] == 256
                && ram["ram_sha256"].is_string()
                && ram["ram_sha256"] == seal["ram_sha256"]
                && bound(next("destination-writer")?)
                && bound(next("dispatch-intent")?),
            "wrong RAM or grant"
        );
        next("standby-linked")?;
        next("dispatched")?;
        next("application-receipt")?;
        let fp = next("fp-result")?;
        let e = &result["evidence"];
        let journal = &e["records"];
        ensure!(
            fp["matched"] == true
                && fp["damage"] == false
                && e["activated"] == true
                && e["released"] == true
                && e["connection_preserved"] == true
                && e["readback"]["ram_sha256"] == seal["ram_sha256"]
                && journal["http_retry_seen"] == false
                && journal["acknowledged"].as_u64().is_some_and(|n| n > 0)
                && journal["target"] == journal["acknowledged"]
                && next("destination-revoked")?["pid"] == pid,
            "missing workload or revocation proof"
        );
        summary["application_us"] = e["application_us"].clone();
        summary["acknowledged"] = journal["acknowledged"].clone();
    } else {
        let (phase, error) = match case {
            "commit-timer" => (
                "committed-state-rejected",
                "committed receiver state changed at word Some(320), distributor=false",
            ),
            "commit-damage" => {
                ensure!(
                    next("committed-ram-damaged")?["byte"] == 536870911,
                    "wrong byte"
                );
                (
                    "committed-ram-rejected",
                    "committed receiver RAM changed: guest RAM digest mismatch",
                )
            }
            "commit-map" => {
                ensure!(
                    next("committed-map-swapped")?["frames"] == json!([0, 1]),
                    "wrong frames"
                );
                (
                    "committed-ram-rejected",
                    "committed receiver frame map changed",
                )
            }
            _ => bail!("unknown injection"),
        };
        let rejection = next(phase)?;
        let probe = &events[events.len() - 2];
        ensure!(
            result["error"] == error
                && bound(rejection)
                && rejection["paused"] == true
                && rejection["nic_idle"] == true
                && events.last() == Some(rejection)
                && probe["phase"] == "destination-readback"
                && probe["point"] == "committed"
                && probe["disk"] == disk["disk_sha256"]
                && probe["probe_write_denied"] == true
                && !events.iter().any(|e| matches!(
                    e["phase"].as_str(),
                    Some(
                        "destination-writer"
                            | "dispatch-intent"
                            | "standby-linked"
                            | "dispatched"
                            | "committed-ram-verified"
                    )
                )),
            "unproven refusal"
        );
        if case == "commit-timer" {
            ensure!(
                rejection["timer_fault"] == true
                    && rejection["word"] == 320
                    && rejection["distributor_changed"] == false,
                "wrong timer refusal"
            );
        }
        summary["refusal"] = json!(error);
    }
    Ok(summary)
}

pub(super) fn test(run: &Run) -> Result<Value> {
    let pin = private_dir().tempdir_in(&run.dir)?;
    let binary = pin.path().join("xtask");
    fs::copy("/proc/self/exe", &binary)?;
    let selected = std::env::var("AOS_INTEGRITY_CASE").ok();
    let mut trials = Vec::new();
    for case in CASES {
        if selected.as_deref().is_some_and(|name| name != case) {
            continue;
        }
        let mut cmd = Command::new(&binary);
        cmd.args(["qualify", "checkpoint-supervisor"])
            .env("AOS_FP_STORAGE", "transfer")
            .env("AOS_SUPERVISOR_PHASE", "storage")
            .env("AOS_FP_PRECOPY", "copy")
            .env("AOS_FP_SOURCE_RAM", "file")
            .env("AOS_FP_GATEWAY", "hold")
            .env(
                "AOS_FP_RECOVER",
                if matches!(case, "file" | "commit-map") {
                    "granted"
                } else {
                    "dual-reply"
                },
            )
            .env_remove("AOS_FP_PREBOOT");
        if case != "file" {
            cmd.env("AOS_FP_PREBOOT", case);
        }
        let mut child = run.launch(&mut cmd, case)?;
        let started = Instant::now();
        let status = loop {
            if let Some(s) = child.0.try_wait()? {
                break s;
            }
            ensure!(
                started.elapsed() < Duration::from_secs(480),
                "{case} timeout"
            );
            sleep(Duration::from_millis(100));
        };
        let log = fs::read_to_string(run.dir.join(format!("{case}.log")))?;
        let dir = Path::new(
            log.lines()
                .find_map(|s| s.strip_prefix("Qualification evidence: "))
                .context("missing receipt")?,
        )
        .canonicalize()?;
        ensure!(
            dir.parent() == run.dir.canonicalize()?.parent(),
            "foreign child"
        );
        let result: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
        ensure!(
            status.code() == Some(if case.starts_with("commit-") { 1 } else { 0 }),
            "unexpected {case} exit {status}"
        );
        let mut events = Vec::new();
        for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
            let mut row: Value = serde_json::from_str(&line?)?;
            if row["event"]["phase"].is_string() {
                events.push(row["event"].take());
            }
        }
        let mut row = verify(case, &result, &events).with_context(|| format!("checking {case}"))?;
        row["child"] = json!(dir.file_name().unwrap().to_string_lossy());
        run.event(row.clone())?;
        trials.push(row);
    }
    ensure!(!trials.is_empty(), "unknown AOS_INTEGRITY_CASE");
    Ok(json!({"complete_matrix":trials.len()==CASES.len(),"trials":trials}))
}

#[test]
fn refusal_requires_a_bound_probe_and_no_grant() {
    let cut = "a".repeat(64);
    let disk = "b".repeat(64);
    let result = json!({"suite":"checkpoint-supervisor","passed":false,
        "cleanup":{"children_remaining":0,"owner_lost":false,"scratch_removed":true},
        "error":"committed receiver state changed at word Some(320), distributor=false"});
    let mut events = vec![
        json!({"phase":"supervised-precopy","cut":cut}),
        json!({"phase":"fp-stage","pid":20,"recovery_readback":true}),
        json!({"phase":"fp-submit","pid":20}),
        json!({"phase":"commit","epoch":3,"activated":false,"cut":cut}),
        json!({"phase":"committed-disk-verified","pid":20,"disk_sha256":disk}),
        json!({"phase":"destination-readback","disk":disk,"point":"committed","probe_write_denied":true}),
        json!({"phase":"committed-state-rejected","pid":20,"cut":cut,"paused":true,"nic_idle":true,
            "timer_fault":true,"word":320,"distributor_changed":false}),
    ];
    let check = |rows: &[Value]| verify("commit-timer", &result, rows);
    assert!(check(&events).is_ok());
    for i in 0..events.len() {
        let mut partial = events.clone();
        partial.remove(i);
        assert!(check(&partial).is_err());
    }
    for (i, key, value) in [
        (6, "word", json!(321)),
        (6, "pid", json!(19)),
        (6, "cut", json!(disk)),
        (5, "probe_write_denied", json!(false)),
        (5, "disk", json!(cut)),
        (3, "epoch", json!(2)),
    ] {
        let mut wrong = events.clone();
        wrong[i][key] = value;
        assert!(check(&wrong).is_err());
    }
    events.swap(3, 4);
    assert!(check(&events).is_err());
    events.swap(3, 4);
    events.insert(4, json!({"phase":"destination-writer","pid":20,"cut":cut}));
    assert!(check(&events).is_err());
}

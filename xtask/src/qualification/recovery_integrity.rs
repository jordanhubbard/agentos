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

// Phase stamps come from the outer supervisor's monotonic clock. The
// receipt itself is timed at the socket, before its event is persisted.
fn timing(events: &[Value], evidence: &Value, mode: &str) -> Result<Value> {
    let find = |name: &str| -> Result<&Value> {
        let mut rows = events.iter().filter(|e| e["phase"] == name);
        let event = rows.next().with_context(|| format!("missing {name}"))?;
        ensure!(rows.next().is_none(), "duplicate {name}");
        Ok(event)
    };
    let staged = find("recovery-files-staged")?;
    let overlap = staged["overlap_us"].as_u64().context("missing overlap")?;
    let stage = find("fp-stage")?;
    let reused = find("preboot-reused")?;
    let copy = staged["copy_us"]
        .as_u64()
        .context("missing copy interval")?;
    let retire = staged["retire_us"]
        .as_u64()
        .context("missing retirement interval")?;
    ensure!(
        overlap > 0
            && overlap <= copy.min(retire)
            && staged["pin"].is_string()
            && evidence["mode"] == "granted"
            && staged["pin"] == evidence["manifest_sha256"]
            && staged["pid"] == stage["pid"]
            && staged["deferred_ram"] == stage["recovery_readback"]
            && staged["cut"] == evidence["cut"]
            && reused["cut"] == staged["cut"]
            && reused["children"][0] == stage["pid"]
            && staged["slot_revision"] == reused["slot_revision"],
        "unbound recovery staging or missing overlap"
    );
    let scan = find("receiver-scan")?;
    ensure!(
        scan["mode"] == mode
            && scan["frames"] == 256
            && scan["sha256"].is_string()
            && scan["sha256"] == evidence["export"]["ram_sha256"]
            && scan["expected"] == scan["sha256"]
            && scan["scan_us"].is_u64()
            && (mode == "file" && scan["qmp_us"].is_null()
                || mode == "compare-parallel" && scan["qmp_us"].is_u64()),
        "wrong recovery scan"
    );
    let ipc = &evidence["native_ipc"];
    let rounds = ipc["complete_rounds_min"]
        .as_u64()
        .context("missing IPC progress")?;
    ensure!(
        rounds > 0
            && ipc["malformed_denials_min"]
                == rounds.checked_mul(4).context("IPC count overflow")?
            && ipc["network_refusals_min"] == rounds,
        "incomplete native pressure"
    );
    let loss = find("storage-custody")?["loss_at_us"]
        .as_u64()
        .context("missing loss time")?;
    let callback = evidence["application_us"]
        .as_u64()
        .context("missing application time")?;
    let mut prior = 0;
    let mut windows = json!({});
    for (name, phase) in [
        ("custody_and_copy", "storage-custody"),
        ("staging", "fp-stage"),
        ("import", "fp-submit"),
        ("readback", "verified-before-activation"),
        ("ownership", "commit"),
        ("revalidation", "committed-ram-verified"),
        ("grant", "destination-writer"),
        ("activation", "dispatched"),
        ("guest", "application-receipt"),
    ] {
        let event = find(phase)?;
        let stamp = event["outer_us"]
            .as_u64()
            .and_then(|x| x.checked_sub(loss))
            .context("event before loss")?;
        let end = if name == "guest" {
            ensure!(
                stamp >= callback && event["elapsed_ms"] == callback / 1000,
                "inconsistent callback"
            );
            callback
        } else {
            stamp
        };
        windows[name] = json!(end
            .checked_sub(prior)
            .context("unordered recovery phases")?);
        prior = end;
    }
    Ok(
        json!({"windows_us":windows,"under_limit":callback<5_000_000,"ipc_rounds_min":rounds,
        "pipelined":stage["pipelined"]==true,"copy_us":copy,"retire_us":retire,"overlap_us":overlap,
        "reader":mode,"scan_us":scan["scan_us"],"qmp_us":scan["qmp_us"]}),
    )
}

fn admission(rows: &[Value], policy: &str) -> Result<Value> {
    ensure!(
        matches!(policy, "fixed" | "spread" | "eoi"),
        "invalid IRQ policy"
    );
    let probes: Vec<_> = rows.iter().filter(|r| r["phase"] == "source-irq").collect();
    ensure!(
        (1..=12).contains(&probes.len()),
        "missing or excess IRQ probes"
    );
    let first = probes[0]["request_us"]
        .as_u64()
        .context("missing request")?;
    let mut end = first;
    let mut occupied = 0;
    for (i, p) in probes.iter().enumerate() {
        let request = p["request_us"].as_u64().context("missing request")?;
        ensure!(request >= end, "overlapping IRQ probes");
        end = p["suspended_us"].as_u64().context("missing suspension")?;
        let accepted = i + 1 == probes.len();
        ensure!(
            p["attempt"] == i + 1
                && p["policy"] == policy
                && p["accepted"] == accepted
                && p["withheld"] == false
                && end >= request
                && p["span_us"] == end - first,
            "invalid IRQ probe"
        );
        if let Some(irqs) = p["irqs"].as_array() {
            ensure!(
                irqs.len() <= 4 && irqs.iter().all(Value::is_u64) && (!accepted || irqs.is_empty()),
                "invalid interrupt sample"
            );
            occupied += usize::from(!irqs.is_empty());
        } else {
            ensure!(
                !accepted && p["irqs"].is_null(),
                "missing final interrupt sample"
            );
        }
    }
    let mut result =
        json!({"policy":policy,"attempts":probes.len(),"occupied":occupied,"span_us":end-first});
    let mut steps = rows
        .iter()
        .filter(|r| r["phase"] == "timer-wait" || (policy == "eoi" && r["phase"] == "source-irq"));
    if policy == "eoi" {
        let mut generation = 0u64;
        let mut observed = 0u64;
        for (i, p) in probes.iter().enumerate() {
            ensure!(steps.next() == Some(*p), "reordered timer probe");
            if i + 1 == probes.len() {
                ensure!(
                    p["publication"] == 1 && p["timer_hint"] == 0,
                    "timer hint on accepted cut"
                );
            } else if p["publication"] == 0 {
                ensure!(
                    p["irqs"].is_null() && p["timer_hint"] == 0,
                    "invalid busy hint"
                );
            } else {
                generation += 1;
                let w = steps
                    .next()
                    .filter(|r| r["phase"] == "timer-wait")
                    .context("missing timer wait")?;
                let sample = &w["sample"];
                let running = w["running_us"].as_u64().context("missing resume")?;
                let begin = sample["begin_us"].as_u64().context("missing wait start")?;
                let finish = sample["end_us"].as_u64().context("missing wait end")?;
                let done = sample["observed"]
                    .as_bool()
                    .context("missing timer outcome")?;
                ensure!(
                    p["publication"] == 11
                        && p["irqs"].is_array()
                        && p["timer_hint"] == 2 * generation - 1
                        && w["attempt"] == i + 1
                        && sample["generation"] == generation
                        && sample["seen"] == 2 * generation - u64::from(!done)
                        && sample["polls"]
                            .as_u64()
                            .is_some_and(|n| (1..=160).contains(&n))
                        && p["suspended_us"].as_u64().unwrap() <= running
                        && running <= begin
                        && begin <= finish
                        && finish <= probes[i + 1]["request_us"].as_u64().unwrap()
                        && (done || finish - begin >= 150_000),
                    "unbound timer wait"
                );
                observed += u64::from(done);
            }
        }
        result["eoi"] = json!(observed);
        result["timeouts"] = json!(generation - observed);
    }
    ensure!(steps.next().is_none(), "extra timer wait");
    Ok(result)
}

fn clock_records(
    worker: &[Value],
    outer: &[Value],
    enabled: bool,
    intact: bool,
) -> Result<Option<Value>> {
    let mut source = None;
    let mut finish = None;
    for (rows, phase, target) in [
        (worker, "clock-start", &mut source),
        (outer, "clock-finish", &mut finish),
    ] {
        for (index, row) in rows.iter().enumerate() {
            if matches!(row["phase"].as_str(), Some("clock-start" | "clock-finish")) {
                ensure!(
                    row["phase"] == phase && target.replace(index).is_none(),
                    "unexpected clock sample"
                );
            }
        }
    }
    if !enabled {
        ensure!(
            source.is_none() && finish.is_none(),
            "unexpected clock evidence"
        );
        return Ok(None);
    }
    let i = source.context("missing source clock")?;
    ensure!(
        i >= 2
            && worker[i - 2]["phase"] == "timer-start"
            && worker[i - 1]["phase"] == "fp-armed"
            && worker
                .iter()
                .position(|r| r["phase"] == "fp-cut")
                .is_some_and(|cut| i < cut),
        "clock baseline out of order"
    );
    let initial = &worker[i]["stats"];
    guest_clock::baseline(initial)?;
    let mut report = json!({"start":initial});
    if intact {
        let j = finish.context("missing destination clock")?;
        ensure!(
            j > 0
                && outer[j - 1]["phase"] == "timer-reaped"
                && outer
                    .iter()
                    .position(|r| r["phase"] == "fp-result")
                    .is_some_and(|done| j < done),
            "clock finish out of order"
        );
        let last = &outer[j]["stats"];
        guest_clock::validate(initial, last)?;
        report["finish"] = last.clone();
    } else {
        ensure!(finish.is_none(), "clock completion after rejected import");
    }
    Ok(Some(report))
}

pub(super) fn timer_pressure(worker: &[Value], outer: &[Value], intact: bool) -> Result<Value> {
    let mut starts = worker.iter().filter(|r| r["phase"] == "timer-start");
    let mut results = outer
        .iter()
        .filter(|r| matches!(r["phase"].as_str(), Some("timer-progress" | "timer-reaped")));
    let mut pressure = worker
        .iter()
        .enumerate()
        .filter(|(_, r)| r["phase"] == "guest-page-pressure");
    let observed = pressure.next();
    ensure!(
        pressure.next().is_none() && !outer.iter().any(|r| r["phase"] == "guest-page-pressure"),
        "unexpected page evidence"
    );
    let Some(start) = starts.next() else {
        ensure!(observed.is_none(), "orphan page evidence");
        ensure!(results.next().is_none(), "orphan timer progress");
        clock_records(worker, outer, false, intact)?;
        return Ok(Value::Null);
    };
    let count = start["count"]
        .as_u64()
        .context("missing initial tick count")?;
    ensure!(
        starts.next().is_none()
            && start["sleep_us"] == 250
            && start["pid"].as_u64().is_some_and(|p| p > 1)
            && (1..1 << 20).contains(&count),
        "invalid timer start"
    );
    let mut summary = json!({"sleep_us":250,"pid":start["pid"],"initial":count});
    let clock = match start.get("clock") {
        None => false,
        Some(Value::Bool(true)) => true,
        Some(v) if v == "paced" || v == "pages" => true,
        _ => bail!("invalid timer clock mode"),
    };
    if let Some(samples) = clock_records(worker, outer, clock, intact)? {
        summary["clock"] = samples;
        if start["clock"] == "paced" || start["clock"] == "pages" {
            summary["clock"]["delay_loops"] = json!(65536);
        }
    }
    ensure!(
        observed.is_some() == (start["clock"] == "pages"),
        "page workload mismatch"
    );
    ensure!(
        start.get("nice").is_none() || (observed.is_some() && start["nice"] == 10),
        "invalid timer priority"
    );
    if let Some((i, event)) = observed {
        let pass = worker.get(i + 1).context("missing RAM refresh")?;
        let pages = pass["pages_written"]
            .as_u64()
            .context("missing refresh size")?;
        ensure!(
            worker[..i].iter().any(|r| r["phase"] == "clock-start")
                && !worker[..i].iter().any(|r| r["phase"] == "fp-cut")
                && event["round"] == 2
                && event["budget"] == 8192
                && event["limited"] == false
                && event["advancing_indices"] == 4096
                && event["min_generation_delta"]
                    .as_u64()
                    .is_some_and(|v| v > 0)
                && pass["phase"] == "ram-pass"
                && pass["round"] == 2
                && pass["direct"] == true
                && pass["frozen"] == false
                && (4096..=8192).contains(&pages)
                && pass["bytes_written"] == pages * 4096,
            "invalid guest page refresh"
        );
        let mut armed = worker.iter().filter(|r| r["phase"] == "fp-armed");
        let witness = armed.next().context("missing FP witness")?;
        let traced = witness["job_profile"] == "trace" && witness["nice"] == 0;
        let background = witness["job_profile"] == "background-plain" && witness["nice"] == 10;
        ensure!(
            armed.next().is_none()
                && (traced
                    || background
                    || (witness["job_profile"].is_null() && witness["nice"].is_null())),
            "unexpected page witness priority"
        );
        let mut finished = outer.iter().filter(|r| r["phase"] == "fp-result");
        if intact {
            let result = finished.next().context("missing page witness result")?;
            ensure!(
                result["nice"] == witness["nice"]
                    && result["job_profile"] == witness["job_profile"],
                "changed page witness priority"
            );
        }
        ensure!(finished.next().is_none(), "unexpected page witness result");
        summary["pages"] = json!({"refresh": pages,"advancing":4096,"min_generation_delta":event["min_generation_delta"]});
        if traced {
            let mut jobs = outer.iter().filter(|r| r["phase"] == "guest-job");
            if intact {
                let counters = &jobs.next().context("missing guest CPU trace")?["counters"];
                ensure!(
                    counters["schedstat"] == true
                        && counters["samples"].as_array().is_some_and(|s| s.len() == 3),
                    "missing guest scheduler readings"
                );
                summary["guest_job"] = counters.clone();
            }
            ensure!(jobs.next().is_none(), "unexpected guest CPU trace");
            summary["pages"]["fp_nice"] = json!(0);
        } else {
            ensure!(
                !outer.iter().any(|r| r["phase"] == "guest-job"),
                "unreported guest CPU trace"
            );
        }
        if background {
            summary["pages"]["fp_nice"] = json!(10);
        }
        if start["nice"] == 10 {
            ensure!(background, "timer priority requires background FP");
            summary["pages"]["timer_nice"] = json!(10);
        }
    }
    if intact {
        let progress = results.next().context("missing timer progress")?;
        let before = progress["before"]
            .as_u64()
            .context("missing resumed ticks")?;
        let after = progress["after"].as_u64().context("missing final ticks")?;
        let exit = results.next().context("missing timer exit")?;
        ensure!(
            progress["phase"] == "timer-progress"
                && progress["pid"] == start["pid"]
                && progress.get("nice") == start.get("nice")
                && count < before
                && before < after
                && after < 1 << 20
                && exit["phase"] == "timer-reaped"
                && exit["success"] == true,
            "invalid timer progress"
        );
        summary["resumed"] = json!(before);
        summary["final"] = json!(after);
    }
    ensure!(results.next().is_none(), "unexpected timer completion");
    Ok(summary)
}

// Cross-check the observations made by the worker and its successor.
// A rejected receiver may never supply a completed clock witness.
fn timer_evidence(dir: &Path, worker: &[Value], outer: &[Value], intact: bool) -> Result<Value> {
    let timer = timer_pressure(worker, outer, intact)?;
    let clock = &timer["clock"];
    let source = dir.join("worker/clock-start.console");
    let finish = dir.join("clock-finish.console");
    ensure!(
        source.try_exists()? == clock.is_object()
            && finish.try_exists()? == (clock.is_object() && intact),
        "inconsistent guest clock artifacts"
    );
    if clock.is_object() {
        let read = |path: &Path| -> Result<String> {
            let meta = path.symlink_metadata()?;
            ensure!(
                meta.is_file() && meta.len() <= 65536,
                "invalid clock console"
            );
            Ok(fs::read_to_string(path)?)
        };
        let start = read(&source)?;
        ensure!(
            guest_clock::parse(&start)? == clock["start"],
            "source clock evidence mismatch"
        );
        if intact {
            ensure!(
                read(&dir.join("clock-start.console"))? == start
                    && guest_clock::parse(&read(&finish)?)? == clock["finish"],
                "destination clock evidence mismatch"
            );
        }
    }
    Ok(timer)
}

fn read_events(dir: &Path) -> Result<Vec<Value>> {
    let mut events = Vec::new();
    for line in BufReader::new(File::open(dir.join("events.jsonl"))?).lines() {
        let mut row: Value = serde_json::from_str(&line?)?;
        if row["event"]["phase"].is_string()
            || row["event"]["receiver_period"].is_string()
            || row["event"]["released"] == true
        {
            let mut event = row["event"].take();
            event["outer_us"] = row["us"].take();
            events.push(event);
        }
    }

    Ok(events)
}

// Count the last per-device total once, even when capture took many
// attempts. Legacy traces do not contain either diagnostic.
fn source_observations(rows: &[Value]) -> Result<Option<Value>> {
    let probes: Vec<_> = rows.iter().filter(|e| e["phase"] == "source-irq").collect();
    if !probes
        .iter()
        .any(|p| p.get("timer_hint").is_some() || p.get("console_coalesced").is_some())
    {
        return Ok(None);
    }
    let guarded = probes[0].get("console_coalesced").is_some();
    let mut prior = 0u64;
    let mut console_slots = 0;
    let mut timer_slots = 0;
    for p in probes {
        ensure!(
            p["timer_hint"].is_u64() && p.get("console_coalesced").is_some() == guarded,
            "mixed source diagnostic versions"
        );
        if p["publication"] == 0 {
            ensure!(
                p["console_coalesced"].is_null() && p["irqs"].is_null(),
                "invalid busy counters"
            );
            continue;
        }
        let irqs = p["irqs"].as_array().context("missing IRQ list")?;
        console_slots += usize::from(irqs.contains(&json!(53)));
        timer_slots += usize::from(irqs.contains(&json!(27)));
        if guarded {
            let now = p["console_coalesced"]
                .as_u64()
                .context("missing console counter")?;
            ensure!(now >= prior, "console counter regressed");
            prior = now;
        }
    }
    Ok(Some(json!({"console_coalesced":guarded.then_some(prior),
        "console_occupied_samples":console_slots,"timer_occupied_samples":timer_slots})))
}

#[test]
fn console_counts_are_per_source() -> Result<()> {
    let mut probes = [
        json!({"phase":"source-irq","timer_hint":1,"publication":11,"irqs":[27,53],"console_coalesced":42}),
        json!({"phase":"source-irq","timer_hint":0,"publication":1,"irqs":[],"console_coalesced":43}),
    ];
    assert_eq!(
        source_observations(&probes)?,
        Some(json!({"console_coalesced":43,
        "console_occupied_samples":1,"timer_occupied_samples":1}))
    );
    probes[1]["console_coalesced"] = json!(41);
    assert!(source_observations(&probes).is_err());
    probes[1]
        .as_object_mut()
        .unwrap()
        .remove("console_coalesced");
    assert!(source_observations(&probes).is_err());
    Ok(())
}

// Replay the raw children. A parent summary alone cannot establish a deadline.
pub fn check_recovery_deadline(runs: &[PathBuf]) -> Result<()> {
    let mut cuts = std::collections::BTreeSet::new();
    let mut instances = std::collections::BTreeSet::new();
    let mut samples = Vec::new();
    let mut profile = None;
    let mut schedule = None;
    let mut pressure = None;
    let mut diagnostic_version = None;
    let mut cpu_profile = None;
    let mut sources = Vec::new();
    ensure!(runs.len() >= 2, "need at least two matrices");
    for root in runs {
        let root = root.canonicalize()?;
        let base = root.parent().context("missing evidence base")?;
        let parent: Value = serde_json::from_reader(File::open(root.join("result.json"))?)?;
        let trials = parent["evidence"]["trials"]
            .as_array()
            .context("missing trials")?;
        ensure!(
            parent["suite"] == "recovery-integrity"
                && parent["passed"] == true
                && parent["evidence"]["complete_matrix"] == true
                && trials.len() == CASES.len(),
            "incomplete matrix"
        );
        for (case, trial) in CASES.iter().copied().zip(trials) {
            let name = trial["child"].as_str().context("missing child")?;
            ensure!(
                name.starts_with("checkpoint-supervisor-") && !name.contains('/'),
                "invalid child"
            );
            let dir = base.join(name);
            ensure!(dir.canonicalize()? == dir, "redirected child");
            let raw: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
            let rows = read_events(&dir)?;
            let policy = trial["admission"]["policy"].as_str().unwrap_or("fixed");
            ensure!(
                *schedule.get_or_insert(policy.to_owned()) == policy,
                "mixed IRQ policies"
            );
            let worker = read_events(&dir.join("worker"))?;
            let timer = timer_evidence(&dir, &worker, &rows, matches!(case, "direct" | "file"))?;
            let load = (
                !timer.is_null(),
                timer["clock"].is_object(),
                timer["clock"]["delay_loops"].as_u64(),
                timer["pages"].is_object(),
                timer["pages"]["fp_nice"].as_i64(),
                timer["pages"]["timer_nice"].as_i64(),
            );
            ensure!(
                trial["timer"] == timer && *pressure.get_or_insert(load) == load,
                "changed or mixed timer pressure"
            );
            if !trial["admission"].is_null() || worker.iter().any(|e| e["phase"] == "source-irq") {
                ensure!(
                    trial["admission"] == admission(&worker, policy)?,
                    "changed IRQ receipt"
                );
            }
            let diagnostic = source_observations(&worker)?;
            let version = diagnostic.as_ref().map(|v| v["console_coalesced"].is_u64());
            ensure!(
                *diagnostic_version.get_or_insert(version) == version,
                "mixed source diagnostic versions"
            );
            if let Some(observation) = diagnostic {
                sources.push(json!({"case":case,"child":name,"admission":trial["admission"],"observed":observation}));
            }
            let actual = verify(case, &raw, &rows).with_context(|| format!("{name} {case}"))?;
            ensure!(
                trial["case"] == case
                    && trial["pid"] == actual["pid"]
                    && trial["cut"] == actual["cut"]
                    && cuts.insert(actual["cut"].as_str().context("empty cut")?.to_owned()),
                "changed or reused cut"
            );
            let id = rows
                .iter()
                .find(|r| r["phase"] == "gateway-held")
                .and_then(|r| r["instance"].as_str())
                .context("no gateway identity")?;
            ensure!(
                id.len() == 16 && instances.insert(id.to_owned()),
                "repeated recovery instance"
            );
            if !matches!(case, "direct" | "file") {
                continue;
            }
            let e = &raw["evidence"];
            let cpu = handoff::replay_cpu(&dir, e)?;
            ensure!(
                *cpu_profile.get_or_insert(cpu.is_object()) == cpu.is_object(),
                "mixed receiver CPU instrumentation"
            );
            if timer["pages"].is_object() {
                ensure!(
                    timer["guest_job"] == e["guest_job"],
                    "changed guest CPU trace"
                );
            }
            let period = trial["period"].as_str().context("missing period")?;
            ensure!(
                matches!(period, "seven" | "seven-vmm" | "seven-refill")
                    && e["instance"] == id
                    && e["export"] == e["readback"]
                    && e["cut"] == trial["cut"]
                    && rows.iter().any(|r| r["receiver_period"] == period
                        && r["short_vcpu"] == false
                        && r["short_monitor_only"] == (period != "seven")
                        && if period == "seven-refill" {
                            r["guest_extra_refills"] == 56 && r["extra_sc_bytes"] == 8064
                        } else {
                            r["guest_extra_refills"].is_null() || r["guest_extra_refills"] == 0
                        }),
                "different guest or period"
            );
            let mode = trial["timing"]["reader"]
                .as_str()
                .context("missing scan mode")?;
            let observed = timing(&rows, e, mode)?;
            let key = (
                period.to_owned(),
                mode.to_owned(),
                observed["pipelined"] == true,
            );
            ensure!(
                profile.get_or_insert(key.clone()) == &key,
                "mixed recovery profiles"
            );
            ensure!(
                trial["application_us"] == actual["application_us"]
                    && trial["timing"]["under_limit"] == observed["under_limit"],
                "changed deadline evidence"
            );
            samples.push(json!({"case":case,"instance":id,"child":name,"application_us":actual["application_us"],"timing":observed}));
            if cpu.is_object() {
                samples.last_mut().unwrap()["receiver_cpu"] = cpu;
            }
            if timer["guest_job"].is_object() {
                samples.last_mut().unwrap()["guest_job"] = timer["guest_job"].clone();
            }
            if timer["pages"].is_object() {
                samples.last_mut().unwrap()["pages"] = timer["pages"].clone();
            }
            if timer["clock"].is_object() {
                samples.last_mut().unwrap()["clock"] = timer["clock"].clone();
            }
        }
    }
    let pass = samples.iter().all(|s| s["timing"]["under_limit"] == true);
    let mut report = json!({"matrices":runs.len(),"cuts":cuts.len(),"profile":profile,
        "limit_us":5_000_000,"passed":pass,"samples":samples});
    if !sources.is_empty() {
        report["sources"] = json!(sources);
    }
    println!("{report}");
    ensure!(pass, "recovery callback at or over five seconds");
    Ok(())
}

fn cancelled(dir: &Path, result: &Value) -> Result<Value> {
    let rows = read_events(&dir.join("worker"))?;
    let outer = read_events(dir)?;
    ensure!(result["suite"] == "checkpoint-supervisor" && result["passed"] == false
        && result["error"] == "supervisor exited before barrier"
        && result["cleanup"]["scratch_removed"] == true
        && result["cleanup"]["children_remaining"] == 0
        && result["cleanup"]["owner_lost"] == false
        && fs::read_to_string(dir.join("supervisor.stderr"))?.lines()
            .any(|s|s=="Error: no eligible FP cut, source checked and reservation cancelled"),
        "unrelated supervisor failure");
    ensure!(
        !rows.iter().chain(&outer).any(|e| matches!(
            e["phase"].as_str(),
            Some("fp-sealed" | "supervised-precopy" | "commit" | "destination-writer" | "staged")
        )),
        "cancelled source escaped"
    );
    let mut attempts = 0;
    let mut withheld = 0;
    let mut resumed = 0;
    let mut milestones = Vec::new();
    for r in &rows {
        match r["phase"].as_str() {
            Some("source-irq") => {
                attempts += 1;
                ensure!(
                    r["policy"] == "withhold"
                        && r["attempt"] == attempts
                        && r["accepted"] == false
                        && attempts == resumed + 1,
                    "bad withheld attempt"
                );
                if r["withheld"] == true {
                    ensure!(r["irqs"] == json!([]), "occupied withheld sample");
                    withheld += 1;
                }
            }
            Some("fp-retry") => {
                resumed += 1;
                ensure!(
                    r["attempt"] == resumed
                        && resumed == attempts
                        && r["running_us"].as_u64().context("missing resume")?
                            >= r["resume_us"].as_u64().context("missing resume request")?,
                    "missing source resume"
                );
            }
            Some("replica-cancelled") if r["sealed"] == false && resumed == 12 => {
                milestones.push("replica")
            }
            Some("fp-source-resumed") if r["attempts"] == 12 => milestones.push("source"),
            Some("fp-result")
                if r["matched"] == true
                    && r["expected"].is_string()
                    && r["expected"] == r["observed"] =>
            {
                milestones.push("witness")
            }
            Some("storage-revoked")
                if r["retained_denied"] == json!(["write", "flush", "read", "reconnect"]) =>
            {
                milestones.push("revoked")
            }
            Some("cancelled-storage-revoked") if r["after_source_exit"] == true => {
                milestones.push("exit")
            }
            None if r["released"] == true && r["slot"] == 3 => milestones.push("released"),
            _ => {}
        }
    }
    ensure!(
        attempts == 12
            && resumed == 12
            && withheld > 0
            && milestones == ["replica", "source", "witness", "revoked", "exit", "released"],
        "incomplete source cancellation"
    );
    Ok(
        json!({"case":"irq-cancel","complete_matrix":false,"attempts":attempts,"withheld":withheld,
        "resumed":resumed,"checked":milestones,"child":dir.file_name().unwrap().to_string_lossy()}),
    )
}

pub(super) fn test(run: &Run) -> Result<Value> {
    let pin = private_dir().tempdir_in(&run.dir)?;
    let binary = pin.path().join("xtask");
    fs::copy("/proc/self/exe", &binary)?;
    let selected = std::env::var("AOS_INTEGRITY_CASE").ok();
    let reader = std::env::var("AOS_RECOVERY_SCAN").ok();
    let period = std::env::var("AOS_RECEIVER_PERIOD").unwrap_or_else(|_| "seven".into());
    if reader.is_some() {
        ensure!(
            matches!(period.as_str(), "seven" | "seven-vmm" | "seven-refill"),
            "timed recovery requires seven, seven-vmm or seven-refill"
        );
    }
    let fin_loss = std::env::var_os("AOS_RECOVERY_FIN");
    if let Some(mode) = &fin_loss {
        ensure!(
            mode == "drop-ack" && selected.as_deref() == Some("direct") && reader.is_some(),
            "FIN fault requires timed direct recovery"
        );
    }
    let cancel = selected.as_deref() == Some("irq-cancel");
    if cancel {
        ensure!(
            reader.is_some() && std::env::var_os("AOS_RECOVERY_IRQ").is_none(),
            "irq-cancel requires a timed profile and sets its own IRQ policy"
        );
    }
    let mut trials = Vec::new();
    for case in CASES {
        if !cancel && selected.as_deref().is_some_and(|name| name != case) {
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
        if reader.is_some() {
            cmd.env("AOS_RECEIVER_PERIOD", &period)
                .env("AOS_RECEIVER_IPC", "1");
            if matches!(case, "file" | "direct") {
                cmd.env("AOS_FP_RECOVER", "granted").env(
                    "AOS_FP_PREBOOT",
                    if case == "file" { "1" } else { "direct" },
                );
            }
        }
        if cancel {
            cmd.env("AOS_RECOVERY_IRQ", "withhold");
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
        if cancel {
            ensure!(
                status.code() == Some(1),
                "unexpected cancellation exit {status}"
            );
            return cancelled(&dir, &result);
        }
        ensure!(
            status.code() == Some(if case.starts_with("commit-") { 1 } else { 0 }),
            "unexpected {case} exit {status}"
        );
        let events = read_events(&dir)?;
        let mut row = verify(case, &result, &events).with_context(|| format!("checking {case}"))?;
        if let Some(mode) = reader
            .as_deref()
            .filter(|_| matches!(case, "direct" | "file"))
        {
            row["period"] = json!(period);
            row["timing"] = timing(&events, &result["evidence"], mode)?;
        }
        if fin_loss.is_some() {
            let tail = &result["evidence"]["relay"]["intervals_us"]["download_tail"];
            ensure!(
                tail["fin_ack_dropped"] == true
                    && tail["fin_retry_us"].as_u64().is_some_and(|n| n > 0),
                "missing verified FIN retransmission"
            );
            row["download_tail"] = tail.clone();
        }
        let worker = read_events(&dir.join("worker"))?;
        let timer = timer_evidence(&dir, &worker, &events, matches!(case, "direct" | "file"))?;
        ensure!(
            timer.is_null() == std::env::var_os("AOS_RECOVERY_TIMER").is_none()
                && timer["clock"].is_object() == guest_clock::supervised()
                && (timer["clock"]["delay_loops"] == 65536) == guest_clock::paced()
                && timer["pages"].is_object() == guest_clock::pages()
                && (timer["pages"]["fp_nice"] == 10) == guest_clock::background()
                && (timer["pages"]["timer_nice"] == 10) == guest_clock::workers(),
            "missing requested timer pressure"
        );
        if timer["pages"].is_object() && matches!(case, "direct" | "file") {
            let cpu = handoff::replay_cpu(&dir, &result["evidence"])?;
            ensure!(
                cpu.is_object() == std::env::var_os("AOS_RECEIVER_CPU").is_some()
                    && timer["guest_job"] == result["evidence"]["guest_job"]
                    && timer["guest_job"].is_object()
                        == (std::env::var("AOS_FP_JOB").as_deref() == Ok("trace")),
                "missing requested scheduling measurements"
            );
        }
        if !timer.is_null() {
            row["timer"] = timer;
        }
        row["admission"] = admission(
            &worker,
            &std::env::var("AOS_RECOVERY_IRQ").unwrap_or_else(|_| "fixed".into()),
        )?;
        row["child"] = json!(dir.file_name().unwrap().to_string_lossy());
        run.event(row.clone())?;
        trials.push(row);
    }
    ensure!(!trials.is_empty(), "unknown AOS_INTEGRITY_CASE");
    let complete = trials.len() == CASES.len();
    let deadline = (complete && reader.is_some()).then(|| {
        trials
            .iter()
            .take(2)
            .all(|row| row["timing"]["under_limit"] == true)
    });
    Ok(json!({"complete_matrix":complete,"both_callbacks_under_limit":deadline,"trials":trials}))
}

#[test]
fn recovery_timer_requires_same_live_child_and_clean_exit() -> Result<()> {
    let initial = [json!({"phase":"timer-start","sleep_us":250,"pid":12,"count":10})];
    let final_rows = [
        json!({"phase":"timer-progress","pid":12,"before":20,"after":30}),
        json!({"phase":"timer-reaped","success":true}),
    ];
    assert_eq!(timer_pressure(&initial, &final_rows, true)?["final"], 30);
    assert_eq!(timer_pressure(&initial, &[], false)?["initial"], 10);
    assert!(timer_pressure(&initial, &final_rows, false).is_err());
    assert!(timer_pressure(&[], &final_rows, true).is_err());
    assert!(timer_pressure(&initial, &final_rows[..1], true).is_err());
    for (i, key, v) in [
        (0, "pid", json!(13)),
        (0, "before", json!(10)),
        (0, "after", json!(20)),
        (0, "after", json!(1048576)),
        (1, "success", json!(false)),
    ] {
        let mut changed = final_rows.clone();
        changed[i][key] = v;
        assert!(timer_pressure(&initial, &changed, true).is_err());
    }
    Ok(())
}

#[test]
fn timer_wait_must_match_the_resume_and_next_probe() -> Result<()> {
    let mut rows = [
        json!({"phase":"source-irq","policy":"eoi","attempt":1,"irqs":[27],
            "timer_hint":1,"publication":11,"accepted":false,"withheld":false,"request_us":1,"suspended_us":2,"span_us":1}),
        json!({"phase":"timer-wait","attempt":1,"running_us":3,"sample":{
            "generation":1,"observed":true,"seen":2,"polls":1,"begin_us":4,"end_us":6}}),
        json!({"phase":"source-irq","policy":"eoi","attempt":2,"irqs":[],
            "timer_hint":0,"publication":1,"accepted":true,"withheld":false,"request_us":160000,"suspended_us":160002,"span_us":160001}),
    ];
    assert_eq!(admission(&rows, "eoi")?["eoi"], 1);
    for (field, value) in [
        ("seen", json!(1)),
        ("generation", json!(2)),
        ("polls", json!(161)),
        ("begin_us", json!(2)),
        ("end_us", json!(160001)),
    ] {
        let mut bad = rows.clone();
        bad[1]["sample"][field] = value;
        assert!(admission(&bad, "eoi").is_err());
    }
    for i in [0, 2] {
        let mut bad = rows.clone();
        bad.swap(1, i);
        assert!(admission(&bad, "eoi").is_err());
    }
    rows[1]["sample"]["seen"] = json!(1);
    rows[1]["sample"]["observed"] = json!(false);
    assert!(admission(&rows, "eoi").is_err());
    rows[1]["sample"]["end_us"] = json!(150004);
    assert_eq!(admission(&rows, "eoi")?["timeouts"], 1);
    rows[2]["timer_hint"] = json!(2);
    assert!(admission(&rows, "eoi").is_err());
    Ok(())
}

#[test]
fn admission_requires_an_ordered_empty_final_sample() -> Result<()> {
    let rows = [
        json!({"phase":"source-irq","policy":"spread","attempt":1,"irqs":[27,36],
            "accepted":false,"withheld":false,"request_us":10,"suspended_us":22,"span_us":12}),
        json!({"phase":"source-irq","policy":"spread","attempt":2,"irqs":[],
            "accepted":true,"withheld":false,"request_us":28,"suspended_us":40,"span_us":30}),
    ];
    assert_eq!(
        admission(&rows, "spread")?,
        json!({"policy":"spread","attempts":2,"occupied":1,"span_us":30})
    );
    assert!(admission(&rows, "fixed").is_err());
    assert!(admission(&rows[..1], "spread").is_err());
    for (field, value) in [
        ("attempt", json!(3)),
        ("irqs", json!([27])),
        ("irqs", Value::Null),
        ("request_us", json!(21)),
        ("span_us", json!(31)),
        ("withheld", json!(true)),
    ] {
        let mut bad = rows.clone();
        bad[1][field] = value;
        assert!(admission(&bad, "spread").is_err(), "{field}");
    }
    Ok(())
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

#[test]
fn timing_requires_matched_staging_and_a_strict_deadline() -> Result<()> {
    let mut events = vec![
        json!({"phase":"storage-custody","loss_at_us":100,"outer_us":200}),
        json!({"phase":"recovery-files-staged","copy_us":60,"retire_us":40,"overlap_us":30,
            "slot_revision":7,"pid":31,"cut":"cut","pin":"pin","deferred_ram":true}),
        json!({"phase":"preboot-reused","slot_revision":7,"cut":"cut","children":[31,32]}),
        json!({"phase":"fp-stage","outer_us":300,"recovery_readback":true,"pid":31}),
        json!({"phase":"fp-submit","outer_us":400}),
        json!({"phase":"receiver-scan","mode":"file","expected":"hash","sha256":"hash","frames":256,"scan_us":40,"qmp_us":null}),
        json!({"phase":"verified-before-activation","outer_us":500}),
        json!({"phase":"commit","outer_us":600}),
        json!({"phase":"committed-ram-verified","outer_us":700}),
        json!({"phase":"destination-writer","outer_us":800}),
        json!({"phase":"dispatched","outer_us":900}),
        json!({"phase":"application-receipt","outer_us":5_000_200,"elapsed_ms":5000}),
    ];
    let mut evidence = json!({"application_us":5_000_000,"mode":"granted","cut":"cut","manifest_sha256":"pin",
        "export":{"ram_sha256":"hash"},"native_ipc":{"complete_rounds_min":1,"malformed_denials_min":4,"network_refusals_min":1}});
    let sample = timing(&events, &evidence, "file")?;
    assert_eq!(sample["under_limit"], false);
    assert_eq!(sample["windows_us"]["guest"], 4_999_200);
    evidence["application_us"] = json!(4_999_999);
    events.last_mut().unwrap()["elapsed_ms"] = json!(4999);
    assert_eq!(timing(&events, &evidence, "file")?["under_limit"], true);
    for (i, key, value) in [
        (1, "overlap_us", json!(41)),
        (1, "pin", json!("other")),
        (1, "deferred_ram", json!(false)),
        (2, "children", json!([32, 31])),
        (4, "outer_us", json!(201)),
        (5, "sha256", json!("changed")),
        (11, "outer_us", json!(5_000_000)),
    ] {
        let mut wrong = events.clone();
        wrong[i][key] = value;
        assert!(timing(&wrong, &evidence, "file").is_err());
    }
    evidence["native_ipc"]["complete_rounds_min"] = json!(u64::MAX);
    assert!(timing(&events, &evidence, "file").is_err());
    Ok(())
}

#[test]
fn supervised_clock_requires_ordered_matching_snapshots() -> Result<()> {
    let start = json!({"first_ns":10,"last_ns":265,"samples":256,"max_gap_ns":1,"backwards":0});
    let end = json!({"first_ns":10,"last_ns":810,"samples":700,"max_gap_ns":10,"backwards":0});
    let worker = [
        json!({"phase":"timer-start","sleep_us":250,"pid":12,"count":10,"clock":true}),
        json!({"phase":"fp-armed"}),
        json!({"phase":"clock-start","stats":start}),
        json!({"phase":"fp-cut"}),
    ];
    let outer = [
        json!({"phase":"timer-progress","pid":12,"before":20,"after":30}),
        json!({"phase":"timer-reaped","success":true}),
        json!({"phase":"clock-finish","stats":end}),
        json!({"phase":"fp-result"}),
    ];
    assert_eq!(
        timer_pressure(&worker, &outer, true)?["clock"],
        json!({"start":start,"finish":end})
    );
    assert_eq!(
        timer_pressure(&worker, &[], false)?["clock"],
        json!({"start":start})
    );
    assert!(timer_pressure(&worker, &outer[2..], false).is_err());
    let mut paced = worker.clone();
    paced[0]["clock"] = json!("paced");
    assert_eq!(
        timer_pressure(&paced, &outer, true)?["clock"]["delay_loops"],
        65536
    );
    let mut pages = paced.to_vec();
    pages[0]["clock"] = json!("pages");
    assert!(timer_pressure(&pages, &outer, true).is_err());
    pages.insert(3,json!({"phase":"guest-page-pressure","round":2,"budget":8192,"limited":false,"advancing_indices":4096,"min_generation_delta":1}));
    pages.insert(4,json!({"phase":"ram-pass","round":2,"direct":true,"frozen":false,"pages_written":4096,"bytes_written":16777216}));
    assert_eq!(
        timer_pressure(&pages, &outer, true)?["pages"]["refresh"],
        4096
    );
    for (i, key, value) in [
        (0, "clock", json!("paced")),
        (3, "advancing_indices", json!(4095)),
        (3, "min_generation_delta", json!(0)),
        (3, "limited", json!(true)),
        (4, "bytes_written", json!(0)),
        (4, "frozen", json!(true)),
    ] {
        let mut bad = pages.clone();
        bad[i][key] = value;
        assert!(timer_pressure(&bad, &outer, true).is_err());
    }
    let mut low = pages.clone();
    let mut done = outer.clone();
    for row in [&mut low[1], &mut done[3]] {
        row["nice"] = json!(10);
        row["job_profile"] = json!("background-plain");
    }
    assert_eq!(timer_pressure(&low, &done, true)?["pages"]["fp_nice"], 10);
    assert!(timer_pressure(&low, &outer, true).is_err());
    assert!(timer_pressure(&pages, &done, true).is_err());
    assert!(timer_pressure(&low, &[], false).is_ok());
    low[0]["nice"] = json!(10);
    assert!(timer_pressure(&low, &done, true).is_err());
    done[0]["nice"] = json!(10);
    assert_eq!(
        timer_pressure(&low, &done, true)?["pages"]["timer_nice"],
        10
    );
    paced[0]["clock"] = json!("unknown");
    assert!(timer_pressure(&paced, &outer, true).is_err());
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    fs::create_dir(dir.join("worker"))?;
    let raw = |a, b, c, d| format!("clock-{a:016x}{b:016x}{c:016x}{d:016x}{:016x}\n", 0);
    let baseline = raw(10, 265, 256, 1);
    fs::write(dir.join("worker/clock-start.console"), &baseline)?;
    timer_evidence(dir, &worker, &[], false)?;
    fs::write(dir.join("clock-start.console"), &baseline)?;
    assert!(timer_evidence(dir, &worker, &outer, true).is_err());
    fs::write(dir.join("clock-finish.console"), raw(10, 810, 700, 10))?;
    timer_evidence(dir, &worker, &outer, true)?;
    assert!(timer_evidence(dir, &worker, &[], false).is_err());
    fs::write(dir.join("clock-finish.console"), raw(10, 811, 700, 10))?;
    assert!(timer_evidence(dir, &worker, &outer, true).is_err());
    assert!(timer_pressure(&worker, &outer[..2], true).is_err());
    let mut changed = worker.to_vec();
    changed.swap(2, 3);
    assert!(timer_pressure(&changed, &outer, true).is_err());
    changed.swap(2, 3);
    changed[0].as_object_mut().unwrap().remove("clock");
    assert!(timer_pressure(&changed, &outer, true).is_err());
    let mut changed = outer.to_vec();
    changed.push(outer[2].clone());
    assert!(timer_pressure(&worker, &changed, true).is_err());
    for (k, v) in [
        ("backwards", 1),
        ("first_ns", 11),
        ("samples", 512),
        ("max_gap_ns", 546),
    ] {
        let mut bad = outer.clone();
        bad[2]["stats"][k] = json!(v);
        assert!(timer_pressure(&worker, &bad, true).is_err());
    }
    Ok(())
}

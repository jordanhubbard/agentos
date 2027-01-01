// SPDX-License-Identifier: BSD-2-Clause
//! Cross-check held-write stops on the guest controller's own clock.
use super::*;

// Validate the guest transcript before copying its measurements to the
// resource controller. All markers here use the same Run clock.
fn readbacks(entries: &[Value]) -> Result<()> {
    let marker = |phase: &str| -> Result<u64> {
        let mut hits = entries.iter().filter(|r| {
            let event = &r["event"];
            event["phase"] == phase && (phase != "source-irq" || event["accepted"] == true)
        });
        let at = hits
            .next()
            .and_then(|r| r["us"].as_u64())
            .with_context(|| format!("missing readback marker {phase}"))?;
        ensure!(hits.next().is_none(), "duplicate readback marker {phase}");
        Ok(at)
    };
    for (start, phase) in [
        ("source-irq", "stop-read"),
        ("source-reaped", "fence-read"),
        ("fp-verified", "receiver-scan"),
    ] {
        // Trial replay separately requires the events for the selected
        // profile. Sequential receiver scans have no joined duration.
        let Some(row) = entries.iter().find(|r| r["event"]["phase"] == phase) else {
            continue;
        };
        let event = &row["event"];
        if phase == "receiver-scan" && event.get("total_us").is_none() {
            continue;
        }
        let span = marker(phase)?
            .checked_sub(marker(start)?)
            .context("readback time regressed")?;
        // Subtracting truncated timestamps cannot understate the
        // truncated duration of a contained interval.
        ensure!(
            event["total_us"].as_u64().is_some_and(|n| n <= span),
            "{phase} exceeds controller interval"
        );
        if phase == "stop-read" {
            // Both events occur inside stop(). Their difference can
            // exceed its truncated duration by one microsecond.
            let gap = marker("storage-revoked")?
                .checked_sub(marker("held-write-verified")?)
                .context("revocation time regressed")?;
            ensure!(
                event["stop_us"]
                    .as_u64()
                    .is_some_and(|n| gap <= n.saturating_add(1)),
                "revocation exceeds stop worker interval"
            );
        }
    }
    Ok(())
}

// Context replay checks why a cut was refused. Bind the IRQ sample
// between that decision and its retry (or the final frozen state).
pub(super) fn stops(entries: &[Value], stop: &Value) -> Result<()> {
    let mut samples = entries
        .iter()
        .map(|entry| &entry["event"])
        .filter(|e| {
            matches!(
                e["phase"].as_str(),
                Some(
                    "source-write-held"
                        | "fp-cut"
                        | "source-irq"
                        | "fp-retry"
                        | "held-write-verified"
                )
            )
        })
        .peekable();
    fn next<'a>(samples: &mut impl Iterator<Item = &'a Value>, phase: &str) -> Result<&'a Value> {
        samples
            .next()
            .filter(|v| v["phase"] == phase)
            .with_context(|| format!("expected held stop event {phase}"))
    }
    next(&mut samples, "source-write-held")?;
    let mut first = None;
    for attempt in 1..=12 {
        let cut = samples.next_if(|e| e["phase"] == "fp-cut");
        let irq = next(&mut samples, "source-irq")?;
        let request = irq["request_us"].as_u64().context("missing IRQ request")?;
        let suspended = irq["suspended_us"]
            .as_u64()
            .context("missing IRQ suspension")?;
        let begin = *first.get_or_insert(request);
        let accepted = cut.is_some_and(|v| v["state"] == 1);
        ensure!(
            irq["attempt"] == attempt
                && irq["policy"] == "fixed"
                && irq["withheld"] == false
                && irq["accepted"] == accepted
                && begin <= request
                && request <= suspended
                && irq["span_us"] == suspended - begin,
            "inconsistent source IRQ timing"
        );
        if let Some(v) = cut {
            ensure!(
                v["attempt"] == attempt
                    && v["state"] == irq["publication"]
                    && irq["irqs"]
                        .as_array()
                        .is_some_and(|a| v["occupied"] == a.len()),
                "wrong source IRQ cut"
            );
        } else {
            ensure!(
                irq["publication"] == 0 && irq.get("irqs") == Some(&Value::Null),
                "invalid held write IRQ sample"
            );
        }
        if accepted {
            ensure!(
                stop["request_us"] == request && stop["suspended_us"] == suspended,
                "accepted IRQ differs from final stop"
            );
            next(&mut samples, "held-write-verified")?;
            ensure!(samples.next().is_none(), "extra held stop event");
            return readbacks(entries);
        }
        let retry = next(&mut samples, "fp-retry")?;
        ensure!(
            retry["busy"] == cut.is_none()
                && retry["attempt"] == attempt
                && retry["request_us"] == request
                && retry["suspended_us"] == suspended,
            "source IRQ differs from retry"
        );
    }
    bail!("missing accepted IRQ")
}

// Run events and cut-relative samples use the same monotonic clock but
// different origins. Intersect bounds on floor(cut_start - run_start)
// in microseconds. Adding two truncated durations can carry one us.
fn check_origin(entries: &[Value], submit: u64) -> Result<()> {
    let mut earliest = 0;
    let mut latest = u64::MAX;
    let mut before_request = None;
    let mut irq = None;
    for row in entries {
        let v = &row["event"];
        let at = || row["us"].as_u64().context("missing event time");
        let sample = |key: &str| v[key].as_u64().with_context(|| format!("missing {key}"));
        let before = |t: u64, elapsed: u64| t.saturating_sub(elapsed).saturating_sub(1);
        let after =
            |t: u64, elapsed: u64| t.checked_sub(elapsed).context("event precedes cut sample");
        match v["phase"].as_str() {
            Some("context-backoff") => earliest = earliest.max(at()?),
            Some("source-write-held") => {
                latest = latest.min(at()?);
                before_request = Some(at()?);
            }
            Some("source-irq") => {
                let prior = before_request.take().context("missing hold or retry")?;
                earliest = earliest.max(before(prior, sample("request_us")?));
                latest = latest.min(after(at()?, sample("suspended_us")?)?);
                irq = Some(at()?);
            }
            Some("fp-retry") => {
                earliest = earliest.max(before(
                    irq.take().context("missing IRQ")?,
                    sample("resume_us")?,
                ));
                let completed = if v["drain"].is_null() {
                    sample("running_us")?
                } else {
                    v["drain"]["end_us"].as_u64().context("missing drain end")?
                };
                latest = latest.min(after(at()?, completed)?);
                before_request = Some(at()?);
            }
            Some("dispatched") => earliest = earliest.max(before(at()?, submit)),
            _ => continue,
        }
        ensure!(
            earliest <= latest,
            "inconsistent cut origin at {}",
            v["phase"]
        );
    }
    Ok(())
}

// Elapsed gaps between transcript events, including recording costs.
// Never subtract an outer management timestamp from an inner event.
pub(super) fn dispatch(entries: &[Value], budget: &Value) -> Result<Value> {
    let mut result = json!({});
    let mut previous = None;
    let mut suspension = None;
    let mut first = None;
    for phase in [
        "source-write-held",
        "source-irq",
        "held-write-verified",
        "storage-revoked",
        "stop-read",
        "source-reaped",
        "fence-read",
        "import-buffers-verified",
        "wrong_volume_rejected",
        "frequency_mismatch_rejected",
        "fp-verified",
        "receiver-scan",
        "validation-ready",
        "commit",
        "destination-writer",
        "standby-linked",
        "dispatched",
    ] {
        let mut hits = entries.iter().filter(|e| {
            let v = &e["event"];
            match phase {
                "wrong_volume_rejected" | "frequency_mismatch_rejected" => v[phase] == true,
                "source-irq" => v["phase"] == phase && v["accepted"] == true,
                _ => v["phase"] == phase,
            }
        });
        let entry = hits
            .next()
            .with_context(|| format!("missing dispatch marker {phase}"))?;
        let at = entry["us"]
            .as_u64()
            .with_context(|| format!("missing dispatch marker {phase}"))?;
        ensure!(hits.next().is_none(), "duplicate dispatch marker {phase}");
        if phase == "source-irq" {
            suspension = Some((
                at,
                entry["event"]["suspended_us"]
                    .as_u64()
                    .context("missing suspension")?,
            ));
        }
        if let Some(start) = previous {
            result[phase] = json!(at.checked_sub(start).context("dispatch time regressed")?);
        }
        first.get_or_insert(at);
        previous = Some(at);
    }
    let end = previous.context("no dispatch")?;
    let span = end - first.context("no hold")?;
    // The held event is recorded after cut-loop entry. Dispatch is
    // recorded before relay submission. Allow one us for truncation.
    let submit = budget["cut_to_submit"]
        .as_u64()
        .context("missing cut interval")?;
    check_origin(entries, submit)?;
    let limit = submit.saturating_add(1);
    ensure!(span <= limit, "held dispatch exceeds submission interval");
    // The IRQ observation follows the suspend acknowledgement, so
    // its remaining time to dispatch must fit after that acknowledgement.
    let (irq, suspended) = suspension.context("missing accepted IRQ")?;
    ensure!(
        suspended.checked_add(end - irq).is_some_and(|t| t <= limit),
        "dispatch after suspension exceeds submission interval"
    );
    result["held_to_dispatch"] = json!(span);
    Ok(result)
}

#[test]
fn bind_accepted_and_retried_suspensions() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/guest-period/b1/guest");
    let mut entries = fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    let result: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let stop = &result["evidence"]["final_stop"];
    stops(&entries, stop)?;
    let mut skew = stop.clone();
    for key in ["suspended_us", "activation_us"] {
        skew[key] = json!(stop[key].as_u64().unwrap() + 1);
    }
    check_stop(
        &skew,
        result["evidence"]["execution"]["dispatch_ms"]
            .as_u64()
            .unwrap(),
    )?;
    assert!(stops(&entries, &skew).is_err());
    let irq: Vec<_> = entries
        .iter()
        .enumerate()
        .filter_map(|(i, e)| (e["event"]["phase"] == "source-irq").then_some(i))
        .collect();
    assert_eq!(irq.len(), 3);
    for &i in &irq {
        let mut copy = entries.clone();
        copy.remove(i);
        assert!(stops(&copy, stop).is_err());
        copy.insert(i, entries[i].clone());
        copy.insert(i, entries[i].clone());
        assert!(stops(&copy, stop).is_err());
    }
    for (i, field, value) in [
        (0, "publication", json!(1)),
        (1, "span_us", json!(7)),
        (1, "irqs", json!([])),
        (1, "accepted", json!(true)),
        (2, "attempt", json!(1)),
    ] {
        let mut copy = entries.clone();
        copy[irq[i]]["event"][field] = value;
        assert!(stops(&copy, stop).is_err(), "{field}");
    }
    entries.swap(irq[1], irq[2]);
    assert!(stops(&entries, stop).is_err());

    // The original fixture predates the validation step. Add just the
    // interval boundary for this arithmetic test.
    entries.swap(irq[1], irq[2]);
    let budget = json!({"cut_to_submit":result["evidence"]["relay"]["submit_us"]});
    assert!(dispatch(&entries, &budget).is_err());
    let commit = entries
        .iter()
        .position(|e| e["event"]["phase"] == "commit")
        .unwrap();
    entries.insert(
        commit,
        json!({"event":{"phase":"validation-ready"},"us":entries[commit]["us"]}),
    );
    let parts = dispatch(&entries, &budget)?;
    for (phase, field, invalid) in [
        ("stop-read", "total_us", u64::MAX),
        ("fence-read", "total_us", u64::MAX),
        ("receiver-scan", "total_us", u64::MAX),
        ("stop-read", "stop_us", 1),
    ] {
        let mut changed = entries.clone();
        let event = changed
            .iter_mut()
            .find(|r| r["event"]["phase"] == phase)
            .unwrap();
        event["event"][field] = json!(invalid);
        assert!(stops(&changed, stop)
            .unwrap_err()
            .to_string()
            .contains("exceeds"));
    }
    let retry = entries
        .iter()
        .position(|r| r["event"]["phase"] == "fp-retry")
        .unwrap();
    let mut early = entries.clone();
    // Still ordered, but the retry now predates the recorded drain.
    early[retry]["us"] = early[retry - 1]["us"].clone();
    assert!(dispatch(&early, &budget)
        .unwrap_err()
        .to_string()
        .contains("inconsistent cut origin"));
    let mut late = entries.clone();
    late[retry]["us"] = late[irq[1]]["us"].clone();
    assert!(dispatch(&late, &budget).is_err());
    let mut overflow = entries.clone();
    overflow[retry]["event"]["drain"]["end_us"] = json!(u64::MAX);
    assert!(dispatch(&overflow, &budget).is_err());
    let total: u64 = parts
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, _)| *name != "held_to_dispatch")
        .map(|(_, v)| v.as_u64().unwrap())
        .sum();
    assert_eq!(parts["held_to_dispatch"], total);
    assert!(dispatch(&entries, &json!({"cut_to_submit":total-2})).is_err());
    entries[irq[2]]["event"]["suspended_us"] = budget["cut_to_submit"].clone();
    assert!(dispatch(&entries, &budget).is_err());
    entries[irq[2]]["event"]["suspended_us"] = stop["suspended_us"].clone();
    entries[commit]["us"] = json!(0);
    assert!(dispatch(&entries, &budget).is_err());
    Ok(())
}

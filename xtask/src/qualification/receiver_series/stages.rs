// SPDX-License-Identifier: BSD-2-Clause
//! Cross-check held-write stops on the guest controller's own clock.
use super::*;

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
            return Ok(());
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
    let limit = budget["cut_to_submit"]
        .as_u64()
        .context("missing cut interval")?
        .saturating_add(1);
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

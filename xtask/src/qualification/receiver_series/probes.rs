// SPDX-License-Identifier: BSD-2-Clause
//! Reconcile the v7 receiver's deliberate invalid submissions before
//! accepting a live approval. See handoff/checkpoint/import.rs.
use super::*;

fn queues(cuts: &Value) -> Result<()> {
    let rings = cuts.as_array().context("missing import queues")?;
    ensure!(rings.len() == 5, "wrong import queue count");
    for (i, ring) in rings.iter().enumerate() {
        let size = ring["size"].as_u64().context("missing ring size")?;
        let posted = ring["posted"].as_u64().context("missing posted count")?;
        let rx = matches!(i, 1 | 3);
        let faults = if rx && posted >= 2 {
            json!(["head", "duplicate", "cycle", "direction", "metadata", "gpa"])
        } else {
            json!([])
        };
        ensure!(
            ring["queue"] == i
                && size.is_power_of_two()
                && size <= 128
                && ring["used"].as_u64().is_some_and(|n| n <= u16::MAX as u64)
                && posted <= if rx { size } else { 0 }
                && ring["used_mismatch_rejected"] == true
                && ring["invalid_avail_rejected"] == true
                && ring["chain_rejections"] == faults,
            "invalid import queue {i}"
        );
    }
    Ok(())
}

// The wrong-ID probe reads the disk and is outside the structural waits.
pub(super) fn reject_poll(entries: &[Value], receipt: &Value) -> Result<Option<Value>> {
    let mut samples = entries
        .iter()
        .filter(|e| e["event"].get("reject_poll").is_some());
    let Some(poll) = receipt.get("reject_poll") else {
        ensure!(samples.next().is_none(), "lost receiver polling receipt");
        return Ok(None);
    };
    let end = samples.next().context("missing refusal timings")?;
    ensure!(
        samples.next().is_none()
            && end["event"]["frequency_mismatch_rejected"] == true
            && end["event"]["reject_poll"] == *poll,
        "inconsistent refusal timings"
    );
    let start = entries
        .iter()
        .find(|e| e["event"]["wrong_volume_rejected"] == true)
        .context("missing volume refusal")?;
    let span = end["us"]
        .as_u64()
        .context("missing frequency time")?
        .checked_sub(start["us"].as_u64().context("missing volume time")?)
        .context("reversed refusals")?;
    let bounded = poll["bounded"].as_bool().context("missing polling mode")?;
    let rows: Vec<[u64; 4]> = serde_json::from_value(poll["samples"].clone())?;
    // Two CPU, two interrupt, overlap, three link and one frequency fault.
    let mut count = 9;
    for cut in receipt["ring_cuts"].as_array().context("missing rings")? {
        count += 2 + cut["chain_rejections"]
            .as_array()
            .context("missing chain probes")?
            .len();
    }
    ensure!(rows.len() == count, "wrong structural refusal count");
    let mut total = 0u64;
    for [immediate, sleeps, wait, pause] in rows {
        ensure!(
            immediate <= if bounded { 1024 } else { 0 } && sleeps <= wait / 250,
            "impossible refusal polling counts"
        );
        total = total
            .checked_add(wait)
            .and_then(|n| n.checked_add(pause))
            .context("refusal time overflow")?;
    }
    ensure!(total <= span, "refusal waits exceed controller span");
    Ok(Some(poll.clone()))
}

fn volume_samples(events: &[Value], receipt: &Value) -> Result<()> {
    // Older archives have no sample fields. Do not silently downgrade a
    // partial recording. Fresh campaigns require both samples separately.
    let fields = [
        "volume_sample_bytes",
        "volume_rejection",
        "volume_sample_cleared",
        "volume_accepted_ticks",
        "observed_volume",
    ];
    if !events
        .iter()
        .chain([receipt])
        .any(|e| fields.iter().any(|k| e.get(*k).is_some()))
    {
        return Ok(());
    }
    let mut samples = events
        .iter()
        .filter(|e| fields.iter().any(|k| e.get(*k).is_some()));
    let (Some(start), Some(wrong), Some(freq), Some(valid), None) = (
        samples.next(),
        samples.next(),
        samples.next(),
        samples.next(),
        samples.next(),
    ) else {
        bail!("missing or duplicate volume sample event")
    };
    let id = receipt["instance"]
        .as_str()
        .context("missing volume instance")?;
    ensure!(
        id.len() == 16
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "invalid volume instance"
    );
    let expected = format!(
        "{}{}",
        if id.starts_with('0') { '1' } else { '0' },
        &id[1..]
    );
    let sample = &receipt["volume_rejection"];
    ensure!(
        start["phase"] == "import-buffers-verified"
            && start["volume_sample_bytes"] == 24
            && wrong["wrong_volume_rejected"] == true
            && wrong["volume_rejection"] == *sample
            && sample["expected"] == expected
            && sample["observed"] == id
            && sample["ticks"].as_u64().is_some_and(|n| n > 0)
            && sample["hz"].as_u64().is_some_and(|n| n > 0)
            && sample["hz"] == receipt["export"]["counter_hz"]
            && sample["hz"] == receipt["readback"]["counter_hz"]
            && freq["frequency_mismatch_rejected"] == true
            && freq["volume_sample_cleared"] == true
            && valid["phase"] == "fp-verified"
            && valid["observed_volume"] == id
            && valid["volume_accepted_ticks"] == receipt["volume_accepted_ticks"]
            && valid["volume_accepted_ticks"]
                .as_u64()
                .is_some_and(|n| n > 0),
        "inconsistent receiver volume observations"
    );
    Ok(())
}

pub(super) fn verify(events: &[Value], receipt: &Value) -> Result<()> {
    volume_samples(events, receipt)?;
    let cuts = &receipt["ring_cuts"];
    queues(cuts)?;
    ensure!(
        receipt["boot_block_instance_verified"] == true,
        "unverified boot volume"
    );
    // Historical pairs committed directly, before the independent
    // validator was introduced. fence::validate checks both roles.
    let boundary = if events.iter().any(|v| v["phase"] == "validation-ready") {
        "validation-ready"
    } else {
        "commit"
    };
    let probes = [
        json!({"phase":"import-buffers-verified","ram_bytes":536870912}),
        json!({"wrong_volume_rejected":true}),
        json!({"phase":"fp-pc-rejected"}),
        json!({"phase":"fp-kernel-rejected"}),
        json!({"incompatible_distributor_rejected":true,"occupied_lr_rejected":true}),
        json!({"overlap_rejected":true}),
        json!({"bad_status_rejected":true,"carrier_mismatch_rejected":true,"wrong_mac_rejected":true}),
        json!({"ring_cuts":cuts}),
        json!({"frequency_mismatch_rejected":true}),
        json!({"phase":"fp-verified","accepted":true}),
        json!({"phase":"verified-before-activation"}),
        json!({"phase":boundary}),
    ];
    let mut previous = None;
    for probe in probes {
        let fields = probe.as_object().unwrap();
        let mut found = events.iter().enumerate().filter(|(_, event)| {
            if let Some(phase) = probe.get("phase") {
                return event["phase"] == *phase;
            }
            fields.keys().any(|key| event.get(key).is_some())
        });
        let (index, event) = found.next().context("missing import probe")?;
        ensure!(
            found.next().is_none()
                && previous.is_none_or(|last| index > last)
                && fields.iter().all(|(key, value)| {
                    event[key] == *value
                        && (probe.get("phase").is_some()
                            || key == "frequency_mismatch_rejected"
                            || receipt[key] == *value)
                }),
            "invalid import probe {probe}"
        );
        previous = Some(index);
    }
    Ok(())
}

#[test]
fn refusal_timings_fit_the_controller_and_match_each_ring() -> Result<()> {
    let cuts = json!([{"chain_rejections":["head","cycle"]}]);
    let check = |rows: Vec<[u64; 4]>, fast: bool| {
        let poll = json!({"samples":rows,"bounded":fast});
        let receipt = json!({"ring_cuts":cuts,"reject_poll":poll});
        let entries = [
            json!({"us":100,"event":{"wrong_volume_rejected":true}}),
            json!({"us":4000,"event":{"frequency_mismatch_rejected":true,"reject_poll":poll}}),
        ];
        reject_poll(&entries, &receipt)
    };
    let rows = vec![[0, 1, 250, 50]; 13];
    check(rows.clone(), false)?;
    assert!(check(rows[1..].to_vec(), false).is_err());
    let mut fast = rows.clone();
    fast[0][0] = 1024;
    check(fast.clone(), true)?;
    assert!(check(fast, false).is_err());
    for invalid in [
        [1025, 1, 250, 50],
        [0, 2, 250, 50],
        [0, 1, 250, 51],
        [0, 0, u64::MAX, 50],
    ] {
        let mut changed = rows.clone();
        changed[0] = invalid;
        assert!(check(changed, true).is_err());
    }
    Ok(())
}

#[test]
fn volume_probes_require_the_original_instance_and_both_reads() -> Result<()> {
    let id = "0123456789abcdef";
    let sample = json!({"expected":"1123456789abcdef","observed":id,"ticks":90,"hz":62500000});
    let receipt = json!({"instance":id,"volume_rejection":sample,"volume_accepted_ticks":42,
        "export":{"counter_hz":62500000},"readback":{"counter_hz":62500000}});
    let events = vec![
        json!({"phase":"import-buffers-verified","volume_sample_bytes":24}),
        json!({"wrong_volume_rejected":true,"volume_rejection":sample}),
        json!({"frequency_mismatch_rejected":true,"volume_sample_cleared":true}),
        json!({"phase":"fp-verified","observed_volume":id,"volume_accepted_ticks":42}),
    ];
    volume_samples(&events, &receipt)?;
    for i in 0..events.len() {
        let mut missing = events.clone();
        missing.remove(i);
        assert!(volume_samples(&missing, &receipt).is_err());
        let mut duplicate = events.clone();
        duplicate.push(events[i].clone());
        assert!(volume_samples(&duplicate, &receipt).is_err());
    }
    for (key, value) in [
        ("expected", json!(id)),
        ("observed", json!("0123456789abcdee")),
        ("ticks", json!(0)),
        ("hz", json!(62500001)),
    ] {
        let mut forged = receipt.clone();
        let mut rows = events.clone();
        forged["volume_rejection"][key] = value.clone();
        rows[1]["volume_rejection"][key] = value;
        assert!(volume_samples(&rows, &forged).is_err());
    }
    let mut bad = events.clone();
    bad[2]["volume_sample_cleared"] = json!(false);
    assert!(volume_samples(&bad, &receipt).is_err());
    let mut bad = events;
    bad[3]["volume_accepted_ticks"] = json!(43);
    assert!(volume_samples(&bad, &receipt).is_err());
    Ok(())
}

#[test]
fn refusal_sequence_and_queue_receipts() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/guest-period/b1/guest");
    let receipt: Value = serde_json::from_reader(File::open(dir.join("result.json"))?)?;
    let evidence = &receipt["evidence"];
    let mut events = Vec::new();
    for line in fs::read_to_string(dir.join("events.jsonl"))?.lines() {
        let mut row: Value = serde_json::from_str(line)?;
        events.push(row["event"].take());
    }
    verify(&events, evidence)?;
    let frequency = events
        .iter()
        .position(|v| v.get("frequency_mismatch_rejected").is_some())
        .unwrap();
    let rings = events
        .iter()
        .position(|v| v.get("ring_cuts").is_some())
        .unwrap();
    let commit = events.iter().position(|v| v["phase"] == "commit").unwrap();
    events.insert(commit, json!({"phase":"validation-ready"}));
    verify(&events, evidence)?;
    for i in [frequency, rings, commit] {
        let mut bad = events.clone();
        bad.swap(i, rings - 1);
        assert!(verify(&bad, evidence).is_err());
    }
    let mut bad = events.clone();
    bad.remove(frequency);
    assert!(verify(&bad, evidence).is_err());
    bad.push(events[frequency].clone());
    assert!(verify(&bad, evidence).is_err());
    let mut bad = events.clone();
    bad.push(events[rings].clone());
    assert!(verify(&bad, evidence).is_err());
    for (path, value) in [
        ("/0/queue", json!(1)),
        ("/0/posted", json!(1)),
        ("/1/chain_rejections", json!([])),
        ("/2/used", json!(65536)),
        ("/3/size", json!(127)),
        ("/3/posted", json!(129)),
        ("/4/invalid_avail_rejected", json!(false)),
    ] {
        let mut bad = evidence.clone();
        *bad["ring_cuts"].pointer_mut(path).unwrap() = value;
        let mut changed = events.clone();
        changed[rings]["ring_cuts"] = bad["ring_cuts"].clone();
        assert!(verify(&changed, &bad).is_err(), "{path}");
    }
    let mut bad = evidence.clone();
    bad["ring_cuts"][0]["used"] = json!(0);
    assert!(verify(&events, &bad).is_err());
    for name in [
        "wrong_volume_rejected",
        "boot_block_instance_verified",
        "occupied_lr_rejected",
        "wrong_mac_rejected",
    ] {
        let mut bad = evidence.clone();
        bad[name] = json!(false);
        assert!(verify(&events, &bad).is_err(), "{name}");
    }
    Ok(())
}

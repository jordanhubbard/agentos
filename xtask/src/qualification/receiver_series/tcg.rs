// SPDX-License-Identifier: BSD-2-Clause
//! Match the recorded machine and workload before comparing receiver configurations.
use super::*;

// live_accelerator has already checked the board, CPU model and vCPU count.
// Reject overrides and different RAM or block cache settings in the comparison.
pub(super) fn check_launches(entries: &[Value]) -> Result<()> {
    for role in ["source", "target"] {
        let command = entries
            .iter()
            .map(|r| &r["event"])
            .find(|e| e["launch"] == role)
            .and_then(|e| e["command"].as_str())
            .context("missing QEMU command")?;
        ensure!(
            ["\"-cpu\"", "\"-smp\"", "\"-m\""]
                .iter()
                .all(|arg| command.matches(arg).count() == 1)
                && command.contains(r#""-smp" "1" "-m" "2G""#)
                && command.contains(
                    r#""virtio-blk-device,drive=hd0,write-cache=off,bus=virtio-mmio-bus.8""#
                ),
            "different {role} QEMU configuration"
        );
    }
    Ok(())
}

pub(super) fn machine(entries: &[Value], row: &Value) -> Result<Value> {
    let one = |key: &str| -> Result<&Value> {
        let mut found = entries
            .iter()
            .map(|entry| &entry["event"])
            .filter(|v| v.get(key).is_some());
        let event = found
            .next()
            .with_context(|| format!("missing machine field {key}"))?;
        ensure!(found.next().is_none(), "duplicate machine field {key}");
        Ok(event)
    };
    let source = one("image")?;
    let target = one("receiver_image")?;
    // The package contains per-instance register data. Only the compiled
    // probe, before that data is added, should be identical across runs.
    let probe = one("elf")?;
    ensure!(
        source["instance"] == row["instance"]
            && target["execute"] == true
            && probe["phase"] == "fp-armed",
        "unattributed machine evidence"
    );
    let qemu = source["qemu"]
        .as_str()
        .filter(|s| s.starts_with("QEMU emulator version "))
        .context("missing QEMU version")?;
    Ok(json!({
        "source":ownership::digest(&source["image"])?,
        "receiver":ownership::digest(&target["receiver_image"])?,
        "probe":ownership::digest(&probe["elf"])?,
        "qemu":qemu
    }))
}

pub(super) fn comparison(
    control: &[Value],
    candidate: &[Value],
    mode: Comparison,
) -> Result<Value> {
    ensure!(
        control.len() == 3 && candidate.len() == 3,
        "incomplete receiver comparison"
    );
    let mut pairs = Vec::new();
    for ((a, b), order) in control
        .iter()
        .zip(candidate)
        .zip(["storage", "network", "storage"])
    {
        if mode == Comparison::Block50 {
            ensure!(
                a["receiver_period"] == "seven-net20-guest36"
                    && b["receiver_period"] == "seven-net20-guest36-blk50"
                    && a["source_period"] == "live-100"
                    && b["source_period"] == "live-100"
                    && a["live"]["receiver_accel"] == "tcg"
                    && b["live"]["receiver_accel"] == "tcg",
                "expected default TCG guest36 and block50 receivers"
            );
            ensure!(
                a["machine"]["receiver"] != b["machine"]["receiver"]
                    && ["source", "probe", "qemu"].iter().all(|&field| {
                        a["machine"][field].is_string()
                            && a["machine"][field] == b["machine"][field]
                    }),
                "block comparison must change only the receiver image"
            );
        } else {
            ensure!(
                a["live"]["receiver_accel"] == "tcg"
                    && b["live"]["receiver_accel"] == "tcg,thread=single",
                "expected default and single-thread receivers"
            );
        }
        ensure!(
            a["resources"]["first"] == order && b["resources"]["first"] == order,
            "unmatched withdrawal order"
        );
        let mut delta = json!({});
        for path in [
            "/application_us",
            "/live/transfer_us",
            "/callback_budget_us/cut_to_submit",
            "/live/network/submit_to_callback_us",
            "/dispatch_stages_us/wrong_volume_rejected",
            "/dispatch_stages_us/fp-verified",
            "/dispatch_stages_us/held_to_dispatch",
        ] {
            let time = |r: &Value| {
                r.pointer(path)
                    .and_then(Value::as_u64)
                    .with_context(|| format!("missing comparison time {path}"))
            };
            delta[path] = json!(i128::from(time(b)?) - i128::from(time(a)?));
        }
        pairs.push(
            json!({"first":order,"control":a["instance"],"candidate":b["instance"],
            "candidate_minus_control_us":delta}),
        );
    }
    Ok(match mode {
        Comparison::Tcg => json!({"receiver_tcg_comparison":pairs}),
        Comparison::Block50 => json!({"receiver_block50_comparison":pairs}),
    })
}

#[test]
fn bind_executables_but_allow_fresh_register_payloads() -> Result<()> {
    let digest = "1".repeat(64);
    let row = json!({"instance":"source"});
    let mut events = vec![
        json!({"event":{"image":digest,"instance":"source","qemu":"QEMU emulator version 10"}}),
        json!({"event":{"receiver_image":digest,"execute":true}}),
        json!({"event":{"phase":"fp-armed","elf":digest,"package_sha256":digest}}),
    ];
    let expected = machine(&events, &row)?;
    events[2]["event"]["package_sha256"] = json!("2".repeat(64));
    assert_eq!(machine(&events, &row)?, expected);
    for (index, key) in [(0, "image"), (1, "receiver_image"), (2, "elf")] {
        let mut changed = events.clone();
        changed[index]["event"][key] = json!("3".repeat(64));
        assert_ne!(machine(&changed, &row)?, expected);
        changed[index]["event"][key] = json!("invalid");
        assert!(machine(&changed, &row).is_err());
        changed.remove(index);
        assert!(machine(&changed, &row).is_err());
        changed.extend(events.clone());
        assert!(machine(&changed, &row).is_err());
    }
    events[0]["event"]["instance"] = json!("unrelated");
    assert!(machine(&events, &row).is_err());
    Ok(())
}

#[test]
fn compare_in_order_and_preserve_signed_differences() -> Result<()> {
    let series: Value = serde_json::from_str(include_str!(
        "../../../../docs/qualification/dec26/live-series-inputs/series.json"
    ))?;
    let control = series["trials"].as_array().unwrap();
    let mut single = control.clone();
    assert!(comparison(control, &single, Comparison::Tcg).is_err());
    for r in &mut single {
        r["live"]["receiver_accel"] = json!("tcg,thread=single");
    }
    single[0]["application_us"] = json!(control[0]["application_us"].as_u64().unwrap() - 1);
    let report = comparison(control, &single, Comparison::Tcg)?;
    assert_eq!(
        report["receiver_tcg_comparison"][0]["candidate_minus_control_us"]["/application_us"],
        -1
    );
    single.swap(0, 1);
    assert!(comparison(control, &single, Comparison::Tcg).is_err());
    assert!(comparison(control, &single[..2], Comparison::Tcg).is_err());
    Ok(())
}

#[test]
fn compare_block_period_requires_distinct_receiver_and_stable_source() -> Result<()> {
    let series: Value = serde_json::from_str(include_str!(
        "../../../../docs/qualification/dec26/live-series-inputs/series.json"
    ))?;
    let mut control = series["trials"].as_array().unwrap().clone();
    for r in &mut control {
        r["machine"] = json!({"source":"a","probe":"b","qemu":"c","receiver":"d"});
    }
    let mut candidate = control.clone();
    for r in &mut candidate {
        r["receiver_period"] = json!("seven-net20-guest36-blk50");
        r["machine"]["receiver"] = json!("e");
    }
    let report = comparison(&control, &candidate, Comparison::Block50)?;
    assert_eq!(
        report["receiver_block50_comparison"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(comparison(&control, &candidate, Comparison::Tcg).is_err());
    for path in [
        "/machine/source",
        "/machine/probe",
        "/machine/qemu",
        "/receiver_period",
        "/source_period",
        "/live/receiver_accel",
    ] {
        let mut changed = candidate.clone();
        *changed[1].pointer_mut(path).unwrap() = json!("other");
        assert!(
            comparison(&control, &changed, Comparison::Block50).is_err(),
            "{path}"
        );
    }
    candidate[1]["machine"]["receiver"] = json!("d");
    assert!(comparison(&control, &candidate, Comparison::Block50).is_err());
    Ok(())
}

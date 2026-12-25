// SPDX-License-Identifier: BSD-2-Clause
//! Replay real register-only status calls separately from the full-frame workload.
use super::*;

#[test]
fn register_status_does_not_qualify_full_frames() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24");
    let mut seen = BTreeSet::new();
    for (name, profile) in [("paired", Profile::Paired), ("adjacent", Profile::Adjacent)] {
        for n in 1..=3 {
            let path = format!("{name}/{n}.log");
            let original = fs::read_to_string(root.join("trace-adjacent").join(&path))?;
            let (base, key) = measurements(&original, profile)?;
            ensure!(seen.insert(key), "duplicate control");
            let lab = fs::read_to_string(root.join("trace-register").join(&path))?;
            let serial = verified_serial(&lab)?;
            super::super::super::trace_schedule(serial)?;
            let marker = "[child-spawn-parent] lab status register v1 verified";
            assert_eq!(serial.lines().filter(|line| *line == marker).count(), 1);
            assert_eq!(
                measurements(&lab, profile).unwrap_err().to_string(),
                "experimental transport excluded from qualification"
            );
            let (result, key) = segment_costs(serial, profile)?;
            ensure!(seen.insert(key), "duplicate register trial");
            // Compare the original launcher's JSON with the guest-derived values.
            let decoded: Value = serde_json::from_slice(&serde_json::to_vec(&result)?)?;
            for (kind, field) in [
                ("peer", "publication"),
                ("batch", "batch"),
                ("paired", "combined"),
            ] {
                let prefix = format!("[xtask:test] {kind} timing ");
                let mut rows = lab.lines().filter_map(|s| s.strip_prefix(&prefix));
                let saved: Value =
                    serde_json::from_str(rows.next().context("missing launch cost")?)?;
                assert!(rows.next().is_none());
                assert_eq!(decoded[field], saved);
            }
            println!(
                "{}",
                json!({"profile":name,"boot":n,"full":base,"register":result})
            );
        }
    }
    Ok(())
}

// Check the archived pinned-kernel observations. A window can span other
// threads' calls, so classify a specific request only for single-call rows.
fn fallback_counts(events: &str, compact: bool) -> Result<(usize, usize, usize)> {
    let mut rows = events.lines();
    let (call, reply) = if compact {
        ("ffc0010b58", "ffc0010eb8")
    } else {
        ("ffc0010a44", "ffc0010d84")
    };
    let mut singles = 0;
    let mut total = 0;
    let mut other = 0;
    for n in 1..=200 {
        ensure!(
            rows.next() == Some(format!("{n},begin,0").as_str()),
            "missing begin"
        );
        let mut calls = 0;
        let mut matches = 0;
        let mut replied = false;
        loop {
            let row = rows.next().context("truncated event stream")?;
            if row == format!("{n},end,0") {
                break;
            }
            let result = rows.next().context("missing handler result")?;
            if row == format!("{n},call,0") {
                calls += 1;
                if result == format!("{n},call-slow,{call}") {
                    matches += 1;
                } else {
                    ensure!(
                        result == format!("{n},call-slow,ffc0010ac8"),
                        "unexpected call path"
                    );
                    other += 1;
                }
            } else {
                ensure!(
                    calls > 0
                        && !replied
                        && row == format!("{n},reply,0")
                        && result == format!("{n},reply-slow,{reply}"),
                    "unexpected reply path"
                );
                replied = true;
            }
        }
        ensure!(replied && matches != 0, "incomplete IPC window");
        total += calls;
        singles += usize::from(calls == 1);
    }
    ensure!(rows.next().is_none(), "trailing events");
    Ok((singles, total, other))
}

#[test]
fn distinguish_fastpath_entry_from_completion() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/trace-register/probe");
    for (name, compact, expected) in [
        ("full", false, (143, 297, 2)),
        ("compact", true, (155, 291, 2)),
    ] {
        let log = fs::read_to_string(root.join(format!("{name}.log")))?;
        let serial = verified_serial(&log)?;
        super::super::super::trace_schedule(serial)?;
        assert!(serial.contains("[child-spawn-parent] lab fastpath observer"));
        assert_eq!(serial.contains("lab status register v1 verified"), compact);
        assert!(measurements(&log, Profile::Paired).is_err());
        segment_costs(serial, Profile::Paired)?;
        let csv = fs::read_to_string(root.join(format!("{name}.csv")))?;
        assert_eq!(fallback_counts(&csv, compact)?, expected);
        assert!(fallback_counts(&csv, !compact).is_err());
        for corrupt in [
            csv.replacen("call-slow", "call-fast", 1),
            csv.replacen("reply-slow", "reply-fast", 1),
            csv.replacen("200,end,0", "", 1),
            csv.replacen("1,begin,0", "2,begin,0", 1),
            format!("{csv}201,begin,0\n"),
        ] {
            assert!(fallback_counts(&corrupt, compact).is_err());
        }
    }
    Ok(())
}

#[test]
fn donation_requires_separate_accounting() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-donate");
    let mut keys = BTreeSet::new();
    for (mode, compact) in [("full", false), ("compact", true)] {
        for n in 0..=3 {
            let path = if n == 0 {
                format!("{mode}.log")
            } else {
                format!("{mode}/{n}.log")
            };
            let log = fs::read_to_string(root.join(path))?;
            let serial = verified_serial(&log)?;
            super::super::super::trace_schedule(serial)?;
            assert_eq!(
                serial.matches("[rt] lab serial IRQ budget bound").count(),
                1
            );
            assert_eq!(serial.contains("lab status register v1 verified"), compact);
            assert_eq!(serial.contains("lab fastpath observer"), n == 0);
            assert_eq!(
                measurements(&log, Profile::Paired).unwrap_err().to_string(),
                "experimental transport excluded from qualification"
            );
            let (costs, key) = segment_costs(serial, Profile::Paired)?;
            assert!(keys.insert(key));
            if n != 0 {
                assert_eq!(costs["publication"]["within_cost_target"], compact && n < 3);
                for field in ["batch", "combined"] {
                    assert_eq!(costs[field]["within_cost_target"], true);
                }
            }
        }

        // Interrupts and other callers can share a window. Count only
        // windows containing exactly one request and one reply here.
        let csv = fs::read_to_string(root.join(format!("{mode}.csv")))?;
        let mut events = csv.lines();
        let mut singles = 0;
        for n in 1..=200 {
            assert_eq!(events.next(), Some(format!("{n},begin,0").as_str()));
            let mut paths = Vec::new();
            loop {
                let row = events.next().context("missing end")?;
                if row == format!("{n},end,0") {
                    break;
                }
                paths.push(row.strip_prefix(&format!("{n},")).context("wrong window")?);
            }
            if paths.len() == 4 {
                let expected = if compact {
                    ["call,0", "call-fast,0", "reply,0", "reply-fast,0"]
                } else {
                    [
                        "call,0",
                        "call-slow,ffc0010a44",
                        "reply,0",
                        "reply-slow,ffc0010d84",
                    ]
                };
                assert_eq!(paths, expected);
                singles += 1;
            }
        }
        assert!(events.next().is_none());
        assert_eq!(singles, if compact { 194 } else { 190 });
    }
    Ok(())
}

#[test]
fn native_status_receipts() -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    const PARITY: &str =
        "[child-spawn-parent] TX parity, hidden close denial, zero error padding OK";
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-native");
    let mut seen = BTreeSet::new();
    for (dir, marker) in [
        (
            root.clone(),
            "[child-spawn-parent] lab native status v1 verified",
        ),
        (
            root.join("copy"),
            "[child-spawn-parent] lab native status v1 fixed copies verified",
        ),
    ] {
        let mut images = Vec::new();
        for n in ["1", "2", "3", "rx"] {
            let log = calls::read_boot_log(&dir, n, 0)?;
            let serial = verified_serial(&log)?;
            let mut expected = Vec::new();
            if n == "rx" {
                expected.extend([
                    "[child-spawn-parent] lab first IRQ payload OK",
                    "[child-spawn-parent] lab second IRQ payload OK",
                    "[child-spawn-parent] lab overflow IRQ payload OK",
                    "[child-spawn-parent] lab recovery IRQ payload OK",
                    "[child-spawn-parent] lab private serial page intact",
                ]);
            }
            expected.extend([PARITY, marker]);
            let evidence = |s: &str| {
                s.lines()
                    .filter(|l| {
                        *l == PARITY
                            || l.starts_with("[child-spawn-parent] lab ")
                            || l.starts_with("[rt] lab ")
                            || l.starts_with("[serial_pd] lab ")
                    })
                    .eq(expected.iter().copied())
            };
            ensure!(
                evidence(serial)
                    && !evidence(&serial.replace(PARITY, ""))
                    && !evidence(&serial.replace(marker, &format!("{marker}\n{marker}")))
            );
            ensure!(measurements(&log, Profile::Paired).is_err());
            if n == "rx" {
                continue;
            }
            live_trace_schedule(serial)?;
            check_child_authority(serial, false)?;
            check_fixed_pressure(serial, true)?;
            let (costs, key) = segment_costs(serial, Profile::Paired)?;
            ensure!(summaries_match(&log, &costs) && seen.insert(key));
            images.push(trace_image::parse(&log));
            println!(
                "NATIVE {}",
                json!({"boot":n,"profile":marker,"costs":costs})
            );
        }
        ensure!(trace_image::homogeneous(&images, 3));
    }
    Ok(())
}

#[test]
fn rx_pressure_and_irq_contexts() -> Result<()> {
    use super::super::super::{
        check_child_authority, check_fixed_pressure, check_rx_pressure, live_trace_schedule,
    };
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-irq-window");
    let mut seen = BTreeSet::new();
    let mut pressure_images = Vec::new();
    let mut donor_images = Vec::new();
    for name in [
        "1",
        "2",
        "3",
        "rx",
        "standard",
        "pressure1",
        "pressure2",
        "pressure3",
    ] {
        let raw = calls::read_boot_log(&root, name, 0)?;
        let serial = verified_serial(&raw)?;
        let pressure = name.starts_with("pressure");
        let fixed = matches!(name, "1" | "2" | "3");
        let donor = fixed || name == "rx";
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, fixed)?;
        // These archived boots predate the malformed STATUS challenge.
        let old = "[child-spawn-parent] lab RX pressure 41608 bytes verified";
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] lab RX pressure"))
            .eq(pressure.then_some(old)));
        ensure!(check_rx_pressure(serial, true).is_err());
        ensure!(measurements(&raw, Profile::Paired).is_err());
        let (row, key) = segment_costs(serial, Profile::Paired)?;
        ensure!(summaries_match(&raw, &row) && seen.insert(key));
        let binding = "[rt] lab serial IRQ budget bound";
        ensure!(serial.lines().filter(|line| *line == binding).count() == usize::from(donor));
        if donor {
            ensure!(live_trace_schedule(serial).is_err());
            let expected="[rt] trace SC bound serial collector 2000/50000 parent 1000/25000 us extra refills priorities 150/225/235";
            ensure!(serial
                .lines()
                .filter(|l| l.starts_with("[rt] trace SC"))
                .eq([expected]));
        } else {
            live_trace_schedule(serial)?;
        }
        if fixed {
            donor_images.push(trace_image::parse(&raw));
        } else {
            let phases = serial.lines().filter_map(|l| {
                l.strip_prefix("[child-spawn-parent] lab ")?
                    .strip_suffix(" IRQ payload OK")
            });
            ensure!(phases.eq(["first", "second", "overflow", "recovery"]));
            ensure!(
                serial
                    .matches("[child-spawn-parent] lab private serial page intact")
                    .count()
                    == 1
            );
        }
        if pressure {
            pressure_images.push(trace_image::parse(&raw));
            ensure!(
                raw.lines()
                    .filter(|l| *l == "lab RX pressure sent 40 bursts of 1024 bytes")
                    .count()
                    == 1
            );
        }
    }
    let short = calls::read_boot_log(&root, "short", 2)?;
    let serial = failure_serial(&short, "[child-spawn-parent] FAIL IRQ status")
        .context("missing short RX denial")?;
    ensure!(serial
        .lines()
        .filter(|l| l.starts_with("IRQ observed"))
        .eq(["IRQ observed count flags 20479 16"]));
    ensure!(check_rx_pressure(serial, true).is_err());
    pressure_images.push(trace_image::parse(&short));
    ensure!(trace_image::homogeneous(&pressure_images, 4));
    ensure!(trace_image::homogeneous(&donor_images, 3));
    Ok(())
}

#[test]
fn malformed_status_during_irq_pressure() -> Result<()> {
    use super::super::super as launcher;
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-irq-refills");
    let bad = calls::read_boot_log(&dir, "dirty", 2)?;
    let error = "[child-spawn-parent] FAIL malformed STATUS reply residue";
    let failed = failure_serial(&bad, error).context("missing dirty response failure")?;
    ensure!(launcher::check_rx_pressure(failed, true).is_err());
    let mut images = BTreeSet::new();
    for name in ["rx", "rxirq"] {
        let raw = calls::read_boot_log(&dir, name, 0)?;
        let serial = verified_serial(&raw)?;
        launcher::check_child_authority(serial, false)?;
        launcher::check_fixed_pressure(serial, false)?;
        // These images challenged malformed STATUS but never verified TX freshness.
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] lab RX pressure"))
            .eq(["[child-spawn-parent] lab RX pressure 41608 bytes 1300 rejections verified"]));
        ensure!(launcher::check_rx_pressure(serial, true).is_err());
        launcher::live_trace_schedule(serial)?;
        launcher::verify_status_receipt(serial)?;
        let binding = "[rt] lab serial IRQ budget bound";
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[rt] lab "))
            .eq((name == "rxirq").then_some(binding)));
        ensure!(serial
            .lines()
            .filter_map(|l| l
                .strip_prefix("[child-spawn-parent] lab ")?
                .strip_suffix(" IRQ payload OK"))
            .eq(["first", "second", "overflow", "recovery"]));
        ensure!(
            serial
                .matches("[child-spawn-parent] lab private serial page intact")
                .count()
                == 1
        );
        ensure!(
            raw.lines()
                .filter(|l| *l == "lab RX pressure sent 40 bursts of 1024 bytes")
                .count()
                == 1
        );
        ensure!(measurements(&raw, Profile::Paired).is_err());
        let (row, _) = segment_costs(serial, Profile::Paired)?;
        ensure!(summaries_match(&raw, &row));
        ensure!(images.insert(trace_image::parse(&raw).context("missing image")?.marker()));
    }
    Ok(())
}

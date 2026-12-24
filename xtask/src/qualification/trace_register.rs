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

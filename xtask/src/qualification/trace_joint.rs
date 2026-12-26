// SPDX-License-Identifier: BSD-2-Clause
//! Offline diagnostics. Removing observed intervals cannot predict scheduling.
use super::super::super::{
    check_child_authority, check_fixed_pressure, live_trace_schedule, summarize_ticks,
};
use super::*;

const MARKER: &str = "[child-spawn-parent] lab joint intervals v1";
const ROW: &str = "trace-intervals ";

fn inspect(log: &str) -> Result<(Value, TimingKey)> {
    let serial = verified_serial(log)?;
    live_trace_schedule(serial)?;
    check_fixed_pressure(serial, true)?;
    check_child_authority(serial, false)?;
    ensure!(
        serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] lab ")
                || l.starts_with("[serial_pd] lab ")
                || l.starts_with("[rt] lab "))
            .eq([MARKER]),
        "unexpected lab marker"
    );
    let (costs, key) = segment_costs(serial, Profile::Paired)?;
    ensure!(summaries_match(log, &costs), "inconsistent launcher report");
    let [(plain, direct), (control, batch)] = &key;
    let mut ipc = Vec::new();
    let mut before = Vec::new();
    let mut signal = Vec::new();
    let mut tail = Vec::new();
    for line in serial.lines().filter(|l| l.starts_with("trace-intervals")) {
        let i = ipc.len();
        let fields = line
            .strip_prefix(ROW)
            .context("invalid interval prefix")?
            .split(' ')
            .map(str::parse::<u32>)
            .collect::<Result<Vec<_>, _>>()?;
        let [id, a, b, work, wake] = fields[..] else {
            bail!("invalid interval row")
        };
        ensure!(i < 100 && id as usize == i + 1, "unexpected generation");
        for (side, ticks, total) in [(0, a, plain[i]), (1, b, direct[i])] {
            ensure!(ticks > 0 && ticks <= total, "invalid IPC interval");
            for rank in ["peak_phases", "p99_phases"] {
                let reported = &costs["publication"][rank][side];
                if reported["generation"] == id {
                    ensure!(reported["ipc"] == ticks, "rank mismatch");
                }
            }
        }
        ensure!(
            work > 0 && work <= batch[i] && wake <= batch[i] - work,
            "invalid batch interval"
        );
        ipc.push(b);
        before.push(work);
        signal.push(wake);
        tail.push(batch[i] - work - wake);
    }
    ensure!(ipc.len() == 100, "incomplete joint timing");
    let add = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<_>>();
    // Re-rank the sum for each generation, never add independent quantiles.
    let combined = summarize_ticks(add(plain, control), add(&ipc, &before), 65);
    let total = |v: &[u32]| v.iter().map(|&x| u64::from(x)).sum::<u64>();
    let segments = [total(&before), total(&signal), total(&tail)];
    ensure!(segments.iter().sum::<u64>() == total(batch));
    let optimistic = json!({
        "publication":summarize_ticks(plain.clone(),ipc,1),
        "batch":summarize_ticks(control.clone(),before,64),
        "combined":combined,
    });
    Ok((
        json!({"observed":costs,"optimistic":optimistic,"batch_ticks":segments}),
        key,
    ))
}

fn archive() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-collector")
}

#[test]
fn exclude_joint_diagnostics() -> Result<()> {
    let log = calls::read_boot_log(&archive().join("lab"), "1", 0)?;
    let (row, _) = inspect(&log)?;
    ensure!(inspect(&log.replace(
        MARKER,
        &format!("{MARKER}\n[rt] lab parent collector period 25ms")
    ))
    .is_err());
    for text in [&log, &log.replace(MARKER, "")] {
        ensure!(measurements(text, Profile::Paired).is_err());
    }
    let first = log.lines().find(|l| l.starts_with(ROW)).unwrap();
    for bad in [
        String::new(),
        format!("{first}\n{first}"),
        format!("{first} 0"),
        format!("{ROW}1 1 1 1 4294967295"),
        format!("{ROW}1 1 1 0 1"),
        format!("{ROW}1 4294967295 1 1 1"),
        format!("{ROW}2 1 1 1 1"),
    ] {
        ensure!(
            inspect(&log.replacen(first, &bad, 1)).is_err(),
            "accepted {bad}"
        );
    }
    let rank = row["observed"]["publication"]["p99_phases"][1]["generation"]
        .as_u64()
        .unwrap();
    let line = log
        .lines()
        .find(|l| l.starts_with(&format!("{ROW}{rank} ")))
        .unwrap();
    let mut fields: Vec<_> = line.split(' ').collect();
    fields[3] = "1";
    ensure!(inspect(&log.replacen(line, &fields.join(" "), 1)).is_err());
    Ok(())
}

#[test]
fn joint_limits() -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    for n in 1..=6 {
        let log = calls::read_boot_log(&archive().join("lab"), &n.to_string(), 0)?;
        let (row, key) = inspect(&log)?;
        ensure!(seen.insert(key), "duplicate timing series");
        images.push(trace_image::parse(&log));
        println!("JOINT {}", json!({"boot":n,"costs":row}));
    }
    ensure!(trace_image::homogeneous(&images, 6));
    Ok(())
}

#[test]
fn crossing_boundaries() {
    let mut key = [
        (vec![100; 100], vec![109; 100]),
        (vec![9; 100], vec![9; 100]),
    ];
    key[0].1[0] = 110;
    key[0].1[1] = 110;
    key[0].1[2] = 111;
    // The two exact 10% increases exceed the direct limit. Only
    // generation 3 exceeds 109 * 1.1 in the combined comparison.
    let report = tail_crossings(&key);
    assert_eq!(report["publication"]["max_ticks"], 109);
    assert_eq!(report["publication"]["minimum_changes"], 2);
    assert_eq!(
        report["publication"]["crossings"][1],
        json!({"generation":2,"excess_ticks":1,"traced_first":false})
    );
    assert_eq!(
        report["combined"]["crossings"],
        json!([
        {"generation":3,"excess_ticks":1,"traced_first":true}])
    );
    assert_eq!(report["combined"]["minimum_changes"], 0);
    assert_eq!(report["batch"]["crossings"], json!([]));
}

// Compare the side report against the captured guest rows and independently
// check the integer crossing rule against all 90 existing p99 verdicts.
#[test]
fn ordinary_crossings() -> Result<()> {
    let root = archive();
    let saved: Vec<Value> = serde_json::from_slice(&fs::read(root.join("tails.json"))?)?;
    ensure!(saved.len() == BOOTS);
    let mut seen = BTreeSet::new();
    let mut misses = [0; 3];
    let mut minimum = [0u64; 3];
    for (i, row) in saved.iter().enumerate() {
        let n = i + 1;
        let log = calls::read_boot_log(&root.join("series"), &n.to_string(), 0)?;
        ensure!(
            row["boot"] == n
                && row["log_sha256"] == format!("{:x}", Sha256::digest(log.as_bytes()))
        );
        let (actual, key) = measurements(&log, Profile::Paired)?;
        let scopes = tail_crossings(&key);
        let ticks = savings::report(&key, &scopes);
        let passes = |scope: &str| scopes[scope]["minimum_changes"] == 0;
        let all = passes("publication") && passes("batch") && passes("combined");
        ensure!(ticks["both"].is_u64() && (ticks["both"] == 0) == all);
        for (mode, fixed) in [("direct_only", "batch"), ("batch_only", "publication")] {
            if let Some(value) = ticks[mode].as_u64() {
                ensure!(passes(fixed) && value >= ticks["both"].as_u64().unwrap());
            } else {
                ensure!(!all);
            }
        }
        ensure!(scopes == row["scopes"] && seen.insert(key));
        for (j, name) in ["publication", "batch", "combined"].iter().enumerate() {
            let changes = scopes[name]["minimum_changes"]
                .as_u64()
                .context("missing count")?;
            let failed = actual[name]["p99_latency_increase"]
                .as_f64()
                .context("missing p99")?
                >= 0.10;
            ensure!(failed == (changes > 0));
            misses[j] += usize::from(failed);
            minimum[j] += changes;
        }
    }
    assert_eq!(misses, [9, 11, 12]);
    assert_eq!(minimum, [13, 20, 23]);
    Ok(())
}

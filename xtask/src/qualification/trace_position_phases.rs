// SPDX-License-Identifier: BSD-2-Clause
//! Compare the two direct IPC intervals in physical order. Preserve
//! generation pairing even when a phase subtraction changes median rank.
use super::*;

const PHASES: [&str; 9] = [
    "prepare",
    "before_call",
    "call_retry",
    "dispatch",
    "service",
    "before_reply",
    "reply_retry",
    "resume",
    "decode",
];

struct Pair {
    generation: usize,
    delta: [i64; 9],
    retried: [bool; 2],
}

fn components(w: &Window) -> Result<[i64; 9]> {
    let parts = [
        w.prepare,
        w.before_call,
        w.call_retry,
        w.dispatch,
        w.service,
        w.before_reply,
        w.reply_retry,
        w.resume,
        w.decode,
    ];
    ensure!(w.total < 62_500_000 && parts.iter().all(|&v| v <= w.total));
    ensure!(parts[1..4].iter().sum::<u64>() == w.delivery);
    ensure!(parts[5..8].iter().sum::<u64>() == w.reply);
    ensure!(Some(parts.iter().sum::<u64>()) == w.total.checked_sub(w.post));
    Ok(parts.map(|v| v as i64))
}

fn pairs(rows: &[Window]) -> Result<Vec<Pair>> {
    ensure!(rows.len() == 200);
    let mut result = Vec::with_capacity(100);
    for (i, group) in rows.chunks_exact(2).enumerate() {
        let generation = i + 1;
        for (position, w) in group.iter().enumerate() {
            ensure!(w.generation == generation && w.traced == ((generation + position) % 2 == 1));
        }
        let first = components(&group[0])?;
        let second = components(&group[1])?;
        result.push(Pair {
            generation,
            delta: std::array::from_fn(|k| first[k] - second[k]),
            retried: [0, 1].map(|j| group[j].call_retry > 0 || group[j].reply_retry > 0),
        });
    }
    Ok(result)
}

fn stats(mut values: Vec<i64>) -> Value {
    if values.is_empty() {
        return Value::Null;
    }
    values.sort_unstable();
    let n = values.len();
    let median = (values[(n - 1) / 2] + values[n / 2]) as f64 / 2.;
    json!({"median":median, "positive":values.iter().filter(|&&v|v>0).count(),
        "negative":values.iter().filter(|&&v|v<0).count(), "count":n})
}

fn cohort(pairs: &[Pair], select: impl Fn(&Pair) -> bool) -> Value {
    let mut observed = Vec::new();
    let mut changes = Vec::new();
    for pair in pairs.iter().filter(|v| select(v)) {
        let ipc = pair.delta.iter().sum::<i64>();
        observed.push(ipc);
        changes.push((ipc, pair.delta));
    }
    let mut report = json!({"ipc":stats(observed)});
    for (k, name) in PHASES.into_iter().enumerate() {
        report[name] = json!({
            "delta":stats(changes.iter().map(|(_,parts)|parts[k]).collect()),
            "omit":stats(changes.iter().map(|(ipc,parts)|ipc-parts[k]).collect()),
        });
    }
    // Dispatch and resume are disjoint portions of this same IPC.
    report["omit_dispatch_resume"] = stats(
        changes
            .iter()
            .map(|(ipc, parts)| ipc - parts[3] - parts[7])
            .collect(),
    );
    report
}

pub(super) fn report(rows: &[Window]) -> Result<Value> {
    let p = pairs(rows)?;
    let mut counts = [0u32; 4];
    for pair in &p {
        let [a, b] = pair.retried;
        counts[usize::from(a) + 2 * usize::from(b)] += 1;
    }
    let clean = |pair: &Pair| pair.retried == [false, false];
    Ok(json!({"retry_masks":counts, "all":cohort(&p, |_|true),
        "no_retry":cohort(&p,clean),
        "odd":cohort(&p,|v|v.generation%2==1),
        "even":cohort(&p,|v|v.generation%2==0),
        "no_retry_odd":cohort(&p,|v|clean(v)&&v.generation%2==1),
        "no_retry_even":cohort(&p,|v|clean(v)&&v.generation%2==0)}))
}

#[test]
fn subtract_before_ranking_and_preserve_signed_ties() {
    let p = [(10, -10), (9, 0), (-8, 9), (0, 0)].map(|(delivery, reply)| {
        let mut delta = [0; 9];
        delta[3] = delivery;
        delta[7] = reply;
        Pair {
            generation: 1,
            delta,
            retried: [false, false],
        }
    });
    let r = cohort(&p, |_| true);
    assert_eq!(r["ipc"]["median"], 0.5);
    assert_eq!(r["omit_dispatch_resume"]["median"], 0.0);
    assert_eq!(r["dispatch"]["delta"]["median"], 4.5);
    assert_eq!(r["dispatch"]["omit"]["median"], 0.0);
    assert_eq!(r["resume"]["omit"]["median"], 4.5);
    assert_eq!(r["dispatch"]["omit"]["negative"], 1);
    assert_eq!(r["dispatch"]["omit"]["positive"], 1);
    assert!(cohort(&p, |_| false)["ipc"].is_null());
}

fn aggregate(rows: &[Value], cohort: &str) -> Result<Value> {
    let mut n = 0;
    let mut positive = 0;
    let mut largest = 0;
    let mut ranges = [[f64::INFINITY, f64::NEG_INFINITY]; 5];
    for row in rows {
        let group = &row[cohort];
        let ipc = &group["ipc"];
        n += ipc["count"].as_u64().context("empty cohort")?;
        positive += ipc["positive"].as_u64().context("positive count")?;
        let median = |v: &Value| v["median"].as_f64().context("missing median");
        let mut max = f64::NEG_INFINITY;
        for phase in PHASES {
            max = max.max(median(&group[phase]["delta"])?);
        }
        if median(&group["dispatch"]["delta"])? == max {
            largest += 1;
        }
        for (bounds, value) in ranges.iter_mut().zip([
            ipc,
            &group["dispatch"]["delta"],
            &group["resume"]["delta"],
            &group["service"]["delta"],
            &group["omit_dispatch_resume"],
        ]) {
            let m = median(value)?;
            bounds[0] = bounds[0].min(m);
            bounds[1] = bounds[1].max(m);
        }
    }
    let [[min, max], dispatch, resume, service, residual] = ranges;
    Ok(json!({"n":n,"positive":positive,"min":min,"max":max,
        "dispatch_largest":largest,"dispatch":dispatch,"resume":resume,
        "service":service,"residual":residual}))
}

#[test]
#[ignore = "requires make qualification-trace-position-phases-replay"]
fn replay() -> Result<()> {
    let mut direct = serde_json::Map::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let evidence = root.join("docs/qualification/dec31/trace-position-phases");
    let mut seen = BTreeSet::new();
    let mut digests = BTreeSet::new();
    let mut manifest = Vec::new();
    let mut rows = Vec::new();
    for (archive, groups, probe) in [
        ("kernel-clock", ["joint", "eight"], Probe::Budget),
        ("dual-eight", ["base", "trial"], Probe::Budget),
        ("retry-clock", ["base", "trial"], Probe::FirstWake),
        ("request20", ["base", "short"], Probe::FirstWake),
        ("all-wakes", ["base", "cross"], Probe::EveryWake),
    ] {
        let path = format!("docs/qualification/dec28/trace-{archive}/paired");
        replay_archive(
            &root.join(&path),
            groups,
            probe,
            &mut seen,
            |id, digest, row, windows| {
                direct.insert(format!("{archive}/{id}"), costs::profile(windows)?);
                ensure!(digests.insert(digest.to_owned()), "duplicate kernel CSV");
                manifest.push(format!("{digest}  {path}/{id}.csv"));
                rows.push(row);
                Ok(())
            },
        )?;
    }
    ensure!(rows.len() == 30 && seen.len() == 30);
    let expected = std::fs::read_to_string(evidence.join("csv.sha256"))?;
    manifest.sort();
    let mut lines = expected.lines().collect::<Vec<_>>();
    lines.sort();
    ensure!(manifest == lines, "archive identity mismatch");
    let mut masks = [0u64; 4];
    for r in &rows {
        for (i, total) in masks.iter_mut().enumerate() {
            *total += r["retry_masks"][i].as_u64().context("missing mask")?;
        }
    }
    let result = json!({"all":aggregate(&rows,"all")?,"clean":aggregate(&rows,"no_retry")?,
        "odd":aggregate(&rows,"no_retry_odd")?,"even":aggregate(&rows,"no_retry_even")?,
        "masks":masks});
    println!("POSITION_SUMMARY {result}");
    let expected: Value = serde_json::from_slice(&std::fs::read(evidence.join("summary.json"))?)?;
    ensure!(result == expected, "position summary drift");
    let path = evidence
        .with_file_name("trace-direct-cost")
        .join("ranks.json");
    let ranks = Value::Object(direct);
    println!("DIRECT_COST {ranks}");
    let expected: Value = serde_json::from_slice(&std::fs::read(path)?)?;
    ensure!(ranks == expected, "direct cost drift");
    Ok(())
}

#[path = "trace_direct_cost.rs"]
mod costs;

// SPDX-License-Identifier: BSD-2-Clause
//! Link the allocation and refusal checks to the next two serial calls.
use super::*;

#[derive(Default, serde::Serialize)]
struct Setup {
    setup_ticks: u64,
    group_ticks: u64,
    refusal_ticks: u64,
    group_checks: u64,
    group_long: usize,
    refusal_checks: u64,
    before_group_ticks: u64,
    between_ticks: u64,
    group_short: usize,
    refusal_short: usize,
    same_head_and_increasing_use: usize,
    crossed_minimum: usize,
    long_crossings: usize,
    retry: [usize; 2],
    long_retry: [usize; 2],
}

fn summarize(csv: &str, early: bool, direct: &(Vec<u32>, Vec<u32>)) -> Result<Value> {
    ensure!(csv.ends_with('\n') && csv.lines().count() == 200);
    let mut totals = Setup::default();
    let mut calls = String::new();
    for (i, line) in csv.lines().enumerate() {
        let (call, extra) = if i % 2 == 0 {
            let at = line
                .match_indices(',')
                .nth(14)
                .context("short leading call")?
                .0;
            (&line[..at], Some(&line[at + 1..]))
        } else {
            (line, None)
        };
        calls.push_str(call);
        calls.push('\n');
        let v = batch_budget::fields::<15>(Some(call))?;
        totals.retry[i % 2] += usize::from(v[3] > 1);
        totals.long_retry[i % 2] += usize::from(v[5] >= u64::from(LONG));
        let Some(extra) = extra else {
            continue;
        };
        let [setup, gb, gt, gc, gs, gh, gu, fb, ft, fc, fs, fh, fu] =
            batch_budget::fields::<13>(Some(extra))?;
        ensure!(
            gb + gt <= fb && fb + ft <= setup && gt > 0 && ft > 0,
            "pressure clock order"
        );
        for (n, short, head, used) in [(gc, gs, gh, gu), (fc, fs, fh, fu)] {
            ensure!(
                n > short && head <= 125000 && used + 1250 <= head,
                "invalid accepted retype"
            );
        }
        totals.setup_ticks += setup;
        totals.group_checks += gc;
        totals.refusal_checks += fc;
        totals.group_long += usize::from(gt >= u64::from(LONG));
        totals.before_group_ticks += gb;
        totals.between_ticks += fb - (gb + gt);
        totals.group_ticks += gt;
        totals.refusal_ticks += ft;
        totals.group_short += usize::from(gs > 0);
        totals.refusal_short += usize::from(fs > 0);
        // Generation one opens the channel and exercises denials first.
        // Equal amounts alone do not prove refill identity across an IRQ.
        if i != 0 && fh == v[1] && fu <= v[2] {
            totals.same_head_and_increasing_use += 1;
            if v[2] + 1250 > fh {
                totals.crossed_minimum += 1;
                totals.long_crossings += usize::from(v[5] >= u64::from(LONG));
            }
        }
    }
    let phases = spans(&calls, direct, true)?;
    Ok(json!({"reserved_first":early,"pressure":totals,"direct":phases}))
}

#[test]
fn pressure_entry_replay() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-front");
    replay(&dir)
}

#[test]
#[ignore = "requires pressure entry diagnostics and pilots in SCHED_WORK"]
fn new_pressure_entry() -> Result<()> {
    replay(Path::new(&std::env::var("SCHED_WORK")?))
}

fn replay(dir: &Path) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut distinct = BTreeSet::new();
    for profile in ["base", "early", "paired"] {
        let mut images = Vec::new();
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            verify_schedule(serial, false)?;
            let early = profile != "base";
            let observed = profile != "paired";
            let expected = early
                .then_some("[child-spawn-parent] lab pressure reserved first")
                .into_iter()
                .chain(observed.then_some("[child-spawn-parent] lab both budgets"));
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq(expected));
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            if observed {
                let mut csv = String::new();
                GzDecoder::new(fs::File::open(dir.join(format!("{id}.csv.gz")))?)
                    .take(1 << 18)
                    .read_to_string(&mut csv)?;
                ensure!(csv.len() < 1 << 18);
                println!("ENTRY {id} {}", summarize(&csv, early, &key[0])?);
                let (first, remaining) = csv.split_once('\n').unwrap();
                for (field, why) in [
                    (15, "pressure clock order"),
                    (26, "invalid accepted retype"),
                ] {
                    let mut bad = batch_budget::fields::<28>(Some(first))?;
                    bad[field] = 0;
                    let modified = format!("{}\n{remaining}", bad.map(|v| v.to_string()).join(","));
                    ensure!(summarize(&modified, early, &key[0])
                        .unwrap_err()
                        .to_string()
                        .contains(why));
                }
            } else {
                println!("FIRST {id} {row}");
            }
            images.push(trace_image::parse(&raw));
            ensure!(seen.insert(key));
        }
        ensure!(trace_image::homogeneous(&images, 3));
        ensure!(distinct.insert(images[0].as_ref().unwrap().marker()));
    }
    Ok(())
}

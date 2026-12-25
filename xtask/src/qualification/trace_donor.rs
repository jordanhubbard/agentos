// SPDX-License-Identifier: BSD-2-Clause
//! Distinguish collector-funded UART replies from requester-funded status replies.
use super::*;

fn funded(csv: &str, batches: &(Vec<u32>, Vec<u32>)) -> Result<Value> {
    use std::fmt::Write;
    ensure!(csv.ends_with('\n'));
    let mut original = String::new();
    let mut rows = csv.lines();
    let mut retries = 0;
    let mut transfers = 0;
    for i in 0..200 {
        for _ in 0..64 {
            writeln!(original, "{}", rows.next().context("missing request")?)?;
        }
        let row = rows.next().context("missing funding summary")?;
        let r = fields::<25>(Some(row))?;
        let traced = (i / 2 + 1 + i) % 2;
        ensure!(
            r[23] == 2 * traced && (traced == 1 || r[24] == 0),
            "collector funding mismatch"
        );
        transfers += r[23];
        retries += r[24];
        let (prefix, _) = row.rsplit_once(',').unwrap();
        writeln!(original, "{}", prefix.rsplit_once(',').unwrap().0)?;
    }
    ensure!(rows.next().is_none() && transfers == 200);
    let (observations, totals) = extract(&original, batches)?;
    Ok(
        json!({"collector_transfers":transfers,"collector_reply_retries":retries,"end":observations,"totals":totals}),
    )
}

#[test]
fn matched_donor() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-donor");
    replay(&dir)?;
    let control = read_receipt(&dir, "active", 2)?;
    let original = read_receipt(&dir.join("../trace-batch-end"), "end-1", 0)?;
    ensure!(trace_image::homogeneous(
        &[trace_image::parse(&control), trace_image::parse(&original)],
        2
    ));
    ensure!(control.contains("exit status: 81") && !control.contains("PASS [board="));
    ensure!(fs::read_to_string(dir.join("active.stderr"))? == "budget probe failed at 200\n");
    Ok(())
}

#[test]
#[ignore = "requires diagnostic and unobserved donor captures in SCHED_WORK"]
fn new_donor() -> Result<()> {
    replay(Path::new(&std::env::var("SCHED_WORK")?))
}

fn replay(dir: &Path) -> Result<()> {
    let mut seen = BTreeSet::new();
    let mut distinct = BTreeSet::new();
    for profile in ["fund", "paired"] {
        let mut images = Vec::new();
        for i in 1..=3 {
            let id = format!("{profile}-{i}");
            let raw = read_receipt(dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            live_trace_schedule(serial)?;
            check_child_authority(serial, false)?;
            check_fixed_pressure(serial, true)?;
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[rt] lab "))
                .eq(["[rt] lab serial IRQ budget bound"]));
            let probe = profile == "fund";
            ensure!(serial
                .lines()
                .filter(|s| s.starts_with("[child-spawn-parent] lab "))
                .eq(probe.then_some("[child-spawn-parent] lab batch end v1")));
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            if probe {
                let mut csv = String::new();
                GzDecoder::new(fs::File::open(dir.join(format!("{id}.csv.gz")))?)
                    .take(2 << 20)
                    .read_to_string(&mut csv)?;
                ensure!(csv.len() < 2 << 20);
                println!("FUNDED {id} {}", funded(&csv, &key[1])?);
                for (line, wrong) in [(64, 1), (129, 2)] {
                    let mut rows = csv.lines().map(str::to_string).collect::<Vec<_>>();
                    let mut end = fields::<25>(Some(&rows[line]))?;
                    end[23] = wrong;
                    rows[line] = end.map(|v| v.to_string()).join(",");
                    ensure!(funded(&(rows.join("\n") + "\n"), &key[1])
                        .unwrap_err()
                        .to_string()
                        .contains("collector funding mismatch"));
                }
            } else {
                println!("DONOR {id} {row}");
            }
            images.push(trace_image::parse(&raw));
            ensure!(seen.insert(key));
        }
        ensure!(trace_image::homogeneous(&images, 3));
        ensure!(distinct.insert(images[0].as_ref().unwrap().marker()));
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Refill occupancy at ready unblock checks, on the pinned lab kernel only.
use super::*;
use std::fmt::Write;

#[derive(Debug, Default, PartialEq)]
struct Observations {
    // Samples, peak entries, full samples, distinct windows seeing a full queue.
    occupancy: [[usize; 4]; 3],
    // For each endpoint, individual and batch windows with a >=25 ms wait,
    // each paired with the subset already seen full before that first wait.
    delays: [[usize; 4]; 2],
}

fn summarize(csv: &str, limits: [usize; 3]) -> Result<Observations> {
    let mut schedule = String::new();
    let mut counts = [[0; 4]; 3];
    let mut first_full = [[None; 3]; 400];
    let mut active = None;
    let mut previous = 0;
    for line in csv.lines() {
        let fields: [&str; 6] = line
            .split(',')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| anyhow::anyhow!("expected six fields"))?;
        let [window, event, role, slots, limit, ns] = fields;
        let id = window.parse::<usize>()?;
        ensure!((1..=400).contains(&id));
        let now = ns.parse::<u64>()?;
        if event == "start" {
            ensure!(active.replace(id).is_none());
            previous = 0;
        }
        ensure!(active == Some(id) && now >= previous);
        previous = now;
        if event == "finish" {
            active = None;
        }
        if !matches!(event, "single" | "multiple") {
            ensure!(slots == "0" && limit == "0");
            writeln!(schedule, "{window},{event},{role},{ns}")?;
            continue;
        }
        let role = role.parse::<usize>()?;
        ensure!((1..=3).contains(&role));
        let index = role - 1;
        let used = slots.parse::<usize>()?;
        let capacity = limits[index];
        // A singleton branches before the kernel loads queue capacity.
        if event == "single" {
            ensure!(used == 1 && limit == "0");
        } else {
            ensure!(limit.parse::<usize>()? == capacity && (2..=capacity).contains(&used));
        }
        let row = &mut counts[index];
        row[0] += 1;
        row[1] = row[1].max(used);
        if used == capacity {
            row[2] += 1;
            let first = &mut first_full[id - 1][index];
            if first.is_none() {
                *first = Some(now);
                row[3] += 1;
            }
        }
    }
    let mut delays = [[0; 4]; 2];
    for (i, window) in windows_count(&schedule, 400)?.iter().enumerate() {
        let phase = if i % 4 < 2 { 0 } else { 2 };
        for (index, row) in delays.iter_mut().enumerate() {
            if let Some(&(_, start, _)) = window
                .waits
                .iter()
                .find(|&&(role, start, end)| role == index + 1 && end - start >= 25_000_000)
            {
                row[phase] += 1;
                row[phase + 1] += usize::from(first_full[i][index].is_some_and(|t| t < start));
            }
        }
    }
    ensure!(counts.iter().all(|row| row[1] >= 2));
    Ok(Observations {
        occupancy: counts,
        delays,
    })
}

#[test]
fn refill_occupancy() -> Result<()> {
    let dir = archive().join("../trace-capacity");
    for (name, limits, occupancy, delays) in [
        (
            "sample",
            [58; 3],
            [
                [15922, 58, 7545, 178],
                [13492, 58, 4930, 202],
                [301, 22, 0, 0],
            ],
            [[4, 0, 120, 77], [0, 0, 25, 10]],
        ),
        (
            "wide",
            [250, 250, 58],
            [[14837, 157, 0, 0], [13523, 133, 0, 0], [300, 25, 0, 0]],
            [[5, 0, 107, 0], [0, 0, 16, 0]],
        ),
    ] {
        let log = fpu::read(&dir.join(format!("{name}.log.gz")))?;
        let csv = fpu::read(&dir.join(format!("{name}.csv.gz")))?;
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))? == "0\n");
        ensure!(log.contains("PASS [board=qemu_virt_aarch64]:") && !log.contains("FAIL [board="));
        let mut markers = vec!["[child-spawn-parent] lab refill samples",
            "[rt] trace SC bound parent serial collector 2000/50000 us extra refills priorities 150/225/235"];
        if name == "wide" {
            markers.push("[rt] lab both 248 extra refills");
        }
        ensure!(log
            .lines()
            .filter(|line| line.starts_with("[rt] trace SC")
                || line.starts_with("[rt] lab ")
                || line.starts_with("[child-spawn-parent] lab "))
            .eq(markers));
        assert_eq!(summarize(&csv, limits)?, Observations { occupancy, delays });
        assert!(summarize(&csv, [58, 250, 58]).is_err());
        assert!(summarize(&csv.replacen(",multiple,", ",single,", 1), limits).is_err());
        assert!(summarize(&csv.replacen("400,finish", "399,finish", 1), limits).is_err());
    }
    Ok(())
}

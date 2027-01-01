// SPDX-License-Identifier: BSD-2-Clause
//! Test-only attribution. The probe brackets a complete guest interval
//! and cannot locate delay more precisely inside the interval.
use super::*;
use crate::cmd_test::{summarize_ticks, timing_rows};

#[path = "trace_dual_wait.rs"]
mod dual_wait;

type Rows = [[u64; 13]; 400];

fn decode<const N: usize>(raw: &str) -> Result<[[u64; N]; 400]> {
    let mut rows = [[0; N]; 400];
    let mut lines = raw.lines();
    for row in &mut rows {
        let mut fields = lines.next().context("short interval capture")?.split(' ');
        for value in row {
            let field = fields.next().context("short interval row")?;
            *value = field.parse()?;
            ensure!(value.to_string() == field);
        }
        ensure!(fields.next().is_none());
    }
    ensure!(lines.next().is_none() && raw.ends_with('\n'));
    Ok(rows)
}

fn correlate(
    pid: u64,
    rows: &Rows,
    key: &TimingKey,
    ipc: &(Vec<u32>, Vec<u32>),
) -> Result<[[u64; 100]; 4]> {
    let tid = rows[0][1];
    ensure!(pid > 1 && tid > 1 && tid != pid);
    let mut last = (0, 0, 0);
    let mut waits = [[0; 100]; 4];
    for (i, &[process, thread, n, site, start, call, end, a, w0, b, c, w1, d]) in
        rows.iter().enumerate()
    {
        let generation = i / 4;
        let traced = (generation + 1 + i) % 2;
        let batch = i % 4 >= 2;
        let pair = &key[batch as usize];
        let select = |p: &(Vec<u32>, Vec<u32>)| {
            u64::from(if traced == 1 {
                p.1[generation]
            } else {
                p.0[generation]
            })
        };
        ensure!(pid == process && tid == thread && n == i as u64 + 1);
        ensure!(
            site == if !batch {
                1
            } else if traced == 1 {
                3
            } else {
                5
            }
        );
        ensure!(last.0 <= start && start < end && end - start == select(pair));
        ensure!(call == if batch { 0 } else { select(ipc) });
        ensure!(last.1 <= a && a <= b && b <= c && c <= d && 0 < w0 && last.2 <= w0 && w0 <= w1);
        // Host brackets must span both the recorded wait and the guest
        // elapsed time (one tick of endpoint quantization is possible).
        ensure!(w1 - w0 <= d - a && (end - start - 1) * 16 <= d - a);
        waits[2 * batch as usize + traced][generation] = w1 - w0;
        last = (end, d, w1);
    }
    Ok(waits)
}

fn report(key: &TimingKey, waits: &[[u64; 100]; 4]) -> Value {
    let mut best = key.clone();
    let mut totals = Vec::new();
    for (index, pair) in best.iter_mut().enumerate() {
        for traced in 0..2 {
            let series = if traced == 1 {
                &mut pair.1
            } else {
                &mut pair.0
            };
            let mut slow = Vec::new();
            let mut sum = 0u64;
            for (i, ticks) in series.iter_mut().enumerate() {
                let ns = waits[2 * index + traced][i];
                sum += ns;
                if *ticks >= 1_562_500 {
                    slow.push(json!([i + 1, *ticks, ns]));
                }
                // Round wait up and allow even time outside the MRS
                // pair to count. Keep at least one positive guest tick.
                if traced == 1 {
                    *ticks = u64::from(*ticks).saturating_sub(ns.div_ceil(16)).max(1) as u32;
                }
            }
            totals.push(json!({"wait_ns":sum,"slow":slow}));
        }
    }
    let [(a, b), (c, d)] = best;
    let add = |x: &[u32], y: &[u32]| x.iter().zip(y).map(|(i, j)| i + j).collect();
    let combined = summarize_ticks(add(&a, &c), add(&b, &d), 65);
    json!({"arms":totals,"optimistic":[summarize_ticks(a,b,1),summarize_ticks(c,d,64),combined]})
}

#[test]
#[ignore = "requires make qualification-trace-interval-replay"]
fn replay_intervals() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for id in ["sample1", "sample2", "sample3"] {
        let raw = calls::read_boot_log(&dir, id, 0)?;
        let pid = launch_pid(&raw, "interval")?;
        let (serial, costs, key) = host_wait::stock_diagnostic(&raw)?;
        let ipc = timing_rows(serial, "peer-ipc ")?;
        let data = calls::read_transcript(&dir.join(format!("{id}.rows.gz")))?;
        let mut rows = decode(&data)?;
        let waits = correlate(pid, &rows, &key, &ipc).with_context(|| id)?;
        ensure!(decode::<13>(&data.repeat(2)).is_err());
        ensure!(decode::<13>(data.split_once('\n').unwrap().1).is_err());
        ensure!(correlate(pid + 1, &rows, &key, &ipc).is_err());
        for i in 0..400 {
            let saved = rows[i];
            for col in [1, 2, 3, 5, 6, 11] {
                rows[i][col] = if col == 11 { 0 } else { saved[col] ^ 1 };
                ensure!(correlate(pid, &rows, &key, &ipc).is_err());
                rows[i] = saved;
            }
        }
        let model = report(&key, &waits);
        remember_capture(&mut seen, key, serial)?;
        println!("OBSERVED {id} {costs}");
        println!("INTERVAL {id} {model}");
    }
    Ok(())
}

#[test]
fn optimistic_wait_is_local_and_preserves_plain_samples() {
    let key = [
        (vec![100; 100], vec![120; 100]),
        (vec![200; 100], vec![240; 100]),
    ];
    let mut waits = [[0; 100]; 4];
    waits[0].fill(1600);
    waits[1].fill(17);
    waits[2].fill(3200);
    // Tie the two largest batch delays to the first two generations.
    // They cannot be carried over to reduce any other observation.
    waits[3][..2].fill(4800);
    let report = report(&key, &waits);
    let modeled = &report["optimistic"];
    for (i, (plain, traced)) in [(100, 118), (200, 240), (300, 358)].into_iter().enumerate() {
        assert_eq!(modeled[i]["baseline_p99"], plain);
        assert_eq!(modeled[i]["traced_p99"], traced);
    }
    assert_eq!(key[0].1[0], 120);
    assert_eq!(key[1].1[0], 240);
}
fn launch_pid(raw: &str, mode: &str) -> Result<u64> {
    let header = raw
        .split_once("=== Serial output ===\n")
        .context("serial")?
        .0;
    ensure!(header
        .lines()
        .filter(|s| s.contains("diagnostic TCG placement"))
        .eq([format!("[xtask:test] diagnostic TCG placement {mode}").as_str()]));
    let mut pids = header
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid = pids.next().context("QEMU pid")?.parse::<u32>()? as u64;
    ensure!(pids.next().is_none());
    Ok(pid)
}

type CpuRows = [[u64; 21]; 400];

// Thread CPU clock and elapsed time are distinct. Idle callbacks mark
// QEMU idle/resume pairs, which may themselves overlap host wait.
// A WFI with an interrupt pending need not result in a host sleep.
fn cpu_report(rows: &CpuRows, key: &TimingKey) -> Result<Value> {
    let mut previous = 0;
    let mut arms = [vec![], vec![], vec![], vec![]];
    let mut idle = [[0; 100]; 4];
    for (i, r) in rows.iter().enumerate() {
        let [cpu0, cpu1, sleep, wfi, release, irq, expiry, resumes]: [u64; 8] =
            r[13..].try_into()?;
        ensure!(previous <= cpu0 && cpu0 < cpu1 && cpu1 - cpu0 <= r[12] - r[7]);
        ensure!(sleep <= r[10] - r[9] && (sleep > 0) == (resumes > 0) && resumes <= wfi);
        ensure!([wfi, release, irq, expiry, resumes]
            .iter()
            .all(|&x| x <= u32::MAX.into()));
        previous = cpu1;
        let generation = i / 4;
        let arm = i % 4 / 2 * 2 + (generation + 1 + i) % 2;
        idle[arm][generation] = sleep;
        arms[arm].push([
            r[6] - r[4],
            generation as u64 + 1,
            r[5],
            cpu1 - cpu0,
            sleep,
            r[11] - r[8],
            wfi,
            release,
            irq,
            expiry,
            resumes,
        ]);
    }
    let stats = arms.map(|mut arm| {
        arm.sort_unstable();
        let slow: Vec<_> = arm.iter().filter(|r| r[0] >= 1_562_500).collect();
        let sum = |index: usize| slow.iter().map(|r| r[index]).sum::<u64>();
        json!({"middle":[arm[49],arm[50]],"p99":arm[98],
        "long":slow.len(),"long_wfi":slow.iter().filter(|r|r[6]>0).count(),
        "long_release":slow.iter().filter(|r|r[7]>0).count(),
        "long_idle":slow.iter().filter(|r|r[4]>0).count(),
        "long_guest_ns":16*sum(0),"long_cpu_ns":sum(3),"long_idle_ns":sum(4),
        "long_wait_ns":sum(5)})
    });
    Ok(json!({"arms":stats,"without_idle":report(key,&idle)["optimistic"]}))
}

#[test]
#[ignore = "requires make qualification-trace-interval-cpu-replay"]
fn replay_cpu_intervals() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for id in ["run1", "run2", "run3", "park1", "park2", "park3"] {
        let raw = calls::read_boot_log(&dir, id, 0)?;
        let park = id.starts_with("park");
        let pid = launch_pid(&raw, if park { "park" } else { "cpu" })?;
        ensure!(launch_pid(&raw, if park { "cpu" } else { "park" }).is_err());
        let (serial, costs, key) = host_wait::stock_diagnostic(&raw)?;
        let ipc = timing_rows(serial, "peer-ipc ")?;
        let data = calls::read_transcript(&dir.join(format!("{id}.rows.gz")))?;
        let spans = if park {
            Some(decode::<23>(&data)?)
        } else {
            None
        };
        let mut rows: CpuRows = if let Some(full) = &spans {
            ensure!(decode::<21>(&data).is_err());
            std::array::from_fn(|i| full[i][..21].try_into().unwrap())
        } else {
            ensure!(decode::<23>(&data).is_err());
            decode(&data)?
        };
        let timing: Rows = std::array::from_fn(|i| rows[i][..13].try_into().unwrap());
        correlate(pid, &timing, &key, &ipc).with_context(|| id)?;
        let model = cpu_report(&rows, &key).with_context(|| id)?;
        ensure!(decode::<13>(&data).is_err());
        for i in 0..400 {
            let saved = rows[i];
            for col in 13..21 {
                rows[i][col] = u64::MAX;
                ensure!(cpu_report(&rows, &key).is_err());
                rows[i] = saved;
            }
        }
        if let Some(mut full) = spans {
            let detail = park_report(&full, &key).with_context(|| id)?;
            for i in 0..400 {
                let saved = full[i];
                for col in [21, 22] {
                    full[i][col] = u64::MAX;
                    ensure!(park_report(&full, &key).is_err());
                    full[i] = saved;
                }
            }
            println!("PARK {id} {detail}");
        }
        remember_capture(&mut seen, key, serial)?;
        println!("OBSERVED {id} {costs}");
        println!("RESIDENCY {id} {model}");
    }
    Ok(())
}

fn park_report(rows: &[[u64; 23]; 400], key: &TimingKey) -> Result<Value> {
    let mut saved = [[0; 100]; 4];
    let mut totals = [[0u64; 6]; 4];
    let mut ranks = [vec![], vec![], vec![], vec![]];
    for (i, r) in rows.iter().enumerate() {
        let (spans, park) = (r[21], r[22]);
        let cpu = r[14] - r[13];
        ensure!(spans <= r[18] && park <= cpu && (spans > 0) == (park > 0));
        let generation = i / 4;
        let arm = i % 4 / 2 * 2 + (generation + 1 + i) % 2;
        saved[arm][generation] = r[15].checked_add(park).context("duration overflow")?;
        let ticks = r[6] - r[4];
        let row = &mut totals[arm];
        row[0] += u64::from(spans > 0);
        row[1] += park;
        if ticks >= 1_562_500 {
            row[2] += u64::from(spans > 0);
            row[3] += park;
            row[4] += cpu;
            row[5] += 1;
        }
        ranks[arm].push([ticks, generation as u64 + 1, spans, park]);
    }
    let tails = ranks.map(|mut arm| {
        arm.sort_unstable();
        [arm[49], arm[50], arm[98]]
    });
    Ok(
        json!({"totals":totals,"ranks":tails,"without_idle_or_park":report(key,&saved)["optimistic"]}),
    )
}

// Decode is a host interval inside the guest IPC interval. The first
// user instruction may have waited after kernel return before this
// observer starts. The bracket cannot measure that delay.
fn decode_edge(r: &[u64; 29]) -> Result<u64> {
    let [start, end, sleep, wfi, release, irq, expiry, resume]: [u64; 8] = r[21..].try_into()?;
    if r[3] != 1 {
        ensure!(r[21..].iter().all(|&v| v == 0));
        return Ok(0);
    }
    ensure!(r[9] <= start && start < end && end <= r[10]);
    let elapsed = end - start;
    ensure!(
        elapsed <= (r[5] + 1) * 16
            && sleep <= elapsed
            && (sleep > 0) == (resume > 0)
            && resume <= wfi
    );
    // These are subsets, not separate time to add to the outer interval.
    for (inner, outer) in [sleep, wfi, release, irq, expiry, resume]
        .iter()
        .zip(&r[15..21])
    {
        ensure!(inner <= outer);
    }
    Ok(elapsed)
}

#[test]
fn decode_requires_nested_times_and_events() {
    let mut row = [0; 29];
    row[3] = 1;
    row[5] = 9;
    row[9] = 80;
    row[10] = 300;
    row[15..21].copy_from_slice(&[40, 1, 1, 1, 1, 1]);
    row[21..].copy_from_slice(&[90, 250, 40, 1, 1, 1, 1, 1]);
    assert_eq!(decode_edge(&row).unwrap(), 160);
    for (col, bad) in [
        (3, 3),
        (21, 79),
        (21, 250),
        (22, 251),
        (10, 249),
        (23, 41),
        (23, 0),
        (24, 0),
        (25, 2),
        (26, 2),
        (27, 2),
        (28, 2),
    ] {
        let mut changed = row;
        changed[col] = bad;
        assert!(decode_edge(&changed).is_err());
    }
}

#[test]
#[ignore = "requires make qualification-trace-return-replay"]
fn replay_return_irq() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    for id in ["run1", "run2", "run3", "restored"] {
        let raw = calls::read_boot_log(&dir, id, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("missing images")?
            .matches_pilot(
                "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e",
                "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf"
            ));
        if id == "restored" {
            let (_, key) = measurements(&raw, Profile::Paired)?;
            remember_capture(&mut seen, key, framed_serial(&raw)?)?;
            continue;
        }
        let pid = launch_pid(&raw, "decode")?;
        let (serial, costs, key) = host_wait::verified_diagnostic(&raw)?;
        let rows = decode::<29>(&calls::read_transcript(&dir.join(format!("{id}.rows.gz")))?)?;
        let times: Rows = std::array::from_fn(|i| rows[i][..13].try_into().unwrap());
        let cpu: CpuRows = std::array::from_fn(|i| rows[i][..21].try_into().unwrap());
        correlate(pid, &times, &key, &timing_rows(serial, "peer-ipc ")?)?;
        cpu_report(&cpu, &key)?;
        let mut arms = [Vec::new(), Vec::new()];
        for (i, r) in rows.iter().enumerate() {
            let ns = decode_edge(r)?;
            if r[3] != 1 {
                continue;
            }
            let generation = i / 4 + 1;
            arms[(generation + i) % 2].push([ns, generation as u64, r[5], r[26], r[23], r[18]]);
        }
        for (arm, mut values) in arms.into_iter().enumerate() {
            ensure!(values.len() == 100);
            values.sort_unstable();
            let report = json!({"max":values[99],"p99":values[98],
                "decode_irq":values.iter().filter(|r|r[3]>0).count(),
                "slow_decode":values.iter().filter(|r|r[0]>=1_000_000).collect::<Vec<_>>(),
                "slow_ipc":values.iter().filter(|r|r[2]>=62500).collect::<Vec<_>>()});
            println!("RETURN {id} {arm} {report}");
        }
        println!("OBSERVED {id} {costs}");
        remember_capture(&mut seen, key, serial)?;
    }
    Ok(())
}

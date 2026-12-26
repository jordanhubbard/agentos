// SPDX-License-Identifier: BSD-2-Clause
//! Pair single-vCPU kernel path counts with guest-reported timing samples.
//! Alternating execution order differs from the fixed order of serial fields.
use std::{fs, path::Path};

fn correlate(serial: &str, probes: &str) -> [[usize; 6]; 4] {
    classify(serial, probes, None)
}

// Group by measured mode, then short or long. Each row records intervals,
// intervals with each participant enqueued at least once and no enqueue.
type Attribution = [[[usize; 6]; 2]; 4];
fn classify(
    serial: &str,
    probes: &str,
    mut attribution: Option<&mut Attribution>,
) -> [[usize; 6]; 4] {
    assert!(serial
        .lines()
        .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
            && l.contains("100 ordered batches of 64")));
    let mut timing = serial.lines().filter(|s| {
        s.starts_with("peer-ticks ")
            || s.starts_with("batch-ticks ")
            || s.starts_with("peer-drain ")
    });
    let mut events = probes.lines();
    let mut counts = [[0; 6]; 4];
    for generation in 1..=100 {
        let mut charged = 0;
        for (group, name) in ["direct", "batch"].into_iter().enumerate() {
            let mut fields = timing.next().unwrap().split_whitespace();
            assert_eq!(fields.next().unwrap(), ["peer-ticks", "batch-ticks"][group]);
            assert_eq!(fields.next().unwrap().parse::<usize>().unwrap(), generation);
            let ticks: [u64; 2] = fields
                .map(|x| x.parse().unwrap())
                .collect::<Vec<_>>()
                .try_into()
                .unwrap();
            charged += ticks[1];
            for step in 0..2 {
                let traced = (generation + step) % 2;
                let mut row = events.next().unwrap().split(',');
                assert_eq!(row.next().unwrap(), name, "interval type mismatch");
                let [enqueue, idle, irq, ends]: [u64; 4] = row
                    .by_ref()
                    .take(4)
                    .map(|x| x.parse().unwrap())
                    .collect::<Vec<_>>()
                    .try_into()
                    .unwrap();
                let t = ticks[traced];
                assert!(t > 0 && t < 62_500_000);
                let long = t >= 1_562_500;
                if let Some(ref mut out) = attribution {
                    let roles: [u32; 4] = row
                        .by_ref()
                        .map(|x| x.parse().unwrap())
                        .collect::<Vec<_>>()
                        .try_into()
                        .unwrap();
                    assert_eq!(
                        roles.iter().copied().map(u64::from).sum::<u64>(),
                        enqueue,
                        "unaccounted enqueue"
                    );
                    let stats = &mut out[2 * group + traced][usize::from(long)];
                    stats[0] += 1;
                    for (index, value) in roles.into_iter().enumerate() {
                        stats[1 + index] += usize::from(value > 0);
                    }
                    stats[5] += usize::from(enqueue == 0);
                }
                assert!(row.next().is_none());
                let totals = &mut counts[2 * group + traced];
                for (total, occurred) in totals.iter_mut().zip([
                    long,
                    long && enqueue > 0,
                    long && idle > 0,
                    long && irq > 0,
                    long && ends > 0,
                    !long && enqueue > 0,
                ]) {
                    *total += usize::from(occurred);
                }
            }
        }
        let mut drain = timing.next().unwrap().split_whitespace();
        assert_eq!(drain.next(), Some("peer-drain"));
        assert_eq!(drain.next().unwrap().parse::<usize>().unwrap(), generation);
        let delay = drain.next().unwrap().parse::<u64>().unwrap();
        assert!(drain.next().is_none() && charged <= delay && delay < 62_500_000);
    }
    assert!(events.next().is_none() && timing.next().is_none());
    counts
}

#[test]
fn replay_scheduler_observations() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-scheduler");
    for i in 1..=3 {
        let text = fs::read_to_string(root.join(format!("{i}.txt"))).unwrap();
        let events = fs::read_to_string(root.join(format!("{i}.csv"))).unwrap();
        let result = correlate(&text, &events);
        let expected = [
            [(5, 15), (7, 14), (100, 0), (100, 0)],
            [(3, 35), (2, 28), (100, 0), (100, 0)],
            [(2, 34), (4, 19), (98, 1), (100, 0)],
        ];
        for (row, (long, short_queued)) in result.into_iter().zip(expected[i - 1]) {
            assert_eq!(row, [long, long, long, long, long, short_queued]);
        }
    }
}

#[test]
#[should_panic(expected = "interval type mismatch")]
fn reject_swapped_interval_type() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-scheduler");
    let text = fs::read_to_string(root.join("1.txt")).unwrap();
    let events = fs::read_to_string(root.join("1.csv")).unwrap();
    correlate(&text, &events.replacen("direct,", "batch,", 1));
}

#[test]
#[ignore = "requires three new paired boot logs and plugin counters"]
fn correlate_new_boots() {
    let root = std::path::PathBuf::from(std::env::var_os("SCHED_WORK").unwrap());
    let mut boots = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for i in 1..=3 {
        let text = fs::read_to_string(root.join(format!("{i}.log"))).unwrap();
        let events = fs::read_to_string(root.join(format!("{i}.csv"))).unwrap();
        assert_eq!(text.matches("=== Serial output ===").count(), 1);
        let (_, serial) = text.split_once("=== Serial output ===").unwrap();
        assert_eq!(
            serial
                .matches("[child-spawn-parent] paired trace publication 100 signals")
                .count(),
            1
        );
        let counts = correlate(serial, &events);
        assert!(seen.insert(events.clone()), "duplicate probe stream");
        for path in 1..=4 {
            assert!(
                events.lines().any(|line| line
                    .split(',')
                    .nth(path)
                    .unwrap()
                    .parse::<u64>()
                    .unwrap()
                    > 0),
                "missing kernel path {path}"
            );
        }
        boots.push(counts);
    }
    let summary = serde_json::json!({
        "groups":["plain","published","plain_batch","traced_batch"],
        "columns":["long","long_enqueue","long_idle","long_interrupt","long_end_timeslice","short_enqueue"],
        "long_ticks":1562500, "boots":boots
    });
    let out = fs::File::create_new(root.join("scheduler.json")).unwrap();
    serde_json::to_writer_pretty(out, &summary).unwrap();
}

fn attribution(path: &Path, extension: &str) -> Vec<Attribution> {
    let mut seen = std::collections::BTreeSet::new();
    (1..=3)
        .map(|i| {
            let text = fs::read_to_string(path.join(format!("{i}.{extension}"))).unwrap();
            let events = fs::read_to_string(path.join(format!("{i}.csv"))).unwrap();
            let mut out = Attribution::default();
            let serial = if extension == "log" {
                assert_eq!(text.matches("=== Serial output ===").count(), 1);
                text.split_once("=== Serial output ===").unwrap().1
            } else {
                &text
            };
            assert_eq!(
                serial
                    .matches("[child-spawn-parent] paired trace publication 100 signals")
                    .count(),
                1
            );
            classify(serial, &events, Some(&mut out));
            assert!(seen.insert(events), "duplicate events");
            out
        })
        .collect()
}

#[test]
#[ignore = "requires three new identity probe runs"]
fn attribute_new_boots() {
    let path = std::path::PathBuf::from(std::env::var_os("SCHED_WORK").unwrap());
    let results = attribution(&path, "log");
    let file = fs::File::create_new(path.join("attribution.json")).unwrap();
    serde_json::to_writer(file, &results).unwrap();
}

#[test]
fn replay_role_counts() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-identity");
    let expected: Vec<Attribution> =
        serde_json::from_slice(&fs::read(path.join("attribution.json")).unwrap()).unwrap();
    assert_eq!(attribution(&path, "txt"), expected);
}

#[test]
#[should_panic(expected = "unaccounted enqueue")]
fn reject_inconsistent_attribution() {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-identity");
    let text = fs::read_to_string(path.join("1.txt")).unwrap();
    classify(
        &text,
        "direct,1,0,0,0,0,0,0,0",
        Some(&mut Attribution::default()),
    );
}

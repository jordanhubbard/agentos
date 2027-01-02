// SPDX-License-Identifier: BSD-2-Clause
//! Offline only. The private collector timestamps its own ring snapshot
//! before returning the consumed bytes to that same producer.
use super::*;
use crate::cmd_test::trace_slices;

#[path = "trace_cursor.rs"]
mod cursor;
#[path = "trace_endpoint.rs"]
mod endpoint;
#[path = "trace_frame_group.rs"]
mod frame_group;
#[path = "trace_group37.rs"]
mod group37;
#[path = "trace_host_placement.rs"]
mod host_placement;
#[path = "trace_invert.rs"]
mod invert;
#[path = "trace_joint_tail.rs"]
mod joint_tail;
#[path = "trace_oneway.rs"]
mod oneway;
#[path = "trace_serial20.rs"]
mod serial20;
#[path = "trace_serial37.rs"]
mod serial37;
#[path = "trace_short_refill.rs"]
mod short_refill;
#[path = "trace_status_edges.rs"]
mod status_edges;
#[path = "trace_unblock.rs"]
mod unblock;

#[derive(Default, serde::Serialize)]
struct Delays {
    yielded: u32,
    long: u32,
    long_yielded: u32,
    // Intersections of the post-resume wait with the four collector phases.
    // Before scan, through first record, rest of scan, after final sample.
    ticks: [u64; 4],
    longest_phase: [u32; 4],
}

fn fields<const N: usize>(line: &str, prefix: &str, generation: u32) -> Result<[u32; N]> {
    let mut values = line
        .strip_prefix(prefix)
        .context("wrong release row")?
        .split(' ');
    ensure!(values.next().context("generation")?.parse::<u32>()? == generation);
    let mut row = [0; N];
    for field in &mut row {
        *field = values.next().context("short release row")?.parse()?;
    }
    ensure!(values.next().is_none());
    Ok(row)
}

impl Delays {
    fn add(&mut self, edge: [u32; 5], signal: [u32; 2], total: u32, decision: u32) -> Result<()> {
        let [begin, first, end, wait, yields] = edge;
        let [entry, resumed] = signal;
        // A previously pending wake can start draining before Signal.
        ensure!(decision <= begin && begin <= first && first <= end && end <= total);
        ensure!(decision <= entry && entry < resumed && resumed <= total);
        ensure!(if yields == 0 {
            wait == 0
        } else {
            resumed <= wait && wait <= total && yields <= total - wait
        });
        self.yielded += u32::from(yields > 0);
        if total - resumed >= 1_562_500 {
            self.long += 1;
            self.long_yielded += u32::from(yields > 0);
            let mut last = resumed;
            let mut spans = [0; 4];
            for (i, t) in [begin, first, end, total].into_iter().enumerate() {
                spans[i] = t.saturating_sub(last);
                self.ticks[i] += u64::from(spans[i]);
                last = last.max(t);
            }
            ensure!(spans.iter().sum::<u32>() == total - resumed);
            self.longest_phase[(0..4).max_by_key(|&i| spans[i]).unwrap()] += 1;
        }
        Ok(())
    }
}

#[test]
fn release_intersections() -> Result<()> {
    let mut d = Delays::default();
    d.add([8, 16, 24, 21, 1], [10, 20], 1_562_520, 7)?;
    assert_eq!(d.ticks, [0, 0, 4, 1_562_496]);
    assert_eq!(d.long_yielded, 1);
    d.add([8, 16, 18, 0, 0], [10, 20], 1_562_519, 7)?;
    assert_eq!(d.long, 1);
    for bad in [
        [6, 11, 15, 0, 0],
        [9, 12, 11, 0, 0],
        [9, 12, 31, 0, 0],
        [9, 12, 15, 19, 1],
        [9, 12, 15, 21, 0],
        [9, 12, 15, 21, 10],
    ] {
        assert!(d.add(bad, [10, 20], 30, 7).is_err());
    }
    for bad in [
        "edge 1 2",
        "edge 2 2 3",
        "edge 1 2 3 4",
        "edge 1 2 4294967296",
    ] {
        assert!(fields::<2>(bad, "edge ", 1).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires timestamped collector images"]
fn replay_release() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    for profile in ["stock", "scaled", "sp25", "updated"] {
        let mut images = Vec::new();
        let mut delays = Delays::default();
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(&dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            checked_schedule(
                serial,
                if matches!(profile, "stock" | "updated") {
                    "normal"
                } else {
                    profile
                },
            )?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (_, key) = tests::replay_diagnostic(&raw, serial)?;
            remember_capture(&mut seen, key, serial)?;
            let split = trace_slices::check(serial, true)?.context("missing slices")?;
            let mut reported = raw
                .lines()
                .filter_map(|s| s.strip_prefix("[xtask:test] diagnostic batch slices "));
            ensure!(
                serde_json::from_str::<Value>(reported.next().context("missing report")?)? == split
                    && reported.next().is_none()
            );
            let mut rows = serial.lines().filter(|l| {
                [
                    "release-edge",
                    "signal-slices",
                    "batch-ticks",
                    "traced-slices",
                ]
                .iter()
                .any(|s| l.contains(s))
            });
            let prior = delays.long;
            for g in 1..=100 {
                let mut next = || rows.next().context("missing release observation");
                let [_, total] = fields(next()?, "batch-ticks ", g)?;
                let [_, _, _, decision] = fields(next()?, "traced-slices ", g)?;
                let edge = fields(next()?, "release-edge ", g)?;
                let signal = fields(next()?, "signal-slices ", g)?;
                delays.add(edge, signal, total, decision)?;
            }
            ensure!(rows.next().is_none());
            ensure!(split[1]["tail"]["at_least_25_ms"][2] == delays.long - prior);
            images.push(trace_image::parse(&raw));
        }
        require_variant(&images, &mut unique)?;
        println!("RELEASE {profile} {}", serde_json::to_string(&delays)?);
    }
    replay_drivers(&dir, ["old", "write"], &mut seen, &mut unique)
}

#[test]
#[ignore = "requires paired block copy captures"]
fn replay_blocks() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_drivers(
        &dir,
        ["stock", "blocks", "force"],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

#[test]
#[ignore = "requires paired compiler tuning captures"]
fn replay_tune() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_drivers(
        &dir,
        ["stock", "tune"],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

#[test]
#[ignore = "requires paired reply reset captures"]
fn replay_reset() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_drivers(
        &dir,
        ["stock", "lazy"],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

// All driver pilots postdate the per-generation IPC records. The
// general series reader also accepts older images without these rows.
fn driver_measurements(raw: &str) -> Result<(Value, TimingKey)> {
    let (row, key) = measurements(raw, Profile::Paired)?;
    ensure!(
        row["publication"].get("direct_components").is_some(),
        "driver pilot requires all 100 IPC intervals"
    );
    tests::reported_metrics(raw, row, key)
}

fn replay_drivers<const N: usize>(
    dir: &Path,
    drivers: [&str; N],
    seen: &mut BTreeSet<CaptureKey>,
    unique: &mut BTreeSet<String>,
) -> Result<()> {
    replay_captures(dir, drivers.map(|driver| (driver, None)), seen, unique)
}

fn replay_captures<const N: usize>(
    dir: &Path,
    drivers: [(&str, Option<(&str, &str)>); N],
    seen: &mut BTreeSet<CaptureKey>,
    unique: &mut BTreeSet<String>,
) -> Result<()> {
    screen_captures(dir, drivers, seen, unique).map(|_| ())
}

// A valid transcript can still miss the cost limits. Keep the number
// of passing boots for each image separate from replay success.
fn screen_captures<const N: usize>(
    dir: &Path,
    drivers: [(&str, Option<(&str, &str)>); N],
    seen: &mut BTreeSet<CaptureKey>,
    unique: &mut BTreeSet<String>,
) -> Result<[usize; N]> {
    let mut passes = [0; N];
    // Hold the plain framegroup control fixed for additional cross-boot
    // comparisons only. Qualification always uses the paired arm in each boot.
    let names = drivers.iter().map(|(name, _)| *name);
    let five_control = names.clone().eq(["five", "trio"]) || names.clone().eq(["five", "half"]);
    let trio_control = names.clone().eq(["trio", "fifo16"]);
    let fifo_control = matches!(
        drivers.as_slice(),
        [
            ("fifo25", _),
            ("fifohalf" | "fifo28" | "fifo3" | "fifo15", _)
        ]
    );
    let mid_control =
        matches!(drivers.as_slice(), [("frame25", _), (variant, _)] if mid_variant(variant));
    let frame_control = names.clone().eq(["framegroup", "deepgroup", "serial20"])
        || names.clone().eq(["framegroup", "frame25"])
        || names.clone().eq(["framegroup", "five"])
        || names.eq(["framegroup", "fold"]);
    let compare_serial37 = drivers.iter().any(|(name, _)| *name == "serial37");
    let writer_trial = drivers
        .iter()
        .any(|(name, _)| matches!(*name, "inline" | "midcarry"));
    let compare_plain = drivers.iter().any(|(name, _)| {
        mid_variant(name)
            || matches!(
                *name,
                "unblock" | "ratio" | "serial10" | "five" | "frame25" | "fold" | "fifo16"
            )
    });
    // Limit execution-order attribution to pinned images with this pairing loop.
    let alternating = drivers.iter().any(|(name, _)| {
        if mid_variant(name) {
            return true;
        }
        matches!(
            *name,
            "asym"
                | "longserial"
                | "offset"
                | "lanes"
                | "group"
                | "joined"
                | "prefix"
                | "inline"
                | "fold"
                | "deepgroup"
                | "serial20"
                | "five"
                | "frame25"
                | "fifo16"
                | "unblock"
                | "ratio"
                | "serial10"
                | "short8"
                | "deepirq"
                | "serialonly"
                | "shortpair"
                | "sender"
                | "tandem"
                | "sporadic"
        )
    }) && drivers.iter().all(|(_, pins)| pins.is_some());
    let mut controls = Vec::new();
    let mut candidates = Vec::new();
    for (index, (driver, expected)) in drivers.into_iter().enumerate() {
        let mut images = Vec::new();
        let mut launches = Vec::new();
        let mut cost_passes = 0;
        let mut repeat_keys = Vec::new();
        for n in 1..=3 {
            let file = if driver == "frame25" { "mid" } else { driver };
            let id = format!("{file}-{n}");
            let raw = read_receipt(&dir.join("paired"), &id, 0)?;
            let identity = trace_image::parse(&raw).context("pilot launch identity")?;
            if let Some((loader, image)) = expected {
                ensure!(
                    identity.matches_pilot(loader, image),
                    "unexpected {id} loader, capture mode or OS image"
                );
            }
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, driver)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            ensure!(!serial.contains("release-edge"));
            let (row, key) = driver_measurements(&raw)?;
            if ["publication", "batch", "combined"]
                .iter()
                .all(|k| row[k]["within_cost_target"] == true)
            {
                cost_passes += 1;
            }
            let ipc = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
            if compare_serial37 {
                let delays = serial37::paired_delays(&key[1].0, &key[1].1)?;
                println!("PAIRED_DELAYS {id} {}", json!(delays));
            }
            if writer_trial {
                println!(
                    "WRITER_BOUND {id} {}",
                    cursor::writer_bound(serial, &key, &ipc.1)?
                );
            }
            println!(
                "JOINT_TAIL {id} {}",
                joint_tail::report(&key, &ipc.1, &row)?
            );
            let crossings = before::direct_crossings(&key[0].0, &key[0].1, &ipc.1)?;
            println!(
                "DIRECT_BUDGET {id} {}",
                post::direct_budget(&key[0], &ipc.1)?
            );
            println!("DIRECT_CROSSINGS {id} {crossings}");
            let rates = before::direct_rates(&key[0].0, &key[0].1, &ipc.1)?;
            ensure!(
                row["publication"]["within_cost_target"]
                    == (rates["fails_rate"] == false && crossings["fails_latency"] == false),
                "direct ranks disagree with qualification for {id}"
            );
            println!("DIRECT_RATES {id} {rates}");
            let median = combined_median(&key, &ipc.1);
            let crossings = combined_crossings(&key, &ipc.1);
            let rate_ok = median["fails_rate"] == false;
            let tail_ok = crossings["rows"].as_array().context("paired ranks")?.len() < 2;
            ensure!(
                row["combined"]["within_cost_target"] == (rate_ok && tail_ok),
                "combined ranks disagree with qualification for {id}"
            );
            println!("COMBINED_MEDIAN {id} {median}");
            println!("COMBINED_CROSSINGS {id} {crossings}");
            let model = publication_sensitivity(&key, &ipc);
            println!("SENSITIVITY {id} {model}");
            println!("BATCH_SAVINGS {id} {}", post::batch_report(&key));
            let cut = post::service_cut(&key, &ipc.1)?;
            for (scope, name) in [
                ("direct", "publication"),
                ("batch", "batch"),
                ("combined", "combined"),
            ] {
                ensure!(
                    (cut[scope] == 0) == (row[name]["within_cost_target"] == true),
                    "service cut and measured verdict disagree for {id} {scope}"
                );
            }
            println!("SERVICE_CUT {id} {cut}");
            println!(
                "MINIMUM_GENERATIONS {id} {}",
                post::minimum_generations(&key, &ipc.1)
            );
            let delays = long_intervals(&key, &ipc);
            if alternating {
                let direct = by_position(&key[0].0, &key[0].1)?;
                let batch = by_position(&key[1].0, &key[1].1)?;
                for (name, report) in [("publication", &direct), ("batch", &batch)] {
                    let first = report["traced"][0]["crossings"]
                        .as_u64()
                        .context("first count")?;
                    let second = report["traced"][1]["crossings"]
                        .as_u64()
                        .context("second count")?;
                    let base = row[name]["baseline_p99"].as_u64().context("plain p99")?;
                    let trace = row[name]["traced_p99"].as_u64().context("traced p99")?;
                    ensure!(report["plain_p99"] == base);
                    ensure!((first + second <= 1) == (10 * trace < 11 * base));
                }
                println!("POSITIONS {id} {}", json!({"direct":direct,"batch":batch}));
            }
            println!("WINDOWS {id} {}", period_windows(&key, &ipc));
            println!("PERIOD_OFFSETS {id} {}", phase::report(&key, &ipc));
            if matches!(driver, "stock" | "longserial" | "offset") {
                println!(
                    "SERIAL_OFFSETS {id} {}",
                    phase::with_periods([25, 97, 100], &key, &ipc)
                );
            }
            println!("INTERVALS {id} {delays}");
            println!(
                "IPC_EXPOSURE {id} {}",
                json!({"plain":ipc_exposure(&ipc.0),"traced":ipc_exposure(&ipc.1)})
            );
            println!(
                "MEASURED_WINDOWS {id} {}",
                json!({
                    "plain":measured_windows(&key[0].0,&ipc.0,&key[1].0)?,
                    "traced":measured_windows(&key[0].1,&ipc.1,&key[1].1)?
                })
            );
            let delivery =
                crate::cmd_test::qualification::trace_series::delivery::breakdown(serial, &key)?;
            println!("DELIVERY {id} {delivery}");
            launches.push(Launch {
                boot: n,
                costs: Some(campaign::classify(&key, &row)?),
                log_sha256: Some(format!("{:x}", Sha256::digest(raw.as_bytes()))),
                tails: Some(recurrence::collect(&key)),
                ..Default::default()
            });
            remember_capture(seen, key.clone(), serial)?;
            if compare_plain {
                repeat_keys.push(key.clone());
            }
            images.push(Some(identity));
            println!("PILOT {id} {row}");
            if driver == "stock"
                || (frame_control && driver == "framegroup")
                || (five_control && driver == "five")
                || (mid_control && driver == "frame25")
                || (fifo_control && driver == "fifo25")
                || (trio_control && driver == "trio")
            {
                controls.push((id, key));
            } else {
                candidates.push((id, key));
            }
        }
        require_variant(&images, unique)?;
        if compare_plain {
            let keys = repeat_keys
                .try_into()
                .map_err(|_| anyhow::anyhow!("need three plain arms"))?;
            println!("PLAIN_REPEATS {driver} {}", unblock::repeats(&keys));
        }
        let costs = json!({"boots": launches.len(), "all_scopes_passed": cost_passes});
        println!("PILOT_COSTS {driver} {costs}");
        // Use the same exact integer comparisons as the 30-boot series.
        // Report which boots failed each test even for a rejected pilot.
        let report = campaign::report(&launches);
        ensure!(
            report["within_all_costs"]
                .as_array()
                .context("pilot ranks")?
                .len()
                == cost_passes
        );
        let ranks = json!({
            "boots": launches.len(),
            "within_all_costs": report["within_all_costs"],
            "scopes": report["scopes"],
        });
        println!("PILOT_RANKS {driver} {ranks}");
        passes[index] = cost_passes;
        println!("TAILS {driver} {}", recurrence::report(&launches));
    }
    // Compare control runs in both directions. Even without tracing,
    // replenishment and host delays can move the observed order statistics.
    for (id, key) in &controls {
        for (reference, baseline) in &controls {
            if id != reference {
                let comparison = stock_comparison(baseline, key);
                println!("PLAIN_REPEAT {id} {reference} {}", comparison["plain"]);
            }
        }
    }
    for (id, key) in candidates {
        for (control, baseline) in &controls {
            let comparison = stock_comparison(baseline, &key);
            let tag = if fifo_control {
                "FIFO25_COMPARISON"
            } else if mid_control {
                "MID_COMPARISON"
            } else if trio_control {
                "TRIO_COMPARISON"
            } else if five_control {
                "FIVE_COMPARISON"
            } else if frame_control {
                "FRAME_COMPARISON"
            } else {
                "STOCK_COMPARISON"
            };
            println!("{tag} {id} {control} {comparison}");
        }
    }
    Ok(passes)
}

// Rank same-generation sums before selecting either central observation.
// A shorter direct interval can change which generations occupy those ranks.
// This sensitivity check holds scheduling and batch intervals fixed.
fn combined_median(key: &TimingKey, returned: &[u32]) -> Value {
    let [(plain, direct), (control, batch)] = key;
    let middle = |calls: &[u32], batches: &[u32]| {
        let mut rows: Vec<_> = calls
            .iter()
            .zip(batches)
            .enumerate()
            .map(|(i, (&call, &group))| (u64::from(call) + u64::from(group), i))
            .collect();
        rows.sort_unstable();
        let pair = [rows[49], rows[50]];
        let details = pair.map(|(total, i)| {
            json!({"generation":i+1, "direct":calls[i], "batch":batches[i], "total":total})
        });
        (pair[0].0 + pair[1].0, details)
    };
    let (base, reference) = middle(plain, control);
    let (total, measured) = middle(direct, batch);
    let (floor, reduced) = middle(returned, batch);
    json!({"plain":reference, "traced":measured, "without_direct_post":reduced,
           "fails_rate":19*total >= 20*base, "fails_without_direct_post":19*floor >= 20*base})
}

#[test]
fn combined_median_reranks_and_rejects_exact_limit() {
    let mut key = [
        (vec![45; 100], vec![50; 100]),
        (vec![50; 100], vec![50; 100]),
    ];
    // Preserve the sum but separate the two marginal ranks.
    key[0].0[49] = 90;
    key[1].0[49] = 5;
    let mut ipc = vec![50; 100];
    let tie = combined_median(&key, &ipc);
    assert_eq!(tie["plain"][0]["total"], 95);
    assert_eq!(tie["fails_rate"], true);
    assert_eq!(tie["fails_without_direct_post"], true);
    ipc[50..].fill(49);
    let reduced = combined_median(&key, &ipc);
    assert_eq!(reduced["traced"][0]["generation"], 50);
    assert_eq!(reduced["without_direct_post"][0]["generation"], 100);
    assert_eq!(reduced["without_direct_post"][1]["generation"], 1);
    assert_eq!(reduced["fails_without_direct_post"], false);
    assert_eq!(reduced["fails_rate"], true);
}

// Direct and batch can separately pass even when slow calls coincide.
// Compare against the plain p99 of sums, not the sum of plain p99s.
fn combined_crossings(key: &TimingKey, returned: &[u32]) -> Value {
    let [(plain, direct), (control, batch)] = key;
    let mut reference: Vec<u64> = plain
        .iter()
        .zip(control)
        .map(|(&a, &b)| u64::from(a) + u64::from(b))
        .collect();
    let p99 = *reference.select_nth_unstable(98).1;
    let crosses = |n: u64| 10 * n >= 11 * p99;
    let mut rows = Vec::new();
    for (i, &ipc) in returned.iter().enumerate() {
        let b = u64::from(batch[i]);
        let total = b + u64::from(direct[i]);
        if crosses(total) {
            rows.push(json!({
                "generation":i+1, "total":total, "batch":b, "direct_ipc":ipc,
                "direct_post":direct[i]-ipc, "batch_alone":crosses(b),
                "without_direct_post":crosses(b+u64::from(ipc))
            }));
        }
    }
    json!({"plain_p99":p99,"rows":rows})
}

#[test]
fn combined_crossings_use_same_generation_and_strict_limit() {
    let mut key = [
        (vec![40; 100], vec![40; 100]),
        (vec![60; 100], vec![60; 100]),
    ];
    key[0].0[0] = 80;
    key[1].0[0] = 20;
    key[1].1[3] = 70;
    key[0].1[5] = 51;
    key[1].1[6] = 110;
    let mut ipc = vec![39; 100];
    ipc[5] = 50;
    let report = combined_crossings(&key, &ipc);
    assert_eq!(report["plain_p99"], 100);
    let rows = report["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0]["generation"], 4);
    assert_eq!(rows[0]["without_direct_post"], false);
    assert_eq!(rows[1]["without_direct_post"], true);
    assert_eq!(rows[1]["batch_alone"], false);
    assert_eq!(rows[2]["batch_alone"], true);
}

// A slower plain arm can make a within-boot ratio look better. Show both
// candidate arms against every original plain control, never pooling
// boots or feeding cross-boot comparisons into the qualification verdict.
fn stock_comparison(stock: &TimingKey, candidate: &TimingKey) -> Value {
    let series = |direct: &[u32], batch: &[u32]| {
        // Validated by notification_costs. Add within each generation
        // before sorting. Cross-boot ranks need no generation alignment.
        let combined = direct.iter().zip(batch).map(|(a, b)| a + b).collect();
        [direct.to_vec(), batch.to_vec(), combined]
    };
    let control = series(&stock[0].0, &stock[1].0);
    let mut result = json!({});
    for (arm, times) in [
        ("plain", series(&candidate[0].0, &candidate[1].0)),
        ("traced", series(&candidate[0].1, &candidate[1].1)),
    ] {
        for (index, (scope, calls)) in [("direct", 1), ("batch", 64), ("combined", 65)]
            .into_iter()
            .enumerate()
        {
            let stats = crate::cmd_test::summarize_ticks(
                control[index].clone(),
                times[index].clone(),
                calls,
            );
            result[arm][scope] = json!({
                "median_rate_loss":stats["median_rate_loss"],
                "p99_latency_increase":stats["p99_latency_increase"],
                "inside_limits":stats["within_cost_target"],
            });
        }
    }
    result
}

#[test]
fn slower_plain_cannot_hide_drift_against_stock() {
    let stock = [
        (vec![95; 100], vec![200; 100]),
        (vec![105; 100], vec![210; 100]),
    ];
    let mut candidate = [
        (vec![100; 100], vec![101; 100]),
        (vec![105; 100], vec![104; 100]),
    ];
    // Different slow generations in each component leave the combined
    // p99 exactly at the 10% boundary despite both component p99s.
    candidate[0].1[6] += 15;
    candidate[1].1[7] += 15;
    let cross = stock_comparison(&stock, &candidate);
    assert_eq!(cross["plain"]["direct"]["inside_limits"], false);
    assert_eq!(cross["traced"]["batch"]["inside_limits"], true);
    assert_eq!(cross["traced"]["combined"]["inside_limits"], false);
    assert_eq!(
        cross["traced"]["combined"]["p99_latency_increase"],
        220.0 / 200.0 - 1.0
    );
    assert_eq!(
        stock_comparison(&candidate, &candidate)["traced"]["combined"]["inside_limits"],
        true
    );
}

// A new loader build can change its ELF digest without changing the OS.
fn require_variant(
    images: &[Option<trace_image::Identity>],
    unique: &mut BTreeSet<String>,
) -> Result<()> {
    ensure!(trace_image::homogeneous(images, 3));
    let image = images[0].as_ref().context("missing boot identity")?;
    ensure!(
        unique.insert(image.image_digest().to_owned()),
        "reused OS image across trace variants"
    );
    Ok(())
}

#[test]
fn loader_change_alone_is_not_a_variant() -> Result<()> {
    let boots = |loader: &str, image: &str| {
        let log = format!(
            "[xtask:test] Launching QEMU for board=qemu_virt_aarch64...\n\
             [xtask:test] trace-images-v1 {} {}\n\
             [xtask:test] QEMU pid=10\n=== Serial output ===\n",
            loader.repeat(64),
            image.repeat(64)
        );
        vec![trace_image::parse(&log); 3]
    };
    let mut seen = BTreeSet::new();
    require_variant(&boots("a", "1"), &mut seen)?;
    assert!(require_variant(&boots("b", "1"), &mut seen).is_err());
    require_variant(&boots("a", "2"), &mut seen)?;
    let mut mixed = boots("a", "3");
    mixed[1] = boots("b", "3").pop().unwrap();
    assert!(require_variant(&mixed, &mut seen).is_err());
    Ok(())
}

#[test]
#[ignore = "requires paired packed decision captures"]
fn replay_pack() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_drivers(
        &dir,
        ["stock", "pack"],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

#[test]
#[ignore = "requires paired printable word captures"]
fn replay_scan() -> Result<()> {
    let stock = "de6c21057649175b5acfab85cf8b35f9f8dbaa9a0c5cc525d85cbb82c68510e6";
    let scan = "ce880ae78f2f3511472bdfa53c8a95d737f7d9ffa3c0adf061814f1f58f7f88a";
    let original = "68e6e8cae6612225b05d986a3ea2f51cc6ebd8e2d4c1a4c69a4d77c0d3d3ceec";
    let candidate = "c244a92ecb54c2b5f5778de3a9fd96a3a8dabb56fbaaa0b52811fc1a7e35ec2a";
    replay_pinned([("stock", original, stock), ("scan", candidate, scan)])
}

#[test]
#[ignore = "requires paired producer tag captures"]
fn replay_tags() -> Result<()> {
    let stock = "c91bfc57c77480ec576edf8be2b450c825714553930ae09c7bde7d0e2091b3d7";
    let tag = "33b6dea30d5b4f06978ff368de08afdd6986923733f99e69446e3bcc2e245422";
    let candidate = "de97a022f018155c98dc71b2ee6acd54e54b1eeef1b77c346620b390c58efd6f";
    replay_pinned([("stock", STOCK_LOADER, stock), ("tag", candidate, tag)])
}

#[test]
#[ignore = "requires paired requester and serial reservation captures"]
fn replay_duo() -> Result<()> {
    let stock = "cb033040e89d9c58f7f43f6cdcc373f4c5ddc5e3641988dfdafef52fa49f7246";
    let duo = "5b1479e8610db07af4d5ecfc79a344d32e04e7b0198faeb73262753b563cb489";
    replay_pinned([
        ("stock", STOCK_LOADER, stock),
        ("duo", SCHEDULE_LOADER, duo),
    ])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let raw = read_receipt(&dir, "duo-1", 0)?;
    // Removing the entire series and the matching launcher field used
    // to produce a consistent legacy report for this modern image.
    let mut stripped = String::new();
    for line in raw.lines() {
        if line.starts_with("peer-ipc ") {
            continue;
        }
        if let Some(body) = line.strip_prefix("[xtask:test] peer timing ") {
            let mut summary: Value = serde_json::from_str(body)?;
            summary
                .as_object_mut()
                .context("timing object")?
                .remove("direct_components")
                .context("IPC summary")?;
            stripped.push_str(&format!("[xtask:test] peer timing {summary}"));
        } else {
            stripped.push_str(line);
        }
        stripped.push('\n');
    }
    let (row, key) = measurements(&stripped, Profile::Paired)?;
    tests::reported_metrics(&stripped, row, key)?;
    ensure!(driver_measurements(&stripped).is_err());
    let serial = framed_serial(&raw)?;
    ensure!(check_pilot_schedule(serial, "stock").is_err());
    for (from, to) in [
        ("248/248/56", "248/56/56"),
        ("8000/200000 8000/200000", "8000/200000 2000/50000"),
        ("flags 0/0/0", "flags 0/1/0"),
        ("150/225/235", "150/235/225"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "duo").is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires paired IRQ binding and scaled requester captures"]
fn replay_blend() -> Result<()> {
    let stock = "cb033040e89d9c58f7f43f6cdcc373f4c5ddc5e3641988dfdafef52fa49f7246";
    let blend = "ad5d26e2e2a91c38a943218e8e5023a5f632f164b85faff2faf312c43f18cd34";
    replay_pinned([
        ("stock", STOCK_LOADER, stock),
        ("blend", SCHEDULE_LOADER, blend),
    ])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let raw = read_receipt(&dir, "blend-1", 0)?;
    let serial = framed_serial(&raw)?;
    ensure!(check_pilot_schedule(serial, "stock").is_err());
    for (from, to) in [
        (" serial IRQ bound", ""),
        ("248/56/56", "56/56/56"),
        ("8000/200000", "2000/50000"),
        ("flags 0/0/0", "flags 1/0/0"),
        ("150/225/235", "150/235/225"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "blend").is_err());
    }
    Ok(())
}

const STOCK_LOADER: &str = "e0b9a35a48681206c302da9f9113b6aafe8ffd9b1076956e7777b4387f7fa055";
const SCHEDULE_LOADER: &str = "07bc4daf2b0e2155f71be323b70a8e4c71d7856082d45453de21b86156e82fde";

#[test]
#[ignore = "requires paired exact STATUS captures"]
fn replay_exact() -> Result<()> {
    let stock = "cb033040e89d9c58f7f43f6cdcc373f4c5ddc5e3641988dfdafef52fa49f7246";
    let exact = "792824cdefdd5a7a3421568a024b807714208a98f1fa9bc25f02ae3bbdcf51d0";
    replay_pinned([
        ("stock", STOCK_LOADER, stock),
        ("exact", STOCK_LOADER, exact),
    ])
}

#[test]
#[ignore = "requires paired label cache and printable scan captures"]
fn replay_merged() -> Result<()> {
    replay_clang21(
        "merged",
        "65f2e75b94b20d31dcdfaf0d1efe81213fb3c5c94d2bb87a99b7e195c996ff44",
    )
}

#[test]
#[ignore = "requires paired compact serial client captures"]
fn replay_dense() -> Result<()> {
    replay_clang21(
        "dense",
        "1e3fd57f23874b2c582f9cf19efedd39127b9d4f3bb9013cac455aedcb22dc63",
    )
}

#[test]
#[ignore = "requires paired empty ring collector captures"]
fn replay_idle() -> Result<()> {
    replay_clang21(
        "idle",
        "6413519a0a7357ede1d266b065c3eaae5af3349f034e0e38c3c05f0a1cc64688",
    )
}

#[test]
#[ignore = "requires paired fixed delimiter captures"]
fn replay_fixed() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let fixed = "2e3c10b9a0e8160ad4f8c8751591d488cddf7f7cc0d2f1e345ed9230055d141c";
    replay_pinned([("stock", loader, stock), ("fixed", loader, fixed)])
}

#[test]
#[ignore = "requires paired intermediate serial reservation captures"]
fn replay_mid() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let mid = "6fe5d400eb08521cf89bee4ffc54b21948daaff54f6d8e9a2ed3e148116ec4d2";
    replay_pinned([("stock", loader, stock), ("mid", loader, mid)])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let raw = read_receipt(&dir, "mid-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "duo", "joint", "blend"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for (from, to) in [
        ("248/120/56", "248/248/56"),
        ("4000/100000", "8000/200000"),
        ("4000/100000", "4000/50000"),
        ("flags 0/0/0", "flags 0/1/0"),
        ("150/225/235", "150/235/225"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "mid").is_err());
    }
    Ok(())
}

fn replay_clang21(name: &str, candidate: &str) -> Result<()> {
    let loader = "de97a022f018155c98dc71b2ee6acd54e54b1eeef1b77c346620b390c58efd6f";
    let stock = "c8c4494bc3d9551f461ce7682cfaca6fa1a1f93f137fb56a6c9bb5651d816c7b";
    replay_pinned([("stock", loader, stock), (name, loader, candidate)])
}

// Homogeneity alone allows replacing every loader in one triplet.
fn replay_pinned(builds: [(&str, &str, &str); 2]) -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_captures(
        &dir,
        builds.map(|(name, loader, image)| (name, Some((loader, image)))),
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

#[test]
#[ignore = "requires paired aligned record captures"]
fn replay_edges() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_drivers(
        &dir,
        ["stock", "edge"],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )
}

// Keep observed IPC samples together by generation. Swapping the pre-return
// duration is a sensitivity check only. Neither model changes the verdict.
fn publication_sensitivity(key: &TimingKey, ipc: &(Vec<u32>, Vec<u32>)) -> Value {
    let (plain, traced) = &key[0];
    let (base_call, trace_call) = ipc;
    let matched = traced
        .iter()
        .zip(trace_call)
        .zip(base_call)
        .map(|((&total, &call), &base)| total - call + base)
        .collect();
    let summarize = |ticks| {
        let row = crate::cmd_test::summarize_ticks(plain.clone(), ticks, 1);
        json!({
            "rate_loss": row["median_rate_loss"],
            "p99_increase": row["p99_latency_increase"]
        })
    };
    json!({
        "direct_without_post": summarize(trace_call.clone()),
        "direct_with_plain_ipc": summarize(matched),
        "required_post_savings": post::report(key, trace_call),
    })
}

#[test]
fn sensitivity_keeps_generation_pairs_and_original_costs() {
    // Two slow baseline calls coincide with the two expensive publications.
    // Sorting components independently before subtraction loses this pairing.
    let mut base = vec![90; 100];
    let mut total = vec![102; 100];
    let mut ipc = vec![100; 100];
    for i in [2, 73] {
        base[i] = 200;
        total[i] = 101;
        ipc[i] = 1;
    }
    let plain = base.iter().map(|v| v + 10).collect();
    let key = [(plain, total), (vec![100; 100], vec![120; 100])];
    let report = publication_sensitivity(&key, &(base, ipc));
    let expected = 300.0 / 210.0 - 1.0;
    assert_eq!(report["direct_with_plain_ipc"]["p99_increase"], expected);
    assert_eq!(report["direct_without_post"]["rate_loss"], 0.0);
    assert_eq!(report["required_post_savings"]["batch_pass"], false);
    assert!(report["required_post_savings"]["all_ticks"].is_null());
}

#[path = "trace_rx_adjacent.rs"]
mod rx_adjacent;

#[path = "trace_service_clock.rs"]
mod service_clock;

#[path = "trace_child_budget.rs"]
mod child_budget;
#[path = "trace_phase.rs"]
mod phase;
#[path = "trace_turn.rs"]
mod turn;

#[test]
#[ignore = "requires retained child context and exploratory captures"]
fn replay_retained() -> Result<()> {
    use crate::cmd_test::trace_retained::{check, IMAGES};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let first = read_boot_log(&root, "first", 0)?;
    ensure!(trace_image::parse(&first)
        .context("exploratory launch")?
        .matches_pilot(loader, IMAGES[0]));
    ensure!(
        check(framed_serial(&first)?, true).unwrap_err().to_string()
            == "missing or conflicting root context receipt"
    );
    replay_replacements(
        &root,
        loader,
        &[
            ("reuse-1", IMAGES[1], false),
            ("reuse-2", IMAGES[1], false),
            ("reuse-3", IMAGES[1], false),
        ],
    )
}

#[test]
#[ignore = "requires retained child timeout captures"]
fn replay_timeout() -> Result<()> {
    use crate::cmd_test::trace_retained::IMAGES;
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_replacements(
        &root,
        "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
        &[("first", IMAGES[2], true), ("control", IMAGES[3], false)],
    )
}

#[test]
#[ignore = "requires make qualification-trace-quarter-replay"]
fn replay_quarter() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{measurements, verified_serial, Profile};
    use crate::cmd_test::trace_retained::QUARTER_IMAGES;
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let [control, trial, stalled, stop, silent] = QUARTER_IMAGES;
    let results = replacement_measurements(
        &root,
        loader,
        &[
            ("control1", control, false),
            ("trial1", trial, false),
            ("trial2", trial, false),
            ("control2", control, false),
            ("control3", control, false),
            ("trial3", trial, false),
            ("stall", stalled, true),
            ("stop1", stop, false),
            ("yield1", trial, false),
            ("yield2", trial, false),
            ("stop2", stop, false),
            ("stop3", stop, false),
            ("yield3", trial, false),
            ("silent", silent, true),
        ],
    )?;
    for name in ["stock", "restored"] {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
        ensure!(trace_image::parse(&raw)
            .context("missing stock image")?
            .matches_pilot(loader, stock));
        let (cost, _) = measurements(&raw, Profile::Paired)?;
        println!("RET_COST {name} {cost}");
        for image in QUARTER_IMAGES {
            ensure!(verified_serial(&raw.replace(stock, image)).is_err());
        }
    }
    let mut eligible = false;
    for (policy, pairs) in [
        ("quarter", [(0, 1), (3, 2), (4, 5)]),
        ("stop", [(8, 7), (9, 10), (12, 11)]),
    ] {
        let mut all = true;
        for (i, (a, b)) in pairs.into_iter().enumerate() {
            let (pass, ticks, _) = results[b];
            let no_regression = ticks <= results[a].1;
            all &= pass && no_regression;
            println!(
                "SCREEN {policy} pair={} costs={pass} lifetime={no_regression}",
                i + 1
            );
        }
        eligible |= all;
    }
    if std::env::var_os("QUARTER_SCREEN").is_some() {
        ensure!(eligible, "both policies missed cost or lifetime checks");
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-retained-burst-replay"]
fn replay_retained_burst() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{measurements, verified_serial, Profile};
    use crate::cmd_test::trace_retained::{IMAGES, SHORT_IMAGES};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let long = IMAGES[4];
    let [short, cooperative, stalled] = SHORT_IMAGES;
    let results = replacement_measurements(
        &root,
        loader,
        &[
            ("long1", long, false),
            ("short1", short, false),
            ("yield1", cooperative, false),
            ("yield2", cooperative, false),
            ("short2", short, false),
            ("long2", long, false),
            ("long3", long, false),
            ("short3", short, false),
            ("yield3", cooperative, false),
            ("stall", stalled, true),
        ],
    )?;
    let raw = read_receipt(&root.join("paired"), "stock", 0)?;
    let stock = "659b03f73528e8df39b0002f99343643f7e26682f4fa60819ac9300818a64b87";
    ensure!(trace_image::parse(&raw)
        .context("missing stock image")?
        .matches_pilot(loader, stock));
    let (cost, _) = measurements(&raw, Profile::Paired)?;
    println!("RET_COST stock {cost}");
    for image in [long, short, cooperative, stalled] {
        ensure!(verified_serial(&raw.replace(stock, image)).is_err());
    }
    // ABCCBAABC interleaves three repetitions of each policy. The
    // deliberately stalled case is validated above and excluded here.
    let mut eligible = false;
    for (name, indices) in [
        ("long", [0, 5, 6]),
        ("short", [1, 4, 7]),
        ("yield", [2, 3, 8]),
    ] {
        let pass = indices.iter().filter(|&&i| results[i].0).count();
        let ticks = indices.map(|i| results[i].1);
        let charged_us = indices.map(|i| results[i].2);
        let no_regression = indices
            .into_iter()
            .zip([0, 5, 6])
            .all(|(i, control)| results[i].1 <= results[control].1);
        let candidate = name != "long" && pass == 3 && no_regression;
        eligible |= candidate;
        println!(
            "BURST {}",
            serde_json::json!({"policy":name,"elapsed_ticks":ticks,
            "charged_us":charged_us,"cost_passes":pass,"no_lifetime_regression":no_regression,
            "eligible_for_campaign":candidate})
        );
    }
    if std::env::var_os("RETAINED_BURST_SCREEN").is_some() {
        ensure!(
            eligible,
            "no short reservation passed all three paired cost and lifetime checks"
        );
    }
    Ok(())
}

fn replay_replacements(root: &Path, loader: &str, cases: &[(&str, &str, bool)]) -> Result<()> {
    replacement_measurements(root, loader, cases).map(|_| ())
}

fn replacement_measurements(
    root: &Path,
    loader: &str,
    cases: &[(&str, &str, bool)],
) -> Result<Vec<(bool, u64, u64)>> {
    let mut results = Vec::new();
    use crate::cmd_test::trace_retained::{
        check_mode, check_quarter, check_short, QUARTER_IMAGES, SHORT_IMAGES,
    };
    let mut seen = BTreeSet::new();
    let mut accounting = BTreeSet::new();
    for &(name, image, stall) in cases {
        let raw = read_receipt(&root.join("paired"), name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("retained launch")?
            .matches_pilot(loader, image));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "stock")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
        remember_capture(&mut seen, key, serial)?;
        ensure!(check_mode(serial, false, false).is_err());
        ensure!(check_mode(serial, true, !stall).is_err());
        let row = if QUARTER_IMAGES[1..].contains(&image) {
            ensure!(check_mode(serial, true, stall).is_err());
            ensure!(check_short(serial, stall).is_err());
            ensure!(check_quarter(serial, !stall).is_err());
            check_quarter(serial, stall)?
        } else if SHORT_IMAGES.contains(&image) || image == QUARTER_IMAGES[0] {
            ensure!(check_mode(serial, true, stall).is_err());
            ensure!(check_short(serial, !stall).is_err());
            check_short(serial, stall)?
        } else {
            ensure!(check_short(serial, stall).is_err());
            check_mode(serial, true, stall)?.context("missing retained charges")?
        };
        let prefix = "[xtask:test] retained context ";
        let mut reports = raw.lines().filter(|l| l.contains(prefix));
        let report = reports
            .next()
            .and_then(|l| l.strip_prefix(prefix))
            .context("missing report")?;
        ensure!(reports.next().is_none() && report == row.to_string());
        ensure!(accounting.insert(
            serial
                .lines()
                .filter(|l| l.starts_with("retained-sc "))
                .collect::<Vec<_>>()
                .join("\n")
        ));
        println!("RETAINED {name} {row}");
        println!("RET_COST {name} {cost}");
        let passed = ["publication", "batch", "combined"]
            .iter()
            .all(|k| cost[*k]["within_cost_target"] == true);
        results.push((
            passed,
            row["elapsed_ticks"].as_u64().context("elapsed ticks")?,
            row["charged_us"].as_u64().context("child charge")?,
        ));
    }
    Ok(results)
}

fn verify_rx_inputs(raw: &str) -> Result<()> {
    verify_rx_writes(raw, true)
}

fn verify_rx_writes(raw: &str, pressure: bool) -> Result<()> {
    // These are host writes. Console output cannot stand in for them.
    let mut lines = raw.lines().filter(|line| {
        line.starts_with("[xtask:test] QEMU pid=")
            || line.starts_with("lab RX")
            || *line == "=== Serial output ==="
    });
    ensure!(lines
        .next()
        .is_some_and(|s| s.starts_with("[xtask:test] QEMU pid=")));
    if pressure {
        ensure!(lines.next() == Some("lab RX pressure sent 40 bursts of 1024 bytes"));
    } else {
        ensure!(
            lines.next() == Some("lab RX input sent 1")
                && lines.next() == Some("lab RX input sent 2")
        );
    }
    ensure!(
        lines.eq([
            "lab RX overflow input sent",
            "lab RX recovery input sent",
            "=== Serial output ===",
        ]),
        "missing, misplaced or conflicting RX injection evidence"
    );
    Ok(())
}

#[test]
fn rx_injection_requires_ordered_host_writes() {
    let pid = "[xtask:test] QEMU pid=1";
    let burst = "lab RX pressure sent 40 bursts of 1024 bytes";
    let overflow = "lab RX overflow input sent";
    let recovery = "lab RX recovery input sent";
    let frame = "=== Serial output ===";
    let valid = format!("{pid}\n{burst}\n{overflow}\n{recovery}\n{frame}");
    assert!(verify_rx_inputs(&valid).is_ok());
    let ordinary = valid.replace(burst, "lab RX input sent 1\nlab RX input sent 2");
    assert!(verify_rx_writes(&ordinary, false).is_ok());
    assert!(verify_rx_writes(&valid, false).is_err());
    assert!(verify_rx_inputs(&ordinary).is_err());
    assert!(verify_rx_writes(&ordinary.replace("sent 2", "sent 1"), false).is_err());
    for bad in [
        valid.replace(overflow, ""),
        valid.replace(recovery, ""),
        valid.replace("40 bursts", "39 bursts"),
        format!("{pid}\n{burst}\n{recovery}\n{overflow}\n{frame}"),
        format!("{pid}\n{burst}\n{overflow}\n{frame}\n{recovery}"),
        format!("{valid}\n{recovery}"),
    ] {
        assert!(verify_rx_inputs(&bad).is_err());
    }
}

fn rx_serial(rx: &str) -> Result<&str> {
    let serial = verified_serial(rx)?;
    ensure!(
        !crate::cmd_test::qualification::trace_series::boot_sections(rx)?
            .1
            .contains(crate::cmd_test::FIXED_PRESSURE),
        "paired verdict on RX capture"
    );
    Ok(serial)
}

fn check_rx_schedule(serial: &str, profile: &str) -> Result<()> {
    if let Some(marker) = refill_pilot(profile) {
        check_refill_pilot(serial, marker)?;
    } else {
        let normalized = if profile == "stock" {
            serial.to_owned()
        } else {
            normalize_pilot(serial, profile)?
        };
        live_trace_schedule(&normalized)?;
        verify_trace_refills(&normalized)?;
    }
    Ok(())
}

fn replay_rx(dir: &Path, profile: &str, loader: &str, image: &str) -> Result<()> {
    replay_rx_capture(dir, "rx", profile, loader, image)
}

fn replay_rx_capture(
    dir: &Path,
    name: &str,
    profile: &str,
    loader: &str,
    image: &str,
) -> Result<()> {
    let rx = read_receipt(&dir.join("paired"), name, 0)?;
    let serial = rx_serial(&rx)?;
    ensure!(trace_image::parse(&rx)
        .context("missing RX image")?
        .matches_pilot(loader, image));
    check_rx_schedule(serial, profile)?;
    crate::cmd_test::check_child_authority(serial, false)?;
    crate::cmd_test::check_fixed_pressure(serial, false)?;
    crate::cmd_test::check_rx_checkpoints(serial, true)?;
    // A TX or IRQ receipt in a later gap can preserve the order of every
    // other receipt. Challenge the boundary on each historical RX image.
    let irq = "[child-spawn-parent] lab recovery IRQ payload OK\n";
    let last = crate::cmd_test::batch_record(100);
    let delayed =
        serial
            .replacen(irq, "", 1)
            .replacen(&last, &format!("{last}\n{}", irq.trim_end()), 1);
    ensure!(delayed.len() == serial.len() && delayed.contains(&format!("{last}\n{irq}")));
    crate::cmd_test::check_rx_pressure(&delayed, true)?;
    ensure!(
        crate::cmd_test::check_rx_checkpoints(&delayed, true).is_err(),
        "late recovery IRQ accepted"
    );
    verify_status_receipt(serial)?;
    verify_rx_inputs(&rx)?;
    tests::replay_diagnostic(&rx, serial)?;
    Ok(())
}

fn replay_paired_rx(name: &str, trial: &str, rx: &str) -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "90026f6baa3fd403199c7668e62b05107d8675e556513060834d0ec9abd35d9b";
    replay_pinned([("stock", loader, stock), (name, loader, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        rx,
    )
}

// An ordinary launcher failure or a different malformed challenge must
// never count as detection of the requested full-width register fault.
fn challenge_failure(raw: &str, expected: &str) -> Result<()> {
    const FAIL: &str = "[child-spawn-parent] FAIL malformed STATUS reply residue";
    let serial = crate::cmd_test::qualification::trace_series::failure_serial(raw, FAIL)
        .context("missing STATUS failure or conflicting launcher verdict")?;
    let (prefix, _) = serial.split_once(FAIL).context("failure marker")?;
    let records = crate::cmd_test::qualification::trace_series::collector_prefix(serial, FAIL)?;
    ensure!(
        records.before_failure == 2 && records.total == 2,
        "wrong challenge generation"
    );
    ensure!(
        serial
            .lines()
            .filter(|l| l.contains("STATUS challenge"))
            .eq([expected])
            && prefix.lines().last() == Some(expected)
            && !serial.contains("PL011 status replies verified")
            && !serial.contains("OK: 100 paired serial samples"),
        "unexpected STATUS challenge"
    );
    Ok(())
}

fn replay_space_pilot(name: &str, image: &str, rx: &str) -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let control = "2b6d9665edb0573808c9c30b557efd9ba3decfabc46faf38f89784fbfa05c378";
    replay_pinned([("stock", loader, control), (name, loader, image)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        rx,
    )
}

#[test]
#[ignore = "requires four scheduling profiles, two sustained RX boots and a stock restoration"]
fn replay_collector_refills() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
    let dual = "0f9447d5afff922f17caefb19a42e064d7d61a16322e78ac62d75904f91712c2";
    let sink = "856eb3643d39cb37e7e0e2ef05b91ecad04beeaa1c3fc63dddeb7a35f62fd082";
    let all = "86368e4cff806da8f9d66ef0586cd446d2443b1fd99330271f52d5741febb1ed";
    let mut seen = BTreeSet::new();
    replay_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("sink8", Some((loader, sink))),
            ("dual8", Some((loader, dual))),
            ("all8", Some((loader, all))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    let sink_rx = "c0b944f65262d383e9285300ae4d7af89397dd3487ce2a5b3b6f919398704307";
    let all_rx = "01b512e2b52f03ed85a53f79e864be4aae3960af84889167d29463fbe2905af4";
    replay_rx_capture(&dir, "sink8-rx", "sink8", loader, sink_rx)?;
    replay_rx_capture(&dir, "all8-rx", "all8", loader, all_rx)?;
    replay_restoration(&dir, loader, stock, &mut seen)
}

#[test]
#[ignore = "requires drain reuse, sustained RX and stock restoration captures"]
fn replay_credit() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "cd9abf10c6c08ac0374244a6e554d7e4afad7c126e3587c8cdbd6d647191e297";
    let credit = "2448911481045b060468a44ef59ca64c6423f39bef30663080d2245e45131f1f";
    let rx = "af1de92e3690c2b762ebf581a1a38ee673082d09639a07171ff076fc71ed0b91";
    let mut seen = BTreeSet::new();
    replay_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("credit", Some((loader, credit))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&dir, "stock", loader, rx)?;
    replay_restoration(&dir, loader, stock, &mut seen)
}

fn decision_mask() -> Result<[usize; 2]> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
    let mask = "41afa1901263f1aa71ea77d98b94111ccc0f4c7348697303ed5ddccb9b5e8b0e";
    let aligned = "f0562ac2d452d7e22a36575ea1ffd5dae460846be49df294adf261ad685a1ca6";
    let mut seen = BTreeSet::new();
    let [base, packed, words] = screen_captures(
        &dir,
        [("stock", stock), ("mask", mask), ("aligned", aligned)]
            .map(|(name, image)| (name, Some((loader, image)))),
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    for (name, rx) in [
        (
            "mask-rx",
            "786e05cf12d490243bf69be335a4ec1386389b70a9e20cedb8532ea840978905",
        ),
        (
            "aligned-rx",
            "538795489baa1e80433f44507af637598b927672995f27a5a0e1646e1a730144",
        ),
    ] {
        replay_rx_capture(&dir, name, "stock", loader, rx)?;
    }
    replay_restoration(&dir, loader, stock, &mut seen)?;
    check_restored_boot(&dir, "aligned-restore", loader, stock, &mut seen)?;
    println!(
        "MASK_SCREEN {}",
        json!({"stock":base,"mask":packed,"aligned":words})
    );
    Ok([packed, words])
}

#[test]
#[ignore = "requires paired decision mask, sustained RX and restoration captures"]
fn replay_mask() -> Result<()> {
    decision_mask().map(|_| ())
}

#[test]
#[ignore = "requires one decision mask image to pass all three ordinary boots"]
fn screen_mask() -> Result<()> {
    let [mask, aligned] = decision_mask()?;
    ensure!(
        mask == 3 || aligned == 3,
        "cost passes by image: mask {mask}/3, aligned {aligned}/3"
    );
    Ok(())
}

fn requester_cross() -> Result<usize> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
    let cross = "5d466c75a85f5a9d3c67579bc3b9be0142e35ba4486e703a4eecaa3bdd199fe7";
    let rx = "7380471b1e9502dfba4a29dc30c40e2fe4a83b7f40231f22c4beaefd280ae913";
    let mut seen = BTreeSet::new();
    let [control, candidate] = screen_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("cross", Some((loader, cross))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx_capture(&dir, "cross-rx", "cross", loader, rx)?;
    replay_restoration(&dir, loader, stock, &mut seen)?;
    let raw = read_receipt(&dir.join("paired"), "cross-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "req40", "refill8"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    println!(
        "REQUESTER_SCREEN {}",
        json!({
            "stock_passes":control, "candidate_passes":candidate,
            "eligible_for_30_boot_trial":candidate == 3
        })
    );
    Ok(candidate)
}

#[test]
#[ignore = "requires paired requester captures, sustained RX and restoration"]
fn replay_requester_cross() -> Result<()> {
    requester_cross().map(|_| ())
}

#[test]
#[ignore = "requires three passing requester boots before a fresh series"]
fn screen_requester_cross() -> Result<()> {
    let count = requester_cross()?;
    ensure!(count == 3, "only {count}/3 requester boots met all costs");
    Ok(())
}

fn replay_restoration(
    dir: &Path,
    loader: &str,
    stock: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    check_restored_boot(dir, "restore", loader, stock, seen)
}

fn check_restored_boot(
    dir: &Path,
    name: &str,
    loader: &str,
    stock: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    check_restored_capture(&dir.join("paired"), name, loader, stock, seen)
}

fn check_restored_capture(
    dir: &Path,
    name: &str,
    loader: &str,
    stock: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    let raw = read_receipt(dir, name, 0)?;
    ensure!(trace_image::parse(&raw)
        .context("missing restored image")?
        .matches_pilot(loader, stock));
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (row, key) = driver_measurements(&raw)?;
    remember_capture(seen, key, serial)?;
    println!("RESTORED {row}");
    Ok(())
}

#[test]
#[ignore = "requires paired word publication captures and sustained RX"]
fn replay_words() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "cd9abf10c6c08ac0374244a6e554d7e4afad7c126e3587c8cdbd6d647191e297";
    let words = "92acc8e12d08f145f38a73852c153f306dd0563cf26e9704c39ecb3ed47e8ed0";
    let rx = "8a80a2ec523188abd9ab0a370b19f24a5dfc302398f6588be6e057e3e84a52c6";
    replay_pinned([("stock", loader, stock), ("words", loader, words)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        rx,
    )
}

#[test]
#[ignore = "requires paired in-place decisions and sustained RX"]
fn replay_pair_span() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b";
    let span = "f8820e957c048838eda97e901f2413f6d180ef4cf20bb15bc92ddebd57ba2e1c";
    let rx = "4b1cacd1d161e19d01e8c90cb09907e1c22e2f8622b388f3b95de72953834f7e";
    replay_pinned([("stock", loader, stock), ("span", loader, span)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        rx,
    )
}

#[test]
#[ignore = "requires the paired capacity and child yield captures"]
fn replay_yield_space() -> Result<()> {
    use crate::cmd_test::{paired_costs, receipt_fragment, PAIR_SIGNALS};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b";
    let lab = "71b7e6f23d5cfb7bbc4b1348d465c859d7a5bccc09d19c8319b00230c06b85a6";
    let trial = "586bdd4bc7307c34fe3e844335b5caef77af267da6052a2a681f1f50314dee66";
    let rx = "b462b2faf3082514702b262920f1e9be9815748dcfc731aee56ca7a080aaa851";
    // RX reserves all lab records for the TX, IRQ and isolation checkpoints.
    let failed = read_receipt(&root.join("paired"), "rx-lab", 2)?;
    ensure!(trace_image::parse(&failed)
        .context("missing failed RX image")?
        .matches_pilot(
            loader,
            "b1727268a097948ec41e32df9196a3726f803a07f2e89de64c7db06fb0d6de55"
        ));
    let (serial, verdict) = crate::cmd_test::qualification::trace_series::boot_sections(&failed)?;
    let error = "missing, misplaced or conflicting serial isolation evidence";
    ensure!(verdict == format!("FAIL [board=qemu_virt_aarch64]: {error}"));
    ensure!(
        crate::cmd_test::check_rx_checkpoints(serial, true)
            .unwrap_err()
            .to_string()
            == error
    );
    let without_lab = serial.replacen("[child-spawn-parent] lab child yield\n", "", 1);
    crate::cmd_test::check_rx_checkpoints(&without_lab, true)?;
    // Retain the entire first order as diagnostic evidence. The lab
    // marker must keep the experimental image out of ordinary admission.
    let mut seen = BTreeSet::new();
    for n in 1..=3 {
        for (mode, image) in [("stock", stock), ("ys", lab)] {
            let id = format!("{mode}-{n}");
            let raw = read_receipt(&root.join("lab"), &id, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("missing pilot")?
                .matches_pilot(loader, image));
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, mode)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (row, key) = if mode == "ys" {
                ensure!(serial
                    .lines()
                    .filter(|l| l.contains("[child-spawn-parent] lab "))
                    .eq(["[child-spawn-parent] lab child yield"]));
                tests::replay_diagnostic(&raw, serial)?
            } else {
                driver_measurements(&raw)?
            };
            remember_capture(&mut seen, key, serial)?;
            println!("LAB {id} {row}");
        }
    }
    replay_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("ys", Some((loader, trial))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "stock", loader, rx)?;
    for id in [
        "stock-1", "ys-1", "ys-2", "stock-2", "stock-3", "ys-3", "rx",
    ] {
        let raw = read_receipt(&root.join("paired"), id, 0)?;
        let serial = if id == "rx" {
            rx_serial(&raw)?
        } else {
            framed_serial(&raw)?
        };
        ensure!(
            serial
                .lines()
                .all(|l| !receipt_fragment(l, "lab", "child", "yield")),
            "wrong child parking mode for {id}"
        );
        // Preserve the original count alongside a conflicting second count.
        // A reader that finds just the canonical line will miss the conflict.
        let corrupt = serial.replacen(
            PAIR_SIGNALS,
            &format!("{PAIR_SIGNALS}\n[child-spawn-parent] paired\ttrace publication 99 signals"),
            1,
        );
        ensure!(paired_costs(serial, true)?.is_some());
        ensure!(paired_costs(&corrupt, true).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires paired space-check pilots and sustained RX"]
fn replay_pair_space() -> Result<()> {
    replay_space_pilot(
        "space",
        "dd563dc6782f87f122862e859b6a5edbc5ec237c23fb3b3ef1175d990a037b09",
        "c213a0957db3acc497dee6ea1cd8572d3a7e7c3b001942533c55a89ee0f46c6e",
    )
}

#[test]
#[ignore = "requires paired producer and collector captures and sustained RX"]
fn replay_endpoints() -> Result<()> {
    use crate::cmd_test::{batch_costs, batch_record, check_pressure_order, paired_costs};
    replay_space_pilot(
        "ends",
        "8828ee076509dd841d3c67407fdfb8276aac954c960cffe437f33df57d744d41",
        "d430eb22a75cc1c587a7b39e5fb1dc831f5bb03296446b2d4363a7ba6e41d19a",
    )?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let raw = read_receipt(&dir, "ends-1", 0)?;
    let serial = framed_serial(&raw)?;
    // A stale second record can have the exact same 64 decisions.
    // Preserve record type, tag, length and FIFO order. Both readers
    // must reject the stale generation even at the final publication.
    for generation in 17..=100 {
        let stale = serial.replacen(&batch_record(generation), &batch_record(generation - 16), 1);
        ensure!(stale != serial && stale.len() == serial.len());
        check_pressure_order(&stale)?;
        assert_eq!(
            batch_costs(&stale).unwrap_err().to_string(),
            format!("missing or unordered batch trace {generation}")
        );
        assert_eq!(
            paired_costs(&stale, true).unwrap_err().to_string(),
            format!("out of order paired records or incorrect payload at generation {generation}")
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires four-decision pressure, RX and substitution captures"]
fn replay_quad() -> Result<()> {
    use crate::cmd_test::{batch_costs, paired_costs, qualification::trace_series::boot_sections};
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let builds = [
        (
            "stock",
            "7213c901f2580c4927743ee9c6e59951ca990c0b5a410ef4edc5910ebeff8055",
        ),
        (
            "quad",
            "9961a9417eef3420415fbb9f471143b895156bc52cd367e75185ae87b5882419",
        ),
        (
            "word",
            "22487e9c6bac02b9eedd0ea98e65610414216e1b9e19ccfabbf350ae7a3bf2cf",
        ),
    ];
    replay_captures(
        &dir,
        builds.map(|(name, image)| (name, Some((loader, image)))),
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    replay_rx(
        &dir,
        "stock",
        loader,
        "045388dd09170f19677f9120bb863fd854b1c8001c9eddeae0c55709ee99172d",
    )?;
    replay_rx_capture(
        &dir,
        "word-rx",
        "stock",
        loader,
        "69fd47e54edd2515a02b233d5c9e02b10d763009e58d9c9b513e964678638c65",
    )?;
    let raw = read_receipt(&dir.join("paired"), "fault", 2)?;
    ensure!(trace_image::parse(&raw)
        .context("missing fault image")?
        .matches_pilot(
            loader,
            "4b0b1eb07f3d41ad285c324a0f3d82993ac65d4aeaead9fe5f1e39abf8f8e6ad"
        ));
    let (serial, verdict) = boot_sections(&raw)?;
    let reason = "batch trace 13 decision 4 expected D got A";
    ensure!(verdict == format!("FAIL [board=qemu_virt_aarch64]: {reason}"));
    ensure!(
        !raw.contains("[xtask:test] batch timing ") && !raw.contains("[xtask:test] paired timing ")
    );
    check_pilot_schedule(serial, "stock")?;
    verify_status_receipt(serial)?;
    crate::cmd_test::check_pressure_order(serial)?;
    // The first mismatch alone would also accept a second damaged group.
    let expected = (1..=100).map(|generation| {
        let row = crate::cmd_test::batch_record(generation);
        if generation == 13 {
            row.replacen("batch 013 AAAD", "batch 013 AAAA", 1)
        } else {
            row
        }
    });
    ensure!(crate::cmd_test::collector_records(serial)
        .filter_map(|(kind, row)| (kind == "batch").then_some(row))
        .eq(expected));
    for result in [
        batch_costs(serial).map(|_| ()),
        paired_costs(serial, true).map(|_| ()),
    ] {
        ensure!(result.unwrap_err().to_string() == reason);
    }
    Ok(())
}

#[test]
#[ignore = "requires packed STATUS header, RX and narrowed request captures"]
fn replay_tagfast() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "7213c901f2580c4927743ee9c6e59951ca990c0b5a410ef4edc5910ebeff8055";
    let fast = "9d7ee8122a960effb5a7cf70b3ad115995cdad6f4180bc5d5d9dc96ffcb265a4";
    replay_pinned([("stock", loader, stock), ("fast", loader, fast)])?;
    replay_rx(
        &dir,
        "stock",
        loader,
        "44ba4a3584d14aaf2fb855235441f65e3503068dd581d7a85769dfa718823c1a",
    )?;
    replay_rx_capture(
        &dir,
        "ordinary",
        "stock",
        loader,
        "498574591685a0fcb448da2247ffeb76ca034ecdf5d1b72b2d68a065793ff124",
    )?;
    replay_header_faults(&dir, loader)
}

#[test]
fn detect_narrowed_status_requests() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec28/trace-tagfast");
    replay_header_faults(
        &dir,
        "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
    )
}

fn replay_header_faults(dir: &Path, loader: &str) -> Result<()> {
    for (name, image, fields) in [
        (
            "mr0",
            "3009c1ee00062e3b1c73e51e2134bb1e16dd3fe9043b96a419860fe72ae052b0",
            "10 8 8197 4294975493 4",
        ),
        (
            "mr1",
            "a37f5fd5e19ddecb72184bc026ed321f302a973747a63dcf5ce6b74bbdacfbf6",
            "11 8 8197 8197 4294967300",
        ),
    ] {
        let raw = read_receipt(&dir.join("paired"), name, 2)?;
        ensure!(trace_image::parse(&raw)
            .context("fault image")?
            .matches_pilot(loader, image));
        let expected = format!("STATUS challenge index words label op bytes {fields}");
        challenge_failure(&raw, &expected)?;
        for bad in [
            raw.replace("batch 001 ", "batch 002 "),
            raw.replace(&expected, ""),
            raw.replace(&expected, &format!("{expected}\n{expected}")),
            raw.replace(&expected, &expected.replace("8197", "8196")),
            raw.replace(
                &expected,
                &format!("{expected}\nPL011 status replies verified"),
            ),
        ] {
            ensure!(challenge_failure(&bad, &expected).is_err());
        }
        println!("DETECTED {name} {expected}");
    }
    Ok(())
}

#[test]
#[ignore = "requires paired two-line collector and RX captures"]
fn replay_twin() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "3d2239f775caf3c320f51eed5c92eb40bf0633059ea05eb024e1011f68b05c12";
    let twin = "ae6c2fa5f50449cdaae9bec9d3b98ef527ba4ec0ae881d6bce4a3fa3bd9cd797";
    let rx = "4e3054d06a944f86f2e37b6eb855d5bcbd83698393dc366aa0f3054bee49305e";
    replay_pinned([("stock", loader, stock), ("twin", loader, twin)])?;
    replay_rx(&dir, "stock", loader, rx)
}

#[test]
#[ignore = "requires paired contiguous collector, shared STATUS and RX captures"]
fn replay_chunk() -> Result<()> {
    replay_paired_rx(
        "chunk",
        "34cfd434ff8e714f177f79e8527aa283c3d4bedf7a52977a7e9af10e6e25b168",
        "dca36316b7004bbadd9e600ad621f481a80cc3ce2413a1260bce0fd2b7e4b6ca",
    )
}

#[test]
#[ignore = "requires paired shared STATUS, child Yield and RX captures"]
fn replay_yield_call() -> Result<()> {
    replay_paired_rx(
        "yield",
        "128864ccdc079cf707c349f236ee38375a799370982d600d5c34dd894d0a1e06",
        "3420cf71d278f41c2b4ae01d39f77bda696685288e7ac8d06788e85fd6628963",
    )
}

#[test]
#[ignore = "requires short direct, in-place batch and RX captures"]
fn replay_short_span() -> Result<()> {
    replay_paired_rx(
        "span",
        "e823ca41b17960dbe6899f82b96739f7d3910bc73d7321e0346dab8c04c938b5",
        "b2888d3bca1adcdd82c40b05d33fb0fd8e7c71e7da0e6b79b96cccfd02d1c4fc",
    )
}

#[test]
#[ignore = "requires paired loop specialization and RX captures"]
fn replay_unswitch() -> Result<()> {
    replay_paired_rx(
        "loops",
        "d9df547b2165dec6dbd1d4d4b4494fbe896632605ef5997cb184cae21fd8fc1b",
        "fd6440643c0ebc63d9004c161718899667b59971df4b229a36fcb5f41408bc9b",
    )
}

#[test]
#[ignore = "requires direct STATUS register encoding captures"]
fn replay_status_words() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "90026f6baa3fd403199c7668e62b05107d8675e556513060834d0ec9abd35d9b";
    let trial = "3ad68ed5990957fb26d3a4ffd0da79bb051d5ae60cf233a8e0beb003b05953ca";
    replay_pinned([("stock", loader, stock), ("words", loader, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        "b60ec70ae50acd21ec24707fe180ad849e360e6a5a7761ebd24b3a8e6d9b99d6",
    )
}

#[test]
#[ignore = "requires short direct and shared STATUS captures"]
fn replay_short_call() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "90026f6baa3fd403199c7668e62b05107d8675e556513060834d0ec9abd35d9b";
    let trial = "aff8488ec97d9fceb21404398f3b33d1e332b3a4757dd9630a357f7da12d70a7";
    replay_pinned([("stock", loader, stock), ("smallcall", loader, trial)])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_rx(
        &dir,
        "stock",
        loader,
        "6ace4e93eab3fa7bd95f867aac369a5d552cc2a4f00636c80c28a3442998581e",
    )?;
    let paired = read_receipt(&dir.join("paired"), "smallcall-1", 0)?;
    let rx = read_receipt(&dir.join("paired"), "rx", 0)?;
    let (_, direct) = crate::cmd_test::qualification::trace_series::boot_sections(&paired)?;
    let (_, pressure) = crate::cmd_test::qualification::trace_series::boot_sections(&rx)?;
    ensure!(verified_serial(&paired.replace(direct, pressure)).is_err());
    ensure!(rx_serial(&rx.replace(pressure, direct)).is_err());
    Ok(())
}

#[test]
#[ignore = "requires fixed STATUS register, fault and dynamic RX captures"]
fn replay_idle_call() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::boot_sections;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a541c5914f20b661622b4443a2a6c868948490dd7a400515780de3c8532f083b";
    let trial = "566600785aad306858d4d9c4de09b9126f67fec69f49c7efb2e962593670edd7";
    let corrupt = "9d9cd2da2233f2a2d599807fe69e57c1cba4b567a8c852c536b11f132a0ba9cd";
    let fault = read_boot_log(&dir, "fault", 2)?;
    ensure!(trace_image::parse(&fault)
        .context("fault launch")?
        .matches_pilot(loader, corrupt));
    let (output, verdict) = boot_sections(&fault)?;
    let failure = "[child-spawn-parent] FAIL unexpected fixed STATUS frame";
    ensure!(verdict == format!("FAIL [board=qemu_virt_aarch64]: {failure}"));
    ensure!(output
        .lines()
        .filter(|s| s.contains("[child-spawn-parent] FAIL"))
        .eq([failure]));
    ensure!(output.contains("[serial_pd] PL011 UART ready") && !output.contains("PL011 idle slot"));
    ensure!(verified_serial(&fault).is_err());
    replay_pinned([("stock", loader, stock), ("idlecall", loader, trial)])?;
    let pass = read_receipt(&dir.join("paired"), "idlecall-1", 0)?;
    let serial = verified_serial(&pass)?;
    ensure!(verify_status_receipt(&format!("{failure}\n{serial}")).is_err());
    replay_rx(
        &dir,
        "stock",
        loader,
        "e93534297d5caaeba274dbf2b57de90b2d1e4af945be175051cdcee0aadab460",
    )
}

#[test]
#[ignore = "requires shared register STATUS captures"]
fn replay_mr_call() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "90026f6baa3fd403199c7668e62b05107d8675e556513060834d0ec9abd35d9b";
    let trial = "204667859f4710de1675dc4b922020a4a50812f9382a223e53f89a9eb2107d9f";
    replay_pinned([("stock", loader, stock), ("mr", loader, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        "358e6548fbe4a08cb759cd671613dc8cde9957d04650e5f113bf9ce30addc71d",
    )
}

#[test]
#[ignore = "requires compact STATUS captures"]
fn replay_compact() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a9613745d2a93829e1316df662571446eee0173c96be407a14b3e614a0e9999b";
    let trial = "4ecea08e695c7c355cfad22638d09413e5812e54dc2627c8ccc4f428aefcbe00";
    replay_pinned([("stock", loader, stock), ("compact", loader, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        "d2f35fe75e513106a49d2fd2529b9b83187e43e91b4589e04736c52075c16251",
    )
}

#[test]
#[ignore = "requires common STATUS call captures"]
fn replay_call() -> Result<()> {
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "a9613745d2a93829e1316df662571446eee0173c96be407a14b3e614a0e9999b";
    let trial = "025813f83646efe8ec9da6c29efbae31ca23f7d7ebbbddb7a1b26f368eb61f51";
    replay_pinned([("stock", loader, stock), ("call", loader, trial)])?;
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        "6d731a002073d7438e39fa6e14529e59862e50f8656d2e4bcda350795324ca80",
    )
}

#[test]
#[ignore = "requires separate requester probe captures"]
fn replay_outline() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let trial = "bc76289de1f67da39114a440676e4570e767897d20f9330f728f1ba6b6db3a89";
    replay_pinned([("stock", loader, stock), ("outline", loader, trial)])?;
    // The trial changes requester layout only. Require the stock schedule.
    replay_rx(
        Path::new(&std::env::var("SCHED_WORK")?),
        "stock",
        loader,
        "70fd89d69ceef89abedfdb81619c87842ee0533bbac33925726d5e386b342667",
    )
}

#[test]
#[ignore = "requires crossed serial-period and direct-encoding captures"]
fn replay_window() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let images = [
        (
            "stock",
            "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1",
        ),
        (
            "short",
            "26614c619150d54e910b9a1baa327465c4acc55fdcf95a52db17088c9c0e942a",
        ),
        (
            "window",
            "d14d590000526d30d4aa127abc1633aab2ab3779a9a6081fe06cf66b4cb7bc31",
        ),
        (
            "both",
            "f9e66d25272b14ca9a0ee46d0bc5b34baa8f4e4dfebdee1f0e9036557f4c8289",
        ),
    ];
    replay_captures(
        &dir,
        images.map(|(id, image)| (id, Some((loader, image)))),
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    let raw = read_receipt(&dir.join("paired"), "both-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "short", "quick", "split"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for (from, to) in [
        ("1960/49000", "2000/50000"),
        ("1960/49000", "1960/50000"),
        ("2000/50000 1960/49000", "1960/49000 2000/50000"),
        ("56/56/56", "56/55/56"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "both").is_err());
    }
    replay_rx(
        &dir,
        "both",
        loader,
        "31ed6494f6a067e60775f56a09e5868ee44381f77f377087c8b9bd40b27ea4d6",
    )
}

#[test]
#[ignore = "requires fixed-total requester and collector budget captures"]
fn replay_split() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let split = "0869bcaebe0dd75adf9f35639ab3fb919852197c4bfc34a4c8d1690446d51c1b";
    replay_pinned([("stock", loader, stock), ("split", loader, split)])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let raw = read_receipt(&dir.join("paired"), "split-1", 0)?;
    let serial = framed_serial(&raw)?;
    for profile in ["stock", "quick", "duo", "joint", "pilot", "blend", "mid"] {
        ensure!(check_pilot_schedule(serial, profile).is_err());
    }
    // Check each role independently, including an equal-total swap.
    for (from, to) in [
        (
            "3000/50000 2000/50000 1000/50000",
            "1000/50000 2000/50000 3000/50000",
        ),
        ("3000/50000", "3000/50001"),
        ("2000/50000", "2001/50000"),
        ("1000/50000", "1000/49999"),
        ("56/56/56", "56/56/55"),
        ("0/0/0", "0/0/1"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "split").is_err());
    }
    replay_rx(
        &dir,
        "split",
        loader,
        "21938a29e645eb292981bebf09f52f3004f5bc1245d9f0995f43128c1f064e4e",
    )
}

#[test]
#[ignore = "requires direct-only short record captures"]
fn replay_short_direct() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let short = "26614c619150d54e910b9a1baa327465c4acc55fdcf95a52db17088c9c0e942a";
    replay_pinned([("stock", loader, stock), ("short", loader, short)])
}

#[test]
#[ignore = "requires paired early STATUS encoding captures"]
fn replay_encoded() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let early = "5c37f968c85755ebb4b6b3c4d8792831c4d5dff27d253e784767de7ddf9bc59c";
    replay_pinned([("stock", loader, stock), ("early", loader, early)])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    replay_rx(
        &dir,
        "stock",
        loader,
        "3c46aafb439a30bc8969ecec7ddb1b4d0cf9e33afb965a4a9c8e63cbddeeaae2",
    )
}

#[test]
#[ignore = "requires the IRQ-bound 120-refill requester pilot"]
fn replay_sporadic_irq() -> Result<()> {
    let loader = "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e";
    let stock = "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1";
    let pilot = "ddb8d124e7159eb1580391248f53bcdfbba024741412eca4404694a81cc66e8f";
    replay_pinned([("stock", loader, stock), ("pilot", loader, pilot)])?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let log = read_receipt(&dir.join("paired"), "pilot-1", 0)?;
    let serial = framed_serial(&log)?;
    for other in ["stock", "quick", "mid", "joint", "duo", "blend"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for (from, to) in [
        ("120/56/56", "56/56/56"),
        ("flags 1/0/0", "flags 0/0/0"),
        ("flags 1/0/0", "flags 0/1/0"),
        (" serial IRQ bound", ""),
        ("2000/50000", "2000/40000"),
        ("150/225/235", "225/150/235"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "pilot").is_err());
    }
    replay_rx(
        &dir,
        "pilot",
        loader,
        "e5940338d3afb47e29354da7968bea7354a63864a94b95e1619adb9dd3c3db31",
    )
}

#[test]
#[ignore = "requires short collector captures"]
fn replay_quick() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    let stock = (
        "ec5ffda2ca88b1f56f79fffe9f8341dc4273361be6427addfa422aa0dfb4526e",
        "9fc30a5d1b47a4c279d0ae2146b768f7b9d2f87091c1cf64731409f90cf39da1",
    );
    let quick = (
        "a29b5750ff559316916161df3f12e4397278c316781a24beb473768e50483711",
        "509b8da5adb99501f3c518ed1eede3c01c3b492012b98c5b3a9ab9ffa8155451",
    );
    replay_captures(
        &dir,
        [("stock", Some(stock)), ("quick", Some(quick))],
        &mut seen,
        &mut unique,
    )?;
    let raw = read_receipt(&dir.join("paired"), "quick-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "mid", "joint", "duo", "blend"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for (from, to) in [
        ("56/56/56", "56/56/120"),
        ("400/10000", "400/50000"),
        ("400/10000", "2000/10000"),
        ("flags 0/0/0", "flags 0/0/1"),
        ("150/225/235", "150/235/225"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, "quick").is_err());
    }
    // RX has its own image and an extra IRQ workload. Never pool its
    // timings with the six paired launches or the two slice diagnostics.
    replay_rx(
        &dir,
        "quick",
        quick.0,
        "bd7dc6a0ed021ca7337172cf83cb8c6a7535484acd8991e4b0322b381c949905",
    )?;
    replay_slices(
        &dir,
        "quick",
        &mut seen,
        &mut unique,
        Some([
            (
                stock.0,
                "d9eb5e113cca990ddd3e2930667c3409e2d020727768e6df2a19d5f26cd7d070",
            ),
            (
                quick.0,
                "40266cac37718e8f23fdf9f7d832bf65a14f6d8e43eb74ba535703e8c1945ced",
            ),
        ]),
    )
}

#[test]
#[ignore = "requires joint reservation captures"]
fn replay_joint() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    replay_drivers(&dir, ["stock", "joint"], &mut seen, &mut unique)?;
    replay_slices(&dir, "joint", &mut seen, &mut unique, None)
}

#[test]
fn phase_caps_match_exhaustive_strict_ranks() {
    // Independent integer test, including equality at both thresholds,
    // disjoint direct outliers and changes of the limiting scope.
    let passes = |mut rows: Vec<u32>, base: u32| {
        rows.sort_unstable();
        19 * (rows[49] + rows[50]) < 40 * base && 10 * rows[98] < 11 * base
    };
    for outliers in [0, 1, 2, 49, 51] {
        for offset in [0, 1, 7, 12] {
            let mut t = vec![200; 100];
            t[..outliers].fill(209);
            let mut d = vec![10 + offset; 100];
            d[98] = 39;
            let key = [(vec![10; 100], d.clone()), (vec![190; 100], t.clone())];
            let parts =
                std::array::from_fn(|i| [1, (i % 4) as u32, if i % 2 == 0 { 10 } else { 2 }]);
            let bounds = wake_bounds(&key, &parts);
            for (label, mask) in [
                ("observed", 0),
                ("append", 1),
                ("signal", 2),
                ("wait", 4),
                ("all", 7),
            ] {
                let found = (0..=14).find(|&cap| {
                    let rows: Vec<_> = t
                        .iter()
                        .zip(parts)
                        .map(|(&v, [a, b, c])| {
                            let saving = if mask == 7 {
                                a + b + c
                            } else {
                                match mask {
                                    1 => a,
                                    2 => b,
                                    4 => c,
                                    _ => 0,
                                }
                            };
                            v - saving.min(cap)
                        })
                        .collect();
                    let sums = rows.iter().zip(&d).map(|(a, b)| a + b).collect();
                    passes(rows, 190) && passes(sums, 200)
                });
                assert_eq!(bounds[label]["minimum_cap_ticks"]["both"], json!(found));
            }
        }
    }
}

// Hold actual replies and direct samples fixed. Re-rank both scopes
// after subtracting intervals within a generation, never across ranks.
fn wake_bounds(key: &TimingKey, phases: &[[u32; 3]; 100]) -> Value {
    use crate::cmd_test::summarize_ticks;
    let [(plain, direct), (control, batch)] = key;
    let combine = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect();
    let mut bounds = json!({});
    for (mask, label) in [
        "observed",
        "append",
        "signal",
        "append_signal",
        "wait",
        "append_wait",
        "signal_wait",
        "all",
    ]
    .into_iter()
    .enumerate()
    {
        let adjusted: Vec<u32> = batch
            .iter()
            .zip(phases)
            .map(|(total, parts)| {
                let mut ticks = *total;
                for (k, part) in parts.iter().enumerate() {
                    if mask & (1 << k) != 0 {
                        ticks -= part;
                    }
                }
                ticks
            })
            .collect();
        let (batch_min, combined_min) = post::batch_minima(key, &adjusted);
        let joint = batch_min.zip(combined_min).map(|(a, b)| a.max(b));
        bounds[label] = json!({
            "minimum_cap_ticks":{"batch":batch_min,"combined":combined_min,"both":joint},
            "batch": summarize_ticks(control.clone(), adjusted.clone(), 64),
            "combined": summarize_ticks(combine(plain, control), combine(direct, &adjusted), 65)
        });
    }
    bounds
}

#[test]
fn wait_savings_follow_the_generation_across_rank_changes() {
    let mut direct = vec![1; 100];
    direct[..50].fill(101);
    let key = [(vec![51; 100], direct), (vec![100; 100], vec![110; 100])];
    let mut parts = [[1, 2, 100]; 100];
    parts[..50].fill([1, 2, 0]);
    let bounds = wake_bounds(&key, &parts);
    assert_eq!(bounds["observed"]["combined"]["traced_p99"], 211);
    assert_eq!(bounds["wait"]["batch"]["traced_median"], 60.0);
    assert_eq!(bounds["wait"]["combined"]["traced_p99"], 211);
    assert_eq!(bounds["all"]["combined"]["traced_p99"], 208);
    parts.reverse();
    let reversed = wake_bounds(&key, &parts);
    assert_eq!(bounds["wait"]["batch"], reversed["wait"]["batch"]);
    assert_eq!(reversed["wait"]["combined"]["traced_p99"], 111);
    assert_eq!(reversed["signal"]["batch"]["traced_p99"], 108);
}

#[test]
#[ignore = "requires paired requester period, RX and STATUS span captures"]
fn replay_request40() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let mut unique = BTreeSet::new();
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "1d67a89a78cd37cb82a5ea798f963b6cf062f5203c2009f8194a168d3cad5f01";
    let trial = "5fe799f32309fc84a6980a8480c1770e6c9f95295ec13b07a51c5f917422d644";
    replay_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("req40", Some((loader, trial))),
        ],
        &mut seen,
        &mut unique,
    )?;
    replay_rx(
        &dir,
        "req40",
        loader,
        "6c7f115b81f77a3462dc615c8ef602f4427f144f82bf9ca9fcc4c1c444fedb4d",
    )?;
    for (profile, hash) in [
        (
            "stock",
            "06ca37f0557c3b8ad64401c948e0c567c29eda974f772a5bbc9ed8b1a93f67bf",
        ),
        (
            "req40",
            "3cf1b0070ff022978bf5adf61bb189565ed2d88f502ef225cca183ffa9b68429",
        ),
    ] {
        let raw = read_receipt(&dir.join("paired"), &format!("slice-{profile}"), 0)?;
        let serial = framed_serial(&raw)?;
        let image = trace_image::parse(&raw).context("diagnostic image")?;
        ensure!(image.matches_pilot(loader, hash) && unique.insert(hash.to_owned()));
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let (split, phases) = trace_slices::call_phases(serial)?;
        check_slice_report(&raw, &split)?;
        println!(
            "REQUESTER {profile} {}",
            json!({"arms":split,"removed":wake_bounds(&key,&phases)})
        );
        remember_capture(&mut seen, key, serial)?;
    }
    let raw = read_receipt(&dir.join("paired"), "req40-1", 0)?;
    let serial = framed_serial(&raw)?;
    ensure!(check_pilot_schedule(serial, "stock").is_err());
    for bad in [
        "1600/40001 2000/50000 2000/50000",
        "2000/50000 1600/40000 2000/50000",
        "2000/50000 2000/50000 1600/40000",
    ] {
        ensure!(check_pilot_schedule(
            &serial.replace("1600/40000 2000/50000 2000/50000", bad),
            "req40"
        )
        .is_err());
    }
    Ok(())
}

// Optimistic sensitivity only. Keep the plain control, all post-call
// work and the direct observation paired with this generation. A wrapper
// takes at least one tick. Do not subtract separately sorted percentiles.
fn peak_bounds(key: &TimingKey, peaks: &[[u32; 2]]) -> Result<Value> {
    use crate::cmd_test::summarize_ticks;
    let [(plain, direct), (control, batch)] = key;
    ensure!(peaks.len() == 100 && batch.len() == 100);
    let mut result = json!({});
    for label in ["allowed", "denied", "either", "both"] {
        let mut adjusted = Vec::with_capacity(100);
        for (&total, &[a, d]) in batch.iter().zip(peaks) {
            ensure!(a > 0 && d > 0 && u64::from(a) + u64::from(d) + 62 <= u64::from(total));
            let saved = match label {
                "allowed" => a - 1,
                "denied" => d - 1,
                "either" => a.max(d) - 1,
                _ => a + d - 2,
            };
            adjusted.push(total - saved);
        }
        let combine = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect();
        result[label] = json!({
            "batch":summarize_ticks(control.clone(),adjusted.clone(),64),
            "combined":summarize_ticks(combine(plain,control),combine(direct,&adjusted),65),
        });
    }
    // At most one intervention per generation. Shorten the single
    // longest wrapper by up to S ticks, never below one tick. Both
    // ranks are monotone in S even when their generations change.
    let savings: Vec<_> = peaks.iter().map(|&[a, d]| a.max(d) - 1).collect();
    let passes = |limit: u32| {
        let adjusted: Vec<_> = batch
            .iter()
            .zip(&savings)
            .map(|(&t, &s)| t - s.min(limit))
            .collect();
        let combine = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect();
        summarize_ticks(control.clone(), adjusted.clone(), 64)["within_cost_target"] == true
            && summarize_ticks(combine(plain, control), combine(direct, &adjusted), 65)
                ["within_cost_target"]
                == true
    };
    let mut hi = *savings.iter().max().unwrap();
    result["minimum_savings_limit_ticks"] = if passes(hi) {
        let mut lo = 0;
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if passes(mid) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        json!(hi)
    } else {
        Value::Null
    };
    Ok(result)
}

#[test]
fn peak_savings_preserve_generation_and_one_tick_per_wrapper() -> Result<()> {
    let mut direct = vec![1; 100];
    direct[..50].fill(101);
    let key = [(vec![51; 100], direct), (vec![100; 100], vec![200; 100])];
    let mut peaks = [[2, 1]; 100];
    peaks[..50].fill([10, 101]);
    let bounds = peak_bounds(&key, &peaks)?;
    ensure!(bounds["minimum_savings_limit_ticks"].is_null());
    let uniform = [
        (vec![1; 100], vec![1; 100]),
        (vec![100; 100], vec![110; 100]),
    ];
    for (peak, limit) in [(5, Value::Null), (6, json!(5)), (45, json!(5))] {
        ensure!(peak_bounds(&uniform, &[[peak, 1]; 100])?["minimum_savings_limit_ticks"] == limit);
    }
    let equal = [
        (vec![1; 100], vec![1; 100]),
        (vec![100; 100], vec![100; 100]),
    ];
    ensure!(peak_bounds(&equal, &[[1, 1]; 100])?["minimum_savings_limit_ticks"] == 0);
    ensure!(bounds["either"]["batch"]["traced_median"] == 149.5);
    ensure!(bounds["either"]["combined"]["traced_p99"] == 201);
    ensure!(bounds["both"]["combined"]["traced_p99"] == 200);
    ensure!(bounds["allowed"]["combined"]["traced_p99"] == 292);
    ensure!(bounds["denied"]["combined"]["traced_median"] == 201.0);
    for bad in [[0, 1], [137, 2], [u32::MAX, u32::MAX]] {
        peaks[0] = bad;
        ensure!(peak_bounds(&key, &peaks).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires three live STATUS span captures"]
fn replay_call_spans() -> Result<()> {
    replay_span_set("06ca37f0557c3b8ad64401c948e0c567c29eda974f772a5bbc9ed8b1a93f67bf")
}

#[test]
#[ignore = "requires three v3 captures and an ordinary boot"]
fn replay_span_fit() -> Result<()> {
    replay_span_set("b623266e610515ff49d860032a1043a3fc96ddc0ab34acaa417dc4b98681010a")?;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let raw = read_receipt(&dir, "stock", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    ensure!(trace_image::parse(&raw)
        .context("ordinary image")?
        .matches_pilot(
            "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
            "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b"
        ));
    ensure!(trace_slices::call_phases(serial).is_err());
    let (row, _) = driver_measurements(&raw)?;
    println!("ORDINARY {row}");
    Ok(())
}

fn replay_span_set(hash: &str) -> Result<()> {
    use crate::cmd_test::summarize_ticks;
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let mut seen = BTreeSet::new();
    for n in 1..=3 {
        let raw = read_receipt(&dir, &format!("slices-{n}"), 0)?;
        let serial = framed_serial(&raw)?;
        checked_schedule(serial, "normal")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let image = trace_image::parse(&raw).context("missing diagnostic identity")?;
        ensure!(image.matches_pilot(
            "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
            hash
        ));
        ensure!(driver_measurements(&raw).is_err());
        let (split, phases) = trace_slices::call_phases(serial)?;
        check_slice_report(&raw, &split)?;
        // Lower bound with all non-wrapper time removed from traced
        // batches only. Preserve the full plain control and rerank.
        let mut calls = Vec::new();
        let mut peaks = Vec::new();
        for line in serial
            .lines()
            .filter_map(|s| s.strip_prefix("call-slices "))
        {
            let [_, mode, allowed, ap, _, denied, dp, _] = trace_slices::slice_fields(line)?;
            if mode == 1 {
                calls.push(allowed + denied);
                peaks.push([ap, dp]);
            }
        }
        ensure!(calls.len() == 100);
        let [(plain, direct), (control, batch)] = &key;
        let combine = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect();
        let result = json!({"boot":n,"plain":split[0],"traced":split[1],
            "peak_floor":peak_bounds(&key,&peaks)?,
            "observed":summarize_ticks(control.clone(),batch.clone(),64),
            "removed":wake_bounds(&key,&phases),
            "calls_only":summarize_ticks(control.clone(),calls.clone(),64),
            "combined_floor":summarize_ticks(combine(plain,control),combine(direct,&calls),65)});
        remember_capture(&mut seen, key, serial)?;
        println!("SPANS {result}");
    }
    Ok(())
}

#[test]
#[ignore = "requires the three diagnostic slice captures"]
fn replay_wake_bounds() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?).join("paired");
    let mut seen = BTreeSet::new();
    for n in 1..=3 {
        let raw = read_receipt(&dir, &format!("slices-{n}"), 0)?;
        let serial = framed_serial(&raw)?;
        checked_schedule(serial, "normal")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (metrics, key) = tests::replay_diagnostic(&raw, serial)?;
        let image = trace_image::parse(&raw).context("missing diagnostic identity")?;
        ensure!(image.matches_pilot(
            "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b",
            "06132bb4e434d3aa25f719025bcd4e6163eba1a1de3c7809ccb3dc44fbe53523",
        ));
        let (split, phases) = checked_slices(&raw, serial)?;
        let bounds = wake_bounds(&key, &phases);
        remember_capture(&mut seen, key, serial)?;
        println!(
            "WAKE {}",
            json!({"boot":n,"direct":metrics["publication"],"tail":split[1]["tail"],"removed":bounds})
        );
    }
    Ok(())
}

fn checked_slices(raw: &str, serial: &str) -> Result<(Value, [[u32; 3]; 100])> {
    let (split, phases) = trace_slices::wake_phases(serial)?;
    check_slice_report(raw, &split)?;
    Ok((split, phases))
}

fn check_slice_report(raw: &str, split: &Value) -> Result<()> {
    let mut reports = raw
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] diagnostic batch slices "));
    ensure!(
        &serde_json::from_str::<Value>(reports.next().context("missing report")?)? == split
            && reports.next().is_none()
    );
    Ok(())
}

fn replay_slices(
    dir: &Path,
    candidate: &str,
    seen: &mut BTreeSet<CaptureKey>,
    unique: &mut BTreeSet<String>,
    pins: Option<[(&str, &str); 2]>,
) -> Result<()> {
    for (index, profile) in ["stock", candidate].into_iter().enumerate() {
        let raw = read_receipt(&dir.join("slices"), profile, 0)?;
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let image = trace_image::parse(&raw).context("missing diagnostic identity")?;
        if let Some(pins) = pins {
            let (loader, digest) = pins[index];
            ensure!(
                image.matches_pilot(loader, digest),
                "wrong {profile} diagnostic image"
            );
        }
        ensure!(unique.insert(image.image_digest().to_owned()));
        let (split, _) = checked_slices(&raw, serial)?;
        // The last boundary follows all 64 decisions. Keep each generation
        // intact before ranking. This estimate removes even the final clock
        // read and cannot substitute for a measured notification and drain.
        let through_calls: Vec<u32> = serial
            .lines()
            .filter_map(|line| line.strip_prefix("traced-slices "))
            .map(|row| Ok(trace_slices::slice_fields::<5>(row)?[4]))
            .collect::<Result<_>>()?;
        ensure!(through_calls.len() == 100);
        let floor = crate::cmd_test::summarize_ticks(key[1].0.clone(), through_calls, 64);
        remember_capture(seen, key, serial)?;
        println!("THROUGH_CALLS {profile} {floor}");
        println!("SLICES {profile} {split}");
    }
    Ok(())
}

fn refill_pilot(profile: &str) -> Option<&'static str> {
    match profile {
        "refill8" => Some("[rt] trace refills 8/56/56 flags 0/0/0"),
        "dual8" => Some("[rt] trace refills 8/8/56 flags 0/0/0"),
        "sink8" => Some("[rt] trace refills 56/56/8 flags 0/0/0"),
        "all8" => Some("[rt] trace refills 8/8/8 flags 0/0/0"),
        _ => None,
    }
}

fn check_refill_pilot(serial: &str, marker: &str) -> Result<()> {
    live_trace_schedule(serial)?;
    ensure!(verify_trace_refills(serial).is_err());
    crate::cmd_test::verify_refill_record(serial, marker)
}

// Every frame25 variant uses the same arm order and plain-control analysis.
fn mid_variant(name: &str) -> bool {
    matches!(
        name,
        "fifohalf"
            | "fifo3"
            | "fifo15"
            | "fifo28"
            | "fifo32"
            | "fifo25"
            | "all25"
            | "serial17"
            | "serial32"
            | "midfifo"
            | "midcarry"
            | "rq20"
    )
}

fn check_pilot_schedule(serial: &str, profile: &str) -> Result<()> {
    if let Some(marker) = refill_pilot(profile) {
        crate::cmd_test::check_child_authority(serial, false)?;
        crate::cmd_test::check_fixed_pressure(serial, true)?;
        return check_refill_pilot(serial, marker);
    }
    let other_pilot = matches!(
        profile,
        "pilot"
            | "quick"
            | "mid"
            | "duo"
            | "joint"
            | "blend"
            | "split"
            | "window"
            | "both"
            | "req40"
            | "req100"
            | "deep"
            | "deepgroup"
            | "serial20"
            | "five"
            | "frame25"
            | "trio"
            | "half"
            | "rqhalf"
            | "fifo16"
            | "unblock"
            | "ratio"
            | "serial10"
            | "asym"
            | "serial37"
            | "group37"
            | "longserial"
            | "offset"
            | "deepirq"
            | "tandem"
            | "serialonly"
            | "shortpair"
            | "short8"
            | "sporadic"
            | "sender"
            | "server"
            | "cross"
            | "phase"
            | "req20"
    );
    if !mid_variant(profile) && !other_pilot {
        return checked_schedule(serial, "normal");
    }
    checked_schedule(&normalize_pilot(serial, profile)?, "normal")
}

fn normalize_pilot(serial: &str, profile: &str) -> Result<String> {
    use crate::cmd_test::TRACE_REFILLS;
    let (bound, refills) = match profile {
        "sender" => (
            TRACE_BOUND.replace("2000/50000", "6000/100000 2000/50000 1000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "server" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 3000/50000 1000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "sporadic" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 2000/50000 2000/50000"),
            TRACE_REFILLS.replace("flags 0/0/0", "flags 1/0/0"),
        ),
        "short8" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1000/25000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "8/8/56"),
        ),
        "shortpair" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1000/25000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "serialonly" => (
            TRACE_BOUND.replace("2000/50000", "2000/50000 4000/100000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "tandem" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 4000/100000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "offset" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 3880/97000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "longserial" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 4000/100000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "serial37" | "group37" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 1480/37000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "asym" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 1000/25000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "deepirq" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 2000/50000 2000/50000")
                + " serial IRQ bound",
            TRACE_REFILLS.to_owned(),
        ),
        "serial10" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 400/10000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "ratio" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 800/20000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "18/2/56"),
        ),
        "unblock" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 800/20000 2000/50000"),
            TRACE_REFILLS.replace("flags 0/0/0", "flags 0/1/0"),
        ),
        "trio" | "fifo16" => (
            TRACE_BOUND.replace("2000/50000", "200/5000 200/5000 200/5000"),
            TRACE_REFILLS.to_owned(),
        ),
        "rqhalf" => (
            TRACE_BOUND.replace("2000/50000", "100/2500 200/5000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "half" => (
            TRACE_BOUND.replace("2000/50000", "200/5000 100/2500 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "rq20" => (
            TRACE_BOUND.replace("2000/50000", "800/20000 1000/25000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "serial32" | "fifo32" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1280/32000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "serial17" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 680/17000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "fifo3" | "fifo15" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1000/25000 1000/25000"),
            TRACE_REFILLS.replace(
                "56/56/56",
                if profile == "fifo3" {
                    "56/3/56"
                } else {
                    "56/15/56"
                },
            ),
        ),
        "fifo28" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1120/28000 1000/25000"),
            TRACE_REFILLS.to_owned(),
        ),
        "fifohalf" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 500/12500 1000/25000"),
            TRACE_REFILLS.to_owned(),
        ),
        "all25" | "fifo25" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1000/25000 1000/25000"),
            TRACE_REFILLS.to_owned(),
        ),
        "frame25" | "midfifo" | "midcarry" => (
            TRACE_BOUND.replace("2000/50000", "1000/25000 1000/25000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "five" => (
            TRACE_BOUND.replace("2000/50000", "200/5000 200/5000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "serial20" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 800/20000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "deep" | "deepgroup" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 2000/50000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "req100" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000 2000/50000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "8/56/56"),
        ),
        "phase" => (
            TRACE_BOUND.replace("2000/50000", "1480/37000 2000/50000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "8/56/56"),
        ),
        "req20" => (
            TRACE_BOUND.replace("2000/50000", "800/20000 2000/50000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "req40" => (
            TRACE_BOUND.replace("2000/50000", "1600/40000 2000/50000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "cross" => (
            TRACE_BOUND.replace("2000/50000", "1600/40000 2000/50000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "8/56/56"),
        ),
        "pilot" => (
            format!("{TRACE_BOUND} serial IRQ bound"),
            TRACE_REFILLS.replace("56/56/56 flags 0/0/0", "120/56/56 flags 1/0/0"),
        ),
        "window" | "both" => (
            TRACE_BOUND.replace("2000/50000", "2000/50000 1960/49000 2000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "split" => (
            TRACE_BOUND.replace("2000/50000", "3000/50000 2000/50000 1000/50000"),
            TRACE_REFILLS.to_owned(),
        ),
        "quick" => (
            TRACE_BOUND.replace("2000/50000", "2000/50000 2000/50000 400/10000"),
            TRACE_REFILLS.to_owned(),
        ),
        "mid" => (
            TRACE_BOUND.replace("2000/50000", "8000/200000 4000/100000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "248/120/56"),
        ),
        "duo" => (
            TRACE_BOUND.replace("2000/50000", "8000/200000 8000/200000 2000/50000"),
            TRACE_REFILLS.replace("56/56/56", "248/248/56"),
        ),
        "joint" => (
            TRACE_BOUND.replace("2000/50000", "4000/100000"),
            TRACE_REFILLS.replace("56/56/56", "120/120/120"),
        ),
        "blend" => (
            TRACE_BOUND.replace("2000/50000", "8000/200000 2000/50000 2000/50000")
                + " serial IRQ bound",
            TRACE_REFILLS.replace("56/56/56", "248/56/56"),
        ),
        _ => anyhow::bail!("unknown pilot schedule"),
    };
    ensure!(live_trace_schedule(serial).is_err() && verify_trace_refills(serial).is_err());
    ensure!(serial
        .lines()
        .filter(|line| line.contains("trace refills") || line.contains("trace SC"))
        .eq([refills.as_str(), bound.as_str()]));
    // Only reuse the production ordering and authority checks after matching
    // the private profile. Timing validation always reads the original log.
    Ok(serial
        .replace(&bound, TRACE_BOUND)
        .replace(&refills, TRACE_REFILLS))
}

// Disjoint elapsed-time windows around the two requester periods.
// Include both tails of the paired batch difference. A difference of
// medians need not occur in any individual generation.
fn period_windows(key: &TimingKey, ipc: &(Vec<u32>, Vec<u32>)) -> Value {
    let [(plain, traced), (baseline, batch)] = key;
    let bins = |values: &[u32]| {
        let mut counts = [0usize; 4];
        for &ticks in values {
            let bin = [35, 45, 55].partition_point(|ms| ticks >= ms * 62_500);
            counts[bin] += 1;
        }
        counts
    };
    let mut slower = Vec::new();
    let mut faster = Vec::new();
    let mut equal = 0;
    for (&a, &b) in baseline.iter().zip(batch) {
        match b.cmp(&a) {
            std::cmp::Ordering::Greater => slower.push(b - a),
            std::cmp::Ordering::Less => faster.push(a - b),
            std::cmp::Ordering::Equal => equal += 1,
        }
    }
    json!({"lower_ms":[0,35,45,55],
        "plain":{"direct":bins(plain),"ipc":bins(&ipc.0),"batch":bins(baseline)},
        "traced":{"direct":bins(traced),"ipc":bins(&ipc.1),"batch":bins(batch)},
        "batch_difference":{"traced_slower":bins(&slower),"traced_faster":bins(&faster),"equal":equal}})
}

#[test]
fn period_windows_keep_sign_ties_and_exact_boundaries() {
    let ms = 62_500;
    let key = [
        (
            vec![35 * ms - 1, 35 * ms, 45 * ms, 55 * ms],
            vec![1, 1, 1, 1],
        ),
        (
            vec![1, 45 * ms + 1, 5, 1],
            vec![35 * ms + 1, 1, 5, 55 * ms + 1],
        ),
    ];
    let row = period_windows(&key, &key[0]);
    assert_eq!(row["plain"]["ipc"], json!([1, 1, 1, 1]));
    assert_eq!(row["traced"]["direct"], json!([4, 0, 0, 0]));
    assert_eq!(
        row["batch_difference"],
        json!({"traced_slower":[0,1,0,1],"traced_faster":[0,0,1,0],"equal":1})
    );
}

// peer_probe and batch_probe both run traced first in odd generations.
// Each bucket has 50 samples. Use the original 100-sample baseline
// for every p99 comparison, never a separate limit per bucket.
fn by_position(plain: &[u32], traced: &[u32]) -> Result<Value> {
    positions(plain, traced, false)
}

fn positions(plain: &[u32], traced: &[u32], reversed: bool) -> Result<Value> {
    ensure!(plain.len() == 100 && traced.len() == 100);
    let mut sorted = plain.to_vec();
    sorted.sort_unstable();
    let baseline = sorted[98];
    let split = |samples: &[u32], first: usize| {
        [first, first ^ 1].map(|start| {
            let mut ticks: Vec<_> = samples.iter().copied().skip(start).step_by(2).collect();
            ticks.sort_unstable();
            let crossings = ticks
                .iter()
                .filter(|&&t| u64::from(t) * 10 >= u64::from(baseline) * 11)
                .count();
            json!({
                "median": (f64::from(ticks[24]) + f64::from(ticks[25])) / 2.0,
                "crossings": crossings,
                "max": ticks[49]
            })
        })
    };
    // Use generation as the tie break. A tied sample does not uniquely
    // identify which position determined the median.
    let middle = |samples: &[u32], first: usize| {
        let mut order = (0..100).collect::<Vec<usize>>();
        order.sort_unstable_by_key(|&i| (samples[i], i));
        [order[49], order[50]].map(|i| {
            json!({
                "generation":i+1, "position":1+((i & 1)^first), "ticks":samples[i],
                "tied":samples.iter().filter(|&&x| x == samples[i]).count() > 1
            })
        })
    };
    let traced_first = usize::from(reversed);
    Ok(
        json!({"plain_p99":baseline, "plain":split(plain,1 ^ traced_first), "traced":split(traced,traced_first),
        "plain_middle":middle(plain,1 ^ traced_first),"traced_middle":middle(traced,traced_first)}),
    )
}

#[test]
fn alternating_positions_keep_original_p99_and_strict_boundary() -> Result<()> {
    let mut plain = vec![10; 100];
    let mut traced = (0..100)
        .map(|i| if i % 2 == 0 { 8 } else { 9 })
        .collect::<Vec<_>>();
    plain[99] = u32::MAX;
    traced[0] = 11;
    traced[1] = 10;
    traced[98] = u32::MAX;
    traced[99] = 12;
    let row = by_position(&plain, &traced)?;
    assert_eq!(row["plain_p99"], 10);
    assert_eq!(
        row["plain_middle"][0],
        json!({"generation":50,"position":1,"ticks":10,"tied":true})
    );
    assert_eq!(
        row["traced_middle"][0],
        json!({"generation":6,"position":2,"ticks":9,"tied":true})
    );
    assert_eq!(row["plain"][0]["crossings"], 1);
    assert_eq!(row["plain"][1]["crossings"], 0);
    assert_eq!(
        row["traced"][0],
        json!({"crossings":2,"median":8.0,"max":u32::MAX})
    );
    assert_eq!(
        row["traced"][1],
        json!({"crossings":1,"median":9.0,"max":12})
    );
    assert!(by_position(&plain[..99], &traced).is_err());
    assert!(by_position(&plain, &traced[..99]).is_err());
    Ok(())
}

// Both time series use the same 62.5 MHz counter. Count elapsed intervals,
// including descheduling. These counts cannot identify kernel refill events.
fn long_intervals(key: &TimingKey, ipc: &(Vec<u32>, Vec<u32>)) -> Value {
    let mode = |direct: &[u32], call: &[u32], batch: &[u32]| {
        let mut counts = [[0u32; 3]; 3];
        for ((total, through), group) in direct.iter().zip(call).zip(batch) {
            for (row, value) in counts.iter_mut().zip([*through, total - through, *group]) {
                for (count, limit) in row.iter_mut().zip([1_562_500, 3_125_000, 6_250_000]) {
                    *count += u32::from(value >= limit);
                }
            }
        }
        json!({"ipc":counts[0], "post":counts[1], "batch":counts[2]})
    };
    json!({
        "ms": [25, 50, 100],
        "plain": mode(&key[0].0, &ipc.0, &key[1].0),
        "traced": mode(&key[0].1, &ipc.1, &key[1].1),
    })
}

#[test]
fn elapsed_thresholds_include_exact_boundary_and_keep_modes_separate() {
    let key = [
        (vec![1_562_501, 3_125_001], vec![6_250_000, 6_250_001]),
        (vec![1_562_499, 3_125_000], vec![6_249_999, 6_250_000]),
    ];
    let ipc = (vec![1_562_500, 1], vec![6_249_999, 6_250_000]);
    let report = long_intervals(&key, &ipc);
    assert_eq!(
        report["plain"],
        json!({"ipc":[1,0,0],"post":[1,1,0],"batch":[1,1,0]})
    );
    assert_eq!(
        report["traced"],
        json!({"ipc":[2,2,1],"post":[0,0,0],"batch":[2,2,1]})
    );
}

const STOCK: &str = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
const CHAIN: &str = "9e8206c308e1807e3cd1e0a7d5c154df674ba5e7a92e6608da300646620618a2";
const BAUD_FAILURE: &str = "[child-spawn-parent] FAIL unexpected idle slot status";
const BAD_FRAME: &str = "[child-spawn-parent] FAIL noncanonical serial status reply";

#[test]
#[ignore = "requires make qualification-trace-repeat-status-replay"]
fn repeat_status() -> Result<()> {
    status_service_screen(
        "repeat STATUS",
        "REPEAT_STATUS_SCREEN",
        [
            ("stock", STOCK),
            (
                "trial",
                "09dcca2abd91cd2feae9fd0b1cac28811170cb66b9c2b18472750717b50d3185",
            ),
        ],
        "c3f6da4942c6509d974d6d8ada637b744c63a3af88d36abaa28c81e0785cfd95",
        &[(
            "fault",
            "b3fb1f19d8abc5db45c973cf50949c3ee99b9ab78ba7e0a40cd33d36c05a652f",
            BAUD_FAILURE,
        )],
    )
}

#[test]
#[ignore = "requires make qualification-trace-status-chain-replay"]
fn status_chain() -> Result<()> {
    status_service_screen(
        "STATUS chain",
        "STATUS_CHAIN_SCREEN",
        [("stock", STOCK), ("trial", CHAIN)],
        "f4acddf2ae32b1ee7290a55b867108f8a719fb24be96b9ddf198c1cdddebf718",
        &[(
            "fault",
            "07502c62f82f50e89807cec6a7194b8624c6343b06ed9b595e9add73a082c0d1",
            BAUD_FAILURE,
        )],
    )
}

#[test]
#[ignore = "requires make qualification-trace-status-frame-replay"]
fn status_frame() -> Result<()> {
    status_service_screen(
        "STATUS frame",
        "STATUS_FRAME_SCREEN",
        [
            ("stock", STOCK),
            ("chain", CHAIN),
            (
                "trial",
                "570cf0291b76526a4f04897a973a90faf9eed5bc301239a388c4f09733ade20a",
            ),
        ],
        "10dab9b1597c7571bd01dab4dede414fc1e26af5a52f12adae2eb8e523ad9abe",
        &[
            (
                "fault",
                "5fefbcac09d44bdc59d8e785ed9a7bb4cd5ed7aa216fb3a6c3254b11f1d9b8b2",
                BAUD_FAILURE,
            ),
            (
                "dirty",
                "21215b3c7c9c9e73fe3f09439fb6571f3ee4916ed6baaafcbb31c815be707d81",
                BAD_FRAME,
            ),
        ],
    )
}

#[test]
#[ignore = "requires make qualification-trace-status-scalar-replay"]
fn status_scalar() -> Result<()> {
    status_service_screen(
        "STATUS scalar",
        "STATUS_SCALAR_SCREEN",
        [
            ("stock", STOCK),
            (
                "trial",
                "95c9014a1918f3e4ab5f5375e8241a656b1e1d8d931274be7c6817eff5834167",
            ),
        ],
        "df780a3e04a7b62198c46899cfe11d6023aace4305d4b4eb784697f190e19c8e",
        &[
            (
                "fault",
                "562afc647bb8dcf8d1f5ea3330b754d8b0c123d5d93fdd94dd692c7b16c08760",
                BAUD_FAILURE,
            ),
            (
                "dirty",
                "f03ba07a6074441535db1938de6ae4641a878df7ecf05a7a138817c5359069d7",
                BAD_FRAME,
            ),
        ],
    )
}

fn status_service_screen<const N: usize>(
    description: &str,
    screen: &str,
    drivers: [(&str, &str); N],
    rx: &str,
    faults: &[(&str, &str, &str)],
) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let paired = root.join("paired");
    let stock = drivers
        .iter()
        .find_map(|(name, image)| (*name == "stock").then_some(*image))
        .context("missing stock")?;
    let (loader, mut seen) = match stock {
        STOCK => (
            "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e",
            BTreeSet::new(),
        ),
        SERIAL_STOCK => (SERIAL_LOADER, prior_pair_controls()?),
        _ => anyhow::bail!("unknown STATUS control"),
    };
    let trial = drivers
        .iter()
        .position(|(name, _)| *name == "trial")
        .context("missing trial")?;
    let passes = screen_captures(
        &root,
        drivers.map(|(name, image)| (name, Some((loader, image)))),
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "stock", loader, rx)?;
    check_status_faults(&paired, loader, faults)?;
    let raw = read_receipt(&paired, "restored", 0)?;
    ensure!(trace_image::parse(&raw)
        .context("missing restored identity")?
        .matches_pilot(loader, stock));
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (_, key) = driver_measurements(&raw)?;
    remember_capture(&mut seen, key, serial)?;
    if std::env::var_os(screen).is_some() {
        ensure!(
            passes[trial] == 3,
            "{description} passed {} of 3 full cost checks",
            passes[trial]
        );
    }
    Ok(())
}

// Guest elapsed ticks through STATUS return include descheduling. Count the
// entire long interval, not just its excess over the diagnostic threshold.
fn ipc_exposure(samples: &[u32]) -> Value {
    let mut total = 0u64;
    let mut long_ticks = 0u64;
    let mut long_count = 0;
    for &ticks in samples {
        total += u64::from(ticks);
        if ticks >= 1_562_500 {
            long_count += 1;
            long_ticks += u64::from(ticks);
        }
    }
    json!({"samples":samples.len(), "total_ticks":total,
           "long_ticks":long_ticks, "long_count":long_count})
}

#[test]
fn ipc_exposure_keeps_boundary_and_wide_sums() {
    assert_eq!(
        ipc_exposure(&[1_562_499, 1_562_500, 1_562_501]),
        json!({"samples":3,"total_ticks":4_687_500,"long_ticks":3_125_001,"long_count":2})
    );
    assert_eq!(
        ipc_exposure(&[60_000_000; 100])["long_ticks"],
        6_000_000_000u64
    );
}

#[test]
#[ignore = "requires make qualification-trace-request100-replay"]
fn request100() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let trial = "515efd4f528f3a43668fec8e68094cb5957760dc2d896ae4d96edcd1633d8865";
    let rx = "89f2866c24a5006b91fd5c56383f4312d7af9de5ae56dfa75932a0159f0e589c";
    let mut seen = BTreeSet::new();
    let [control, candidate] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("req100", Some((loader, trial))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "req100", loader, rx)?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    let raw = read_receipt(&root.join("paired"), "req100-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "phase", "cross", "refill8"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for bad in [
        serial.replace("8/56/56 flags", "56/8/56 flags"),
        serial.replace("4000/100000", "4001/100000"),
        serial.replace("4000/100000 2000/50000", "2000/50000 4000/100000"),
        serial.replace("4000/100000", "4000/99999"),
    ] {
        ensure!(check_pilot_schedule(&bad, "req100").is_err());
    }
    println!(
        "REQUEST100_SCREEN {}",
        json!({"control":control,"candidate":candidate})
    );
    if std::env::var_os("REQUEST100_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "100 ms requester passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

// Guest elapsed time, including descheduling. Keep the complete batch
// beside the direct interval so an apparent saving through IPC return
// can be compared with the rest of the measured work.
fn measured_windows(direct: &[u32], through: &[u32], batch: &[u32]) -> Result<Value> {
    ensure!(direct.len() == through.len() && direct.len() == batch.len());
    let mut post = 0u64;
    let mut total = 0u64;
    for ((&call, &ipc), &group) in direct.iter().zip(through).zip(batch) {
        post += u64::from(call.checked_sub(ipc).context("IPC exceeds direct window")?);
        total += u64::from(call) + u64::from(group);
    }
    Ok(json!({"ipc":ipc_exposure(through),"post_ticks":post,
              "batch":ipc_exposure(batch),"measured_ticks":total}))
}

#[test]
fn measured_windows_account_for_direct_and_batch_without_wrap() -> Result<()> {
    let windows = measured_windows(&[60_000_000; 100], &[59_000_000; 100], &[62_000_000; 100])?;
    assert_eq!(windows["measured_ticks"], 12_200_000_000u64);
    assert_eq!(windows["post_ticks"], 100_000_000u64);
    assert_eq!(windows["ipc"]["long_ticks"], 5_900_000_000u64);
    assert_eq!(windows["batch"]["long_ticks"], 6_200_000_000u64);
    assert!(measured_windows(&[1], &[2], &[3]).is_err());
    assert!(measured_windows(&[1], &[1], &[]).is_err());
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-request-depth-replay"]
fn request_depth() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "87714e37f26aeb716ca0a014d3b32660863b104b0ca2907687c0cfe8882d95e5";
    let stock = "23276acd51d18d2aa53ed63053278f908eee445d68661246d45bf7c5cbd07f92";
    let deep = "63b1980098ed644ae1e35a00cf635a32e3fee783841a476f930646435aa77900";
    let shallow = "7248b41181533ee3a8cc0c5a0d439f4e8911f35deff789e0daed809e33549970";
    let rx = "e02fa058a75092b29549e7bfdd3edaab9d99c97000d6cc5dd63e6d3fa3824ee5";
    let mut seen = BTreeSet::new();
    let [control, candidate, comparison] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("deep", Some((loader, deep))),
            ("req100", Some((loader, shallow))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "deep", loader, rx)?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    let raw = read_receipt(&root.join("paired"), "deep-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "phase", "cross", "req100"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for bad in [
        serial.replace("56/56/56 flags", "8/56/56 flags"),
        serial.replace("4000/100000", "4001/100000"),
        serial.replace("4000/100000 2000/50000", "2000/50000 4000/100000"),
        serial.replace("4000/100000", "4000/99999"),
    ] {
        ensure!(bad != serial && check_pilot_schedule(&bad, "deep").is_err());
    }
    println!(
        "REQUEST_DEPTH_SCREEN {}",
        json!({"stock":control,"deep":candidate,"req100":comparison})
    );
    if std::env::var_os("REQUEST_DEPTH_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "100 ms requester with 56 extra refills passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-dual-period-replay"]
fn dual_period() -> Result<()> {
    replay_deep_comparison(
        "tandem",
        "916bf467f58fc5e850a2d566304fa0a167f9160abf296af0e744373401d39592",
        "8f9c51746c5790af1f4389272b51687570ef360ee37c78255039302b311bef4a",
        "DUAL_PERIOD_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-deep-sporadic-replay"]
fn deep_sporadic() -> Result<()> {
    replay_deep_comparison(
        "sporadic",
        "1568498833ba350d412f54c4ea82f79c701bc2d533a3f5dafca104c744babed1",
        "2fbab2bf892942274a7125f68ec3643a8545710466719d797a5124342735b04a",
        "DEEP_SPORADIC_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-short-pair-replay"]
fn short_pair() -> Result<()> {
    replay_deep_comparison(
        "shortpair",
        "3837879c3f89abc8ccd85913f5cf643d74c91c959315083730571d306d2820be",
        "435e2f0d29f1d7cf80a483d5a89ec95da17695901d5525c59856bfd7d9adffb7",
        "SHORT_PAIR_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-long-serial-replay"]
fn long_serial() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        LONG_SERIAL_IMAGE, LONG_SERIAL_RX, SHORT_CONTROL_IMAGE,
    };
    compare_serial_period(
        ("shortpair", SHORT_CONTROL_IMAGE),
        ("longserial", LONG_SERIAL_IMAGE, LONG_SERIAL_RX),
        "4000/100000",
        "LONG_SERIAL_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-offset-replay"]
fn offset_serial() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        LONG_SERIAL_IMAGE, OFFSET_IMAGE, OFFSET_RX,
    };
    compare_serial_period(
        ("longserial", LONG_SERIAL_IMAGE),
        ("offset", OFFSET_IMAGE, OFFSET_RX),
        "3880/97000",
        "OFFSET_SCREEN",
    )
}

// These campaigns deliberately reuse the same binaries. A valid digest
// and fresh filename alone cannot distinguish a newly measured control.
// Seed only the uniqueness set, never the current ranks or pass counts.
fn prior_serial_controls(
    seen: &mut BTreeSet<CaptureKey>,
    loader: &str,
    stock: &str,
    include_long: bool,
) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::LONG_SERIAL_IMAGE;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut reserve = |suite: &str, name: &str, profile: &str, image: &str| -> Result<()> {
        let raw = read_receipt(&base.join(suite).join("paired"), name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("prior launch")?
            .matches_pilot(loader, image));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, profile)?;
        let (_, key) = driver_measurements(&raw)?;
        remember_capture(seen, key, serial)
    };
    for name in ["stock-1", "stock-2", "stock-3", "restored", "final"] {
        reserve("trace-asymmetric", name, "stock", stock)?;
    }
    reserve("trace-asym-drain", "restored", "stock", stock)?;
    if include_long {
        for name in ["stock-1", "stock-2", "stock-3", "restored"] {
            reserve("trace-long-serial", name, "stock", stock)?;
        }
        for name in ["longserial-1", "longserial-2", "longserial-3"] {
            reserve("trace-long-serial", name, "longserial", LONG_SERIAL_IMAGE)?;
        }
    }
    Ok(())
}
const SERIAL_LOADER: &str = "c25ccce5c1b8a04026e0d660be6fdc3f25cd184b061796e9328c2b4a2216cb8d";
const SERIAL_STOCK: &str = "91f126040337117c82eae287cfbb7ce94688067da884f1ddd70292213139cb1e";

#[test]
fn historical_serial_controls_are_not_fresh_samples() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut seen = BTreeSet::new();
    prior_serial_controls(&mut seen, SERIAL_LOADER, SERIAL_STOCK, true)?;
    ensure!(seen.len() == 13);
    for (suite, id) in [
        ("trace-asymmetric", "stock-1"),
        ("trace-asym-drain", "restored"),
        ("trace-long-serial", "longserial-2"),
        ("trace-long-serial", "restored"),
    ] {
        let raw = read_receipt(&base.join(suite).join("paired"), id, 0)?;
        let serial = framed_serial(&raw)?;
        let (_, key) = driver_measurements(&raw)?;
        let err = remember_capture(&mut seen, key.clone(), serial).unwrap_err();
        ensure!(err.to_string() == "duplicate guest timing series");
        let mut changed = key;
        changed[0].0[0] += 1;
        let err = remember_capture(&mut seen, changed, serial).unwrap_err();
        ensure!(err.to_string() == "reused guest timing column");
    }
    ensure!(seen.len() == 13);
    let raw = read_receipt(&base.join("trace-offset/paired"), "stock-1", 0)?;
    let (_, key) = driver_measurements(&raw)?;
    remember_capture(&mut seen, key, framed_serial(&raw)?)?;
    ensure!(seen.len() == 14);
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-lanes-replay"]
fn lanes() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{LANES_IMAGE, LANES_RX};
    writer_screen("lanes", LANES_IMAGE, LANES_RX, "LANES_SCREEN")
}

#[test]
#[ignore = "requires make qualification-trace-group-replay"]
fn group() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{GROUP_IMAGE, GROUP_RX};
    writer_screen("group", GROUP_IMAGE, GROUP_RX, "GROUP_SCREEN")
}

#[test]
#[ignore = "requires make qualification-trace-joined-replay"]
fn joined() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{JOINED_IMAGE, JOINED_RX};
    writer_screen("joined", JOINED_IMAGE, JOINED_RX, "JOINED_SCREEN")
}
#[test]
#[ignore = "requires make qualification-trace-deep-group-replay"]
fn deep_group() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{DEEP_GROUP_IMAGE, DEEP_GROUP_RX};
    writer_screen(
        "deepgroup",
        DEEP_GROUP_IMAGE,
        DEEP_GROUP_RX,
        "DEEP_GROUP_SCREEN",
    )
}

#[test]
#[ignore = "requires make qualification-trace-deep-phases-replay"]
fn deep_phases() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{DEEP_GROUP_PHASES, DEEP_PHASES};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    ensure!(check_group_links(&root, "phases")?);
    let mut seen = prior_writer_controls("deepgroup")?;
    let previous = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-deep-group/paired");
    for name in ["stock-1", "stock-2", "stock-3", "restored"] {
        check_restored_capture(&previous, name, SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    }
    for (profile, image) in [("deep", DEEP_PHASES), ("deepgroup", DEEP_GROUP_PHASES)] {
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(&root.join("paired"), &id, 0)?;
            ensure!(
                trace_image::parse(&raw)
                    .context("diagnostic identity")?
                    .matches_pilot(SERIAL_LOADER, image),
                "unexpected image for {id}"
            );
            let serial = framed_serial(&raw)?;
            check_pilot_schedule(serial, profile)?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            let (row, key) = tests::replay_diagnostic(&raw, serial)?;
            let (split, phases) = trace_slices::call_phases(serial)?;
            check_slice_report(&raw, &split)?;
            let bounds = wake_bounds(&key, &phases);
            for scope in ["batch", "combined"] {
                ensure!(
                    bounds["observed"][scope]["within_cost_target"]
                        == row[scope]["within_cost_target"]
                );
            }
            for case in bounds.as_object().context("phase masks")?.values() {
                let possible = ["batch", "combined"]
                    .iter()
                    .all(|s| case[*s]["within_cost_target"] == true);
                ensure!(possible == case["minimum_cap_ticks"]["both"].is_number());
            }
            println!(
                "DEEP_PHASES {id} {}",
                json!({"direct":row["publication"],"arms":split,"removed":bounds})
            );
            remember_capture(&mut seen, key, serial)?;
        }
    }
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)
}

const REQUESTER: &str = "44bdda264864140ddca5be7ab6d2de91a40219c642231991222bb5252b44932a";
const STOCK_DRAIN: &str = "07110da8e1942b63149208f7cce2e36c08ee35bdee6240f175e42617efbb15d8";
const GROUP_DRAIN: &str = "5ca77fc6b3c852c9d13eba48a03181708a084136f0a37e9c1431a68ec98c4b1d";

// Stock and grouped runs share a requester. Verify each exact link
// receipt even when the joined collector fails the raw identity check.
fn check_group_links(root: &Path, profile: &str) -> Result<bool> {
    const JOINED_DRAIN: &str = "b50523d8a69461732353845639461418715a44211007fda4ba5c4097c0cd3049";
    let mut names = vec![
        "stock-1", "stock-2", "stock-3", "group-1", "group-2", "group-3", "restored", "rx",
    ];
    let joined = profile == "joined";
    if profile == "serial20" {
        names = serial20::LAUNCHES.to_vec();
    } else if profile == "unblock" {
        names = unblock::ORDER.to_vec();
    } else if profile == "ratio" {
        names = RATIO_ORDER.to_vec();
    } else if profile == "serial10" {
        names = SERIAL10_ORDER.to_vec();
    }
    if profile == "phases" {
        names = vec!["restored"];
    }
    if matches!(profile, "deepgroup" | "phases") {
        names.extend([
            "deep-1",
            "deep-2",
            "deep-3",
            "deepgroup-1",
            "deepgroup-2",
            "deepgroup-3",
        ]);
    } else if joined {
        names.extend(["joined-1", "joined-2", "joined-3"]);
    } else if profile == "four" {
        names = FOUR_ORDER.to_vec();
    } else if profile == "inline" {
        names = INLINE_ORDER.to_vec();
    } else if profile == "prefix" {
        names.extend(["prefix-1", "prefix-2", "prefix-3"]);
    }
    let mut collectors = BTreeSet::new();
    for name in names {
        let combined = name.starts_with("joined-") || (joined && name == "rx");
        let requester = if profile == "four" && name == "rx" {
            "9b4eaf10aae808a3bdb3a8abe356543bf8ae8f3e5cb0b16db772c469aee1a21b"
        } else if name.starts_with("four-") {
            "968a3f79a0c03ee6935f34ed81d2bd8395f656d5cd2d9f29840bfb01d6e7bd76"
        } else if profile == "inline" && name == "rx" {
            "c89c5e268fa0da9cbe2ad5d71a78a9555476fcb61de6fbe308eb64ef6c42cf84"
        } else if name.starts_with("inline-") {
            "38c18b781264923d2f78ba92f6bc9210f373ea47517e2e9ad65ccefbd3bd8d59"
        } else if profile == "prefix" && name == "rx" {
            "ccdb830ce2391331d2d1362bfff45151c6b61f66698618e6c9fb2e575b06f7db"
        } else if name.starts_with("prefix-") {
            "aefcb2f77ac2945bc206882962215497fd39bd90811954026d5d97ff2585b49e"
        } else if name.starts_with("edge") {
            "583090a6bd18d566fabcf56cce934b7b74a49ce4aa46d0bf21b2cf3513953a6d"
        } else if (profile == "phases" && name != "restored") || name.starts_with("spans-") {
            "e374d9127aab7bcbf9cab9ad06fbbbe921b7909268718a0b67b0edd6e772ecd7"
        } else if combined && name == "rx" {
            "ec6bcca1f26f21e0c3c7f101638a45f8b021a3ffc3584f97f291b2bcdcebc406"
        } else if combined {
            "735bd1af4c1859583ec58c8f1e5142f82cedf223993e60427e6f37ac42f88527"
        } else if name == "rx" {
            "79f33b20589d40df49d51b5f0f935d8695f2c16b3fa749bf8924251992283431"
        } else {
            REQUESTER
        };
        let drain = if combined {
            JOINED_DRAIN
        } else if (matches!(profile, "serial20" | "unblock" | "ratio" | "serial10")
            && name != "restored")
            || name == "rx"
            || name.starts_with("group-")
            || name.starts_with("prefix-")
            || name.starts_with("inline-")
            || name.starts_with("four-")
            || name.starts_with("deepgroup-")
        {
            GROUP_DRAIN
        } else {
            STOCK_DRAIN
        };
        let record = fs::read_to_string(root.join("paired").join(format!("{name}.elf")))?;
        let mut expected = format!(
            "{requester}  _build/qemu_virt_aarch64/child_spawn_parent.elf\n\
             {drain}  _build/qemu_virt_aarch64/log_drain.elf\n"
        );
        if matches!(profile, "unblock" | "ratio" | "serial10") {
            expected.push_str(&format!(
                "{}  _build/qemu_virt_aarch64/serial_pd.elf\n",
                if name.starts_with("edge") {
                    "ba92de22cfd70d167d671b58865defbb522d3e86e9dc8771cdb38cdd7a040218"
                } else {
                    serial20::SERVICE
                }
            ));
        }
        ensure!(record == expected, "linked image mismatch for {name}");
        if drain != STOCK_DRAIN {
            collectors.insert(
                record
                    .lines()
                    .nth(1)
                    .context("collector receipt")?
                    .to_owned(),
            );
        }
    }
    Ok(collectors.len() == 1)
}

// Reserve all prior captures that used the same control images. A
// schedule change can leave both linked PDs byte-identical.
fn prior_writer_controls(profile: &str) -> Result<BTreeSet<CaptureKey>> {
    use crate::cmd_test::qualification::trace_series::{DEEP_CONTROL_IMAGE, GROUP_IMAGE};
    let mut seen = BTreeSet::new();
    prior_serial_controls(&mut seen, SERIAL_LOADER, SERIAL_STOCK, true)?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    let mut reserve = |suite: &str, names: &[&str], pin: &str| -> Result<()> {
        let dir = base.join(suite).join("paired");
        for name in names {
            let raw = read_receipt(&dir, name, 0)?;
            ensure!(trace_image::parse(&raw)
                .context("previous control")?
                .matches_pilot(SERIAL_LOADER, pin));
            let (_, key) = driver_measurements(&raw)?;
            remember_capture(&mut seen, key, framed_serial(&raw)?)?;
        }
        Ok(())
    };
    let stocks = ["stock-1", "stock-2", "stock-3", "restored"];
    let groups = ["group-1", "group-2", "group-3"];
    reserve("trace-offset", &stocks, SERIAL_STOCK)?;
    if profile != "lanes" {
        reserve("trace-lanes", &stocks, SERIAL_STOCK)?;
    }
    if matches!(profile, "joined" | "deepgroup") {
        reserve("trace-group", &stocks, SERIAL_STOCK)?;
        reserve("trace-group", &groups, GROUP_IMAGE)?;
    }
    if profile == "deepgroup" {
        reserve("trace-joined", &stocks, SERIAL_STOCK)?;
        reserve("trace-joined", &groups, GROUP_IMAGE)?;
        reserve(
            "trace-asymmetric",
            &["deep-1", "deep-2", "deep-3"],
            DEEP_CONTROL_IMAGE,
        )?;
    }
    Ok(seen)
}

#[test]
fn deeper_requester_cannot_recycle_prior_factor_controls() -> Result<()> {
    let mut seen = prior_writer_controls("deepgroup")?;
    ensure!(seen.len() == 38);
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for (archive, name) in [
        ("trace-asymmetric", "deep-1"),
        ("trace-joined", "group-2"),
        ("trace-joined", "restored"),
    ] {
        let raw = read_receipt(&base.join(archive).join("paired"), name, 0)?;
        let (_, key) = driver_measurements(&raw)?;
        let err = remember_capture(&mut seen, key, framed_serial(&raw)?).unwrap_err();
        ensure!(err.to_string() == "duplicate guest timing series", "{err}");
    }
    Ok(())
}

fn writer_screen(profile: &str, image: &str, rx: &str, screen: &str) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{DEEP_CONTROL_IMAGE, GROUP_IMAGE};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = if profile == "four" {
        prior_four_controls()?
    } else if profile == "inline" {
        prior_inline_controls()?
    } else if profile == "prefix" {
        prior_prefix_controls()?
    } else {
        prior_writer_controls(profile)?
    };
    let joined = matches!(profile, "joined" | "prefix" | "inline" | "four");
    let deep_group = profile == "deepgroup";
    let same = match profile {
        "lanes" => true,
        "group" | "joined" | "prefix" | "inline" | "four" | "deepgroup" => {
            check_group_links(&root, profile)?
        }
        _ => anyhow::bail!("unknown writer profile {profile}"),
    };
    let stock = ("stock", Some((SERIAL_LOADER, SERIAL_STOCK)));
    let candidate = (profile, Some((SERIAL_LOADER, image)));
    let mut unique = BTreeSet::new();
    let (trial, report) = if deep_group {
        let [control, group, requester, trial] = screen_captures(
            &root,
            [
                stock,
                ("group", Some((SERIAL_LOADER, GROUP_IMAGE))),
                ("deep", Some((SERIAL_LOADER, DEEP_CONTROL_IMAGE))),
                candidate,
            ],
            &mut seen,
            &mut unique,
        )?;
        (
            trial,
            json!({"stock":control,"group":group,"deep":requester,"deepgroup":trial,"same_collector_elf":same}),
        )
    } else if joined {
        let (reference, pin) = if profile == "four" {
            (
                "inline",
                crate::cmd_test::qualification::trace_series::INLINE_IMAGE,
            )
        } else if profile == "inline" {
            (
                "prefix",
                crate::cmd_test::qualification::trace_series::PREFIX_IMAGE,
            )
        } else {
            ("group", GROUP_IMAGE)
        };
        let [control, group, trial] = screen_captures(
            &root,
            [stock, (reference, Some((SERIAL_LOADER, pin))), candidate],
            &mut seen,
            &mut unique,
        )?;
        (
            trial,
            json!({"stock":control,(reference):group,(profile):trial,"same_collector_elf":same}),
        )
    } else {
        let [control, trial] = screen_captures(&root, [stock, candidate], &mut seen, &mut unique)?;
        (trial, json!({"stock":control,(profile):trial}))
    };
    replay_rx(
        &root,
        if deep_group { "deepgroup" } else { "stock" },
        SERIAL_LOADER,
        rx,
    )?;
    check_restored_boot(&root, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    println!("{screen} {report}");
    if std::env::var_os(screen).is_some() {
        ensure!(
            same && trial == 3,
            "{profile} passed {trial} of 3 full cost checks, collector identity={same}"
        );
    }
    Ok(())
}

fn compare_serial_period(
    (reference, reference_image): (&str, &str),
    (trial, image, rx): (&str, &str, &str),
    service: &str,
    screen: &str,
) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = SERIAL_LOADER;
    let stock = SERIAL_STOCK;
    let mut seen = BTreeSet::new();
    prior_serial_controls(&mut seen, loader, stock, trial == "offset")?;
    let [control, comparison, candidate] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            (reference, Some((loader, reference_image))),
            (trial, Some((loader, image))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, trial, loader, rx)?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    let raw = read_receipt(&root.join("paired"), &format!("{trial}-1"), 0)?;
    let serial = framed_serial(&raw)?;
    for other in [
        "stock",
        "asym",
        "shortpair",
        "short8",
        "serialonly",
        if trial == "offset" {
            "longserial"
        } else {
            "offset"
        },
        "tandem",
    ] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    let pair = format!("1000/25000 {service}");
    let reversed = format!("{service} 1000/25000");
    for (field, replacement) in [
        (pair.as_str(), reversed.as_str()),
        ("1000/25000", "1001/25000"),
        (service, "4000/99999"),
        ("2000/50000", "4000/100000"),
        ("56/56/56 flags", "8/56/56 flags"),
        ("flags 0/0/0", "flags 0/1/0"),
    ] {
        let altered = serial.replace(field, replacement);
        ensure!(altered != serial && check_pilot_schedule(&altered, trial).is_err());
    }
    println!(
        "{screen} {}",
        json!({"stock":control,(reference):comparison,(trial):candidate})
    );
    if std::env::var_os(screen).is_some() {
        ensure!(
            candidate == 3,
            "{trial} passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-asymmetric-replay"]
fn asymmetric() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        ASYMMETRIC_IMAGE, ASYMMETRIC_RX, ASYMMETRIC_SPANS, DEEP_CONTROL_IMAGE,
    };
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "c25ccce5c1b8a04026e0d660be6fdc3f25cd184b061796e9328c2b4a2216cb8d";
    let stock = "91f126040337117c82eae287cfbb7ce94688067da884f1ddd70292213139cb1e";
    let mut seen = BTreeSet::new();
    let [control, requester, candidate] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("deep", Some((loader, DEEP_CONTROL_IMAGE))),
            ("asym", Some((loader, ASYMMETRIC_IMAGE))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, "asym", loader, ASYMMETRIC_RX)?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    for n in 1..=3 {
        let raw = read_receipt(&root.join("paired"), &format!("spans-{n}"), 0)?;
        let serial = framed_serial(&raw)?;
        ensure!(trace_image::parse(&raw)
            .context("diagnostic identity")?
            .matches_pilot(loader, ASYMMETRIC_SPANS));
        check_pilot_schedule(serial, "asym")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let (split, phases) = trace_slices::call_phases(serial)?;
        check_slice_report(&raw, &split)?;
        println!(
            "ASYMMETRIC_PHASES {n} {}",
            json!({
                "arms":split, "removed":wake_bounds(&key, &phases)
            })
        );
        remember_capture(&mut seen, key, serial)?;
    }
    check_restored_boot(&root, "final", loader, stock, &mut seen)?;
    let raw = read_receipt(&root.join("paired"), "asym-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "deep", "shortpair", "short8", "tandem", "deepirq"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    let expected = "4000/100000 1000/25000 2000/50000";
    for wrong in [
        "1000/25000 4000/100000 2000/50000",
        "4000/100000 2000/50000 1000/25000",
        "4000/100000 1001/25000 2000/50000",
        "4000/100000 1000/25001 2000/50000",
        "4000/99999 1000/25000 2000/50000",
        "4000/100000 2000/50000 2000/50000",
        "2000/50000",
        "",
    ] {
        let altered = serial.replace(expected, wrong);
        ensure!(altered != serial && check_pilot_schedule(&altered, "asym").is_err());
    }
    println!(
        "ASYMMETRIC_SCREEN {}",
        json!({"stock":control,"deep":requester,"asym":candidate})
    );
    if std::env::var_os("ASYMMETRIC_SCREEN").is_some() {
        ensure!(
            candidate == 3,
            "asym passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-deep-irq-replay"]
fn deep_irq() -> Result<()> {
    replay_deep_comparison(
        "deepirq",
        "c5b2bf3f10a3c5ffa42a779370a3f281f2d77e564bc3b5a7fe04e0f1d8bd74f0",
        "b1967b78c32153de67a2c118a3e73a9153641215e306f489d289626b2939b819",
        "DEEP_IRQ_SCREEN",
    )
}

fn replay_deep_comparison(profile: &str, image: &str, rx: &str, screen: &str) -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let deep = "55f710a71d9fbc9ec061c93f749a9ce44f811b5dc524d91fb34df7f32d47b26a";
    let mut seen = BTreeSet::new();
    let [control, requester, candidate] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("deep", Some((loader, deep))),
            (profile, Some((loader, image))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(&root, profile, loader, rx)?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    let raw = read_receipt(&root.join("paired"), &format!("{profile}-1"), 0)?;
    let serial = framed_serial(&raw)?;
    if profile == "deepirq" {
        let stripped = serial.replace(" serial IRQ bound", "");
        ensure!(stripped != serial && check_pilot_schedule(&stripped, profile).is_err());
        check_pilot_schedule(&stripped, "deep")?;
        let duplicate = serial.replace(" serial IRQ bound", " serial IRQ bound serial IRQ bound");
        ensure!(check_pilot_schedule(&duplicate, profile).is_err());
    }
    for other in ["stock", "deep", "joint", "req100"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    let flags = if profile == "sporadic" {
        "flags 1/0/0"
    } else {
        "flags 0/0/0"
    };
    for other in ["flags 1/0/0", "flags 0/0/0", "flags 0/1/0", "flags 1/0/1"] {
        if other != flags {
            let bad = serial.replace(flags, other);
            ensure!(bad != serial && check_pilot_schedule(&bad, profile).is_err());
        }
    }
    let (endpoint, wrong_budget, wrong_period) = if profile == "shortpair" {
        ("1000/25000", "1001/25000", "1000/24999")
    } else {
        ("4000/100000", "4001/100000", "4000/99999")
    };
    for bad in [
        serial.replace("56/56/56 flags", "56/8/56 flags"),
        serial.replacen(endpoint, wrong_budget, 1),
        serial.replace(
            &format!("{endpoint} 2000/50000"),
            &format!("2000/50000 {endpoint}"),
        ),
        serial.replace(
            &format!("{endpoint} 2000/50000"),
            &format!("{wrong_period} 2000/50000"),
        ),
    ] {
        ensure!(bad != serial && check_pilot_schedule(&bad, profile).is_err());
    }
    println!(
        "{screen} {}",
        json!({"stock":control,"deep":requester,(profile):candidate})
    );
    if std::env::var_os(screen).is_some() {
        ensure!(
            candidate == 3,
            "{profile} passed {candidate} of 3 full cost checks"
        );
    }
    Ok(())
}

#[test]
fn serial_period_binding() -> Result<()> {
    // The serial-only trial must never be accepted as a live schedule.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-serial-period/paired");
    let raw = read_receipt(&dir, "serialonly-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "serialonly")?;
    for other in ["stock", "deep", "tandem", "shortpair", "deepirq", "server"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    let schedule = "2000/50000 4000/100000 2000/50000";
    for (from, to) in [
        (schedule, "4000/100000 2000/50000 2000/50000"),
        (schedule, "2000/50000 2000/50000 4000/100000"),
        ("4000/100000", "4001/100000"),
        ("4000/100000", "4000/99999"),
        ("150/225/235", "150/235/225"),
        ("56/56/56 flags", "56/8/56 flags"),
        ("flags 0/0/0", "flags 0/1/0"),
    ] {
        let bad = serial.replace(from, to);
        ensure!(bad != serial && check_pilot_schedule(&bad, "serialonly").is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-serial-period-replay"]
fn serial_period() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let deep = "55f710a71d9fbc9ec061c93f749a9ce44f811b5dc524d91fb34df7f32d47b26a";
    let tandem = "916bf467f58fc5e850a2d566304fa0a167f9160abf296af0e744373401d39592";
    let serial = "5ec3361048246d93070f2dc4034e603149474d771c1c1ced223eeaa94f65b97f";
    let mut seen = BTreeSet::new();
    let [control, requester, service, both] = screen_captures(
        &root,
        [
            ("stock", Some((loader, stock))),
            ("deep", Some((loader, deep))),
            ("serialonly", Some((loader, serial))),
            ("tandem", Some((loader, tandem))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx(
        &root,
        "serialonly",
        loader,
        "763dc7236163fccdb70c8bf7807cc3138c2d97d06f792f2d6f4671367faea5f9",
    )?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    println!(
        "SERIAL_PERIOD_SCREEN {}",
        json!({"stock":control,"deep":requester,"serialonly":service,"tandem":both})
    );
    if std::env::var_os("SERIAL_PERIOD_SCREEN").is_some() {
        ensure!(
            service == 3,
            "serial-only reservation passed {service} of 3 full cost checks"
        );
    }
    Ok(())
}
const RATIO_ORDER: [&str; 11] = [
    "serial20-1",
    "ratio-1",
    "ratio-2",
    "serial20-2",
    "serial20-3",
    "ratio-3",
    "rx",
    "edge1",
    "edge2",
    "edge3",
    "restored",
];
const SERIAL10_ORDER: [&str; 11] = [
    "serial20-1",
    "serial10-1",
    "serial10-2",
    "serial20-2",
    "serial20-3",
    "serial10-3",
    "rx",
    "edge1",
    "edge2",
    "edge3",
    "restored",
];

fn prior_pair_controls() -> Result<BTreeSet<CaptureKey>> {
    let mut seen =
        unblock::prior_controls(&["trace-unblock", "trace-refill-pair", "trace-serial10"])?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    check_restored_capture(
        &base.join("trace-budget-edges/paired"),
        "restored",
        SERIAL_LOADER,
        SERIAL_STOCK,
        &mut seen,
    )?;
    Ok(seen)
}

const PAIR_WORD_ORDER: [&str; 13] = [
    "trial-1", "stock-1", "scalar-1", "stock-2", "scalar-2", "trial-2", "scalar-3", "trial-3",
    "stock-3", "rx", "fault", "dirty", "restored",
];

#[test]
fn pair_words_requires_rotation() -> Result<()> {
    let log = include_str!("../../../docs/qualification/dec31/trace-pair-words/order");
    unblock::check_launches(log, &PAIR_WORD_ORDER)?;
    for (from, to) in [
        ("stock-1", "scalar-1"),
        ("dirty", "fault"),
        ("restored", "trial-1"),
    ] {
        ensure!(unblock::check_launches(&log.replace(from, to), &PAIR_WORD_ORDER).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-pair-words-replay"]
fn pair_words() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{
        PAIR_DIRTY, PAIR_FAULT, PAIR_RX, PAIR_SCALAR, PAIR_TRIAL,
    };
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &PAIR_WORD_ORDER)?;
    status_service_screen(
        "paired STATUS tail",
        "PAIR_WORDS_SCREEN",
        [
            ("stock", SERIAL_STOCK),
            ("scalar", PAIR_SCALAR),
            ("trial", PAIR_TRIAL),
        ],
        PAIR_RX,
        &[
            ("fault", PAIR_FAULT, BAUD_FAILURE),
            ("dirty", PAIR_DIRTY, BAD_FRAME),
        ],
    )
}

// Include intervening unchanged controls as well as the original writer pilots.
fn prior_prefix_controls() -> Result<BTreeSet<CaptureKey>> {
    use crate::cmd_test::qualification::trace_series::GROUP_IMAGE;
    let mut seen = prior_pair_controls()?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for suite in ["trace-deep-group", "trace-pair-words"] {
        let dir = base.join(suite).join("paired");
        for n in 1..=3 {
            check_restored_capture(
                &dir,
                &format!("stock-{n}"),
                SERIAL_LOADER,
                SERIAL_STOCK,
                &mut seen,
            )?;
            if suite == "trace-deep-group" {
                check_restored_capture(
                    &dir,
                    &format!("group-{n}"),
                    SERIAL_LOADER,
                    GROUP_IMAGE,
                    &mut seen,
                )?;
            }
        }
    }
    check_restored_capture(
        &base.join("trace-pair-words/paired"),
        "restored",
        SERIAL_LOADER,
        SERIAL_STOCK,
        &mut seen,
    )?;
    Ok(seen)
}

const PREFIX_ORDER: [&str; 11] = [
    "prefix-1", "group-1", "stock-1", "group-2", "stock-2", "prefix-2", "stock-3", "prefix-3",
    "group-3", "rx", "restored",
];

#[test]
#[ignore = "requires make qualification-trace-prefix-replay"]
fn prefix() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{PREFIX_IMAGE, PREFIX_RX};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &PREFIX_ORDER)?;
    writer_screen("prefix", PREFIX_IMAGE, PREFIX_RX, "PREFIX_SCREEN")
}

#[test]
fn prefix_retains_control_history_and_order() -> Result<()> {
    let mut seen = prior_prefix_controls()?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for (suite, name) in [
        ("trace-pair-words", "stock-1"),
        ("trace-deep-group", "group-3"),
    ] {
        let raw = read_receipt(&base.join(suite).join("paired"), name, 0)?;
        let (_, key) = driver_measurements(&raw)?;
        ensure!(remember_capture(&mut seen, key, framed_serial(&raw)?).is_err());
    }
    let order = fs::read_to_string(base.join("trace-prefix/order"))?;
    unblock::check_launches(&order, &PREFIX_ORDER)?;
    ensure!(unblock::check_launches(&order.replace("prefix-1", "group-1"), &PREFIX_ORDER).is_err());
    Ok(())
}

const INLINE_ORDER: [&str; 11] = [
    "inline-1", "prefix-1", "stock-1", "prefix-2", "stock-2", "inline-2", "stock-3", "inline-3",
    "prefix-3", "rx", "restored",
];

fn prior_inline_controls() -> Result<BTreeSet<CaptureKey>> {
    use crate::cmd_test::qualification::trace_series::PREFIX_IMAGE;
    let mut seen = prior_prefix_controls()?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-prefix/paired");
    for (profile, pin) in [("stock", SERIAL_STOCK), ("prefix", PREFIX_IMAGE)] {
        for n in 1..=3 {
            check_restored_capture(
                &dir,
                &format!("{profile}-{n}"),
                SERIAL_LOADER,
                pin,
                &mut seen,
            )?;
        }
    }
    check_restored_capture(&dir, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    Ok(seen)
}

#[test]
#[ignore = "requires make qualification-trace-inline-replay"]
fn inline_writer() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{INLINE_IMAGE, INLINE_RX};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &INLINE_ORDER)?;
    writer_screen("inline", INLINE_IMAGE, INLINE_RX, "INLINE_SCREEN")
}

#[test]
fn inline_writer_excludes_previous_controls() -> Result<()> {
    let mut seen = prior_inline_controls()?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for name in ["prefix-2", "stock-3", "restored"] {
        let raw = read_receipt(&base.join("trace-prefix/paired"), name, 0)?;
        let (_, key) = driver_measurements(&raw)?;
        let err = remember_capture(&mut seen, key, framed_serial(&raw)?).unwrap_err();
        ensure!(err.to_string() == "duplicate guest timing series");
    }
    let order = fs::read_to_string(base.join("trace-inline/order"))?;
    unblock::check_launches(&order, &INLINE_ORDER)?;
    ensure!(
        unblock::check_launches(&order.replace("inline-1", "prefix-1"), &INLINE_ORDER).is_err()
    );
    Ok(())
}

const FOUR_ORDER: [&str; 11] = [
    "four-1", "inline-1", "stock-1", "inline-2", "stock-2", "four-2", "stock-3", "four-3",
    "inline-3", "rx", "restored",
];

fn prior_four_controls() -> Result<BTreeSet<CaptureKey>> {
    use crate::cmd_test::qualification::trace_series::INLINE_IMAGE;
    let mut seen = prior_inline_controls()?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-inline/paired");
    for name in &INLINE_ORDER {
        let pin = if name.starts_with("inline-") {
            INLINE_IMAGE
        } else if name.starts_with("stock-") || *name == "restored" {
            SERIAL_STOCK
        } else {
            continue;
        };
        check_restored_capture(&dir, name, SERIAL_LOADER, pin, &mut seen)?;
    }
    Ok(seen)
}

#[test]
#[ignore = "requires make qualification-trace-four-replay"]
fn four_calls() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::{FOUR_IMAGE, FOUR_RX};
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &FOUR_ORDER)?;
    writer_screen("four", FOUR_IMAGE, FOUR_RX, "FOUR_SCREEN")
}

#[test]
fn four_calls_rejects_reused_control_series_and_changed_order() -> Result<()> {
    let mut seen = prior_four_controls()?;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31");
    for name in ["inline-1", "stock-2", "restored"] {
        let raw = read_receipt(&base.join("trace-inline/paired"), name, 0)?;
        let (_, key) = driver_measurements(&raw)?;
        let err = remember_capture(&mut seen, key, framed_serial(&raw)?).unwrap_err();
        ensure!(err.to_string() == "duplicate guest timing series");
    }
    let order = fs::read_to_string(base.join("trace-four/order"))?;
    unblock::check_launches(&order, &FOUR_ORDER)?;
    ensure!(unblock::check_launches(&order.replace("four-1", "inline-1"), &FOUR_ORDER).is_err());
    Ok(())
}

// A misplaced decision can retain the right denial count. Move each
// denial to an adjacent position in its four-call group, including the
// final group of generation 100. Exercise both production readers.
#[test]
fn four_call_groups_reject_rotated_denials() -> Result<()> {
    use crate::cmd_test::{batch_costs, batch_record, paired_costs};
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/trace-four/paired");
    let raw = read_receipt(&dir, "four-1", 0)?;
    let serial = framed_serial(&raw)?;
    batch_costs(serial)?;
    paired_costs(serial, true)?;
    let mut challenged = [0; 4];
    for generation in 85..=100 {
        let record = batch_record(generation);
        let offset = record.len() - 64;
        for (i, decision) in record.bytes().skip(offset).enumerate() {
            if decision != b'D' {
                continue;
            }
            let other = i ^ 1;
            let mut rotated = record.clone().into_bytes();
            ensure!(rotated[offset + other] == b'A');
            rotated.swap(offset + i, offset + other);
            let altered = serial.replacen(&record, &String::from_utf8(rotated)?, 1);
            let error = batch_costs(&altered).unwrap_err();
            ensure!(error.to_string().starts_with(&format!(
                "batch trace {generation} decision {} ",
                i.min(other) + 1
            )));
            ensure!(paired_costs(&altered, true).is_err());
            challenged[i % 4] += 1;
        }
    }
    ensure!(challenged == [16; 4]);
    Ok(())
}
fn check_status_faults(paired: &Path, loader: &str, faults: &[(&str, &str, &str)]) -> Result<()> {
    use crate::cmd_test::qualification::trace_series::qualification_failure_serial;
    for &(name, image, expected) in faults {
        let raw = read_receipt(paired, name, 2)?;
        ensure!(
            trace_image::parse(&raw)
                .context("missing fault identity")?
                .matches_pilot(loader, image),
            "wrong image for {name}"
        );
        qualification_failure_serial(&raw, expected)
            .with_context(|| format!("missing exact {name} failure"))?;
        for marker in [
            "PLACEMENT reverse paused main 1 10 0 0 12",
            "[xtask:test] diagnostic icount shift=4",
            "[xtask:test] timer slack 1",
            "[xtask:test] paired TCG",
            "[rt] lab priorities",
        ] {
            ensure!(qualification_failure_serial(&format!("{marker}\n{raw}"), expected).is_none());
        }
        ensure!(qualification_failure_serial(
            &raw.replacen(expected, "[child-spawn-parent] FAIL other", 1),
            expected
        )
        .is_none());
        for &(_, _, other) in faults {
            if other != expected {
                ensure!(qualification_failure_serial(&raw, other).is_none());
            }
        }
        ensure!(measurements(&raw, Profile::Paired).is_err());
    }
    Ok(())
}

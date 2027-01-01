// SPDX-License-Identifier: BSD-2-Clause
//! Check producer alignment against the records the collector actually emitted.
use super::*;

const PROBE: &str = "trace cursor coverage 100 odd 98 spans 2 wraps";
const TAG: &str = "[child_spawn_parent]\x1b[0m ";

fn cursor_profile(serial: &str) -> Result<Vec<usize>> {
    let mut records = serial.lines().filter_map(|line| {
        line.strip_prefix("\x1b[36m")
            .unwrap_or(line)
            .strip_prefix(TAG)
    });
    let ready = records.next().context("collector startup")?;
    ensure!(ready == "pressure collector ready");
    let mut cursor = ready.len() + 1;
    let mut wraps = Vec::new();
    let mut heads = Vec::with_capacity(100);
    for generation in 1..=100 {
        let peer = records.next().context("missing direct event")?;
        let batch = records.next().context("missing decision line")?;
        ensure!(format!("{TAG}{peer}") == crate::cmd_test::peer_record(generation));
        ensure!(format!("{TAG}{batch}") == crate::cmd_test::batch_record(generation));
        heads.push(cursor);
        let bytes = peer.len() + batch.len() + 2;
        ensure!(cursor % 2 == 1 && bytes == 94);
        if cursor + bytes > 4080 {
            wraps.push(generation);
        }
        cursor = (cursor + bytes) % 4080;
    }
    ensure!(wraps == [44, 87] && cursor == 1265);
    Ok(heads)
}

fn check_probe(serial: &str) -> Result<()> {
    ensure!(serial
        .lines()
        .filter(|line| line.contains("trace cursor coverage"))
        .eq([PROBE]));
    cursor_profile(serial)?;
    Ok(())
}

#[test]
fn cursor_receipts() -> Result<()> {
    let mut serial = format!("{TAG}pressure collector ready\n");
    for generation in 1..=100 {
        serial.push_str(&crate::cmd_test::peer_record(generation));
        serial.push('\n');
        serial.push_str(&crate::cmd_test::batch_record(generation));
        serial.push('\n');
    }
    ensure!(check_probe(&serial).is_err());
    serial.push_str(PROBE);
    check_probe(&serial)?;
    for bad in [
        serial.replace("ready", "ready "),
        serial.replace("peer 044", "peer 043"),
        serial.replace("batch 087", "batch 088"),
        serial.replace("98 spans", "99 spans"),
        format!("{serial}\n{PROBE}"),
    ] {
        ensure!(check_probe(&bad).is_err());
    }
    Ok(())
}

fn evaluate() -> Result<usize> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = LOADER;
    let stock = STOCK;
    let even = "ad4353a66321f1bb0896a4b68d653454d8e63575b8efa429182c25ef60678a8b";
    let peel = "b53699d122ec7d96b4ef7b642044dd8e74936ad395e2f9767d8fd14896788140";
    let mut seen = BTreeSet::new();
    // Two initial controls used the header before the optional odd path
    // was added. Check them separately and never pool the two images.
    let early = "7b7780622709ad37cfc6dca9510a7a6f3d6079c4d740388c8923a8293253598a";
    for name in ["even-1", "even-2"] {
        let raw = read_receipt(&dir.join("early"), name, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("early control identity")?
            .matches_pilot(loader, early));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "stock")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        cursor_profile(serial)?;
        let (row, key) = driver_measurements(&raw)?;
        remember_capture(&mut seen, key, serial)?;
        println!("EARLY {name} {row}");
    }
    let raw = read_receipt(&dir.join("paired"), "probe", 0)?;
    ensure!(trace_image::parse(&raw)
        .context("cursor identity")?
        .matches_pilot(loader, CURSOR_IMAGE));
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    check_probe(serial)?;
    let (_, key) = tests::replay_diagnostic(&raw, serial)?;
    remember_capture(&mut seen, key, serial)?;
    let images = [("stock", stock), ("even", even), ("peel", peel)];
    for (name, _) in images {
        for n in 1..=3 {
            let log = read_receipt(&dir.join("paired"), &format!("{name}-{n}"), 0)?;
            cursor_profile(framed_serial(&log)?)?;
        }
    }
    let [base, control, candidate] = screen_captures(
        &dir,
        images.map(|(name, image)| (name, Some((loader, image)))),
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    for (name, rx) in [
        (
            "even-rx",
            "464d59c0a110e139ed2717283581d86866e050cc00f5213fcc10784008e62cf5",
        ),
        (
            "peel-rx",
            "f29950f2c7a5ebf3eae7a6ee5f6677097a4e9383ce8186518bd9bece690d7a92",
        ),
    ] {
        replay_rx_capture(&dir, name, "stock", loader, rx)?;
    }
    replay_restoration(&dir, loader, stock, &mut seen)?;
    check_restored_boot(&dir, "peel-restore", loader, stock, &mut seen)?;
    check_restored_boot(&dir, "final-restore", loader, stock, &mut seen)?;
    println!(
        "CURSOR_SCREEN {}",
        json!({"stock":base,"byte_fallback":control,"peel":candidate,"odd":100,"wraps":[44,87]})
    );
    Ok(candidate)
}

#[test]
#[ignore = "requires Arm cursor, paired, RX and restoration logs"]
fn replay_cursor() -> Result<()> {
    evaluate().map(|_| ())
}

#[test]
#[ignore = "requires all three odd-address trials within cost"]
fn screen_cursor() -> Result<()> {
    let passed = evaluate()?;
    ensure!(passed == 3, "odd-address cost passes {passed}/3");
    Ok(())
}

// Largest minimum eligible IPC duration for a direct-only intervention.
// Affected calls keep all post-return work and at least one IPC tick.
// Shortening more calls cannot increase any traced order statistic.
fn cutoff(pair: &(Vec<u32>, Vec<u32>), calls: &[u32]) -> Value {
    let passes = |limit: u32| {
        let reduced = pair
            .1
            .iter()
            .zip(calls)
            .map(|(&total, &call)| {
                if call >= limit {
                    total - call + 1
                } else {
                    total
                }
            })
            .collect();
        crate::cmd_test::summarize_ticks(pair.0.clone(), reduced, 1)["within_cost_target"] == true
    };
    if passes(u32::MAX) {
        return json!({"needed": false});
    }
    if !passes(1) {
        return json!({"needed": true, "possible": false});
    }
    let (mut low, mut high) = (1, u32::MAX);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if passes(mid) {
            low = mid;
        } else {
            high = mid;
        }
    }
    json!({"needed":true,"possible":true,"ticks":low,"long_only":low>=1_562_500,
        "eligible":calls.iter().filter(|&&c|c>=low).count()})
}

#[test]
fn cutoff_keeps_post_and_includes_equal_durations() {
    let mut pair = (vec![100; 100], vec![100; 100]);
    let mut calls = vec![90; 100];
    assert_eq!(cutoff(&pair, &calls), json!({"needed":false}));
    calls[..2].fill(1_562_500);
    pair.1[..2].fill(1_562_609);
    assert_eq!(cutoff(&pair, &calls)["possible"], false);
    pair.1[0] -= 1;
    assert_eq!(
        cutoff(&pair, &calls),
        json!({"needed":true,"possible":true,
        "ticks":1_562_500,"long_only":true,"eligible":2})
    );
    pair.1[2..].fill(110);
    assert_eq!(cutoff(&pair, &calls)["ticks"], 90);
}

// The first pair follows channel setup and denial probes. Hold batch,
// post-return work and all later generations fixed. Do not drop a sample
// or change the cost verdict. The separate cutoff considers all calls.
fn startup(pair: &(Vec<u32>, Vec<u32>), ipc: &(Vec<u32>, Vec<u32>)) -> Result<Value> {
    let arm = |total: &[u32], calls: &[u32]| -> Result<(Vec<u32>, u32)> {
        ensure!(total.len() == 100 && calls.len() == 100);
        ensure!(calls
            .iter()
            .zip(total)
            .all(|(&c, &t)| c > 0 && c <= t && t < 62_500_000));
        // Odd generations are traced first, giving 49 same-order peers.
        let mut later: Vec<_> = calls.iter().copied().skip(2).step_by(2).collect();
        later.sort_unstable();
        let mut capped = total.to_vec();
        capped[0] -= calls[0].saturating_sub(later[24]);
        Ok((capped, later[24]))
    };
    let (plain, base) = arm(&pair.0, &ipc.0)?;
    let (traced, cost) = arm(&pair.1, &ipc.1)?;
    let mut best = pair.1.clone();
    best[0] -= ipc.1[0] - 1;
    let summary = |a: Vec<u32>, b: Vec<u32>| {
        let row = crate::cmd_test::summarize_ticks(a, b, 1);
        let p = row["baseline_p99"].as_u64().unwrap();
        let t = row["traced_p99"].as_u64().unwrap();
        json!({"plain":p,"traced":t,"tail_ok":10*t<11*p,"both_ok":row["within_cost_target"]})
    };
    Ok(json!({
        "first_ipc":[ipc.0[0],ipc.1[0]], "later_odd_medians":[base,cost],
        "observed":summary(pair.0.clone(),pair.1.clone()),
        "paired_cap":summary(plain,traced),
        "one_tick_traced":summary(pair.0.clone(),best),
        "cutoff":cutoff(pair,&ipc.1)
    }))
}

#[test]
fn first_ipc_keeps_pair_order_and_post_work() -> Result<()> {
    let mut ipc = (vec![100; 100], vec![100; 100]);
    for i in (1..100).step_by(2) {
        ipc.1[i] = 70;
    }
    ipc.1[0] = 200;
    ipc.1[2] = 210;
    let mut totals = ipc.clone();
    totals.1[0] += 10;
    let report = startup(&totals, &ipc)?;
    ensure!(report["later_odd_medians"] == json!([100, 100]));
    ensure!(report["observed"]["traced"] == 210);
    ensure!(report["paired_cap"]["traced"] == 110 && report["paired_cap"]["tail_ok"] == false);
    ensure!(report["one_tick_traced"]["tail_ok"] == true);
    // Faster baseline IPC can also tighten the comparison.
    ipc.0[0] = 300;
    ipc.0[4] = 300;
    totals.0.clone_from(&ipc.0);
    let report = startup(&totals, &ipc)?;
    ensure!(report["observed"]["tail_ok"] == true && report["paired_cap"]["tail_ok"] == false);
    ipc.1[8] = 101;
    ensure!(startup(&totals, &ipc).is_err());
    ipc.1.pop();
    ensure!(startup(&totals, &ipc).is_err());
    Ok(())
}

const LOADER: &str = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
const STOCK: &str = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
const YIELD_PEEL: &str = "d43836ede552a8fc085889d8a93add52489c41caf546c6a2d3454bb5c0c2cb1d";

fn study(
    dir: &Path,
    group: &str,
    name: &str,
    image: &str,
    seen: &mut BTreeSet<CaptureKey>,
) -> Result<()> {
    for n in 1..=3 {
        let raw = read_receipt(&dir.join("paired"), &format!("{name}-{n}"), 0)?;
        ensure!(trace_image::parse(&raw)
            .context("startup image")?
            .matches_pilot(LOADER, image));
        let serial = framed_serial(&raw)?;
        check_pilot_schedule(serial, "stock")?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        cursor_profile(serial)?;
        let (row, key) = driver_measurements(&raw)?;
        let ipc = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
        let report = startup(&key[0], &ipc)?;
        ensure!(report["observed"]["both_ok"] == row["publication"]["within_cost_target"]);
        remember_capture(seen, key, serial)?;
        println!("STARTUP {group}/{name}-{n} {report}");
    }
    Ok(())
}

fn history() -> Result<BTreeSet<CaptureKey>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification");
    let mut seen = BTreeSet::new();
    for group in [
        "dec28/trace-phase",
        "dec28/trace-collector-refills",
        "dec28/trace-requester-cross",
        "dec28/trace-decision-mask",
        "dec29/trace-even-span",
    ] {
        study(&root.join(group), group, "stock", STOCK, &mut seen).with_context(|| group)?;
    }
    Ok(seen)
}

#[test]
fn same_image_startup_controls() -> Result<()> {
    history().map(|_| ())
}

fn evaluate_yield_peel() -> Result<usize> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut all = history()?;
    study(&dir, "current", "stock", STOCK, &mut all)?;
    study(&dir, "current", "yp", YIELD_PEEL, &mut all)?;
    replay_restoration(&dir, LOADER, STOCK, &mut all)?;
    let [controls, trials] = screen_captures(
        &dir,
        [
            ("stock", Some((LOADER, STOCK))),
            ("yp", Some((LOADER, YIELD_PEEL))),
        ],
        &mut BTreeSet::new(),
        &mut BTreeSet::new(),
    )?;
    replay_rx_capture(
        &dir,
        "yp-rx",
        "stock",
        LOADER,
        "ffeef14d201eddf76f03a26857c1c0ae5695ab17a76ef83b27888f241f06df40",
    )?;
    println!("YIELD_PEEL_SCREEN stock={controls}/3 candidate={trials}/3");
    Ok(trials)
}

#[test]
#[ignore = "requires paired Yield, RX and restored Arm captures"]
fn replay_yield_peel() -> Result<()> {
    evaluate_yield_peel().map(|_| ())
}

#[test]
#[ignore = "requires all three aligned Yield trials within cost"]
fn screen_yield_peel() -> Result<()> {
    let passed = evaluate_yield_peel()?;
    ensure!(passed == 3, "aligned Yield cost passes {passed}/3");
    Ok(())
}

// Zero the post-return interval only for contiguous direct writes.
// The one wrapped direct record stays on the fallback path. Batch times
// and the two plain arms never change. Keep each generation together.
pub(super) fn writer_bound(serial: &str, key: &TimingKey, ipc: &[u32]) -> Result<Value> {
    let heads = cursor_profile(serial)?;
    let [(plain, direct), (base, batch)] = key;
    ensure!(
        [
            plain.len(),
            direct.len(),
            base.len(),
            batch.len(),
            ipc.len()
        ] == [100; 5]
    );
    let mut one = Vec::new();
    let mut three = Vec::new();
    let mut wraps = Vec::new();
    let mut best = ipc.to_vec();
    for (i, head) in heads.into_iter().enumerate() {
        ensure!(ipc[i] > 0 && ipc[i] <= direct[i]);
        let post = direct[i] - ipc[i];
        if head + 19 > 4080 {
            wraps.push(i + 1);
            best[i] = direct[i];
        } else {
            match head.wrapping_neg() & 3 {
                1 => one.push(post),
                3 => three.push(post),
                _ => anyhow::bail!("unexpected even peer head"),
            }
        }
    }
    ensure!(one.len() == 49 && three.len() == 50 && wraps == [44]);
    one.sort_unstable();
    three.sort_unstable();
    let sum = |a: &[u32], b: &[u32]| {
        a.iter()
            .zip(b)
            .map(|(x, y)| x.checked_add(*y).context("paired overflow"))
            .collect::<Result<Vec<_>>>()
    };
    let combined = crate::cmd_test::summarize_ticks(sum(plain, base)?, sum(&best, batch)?, 65);
    let publication = crate::cmd_test::summarize_ticks(plain.clone(), best, 1);
    Ok(
        json!({"one_median":one[24],"three_median":(f64::from(three[24])+f64::from(three[25]))/2.0,"wrap":wraps[0],"direct":publication,"combined":combined}),
    )
}

#[test]
fn writer_bound_keeps_wrap_and_reranks() -> Result<()> {
    let mut serial = format!("{TAG}pressure collector ready\n");
    for generation in 1..=100 {
        serial.push_str(&format!(
            "{}\n{}\n",
            crate::cmd_test::peer_record(generation),
            crate::cmd_test::batch_record(generation)
        ));
    }
    let mut key = [
        (vec![100; 100], vec![140; 100]),
        (vec![200; 100], vec![200; 100]),
    ];
    key[0].1[43] = 300;
    key[1].1[43] = 220;
    let mut ipc = vec![100; 100];
    ipc[1] = 110;
    ipc[0] = 105;
    let v = writer_bound(&serial, &key, &ipc)?;
    ensure!(v["one_median"] == 40 && v["three_median"] == 40.0 && v["wrap"] == 44);
    ensure!(v["direct"]["traced_p99"] == 110 && v["direct"]["within_cost_target"] == false);
    ensure!(v["combined"]["traced_max"] == 520 && v["combined"]["traced_p99"] == 310);
    ensure!(writer_bound(&serial, &key, &ipc[..99]).is_err());
    ipc[43] = 301;
    ensure!(writer_bound(&serial, &key, &ipc).is_err());
    Ok(())
}

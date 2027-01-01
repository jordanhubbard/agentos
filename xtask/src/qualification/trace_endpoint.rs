// SPDX-License-Identifier: BSD-2-Clause
//! Private 12% aggregate reservation experiments. Never substitute
//! an instrumented capture for an ordinary paired comparison.
use super::*;

const LOADER: &str = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
const STOCK: &str = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
const DEEP: &str = "55f710a71d9fbc9ec061c93f749a9ce44f811b5dc524d91fb34df7f32d47b26a";
const SENDER: &str = "731468f66b8e1447fe711c779567b85361f2d83391a44747c3d0f0b1eb96f405";
const SERVER: &str = "1417fd8130ca69a39d409a6d19727ebc6b52997eb79b6ffedc4de9af2f15fd2d";

fn challenge(serial: &str, profile: &str) -> Result<()> {
    for other in ["stock", "deep", "sender", "server", "split"] {
        ensure!(check_pilot_schedule(serial, other).is_ok() == (other == profile));
    }
    for (from, to) in [
        ("1000/50000 us", "2000/50000 us"),
        ("1000/50000 us", "1000/50001 us"),
        ("56/56/56 flags", "56/56/8 flags"),
        ("flags 0/0/0", "flags 0/0/1"),
        ("priorities 150/225/235", "priorities 150/235/225"),
    ] {
        let changed = serial.replace(from, to);
        ensure!(changed != serial && check_pilot_schedule(&changed, profile).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-endpoint-replay"]
fn comparison() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let [stock, deep, sender, server] = screen_captures(
        &root,
        [
            ("stock", Some((LOADER, STOCK))),
            ("deep", Some((LOADER, DEEP))),
            ("sender", Some((LOADER, SENDER))),
            ("server", Some((LOADER, SERVER))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    for (profile, rx) in [
        (
            "sender",
            "154d51d0b17d84d609d19894f9bdda0238b4962e43a13bafe78c93eeace31317",
        ),
        (
            "server",
            "1b0436b88ef8e29d578b54fd5230f78cd2833dd55bb45d69807af15fd8792bab",
        ),
    ] {
        let raw = read_receipt(&root.join("paired"), &format!("{profile}-1"), 0)?;
        challenge(framed_serial(&raw)?, profile)?;
        replay_rx_capture(&root, &format!("rx-{profile}"), profile, LOADER, rx)?;
    }
    check_restored_boot(&root, "restored", LOADER, STOCK, &mut seen)?;
    println!(
        "ENDPOINT_SCREEN {}",
        json!({"stock":stock,"deep":deep,"sender":sender,"server":server})
    );
    if let Some(requested) = std::env::var_os("ENDPOINT_SCREEN") {
        let count = match requested.to_str() {
            Some("sender") => sender,
            Some("server") => server,
            _ => anyhow::bail!("unknown endpoint screen"),
        };
        ensure!(
            count == 3,
            "{requested:?} passed {count} of 3 full cost checks"
        );
    }
    Ok(())
}

// The probe partitions a batch into nonoverlapping elapsed spans, not
// CPU usage. Keep the direct call paired with its own batch even if a
// subtraction changes which generation supplies p99.
fn sensitivity(key: &TimingKey, spans: &[[u64; 5]]) -> Result<Value> {
    use crate::cmd_test::summarize_ticks;
    let [(plain, direct), (control, batch)] = key;
    ensure!(spans.len() == 100);
    for column in [plain, direct, control, batch] {
        ensure!(column.len() == 100 && column.iter().all(|&v| v > 0 && v < 62_500_000));
    }
    for (row, &elapsed) in spans.iter().zip(batch) {
        ensure!(
            row.iter().all(|&v| v <= u64::from(elapsed))
                && row.iter().sum::<u64>() == u64::from(elapsed)
        );
    }
    let sum = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| x + y).collect::<Vec<u32>>();
    let baseline = sum(plain, control);
    let mut report = json!({});
    for (name, mask) in [
        ("measured", 0),
        ("without_gap", 1),
        ("without_call_retry", 2),
        ("without_middle", 4),
        ("without_reply_retry", 8),
        ("without_trailer", 16),
        ("without_both_retries", 10),
    ] {
        let retained: Vec<u32> = spans
            .iter()
            .map(|row| {
                let mut ticks = 0;
                for (i, &v) in row.iter().enumerate() {
                    if mask & (1 << i) == 0 {
                        ticks += v;
                    }
                }
                ticks.max(1) as u32
            })
            .collect();
        report[name] = json!({
            "combined":summarize_ticks(baseline.clone(),sum(direct,&retained),65),
            "batch":summarize_ticks(control.clone(),retained,64)
        });
    }
    Ok(report)
}

#[test]
fn removing_waits_keeps_generation_and_reorders_ranks() -> Result<()> {
    let mut key = [
        (vec![10; 100], vec![10; 100]),
        (vec![100; 100], vec![100; 100]),
    ];
    // A direct outlier coincides with the first batch outlier.
    key[0].1[0] = 100;
    key[1].1[..3].copy_from_slice(&[300, 240, 230]);
    let mut span = vec![[0, 0, 100, 0, 0]; 100];
    span[0] = [0, 200, 100, 0, 0];
    span[1] = [0, 0, 100, 140, 0];
    span[2] = [0, 0, 100, 0, 130];
    let r = sensitivity(&key, &span)?;
    assert_eq!(r["measured"]["combined"]["traced_p99"], 250);
    assert_eq!(r["without_call_retry"]["combined"]["traced_p99"], 240);
    assert_eq!(r["without_both_retries"]["combined"]["traced_p99"], 200);
    assert_eq!(r["without_both_retries"]["batch"]["traced_p99"], 100);
    assert_eq!(r["without_middle"]["batch"]["traced_median"], 1.0);
    assert!(sensitivity(&key, &span[1..]).is_err());
    span[2][2] = u64::MAX;
    assert!(sensitivity(&key, &span).is_err());
    span[2][2] = 101;
    assert!(sensitivity(&key, &span).is_err());
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-endpoint-phases"]
fn phases() -> Result<()> {
    use crate::cmd_test::qualification::trace_series::calls::batch_budget::matched_intervals;
    let root = PathBuf::from(std::env::var("SCHED_WORK")?).join("probe");
    let mut seen = BTreeSet::new();
    for (profile, image) in [
        (
            "deep",
            "631414cc763e64dd61bfc6f946e6db308a71ca8df4db0e1d4b4b19e40851ef69",
        ),
        (
            "sender",
            "f67c58673872171d16b4dadfd82abc3cf366f36d45bf1daaa15cd20b3428428b",
        ),
        (
            "server",
            "5d96162f856aacc3e2513d9e66af481794cb111ae4997b58b8b60f261a88c5e1",
        ),
    ] {
        let raw = read_receipt(&root, profile, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("missing observed image")?
            .matches_pilot(LOADER, image));
        let serial = framed_serial(&raw)?;
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab ")
                || s.starts_with("[rt] lab ")
                || s.starts_with("[serial_pd] lab "))
            .eq(["[child-spawn-parent] lab batch budgets v1"]));
        check_pilot_schedule(serial, profile)?;
        verify_idle_slot(serial, true)?;
        verify_status_receipt(serial)?;
        const HOST: &str = "[xtask:test] lab endpoint transfer probe v1";
        const GUEST: &str = "[child-spawn-parent] lab batch budgets v1";
        ensure!(raw
            .lines()
            .filter(|s| s.starts_with("[xtask:test] lab "))
            .eq([HOST]));
        for marker in [HOST, GUEST] {
            let one = raw.replacen(&format!("{marker}\n"), "", 1);
            ensure!(one != raw && measurements(&one, Profile::Paired).is_err());
        }
        let (cost, key) = tests::replay_diagnostic(&raw, serial)?;
        let csv = read_transcript(&root.join(format!("{profile}.csv.gz")))?;
        ensure!(csv.len() < 2 << 20);
        let (totals, spans) = matched_intervals(&csv, &key)?;
        let report = sensitivity(&key, &spans)?;
        for name in ["batch", "combined"] {
            for field in [
                "baseline_p99",
                "traced_p99",
                "baseline_median",
                "traced_median",
                "within_cost_target",
            ] {
                ensure!(report["measured"][name][field] == cost[name][field]);
            }
        }
        let mut wrong = key.clone();
        wrong[1].1[0] ^= 1;
        ensure!(matched_intervals(&csv, &wrong).is_err());
        remember_capture(&mut seen, key, serial)?;
        println!("MATCHED {profile} {totals}");
        println!("REMOVALS {profile} {report}");
    }
    check_restored_capture(&root, "restored", LOADER, STOCK, &mut seen)
}

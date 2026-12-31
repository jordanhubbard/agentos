// SPDX-License-Identifier: BSD-2-Clause
//! Cross the active endpoints' refill limit with their burst and period.
//! Counts refer to direct STATUS IPC, never to the individual batch calls.
use super::*;

fn thresholds(samples: &[u32]) -> [usize; 2] {
    [1_562_500, 3_125_000].map(|limit| samples.iter().filter(|&&t| t >= limit).count())
}

// Exploratory split between 25 and 50 ms at 62.5 MHz. Keep pairing
// so a shift in each direction is visible even when totals match.
fn batch_quadrants(plain: &[u32], traced: &[u32]) -> Result<[[usize; 2]; 2]> {
    ensure!(plain.len() == traced.len());
    let mut counts = [[0; 2]; 2];
    for (&p, &t) in plain.iter().zip(traced) {
        counts[usize::from(p >= 2_343_750)][usize::from(t >= 2_343_750)] += 1;
    }
    Ok(counts)
}

#[test]
fn short_refill_binding() -> Result<()> {
    let edge = 2_343_750;
    assert_eq!(
        batch_quadrants(&[edge - 1, 1, edge, edge, edge], &[1, edge, 1, 1, edge])?,
        [[1, 1], [2, 1]]
    );
    ensure!(batch_quadrants(&[1], &[]).is_err());
    assert_eq!(
        thresholds(&[1_562_499, 1_562_500, 3_124_999, 3_125_000]),
        [3, 1]
    );
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-short-refill/paired");
    let raw = read_receipt(&dir, "short8-1", 0)?;
    let serial = framed_serial(&raw)?;
    check_pilot_schedule(serial, "short8")?;
    for profile in ["stock", "dual8", "shortpair", "req100", "refill8"] {
        ensure!(check_pilot_schedule(serial, profile).is_err());
    }
    for (from, to) in [
        ("8/8/56", "56/8/56"),
        ("8/8/56", "8/56/56"),
        ("8/8/56", "8/8/8"),
        ("flags 0/0/0", "flags 0/1/0"),
        ("150/225/235", "150/235/225"),
        ("1000/25000 1000/25000", "2000/50000 1000/25000"),
        ("1000/25000 1000/25000", "1000/25000 1000/50000"),
        ("2000/50000 us", "1000/25000 us"),
        (
            "[rt] trace refills",
            "[rt] trace refills 8/8/56 flags 0/0/0\n[rt] trace refills",
        ),
    ] {
        let bad = serial.replace(from, to);
        ensure!(
            bad != serial && check_pilot_schedule(&bad, "short8").is_err(),
            "{from}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-short-refill-replay"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let profiles = [
        ("stock", stock),
        (
            "dual8",
            "079e0986fafd4ea9fb2a120007232abf31f9f49671fb7f733c552addf24217d0",
        ),
        (
            "shortpair",
            "3837879c3f89abc8ccd85913f5cf643d74c91c959315083730571d306d2820be",
        ),
        (
            "short8",
            "82db464c55232b1d8b4288e87e68de58e3a12e95aff7299da70bc8d24146576d",
        ),
    ];
    let mut seen = BTreeSet::new();
    let counts = screen_captures(
        &root,
        profiles.map(|(label, image)| (label, Some((loader, image)))),
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    let mut summary = json!({});
    for ((profile, _), passes) in profiles.into_iter().zip(counts) {
        let mut intervals = [Vec::new(), Vec::new()];
        for n in 1..=3 {
            let id = format!("{profile}-{n}");
            let raw = read_receipt(&root.join("paired"), &id, 0)?;
            let serial = framed_serial(&raw)?;
            for (other, _) in profiles {
                if profile != other {
                    ensure!(check_pilot_schedule(serial, other).is_err());
                }
            }
            let (plain, traced) = crate::cmd_test::timing_rows(serial, "peer-ipc ")?;
            ensure!(plain.len() == 100 && traced.len() == 100);
            let (a, b) = crate::cmd_test::timing_rows(serial, "batch-ticks ")?;
            ensure!(a.len() == 100);
            println!("BATCH_MIDPOINT {id} {}", json!(batch_quadrants(&a, &b)?));
            intervals[0].extend(plain);
            intervals[1].extend(traced);
        }
        let [plain, traced] = intervals.map(|v| thresholds(&v));
        summary[profile] = json!({"passes":passes,"plain":plain,"traced":traced});
    }
    replay_rx(
        &root,
        "short8",
        loader,
        "30423c78a827e50c95916c2c8a7460f5bc039c6aaaab322e39fcf878f9fa3cd1",
    )?;
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    println!("SHORT_REFILL {summary}");
    if std::env::var_os("SHORT_REFILL_SCREEN").is_some() {
        ensure!(
            counts[3] == 3,
            "short8 passed {} of 3 paired cost checks",
            counts[3]
        );
    }
    Ok(())
}

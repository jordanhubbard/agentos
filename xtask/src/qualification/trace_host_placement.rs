// SPDX-License-Identifier: BSD-2-Clause
//! Private paired boots with two Linux thread-affinity observations.
use super::*;

fn placement(raw: &str, mode: &str) -> Result<[[u64; 3]; 2]> {
    let masks = match mode {
        "shared" => ["8,10,12,14"; 2],
        "split" => ["8", "10"],
        "reverse" => ["10", "8"],
        _ => anyhow::bail!("unknown placement"),
    };
    let mut ids = [0; 2];
    let mut stats = [[0; 3]; 2];
    let (prefix, rest) = raw
        .split_once("=== Serial output ===\n")
        .context("missing serial")?;
    ensure!(!rest.contains("PLACEMENT "));
    for line in prefix.lines() {
        if let Some(pid) = line.strip_prefix("[xtask:test] QEMU pid=") {
            ensure!(ids[0] == 0);
            ids[0] = pid.parse::<u32>()?;
            ensure!(ids[0] > 0);
        }
    }
    let mut rows = prefix
        .lines()
        .filter(|l| l.contains("PLACEMENT ") || l.starts_with("[xtask:test] paired timing "));
    for phase in ["paused", "running"] {
        if phase == "running" {
            ensure!(rows
                .next()
                .is_some_and(|l| l.starts_with("[xtask:test] paired timing ")));
        }
        for (i, role) in ["main", "vcpu"].into_iter().enumerate() {
            let line = rows.next().context("missing placement")?;
            let fields: Vec<_> = line.split_ascii_whitespace().collect();
            ensure!(
                fields.len() == 9
                    && fields[..4] == ["PLACEMENT", mode, phase, role]
                    && fields[5] == masks[i]
            );
            let tid = fields[4].parse::<u32>()?;
            if i == 1 && phase == "paused" {
                ensure!(tid != ids[0]);
                ids[1] = tid;
            }
            ensure!(tid > 0 && tid == ids[i]);
            for (k, v) in stats[i].iter_mut().enumerate() {
                let sample = fields[6 + k].parse::<u64>()?;
                *v = sample.checked_sub(*v).context("schedstat went backwards")?;
            }
            ensure!(stats[i][0] > 0);
        }
    }
    ensure!(rows.next().is_none());
    Ok(stats)
}

#[test]
fn placement_binding() -> Result<()> {
    let raw = "[xtask:test] QEMU pid=11\nPLACEMENT split paused main 11 8 100 8 2\nPLACEMENT split paused vcpu 13 10 200 9 3\n[xtask:test] paired timing {}\nPLACEMENT split running main 11 8 101 8 3\nPLACEMENT split running vcpu 13 10 207 15 4\n=== Serial output ===\n";
    assert_eq!(placement(raw, "split")?, [[1, 0, 1], [7, 6, 1]]);
    assert!(placement(raw, "reverse").is_err());
    for (from, to) in [
        ("pid=11", "pid=13"),
        ("13 10", "11 10"),
        ("running vcpu 13", "running vcpu 14"),
        ("13 10", "13 8"),
        ("207", "200"),
        ("15 4", "8 4"),
        ("15 4", "15 2"),
        ("paused main", "running main"),
        ("paired timing", "missing timing"),
        ("=== Serial", "PLACEMENT extra\n=== Serial"),
    ] {
        assert!(
            placement(&raw.replace(from, to), "split").is_err(),
            "{from}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-host-placement-replay"]
fn replay() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    let dir = root.join("paired");
    let loader = "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e";
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    let mut seen = BTreeSet::new();
    let mut passes = [0; 3];
    for (i, mode) in ["shared", "split", "reverse"].into_iter().enumerate() {
        for n in 1..=3 {
            let id = format!("{mode}-{n}");
            let raw = read_receipt(&dir, &id, 0)?;
            let delta = placement(&raw, mode)?;
            ensure!(trace_image::parse(&raw)
                .context("missing identity")?
                .matches_pilot(loader, stock));
            ensure!(measurements(&raw, Profile::Paired).is_err());
            let serial = serial_with_host_placement(&raw)?;
            check_extra_work(serial, Profile::Paired)?;
            check_pilot_schedule(serial, "stock")?;
            verify_idle_slot(serial, true)?;
            verify_status_receipt(serial)?;
            ensure!(!serial.contains("release-edge"));
            let (row, key) = segment_costs(serial, Profile::Paired)?;
            ensure!(row["publication"].get("direct_components").is_some());
            let (row, key) = tests::reported_metrics(&raw, row, key)?;
            campaign::classify(&key, &row)?;
            // Optimistically attribute even overlapping host runnable waits
            // from both threads to traced work. Never change a measured rank.
            let mut bound = crate::cmd_test::qualification::trace_series::host_wait::minimum(
                &key,
                delta[1][1],
                &row,
            )?;
            let sum = delta[0][1]
                .checked_add(delta[1][1])
                .context("wait overflow")?;
            bound["both_insufficient"] =
                json!(bound["lower_ns"].as_u64().context("wait bound")? > sum);
            remember_capture(&mut seen, key, serial)?;
            if ["publication", "batch", "combined"]
                .iter()
                .all(|s| row[s]["within_cost_target"] == true)
            {
                passes[i] += 1;
            }
            println!(
                "PLACEMENT_RESULT {id} {}",
                json!({"main":delta[0],"vcpu":delta[1],"bound":bound,"row":row})
            );
        }
    }
    ensure!(!read_receipt(&dir, "restored", 0)?.contains("PLACEMENT "));
    check_restored_boot(&root, "restored", loader, stock, &mut seen)?;
    println!("PLACEMENT_SCREEN shared split reverse {passes:?}");
    if std::env::var_os("HOST_PLACEMENT_SCREEN").is_some() {
        ensure!(
            passes.contains(&3),
            "no placement met all six limits three times"
        );
    }
    Ok(())
}

#[test]
fn placement_cannot_qualify_as_stock() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-host-placement/paired");
    let stock = read_receipt(&dir, "restored", 0)?;
    measurements(&stock, Profile::Paired)?;
    for id in ["shared-1", "split-1", "reverse-1"] {
        let raw = read_receipt(&dir, id, 0)?;
        ensure!(
            measurements(&raw, Profile::Paired).is_err(),
            "accepted {id}"
        );
    }
    Ok(())
}

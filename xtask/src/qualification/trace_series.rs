//! Keep functional outcomes separate from the M3 overhead gate.
use super::*;
use std::collections::BTreeSet;

const BOOTS: usize = 30;

fn measurements(log: &str, paired: bool) -> Result<Value> {
    let (_, serial) = log
        .split_once("=== Serial output ===")
        .context("missing serial output")?;
    ensure!(
        serial
            .lines()
            .any(|l| l.starts_with("PASS [board=qemu_virt_aarch64]:")
                && l.contains("100 ordered batches of 64")),
        "missing verified boot"
    );
    let direct = super::super::peer_costs(serial)?;
    let batch = super::super::batch_costs(serial)?;
    if let Some(combined) = super::super::paired_costs(serial, paired)? {
        Ok(json!({"publication":direct,"batch":batch,"combined":combined}))
    } else {
        Ok(json!({"direct":direct,"batch":batch}))
    }
}

fn read_boot(dir: &Path, n: usize, seen: &mut BTreeSet<String>, paired: bool) -> Result<Value> {
    ensure!(
        fs::read_to_string(dir.join(format!("{n}.rc")))?.trim() == "0",
        "test process failed"
    );
    let path = dir.join(format!("{n}.log"));
    let mut log = String::new();
    use std::io::Read;
    File::open(&path)?
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut log)?;
    ensure!(log.len() <= 8 * 1024 * 1024, "oversize test log");
    let mut row = measurements(&log, paired)?;
    let hash = sha256_file(&path)?;
    ensure!(seen.insert(hash.clone()), "duplicate log");
    row["boot"] = n.into();
    row["functional"] = true.into();
    row["log_sha256"] = hash.into();
    Ok(row)
}

pub(super) fn test(run: &Run) -> Result<Value> {
    let paired = match std::env::var_os("AOS_TRACE_PAIRED") {
        None => false,
        Some(v) if v == "1" => true,
        _ => bail!("unknown trace series profile"),
    };
    let target = if paired {
        "test-trace-paired"
    } else {
        "test-trace-batch"
    };
    // Explicit replay is for offline measurement only. Do not label it a fresh run.
    let replay = std::env::var_os("AOS_TRACE_REPLAY").map(PathBuf::from);
    let dir = replay.as_deref().unwrap_or(&run.dir);
    let mut seen = BTreeSet::new();
    let mut samples = Vec::new();
    for n in 1..=BOOTS {
        if replay.is_none() {
            let status = run.step(
                &n.to_string(),
                Command::new("make").args([target, "QEMU_TEST_TIMEOUT=240"]),
                480,
            );
            fs::write(
                dir.join(format!("{n}.rc")),
                if status.is_ok() { "0\n" } else { "1\n" },
            )?;
        }
        let row = read_boot(dir, n, &mut seen, paired)
            .unwrap_or_else(|e| json!({"boot":n,"functional":false,"error":format!("{e:#}")}));
        run.event(row.clone())?;
        samples.push(row);
    }
    let pass = |key: &str| {
        samples
            .iter()
            .filter(|s| s[key]["within_cost_target"] == true)
            .count()
    };
    let functional = samples.iter().filter(|s| s["functional"] == true).count();
    let mut summary = json!({"replay":replay.is_some(),"functional":functional,"boots":BOOTS,
        "target":target,"batch_pass":pass("batch"),"samples":samples});
    let primary = if paired { "publication" } else { "direct" };
    summary[format!("{primary}_pass")] = pass(primary).into();
    if paired {
        summary["combined_pass"] = pass("combined").into();
    }
    fs::write(
        run.dir.join("timings.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    ensure!(
        functional == BOOTS,
        "incomplete functional series, see timings.json"
    );
    ensure!(
        pass(primary) == BOOTS && pass("batch") == BOOTS && (!paired || pass("combined") == BOOTS),
        "M3 cost exceeded, see timings.json"
    );
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_signal_requires_order_complete_timing_and_end_to_end_deadline() {
        let mut log = String::from("[child-spawn-parent] paired trace publication 100 signals\n");
        for i in 1..=100 {
            log.push_str(&format!("[child_spawn_parent]\x1b[0m peer {i:03} status ok\n[child_spawn_parent]\x1b[0m batch {i:03} AD\npeer-ticks {i} 5 6\nbatch-ticks {i} 25 26\npeer-drain {i} 40\n"));
        }
        let parse = |s: &str| super::super::super::paired_costs(s, true);
        let report = parse(&log).unwrap().unwrap();
        assert_eq!(report["baseline_median"], 30.0);
        assert_eq!(report["traced_max"], 32);
        assert_eq!(report["drain_max"], 40);
        assert_eq!(report["within_cost_target"], false);
        assert!(super::super::super::paired_costs(&log, false).is_err());
        for bad in [
            log.replace("100 signals", "99 signals"),
            log.replace("peer 003", "batch 003"),
            log.replace("peer-drain 3 40\n", ""),
            log.replace("peer-drain 3 40", "peer-drain 2 40"),
            log.replace("peer-drain 3 40", "peer-drain 3 31"),
            log.replace("peer-drain 3 40", "peer-drain 3 62500000"),
            log.replace("batch-ticks 4 25", "batch-ticks 4 62499995"),
        ] {
            assert!(parse(&bad).is_err());
        }
    }
    #[test]
    fn reject_missing_and_failed_samples() {
        let d = private_dir().tempdir().unwrap();
        let path = d.path();
        let mut seen = BTreeSet::new();
        assert!(read_boot(path, 1, &mut seen, false).is_err());
        fs::write(path.join("1.rc"), "2\n").unwrap();
        assert!(read_boot(path, 1, &mut seen, false).is_err());
        assert!(measurements(
            "=== Serial output ===\nPASS [board=qemu_virt_aarch64]: 100 ordered batches of 64",
            false
        )
        .is_err());
    }
}

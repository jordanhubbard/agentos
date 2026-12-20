//! Keep functional outcomes separate from the M3 overhead gate.
use super::*;
use std::collections::BTreeSet;

const BOOTS: usize = 30;

fn measurements(log: &str) -> Result<(Value, Value)> {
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
    Ok((direct, batch))
}

fn read_boot(dir: &Path, n: usize, seen: &mut BTreeSet<String>) -> Result<Value> {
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
    let (direct, batch) = measurements(&log)?;
    let hash = sha256_file(&path)?;
    ensure!(seen.insert(hash.clone()), "duplicate log");
    Ok(json!({"boot":n,"functional":true,"log_sha256":hash,"direct":direct,"batch":batch}))
}

pub(super) fn test(run: &Run) -> Result<Value> {
    // Explicit replay is for offline measurement only. Do not label it a fresh run.
    let replay = std::env::var_os("AOS_TRACE_REPLAY").map(PathBuf::from);
    let dir = replay.as_deref().unwrap_or(&run.dir);
    let mut seen = BTreeSet::new();
    let mut samples = Vec::new();
    for n in 1..=BOOTS {
        if replay.is_none() {
            let status = run.step(
                &n.to_string(),
                Command::new("make").args(["test-trace-batch", "QEMU_TEST_TIMEOUT=240"]),
                480,
            );
            fs::write(
                dir.join(format!("{n}.rc")),
                if status.is_ok() { "0\n" } else { "1\n" },
            )?;
        }
        let row = read_boot(dir, n, &mut seen)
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
    let summary = json!({"replay":replay.is_some(),"functional":functional,"boots":BOOTS,
        "direct_pass":pass("direct"),"batch_pass":pass("batch"),"samples":samples});
    fs::write(
        run.dir.join("timings.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    ensure!(
        functional == BOOTS,
        "incomplete functional series, see timings.json"
    );
    ensure!(
        pass("direct") == BOOTS && pass("batch") == BOOTS,
        "M3 cost exceeded, see timings.json"
    );
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_missing_and_failed_samples() {
        let d = private_dir().tempdir().unwrap();
        let path = d.path();
        let mut seen = BTreeSet::new();
        assert!(read_boot(path, 1, &mut seen).is_err());
        fs::write(path.join("1.rc"), "2\n").unwrap();
        assert!(read_boot(path, 1, &mut seen).is_err());
        assert!(measurements(
            "=== Serial output ===\nPASS [board=qemu_virt_aarch64]: 100 ordered batches of 64"
        )
        .is_err());
    }
}

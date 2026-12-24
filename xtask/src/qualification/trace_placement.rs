// SPDX-License-Identifier: BSD-2-Clause
//! Reconcile sampled host placement with each paired guest timing series.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

fn verify_threads(log: &str, sample: &str, cpu: &str, minimum: &str) -> Result<()> {
    let mut pids = log
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid = pids.next().context("missing QEMU pid")?.parse::<u32>()?;
    ensure!(pid > 1 && pids.next().is_none(), "ambiguous QEMU pid");
    let mut tasks = BTreeSet::new();
    let mut lines = sample.lines();
    lines.next().context("missing sample time")?;
    while let Some(tid) = lines.next() {
        ensure!(tasks.insert(tid.parse::<u32>()?), "duplicate thread");
        for (key, value) in [
            ("Name", "qemu-system-aar"),
            ("Cpus_allowed_list", cpu),
            ("effective uclamp.min", minimum),
            ("effective uclamp.max", "1024"),
            ("policy", "0"),
            ("prio", "120"),
        ] {
            let (field, observed) = lines
                .next()
                .and_then(|s| s.split_once(':'))
                .context("short placement sample")?;
            ensure!(
                field.trim() == key && observed.trim() == value,
                "unexpected {key}"
            );
        }
    }
    ensure!(
        tasks.len() == 3 && tasks.contains(&pid),
        "wrong thread group sample"
    );
    Ok(())
}

#[test]
fn paired_placement_receipts() -> Result<()> {
    let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24");
    let dir = archive.join("trace-placement");
    let image = fs::read_to_string(archive.join("trace-deadline/live.image"))?;
    let data = fs::read_to_string(dir.join("data.jsonl"))?;
    let mut rows = data.lines().map(serde_json::from_str::<Value>);
    let temp = private_dir().tempdir()?;
    let mut seen = BTreeSet::new();
    for run in "e1 p1 h1 p2 h2 e2 h3 e3 p3 u1 u2 u3".split_whitespace() {
        let path = |ext: &str| dir.join(format!("{run}.{ext}"));
        assert_eq!(fs::read_to_string(path("sha256"))?, image);
        let mut raw = String::new();
        GzDecoder::new(File::open(path("log.gz"))?)
            .take(8 * 1024 * 1024 + 1)
            .read_to_string(&mut raw)?;
        let threads = fs::read_to_string(path("thread"))?;
        let (cpu, minimum) = match run.as_bytes()[0] {
            b'e' => ("28", "0"),
            b'p' => ("8", "0"),
            b'h' => ("8", "1024"),
            b'u' => ("28", "1024"),
            _ => unreachable!(),
        };
        verify_threads(&raw, &threads, cpu, minimum)?;
        assert!(verify_threads(&raw, &threads, "0", minimum).is_err());
        assert!(verify_threads(&raw, &threads, cpu, "512").is_err());
        assert!(verify_threads(&raw, &format!("{threads}{threads}"), cpu, minimum).is_err());
        assert!(verify_threads(
            &raw.replace("QEMU pid=", "QEMU pid=1\n"),
            &threads,
            cpu,
            minimum
        )
        .is_err());
        fs::write(temp.path().join("1.log"), &raw)?;
        fs::copy(path("rc"), temp.path().join("1.rc"))?;
        let boot = read_boot(temp.path(), 1, &mut seen, Profile::Paired);
        if matches!(run, "u1" | "u2") {
            let (generation, ticks) = if run == "u1" {
                (24, 96862445)
            } else {
                (4, 87564604)
            };
            assert_eq!(fs::read_to_string(path("rc"))?.trim(), "2");
            let error = boot.unwrap_err().to_string();
            assert!(error.contains(&format!("generation={generation},")));
            assert!(error.contains(&format!("total_ticks={ticks},")));
            continue;
        }
        let report = boot?;
        for k in [
            "functional",
            "pressure_verified",
            "authority_verified",
            "schedule_verified",
        ] {
            assert_eq!(report[k], true, "{run} {k}");
        }
        for k in ["publication", "batch", "combined"] {
            let mut actual = report[k].clone();
            actual["run"] = json!(run);
            let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&actual)?)?;
            assert_eq!(
                rows.next().context("missing measurement")??,
                normalized,
                "{run} {k}"
            );
        }
    }
    assert_eq!(seen.len(), 10);
    assert!(rows.next().is_none());
    Ok(())
}

//! Replay instruction-clock diagnostics without admitting them to a cost series.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

#[test]
fn instruction_clock_replay() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-icount");
    let rows = fs::read_to_string(dir.join("data.jsonl"))?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    let mut images = BTreeSet::new();
    let mut checked = 0;
    for variant in ["original", "short"] {
        let mut image = None;
        for shift in ["3", "4", "5", "wall"] {
            let marker = format!("[xtask:test] diagnostic icount shift={shift}");
            let mut observations = BTreeSet::new();
            for n in 1..=3 {
                let run = format!("{variant}-{shift}-{n}");
                let path = |ext: &str| dir.join(format!("{run}.{ext}"));
                let status = fs::read_to_string(path("rc")).with_context(|| run.clone())?;
                let digest = fs::read_to_string(path("sha256"))?;
                let hex = digest
                    .strip_suffix("  _build/qemu_virt_aarch64/agentos.img\n")
                    .context("image receipt")?;
                assert!(hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
                assert_eq!(image.get_or_insert(digest.clone()), &digest);
                let mut log = String::new();
                GzDecoder::new(File::open(path("log.gz"))?)
                    .take(8 * 1024 * 1024 + 1)
                    .read_to_string(&mut log)?;
                assert!(log.len() <= 8 * 1024 * 1024);
                if matches!(run.as_str(), "original-wall-1" | "original-wall-3") {
                    assert_eq!(status.trim(), "2");
                    assert_eq!(
                        drain_timeout(&log),
                        Some((if n == 1 { 86 } else { 92 }, String::new()))
                    );
                    assert!(measurements(&log, Profile::Paired).is_err());
                    assert!(!rows.iter().any(|r| r["run"] == run));
                    continue;
                }
                assert_eq!(status.trim(), "0");
                if shift == "wall" {
                    measurements(&log, Profile::Paired)?;
                } else {
                    assert!(log
                        .lines()
                        .filter(|l| l.starts_with("[xtask:test] diagnostic icount"))
                        .eq([marker.as_str()]));
                    assert!(measurements(&log, Profile::Paired)
                        .unwrap_err()
                        .to_string()
                        .contains("instruction-clock"));
                }
                let serial = framed_serial(&log)?;
                super::super::super::check_fixed_pressure(serial, true)?;
                super::super::super::check_child_authority(serial, false)?;
                super::super::super::trace_schedule(serial)?;
                let (stats, key) = segment_costs(serial, Profile::Paired)?;
                observations.insert(key);
                let mut saved = rows.iter().filter(|row| row["run"] == run);
                for field in ["publication", "batch", "combined"] {
                    let mut actual = stats[field].clone();
                    actual["run"] = json!(run);
                    let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&actual)?)?;
                    assert_eq!(saved.next(), Some(&normalized), "{run} {field}");
                    checked += 1;
                }
                assert_eq!(saved.next(), None);
            }
            let distinct = match (variant, shift) {
                ("original", "wall") => 1,
                (_, "wall") => 3,
                ("short", "4") => 2,
                _ => 1,
            };
            assert_eq!(observations.len(), distinct, "{variant} {shift}");
        }
        assert!(images.insert(image.context("no image")?));
    }
    assert_eq!(checked, rows.len());
    Ok(())
}

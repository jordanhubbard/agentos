// SPDX-License-Identifier: BSD-2-Clause
//! Only for the single-vCPU diagnostic. No guest timing qualification.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

pub(super) fn read(path: &Path) -> Result<String> {
    let mut text = String::new();
    GzDecoder::new(fs::File::open(path)?)
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut text)?;
    ensure!(text.len() <= 8 * 1024 * 1024);
    Ok(text)
}

fn owner_counts(log: &str, csv: &str, policy: &str) -> Result<[[usize; 2]; 3]> {
    let (_, output) = log
        .split_once("=== Serial output ===\n")
        .context("serial")?;
    let (serial, verdict) = output
        .split_once("\n=====================\n")
        .context("footer")?;
    ensure!(
        verdict
            .lines()
            .filter(|s| s.starts_with("PASS [board=qemu_virt_aarch64]:"))
            .count()
            == 1
    );
    ensure!(!log.contains("FAIL [board=") && !serial.contains("peer-expired"));
    let markers = serial.lines().filter(|s| {
        s.starts_with("[child-spawn-parent] lab ")
            || s.starts_with("[rt] lab ")
            || s.starts_with("[rt] trace SC")
    });
    let mut expected = vec!["[child-spawn-parent] lab FPU transitions".to_string()];
    if !policy.is_empty() {
        expected.push(format!("[rt] lab {policy} FP disabled and verified"));
    }
    expected.push("[rt] trace SC bound parent serial collector 2000/50000 us extra refills priorities 150/225/235".into());
    ensure!(markers.eq(expected));
    let mut result = [[0usize; 2]; 3];
    for (index, w) in parse_windows(csv, 400, true)?.iter().enumerate() {
        // Two individual windows then two 64-call windows per generation.
        let phase = usize::from(index % 4 >= 2);
        let calls = if phase == 0 { 1 } else { 64 };
        let boundary = w.returned.context("missing return")?;
        for role in 1..=2 {
            ensure!(
                w.dispatch
                    .iter()
                    .filter(|&&(id, t)| id == role && t <= boundary)
                    .count()
                    >= calls,
                "missing role {role} dispatch in window {}",
                index + 1
            );
            result[phase][role - 1] += w.fpu[0][role] as usize;
            result[2][role - 1] += w.fpu[1][role] as usize;
        }
    }
    Ok(result)
}

#[test]
fn observed_owner_changes() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/trace-gpr/observed");
    for (name, policy, counts) in [
        ("original", "", [[274, 200], [13145, 12800], [261, 360]]),
        ("serial", "", [[256, 200], [13224, 12806], [289, 388]]),
        ("parent", "", [[288, 200], [13711, 12803], [120, 216]]),
        ("both", "", [[276, 200], [13841, 12800], [104, 202]]),
        ("scalar", "", [[272, 200], [13747, 12802], [112, 203]]),
        ("disabled", "serial", [[90, 0], [688, 0], [109, 0]]),
        ("pair", "pair", [[0, 0], [0, 0], [0, 0]]),
    ] {
        let csv = read(&dir.join(format!("{name}.csv.gz")))?;
        let log = read(&dir.join(format!("{name}.log.gz")))?;
        ensure!(fs::read_to_string(dir.join(format!("{name}.rc")))?.trim() == "0");
        assert_eq!(
            owner_counts(&log, &csv, policy).context(name)?,
            counts,
            "{name}"
        );
        assert!(owner_counts(&log, &csv, "wrong").is_err());
        assert!(
            owner_counts(&log, &csv.replacen("1,start,0,0", "2,start,0,0", 1), policy).is_err()
        );
    }
    Ok(())
}

#[test]
fn reject_unexpected_owner_event() {
    let csv = "1,start,0,0\n1,fpu,0,1\n1,returned,0,2\n1,fpu,4,3\n1,finish,0,4\n";
    assert!(windows_count(csv, 1).is_err());
    let w = parse_windows(csv, 1, true).unwrap();
    assert_eq!(w[0].fpu, [[1, 0, 0, 0, 0], [0, 0, 0, 0, 1]]);
    for bad in ["1,fpu,5,1", "1,fpu,1,3", "1,fpu,1,1,0", "1,switch,0,1"] {
        assert!(parse_windows(&csv.replace("1,fpu,0,1", bad), 1, true).is_err());
    }
}

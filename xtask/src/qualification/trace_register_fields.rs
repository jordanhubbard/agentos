// SPDX-License-Identifier: BSD-2-Clause
//! Compare complete PL011 register pilots without admitting lab images to M3.
use super::super::super as launcher;
use super::*;
use std::io::Read;

#[test]
fn register_pilots() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec25/trace-register-fields");
    let mut seen = BTreeSet::new();
    let mut images = BTreeSet::new();
    for (variant, label) in [
        ("r", "register"),
        ("s", "register"),
        ("slot", "slot"),
        ("both", "both"),
    ] {
        let marker = format!("[child-spawn-parent] lab {label} fields v1");
        let mut boots = BTreeSet::new();
        for n in 1..=3 {
            let id = format!("{variant}{n}");
            let read = |suffix| fs::read_to_string(dir.join(format!("{id}.{suffix}")));
            ensure!(read("rc")?.trim() == "0");
            let mut log = String::new();
            flate2::read::GzDecoder::new(File::open(dir.join(format!("{id}.log.gz")))?)
                .take(8 * 1024 * 1024 + 1)
                .read_to_string(&mut log)?;
            ensure!(log.len() <= 8 * 1024 * 1024);
            let image = trace_image::parse(&log)
                .context("missing image pair")?
                .marker();
            let hash = read("sha256")?;
            ensure!(image.split_whitespace().last() == hash.split_whitespace().next());
            boots.insert(image);
            let serial = verified_serial(&log)?;
            ensure!(serial
                .lines()
                .filter(|l| l.starts_with("[child-spawn-parent] lab ")
                    || l.starts_with("[rt] lab ")
                    || l.starts_with("[serial_pd] lab "))
                .eq([marker.as_str()]));
            launcher::check_fixed_pressure(serial, true)?;
            launcher::check_child_authority(serial, false)?;
            launcher::live_trace_schedule(serial)?;
            launcher::verify_status_receipt(serial)?;
            ensure!(measurements(&log, Profile::Paired).is_err());
            let (row, key) = segment_costs(serial, Profile::Paired)?;
            ensure!(summaries_match(&log, &row));
            let ipc = bounds::estimate(&row["publication"], &key[0].1)?.context("IPC phases")?;
            ensure!(seen.insert(key));
            let all = ["publication", "batch", "combined"]
                .iter()
                .all(|k| row[k]["within_cost_target"] == true);
            println!("{}", json!({"pilot":id,"all_costs":all,"direct_ipc":ipc}));
        }
        ensure!(boots.len() == 1 && images.insert(boots.pop_first().unwrap()));
    }
    Ok(())
}

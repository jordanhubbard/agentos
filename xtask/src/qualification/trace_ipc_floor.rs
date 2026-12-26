// SPDX-License-Identifier: BSD-2-Clause
//! An optimistic bound with the observed IPC intervals held fixed.
//! Never substitute these values for end-to-end qualification.
use super::super::super::{summarize_ticks, timing_rows, trace_schedule};
use super::*;

fn inspect(log: &str, packed: bool) -> Result<(Value, TimingKey)> {
    let serial = verified_serial(log)?;
    trace_schedule(serial)?;
    ensure!(
        serial
            .matches("[child-spawn-parent] lab direct IPC intervals")
            .count()
            == 1
    );
    ensure!(
        serial
            .matches("[child-spawn-parent] lab packed outcomes v1")
            .count()
            == usize::from(packed)
    );
    ensure!(measurements(log, Profile::Paired).is_err());
    ensure!(measurements(log, Profile::PackedReplay).is_err());
    let (costs, key) = segment_costs(serial, Profile::Paired)?;
    let real = &costs["publication"];
    let (control, trace) = timing_rows(serial, "direct-ipc-ticks ")?;
    let (plain, total) = &key[0];
    for (side, (ipc, elapsed)) in [(&control, plain), (&trace, total)].into_iter().enumerate() {
        ensure!(
            ipc.iter().zip(elapsed).all(|(i, t)| i <= t),
            "IPC exceeds total"
        );
        for rank in ["p99_phases", "peak_phases"] {
            let row = &real[rank][side];
            let index = row["generation"].as_u64().context("missing generation")? as usize - 1;
            ensure!(row["ipc"] == ipc[index], "IPC rank mismatch");
        }
    }
    let mut overhead: Vec<_> = total.iter().zip(&trace).map(|(t, i)| t - i).collect();
    overhead.sort_unstable();
    let floor = summarize_ticks(plain.clone(), trace, 1);
    // Cross-check the sparse series report against all 100 measured calls.
    let range = bounds::estimate(real, total)?.context("missing p99 rank")?;
    let actual = floor["traced_p99"].as_u64().context("missing IPC p99")?;
    ensure!(range.contains(actual), "IPC p99 outside inferred range");
    ensure!(floor["traced_p99"].as_u64() <= real["traced_p99"].as_u64());
    ensure!(floor["traced_median"].as_f64() <= real["traced_median"].as_f64());
    Ok((
        json!({"observed":real,"ipc_only":floor,"sparse_range":range,
        "validation_and_publication_median":(overhead[49]+overhead[50]) as f64/2.,
        "validation_and_publication_p99":overhead[98]}),
        key,
    ))
}

#[test]
fn direct_ipc_floor() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/trace-rerun/phases");
    let mut seen = BTreeSet::new();
    for i in 1..=3 {
        for mode in ["ordinary", "packed"] {
            let stem = dir.join(format!("{mode}{i}"));
            assert_eq!(fs::read_to_string(stem.with_extension("rc"))?.trim(), "0");
            let log = fs::read_to_string(stem.with_extension("log"))?;
            let packed = mode == "packed";
            let (report, key) = inspect(&log, packed)?;
            assert!(seen.insert(key));
            println!("{}", json!({"mode":mode,"boot":i,"report":report}));
            assert!(inspect(&log, !packed).is_err());
            assert!(inspect(
                &log.replacen("direct-ipc-ticks 1 ", "direct-ipc-ticks 2 ", 1),
                packed
            )
            .is_err());
            let first = log
                .lines()
                .find(|l| l.starts_with("direct-ipc-ticks 1 "))
                .context("first IPC")?;
            assert!(inspect(
                &log.replace(first, "direct-ipc-ticks 1 62499999 62499999"),
                packed
            )
            .is_err());
        }
    }
    Ok(())
}

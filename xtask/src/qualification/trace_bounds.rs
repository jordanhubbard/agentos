// SPDX-License-Identifier: BSD-2-Clause
//! Bound the direct IPC component using only validated phase observations.
//! The cost gate continues to compare unmodified end-to-end durations.
use super::*;

#[derive(Debug, serde::Serialize)]
pub(super) struct Bounds {
    lower_ticks: u64,
    upper_ticks: u64,
    plain_total_p99: u64,
    traced_total_p99: u64,
    ipc_only_vs_plain_total: &'static str,
}

#[cfg(test)]
impl Bounds {
    pub(super) fn contains(&self, ticks: u64) -> bool {
        (self.lower_ticks..=self.upper_ticks).contains(&ticks)
    }
}

// peer_phases has checked the sums and stable rank identities. For the
// remaining requests the IPC component is between zero and the total.
// The second largest value is monotone in each of its inputs.
pub(super) fn estimate(cost: &Value, traced: &[u32]) -> Result<Option<Bounds>> {
    if cost.get("p99_phases").is_none() {
        return Ok(None); // Legacy measurements remain readable.
    }
    ensure!(traced.len() == 100);
    let mut upper: Vec<u64> = traced.iter().copied().map(u64::from).collect();
    let mut lower = u64::MAX;
    let mut previous = None;
    for rank in ["peak_phases", "p99_phases"] {
        let phase = &cost[rank][1];
        let id = phase["generation"].as_u64().context("missing generation")?;
        ensure!((1..=100).contains(&id) && previous != Some(id));
        previous = Some(id);
        let ipc = phase["ipc"].as_u64().context("missing IPC ticks")?;
        let total = &mut upper[id as usize - 1];
        ensure!(ipc <= *total);
        *total = ipc;
        lower = lower.min(ipc);
    }
    let mut high = *upper.select_nth_unstable(98).1;
    if let Some(components) = cost.get("direct_components") {
        let exact = components[1]["ipc_p99"]
            .as_u64()
            .context("missing traced IPC p99")?;
        ensure!(
            (lower..=high).contains(&exact),
            "IPC p99 outside phase bounds"
        );
        lower = exact;
        high = exact;
    }
    let base = cost["baseline_p99"]
        .as_u64()
        .context("missing control p99")?;
    let observed = cost["traced_p99"].as_u64().context("missing traced p99")?;
    ensure!(lower <= high && high <= observed && (1..62_500_000).contains(&base));
    let verdict = if lower * 10 >= base * 11 {
        "at_or_above_limit"
    } else if high * 10 < base * 11 {
        "below_limit"
    } else {
        "indeterminate"
    };
    Ok(Some(Bounds {
        lower_ticks: lower,
        upper_ticks: high,
        plain_total_p99: base,
        traced_total_p99: observed,
        ipc_only_vs_plain_total: verdict,
    }))
}

pub(super) fn report(launches: &[Launch]) -> Vec<Value> {
    launches
        .iter()
        .map(|l| {
            json!({
                "boot": l.boot, "log_sha256": l.log_sha256, "direct": l.ipc,
            })
        })
        .collect()
}

pub(super) fn require_complete(launches: &[Launch]) -> Result<()> {
    ensure!(
        launches.len() == BOOTS && launches.iter().all(|l| l.ipc.is_some()),
        "missing paired direct p99 phases, see ipc.json"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::read::GzDecoder;
    use std::io::Read;

    #[test]
    fn sharp_bounds_and_strict_cutoff() -> Result<()> {
        let mut costs = json!({
            "baseline_p99": 100, "traced_p99": 150,
            "peak_phases": [null, {"generation":17,"ipc":110}],
            "p99_phases": [null, {"generation":4,"ipc":111}],
        });
        let mut traced = vec![109; 100];
        traced[3] = 150;
        traced[16] = 150;
        let at = estimate(&costs, &traced)?.unwrap();
        assert_eq!((at.lower_ticks, at.upper_ticks), (110, 110));
        assert_eq!(at.ipc_only_vs_plain_total, "at_or_above_limit");
        costs["peak_phases"][1]["ipc"] = json!(1);
        let below = estimate(&costs, &traced)?.unwrap();
        assert_eq!((below.lower_ticks, below.upper_ticks), (1, 109));
        assert_eq!(below.ipc_only_vs_plain_total, "below_limit");
        traced[99] = 110;
        let uncertain = estimate(&costs, &traced)?.unwrap();
        assert_eq!(uncertain.ipc_only_vs_plain_total, "indeterminate");
        assert_eq!(uncertain.upper_ticks, 110);
        costs["direct_components"] = json!([null, {"ipc_p99":109}]);
        let exact = estimate(&costs, &traced)?.unwrap();
        assert_eq!((exact.lower_ticks, exact.upper_ticks), (109, 109));
        assert_eq!(exact.ipc_only_vs_plain_total, "below_limit");
        costs["direct_components"][1]["ipc_p99"] = json!(111);
        assert!(estimate(&costs, &traced).is_err());
        costs.as_object_mut().unwrap().remove("direct_components");
        costs["p99_phases"][1]["generation"] = json!(17);
        assert!(estimate(&costs, &traced).is_err());
        costs["p99_phases"][1]["generation"] = json!(1);
        assert!(estimate(&costs, &traced).is_err());
        Ok(())
    }

    #[test]
    fn cutoff_replay_and_missing_phase() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24");
        let archive = root.join("trace-cutoff/bound/series");
        let temp = private_dir().tempdir()?;
        let dir = temp.path();
        let mut seen = BTreeSet::new();
        let mut launches = Vec::new();
        let mut misses = Vec::new();
        for boot in 1..=BOOTS {
            let raw = File::open(archive.join(format!("{boot}.log.gz")))?;
            let mut log = String::new();
            GzDecoder::new(raw)
                .take(8 * 1024 * 1024 + 1)
                .read_to_string(&mut log)?;
            let rc = format!("{boot}.rc");
            fs::copy(archive.join(&rc), dir.join(&rc))?;
            fs::write(dir.join(format!("{boot}.log")), log)?;
            let mut launch = Launch {
                boot,
                ..Default::default()
            };
            match read_capture(dir, boot, &mut seen, Profile::Paired, &mut launch) {
                Ok(row) => {
                    if row["publication"]["p99_latency_increase"].as_f64().unwrap() >= 0.10 {
                        misses.push(boot);
                    }
                }
                Err(error) => {
                    ensure!(
                        (27..=29).contains(&boot)
                            && error.to_string().contains("paired trace drain deadline")
                    );
                    ensure!(launch.ipc.is_none());
                }
            }
            launches.push(launch);
        }
        assert_eq!(misses, [3, 6, 8, 10, 21, 26]);
        let paired: Value =
            serde_json::from_slice(&fs::read(root.join("trace-long-pair/long-pairs.json"))?)?;
        assert_eq!(paired.as_array().unwrap().len(), BOOTS);
        for (row, launch) in paired.as_array().unwrap().iter().zip(&launches) {
            assert_eq!(row["boot"], launch.boot);
            assert_eq!(row["log_sha256"], json!(launch.log_sha256));
            assert_eq!(row["pairs"], json!(launch.long_pairs));
            assert_eq!(row["pairs"].is_null(), (27..=29).contains(&launch.boot));
        }
        assert_eq!(
            serde_json::to_vec_pretty(&report(&launches))?,
            fs::read(root.join("trace-bounds/ipc.json"))?
        );
        assert!(require_complete(&launches).is_err());

        // Isolate the phase gate using a single known-good log. This
        // fixture does not exercise or satisfy series uniqueness.
        let path = dir.join("1.log");
        let raw = fs::read_to_string(&path)?;
        let mut complete = Vec::new();
        for _ in 0..BOOTS {
            let mut l = Launch::default();
            read_capture(dir, 1, &mut BTreeSet::new(), Profile::Paired, &mut l)?;
            complete.push(l);
        }
        require_complete(&complete)?;
        let legacy = raw
            .split_inclusive('\n')
            .filter(|s| !s.starts_with("peer-p99-phases "))
            .collect::<String>();
        fs::write(&path, legacy)?;
        let mut old = Launch::default();
        let row = read_capture(dir, 1, &mut BTreeSet::new(), Profile::Paired, &mut old)?;
        assert_eq!(row["functional"], true);
        complete[0] = old;
        assert!(require_complete(&complete).is_err());
        let crossed = raw.replacen("peer-p99-phases 87 1 ", "peer-p99-phases 89 1 ", 1);
        assert_ne!(raw, crossed);
        assert!(measurements(&crossed, Profile::Paired).is_err());
        Ok(())
    }
}

//! Recompute the guest shell deltas independently of the console parser.
//! The relay clock is host time. Never subtract guest uptime from it.
use super::*;

pub(super) fn verify(e: &Value, counters: &Value) -> Result<Value> {
    ensure!(
        counters == &e["guest_job"]
            && counters["pid"]
                .as_u64()
                .is_some_and(|p| (2..=u32::MAX as u64).contains(&p))
            && counters["start_ticks"].as_u64().unwrap_or(0) > 0,
        "inconsistent guest shell identity or trace"
    );
    let width = if counters["schedstat"]
        .as_bool()
        .context("no scheduler flag")?
    {
        7
    } else {
        4
    };
    let samples = counters["samples"]
        .as_array()
        .context("missing guest samples")?;
    ensure!(
        samples.len() == 3
            && samples
                .iter()
                .all(|r| r.as_array().is_some_and(|a| a.len() == width)),
        "wrong guest sample dimensions"
    );
    for (pair, label) in samples.windows(2).zip(["digest", "callback"]) {
        let mut delta = Vec::with_capacity(width);
        for i in 0..width {
            let before = pair[0][i].as_u64().context("bad guest counter")?;
            let after = pair[1][i].as_u64().context("bad guest counter")?;
            delta.push(
                after
                    .checked_sub(before)
                    .context("guest counter regressed")?,
            );
        }
        ensure!(counters[label] == json!(delta), "wrong guest {label} delta");
    }
    let times: &[Value] = e["http_guest_uptime_s"]
        .as_array()
        .context("missing guest HTTP clock")?;
    ensure!(
        times.len() == 3
            && times.iter().all(|t| t.as_f64().is_some_and(|s| s >= 0.0))
            && times
                .windows(2)
                .all(|pair| pair[0].as_f64() <= pair[1].as_f64()),
        "invalid guest HTTP clock"
    );
    let intervals = e
        .get("relay_intervals_us")
        .unwrap_or(&e["relay"]["intervals_us"]);
    let gap = &intervals["download_tail"]["fin_to_syn"];
    ensure!(gap.is_null() || gap.is_u64(), "bad relay gap");
    Ok(
        json!({"digest":counters["digest"],"callback":counters["callback"],
        "schedstat":counters["schedstat"],"fin_to_syn_us":gap,"uptime_s":times}),
    )
}

#[test]
fn shell_samples_require_matching_order_and_deltas() -> Result<()> {
    let mut c = json!({"pid":10,"start_ticks":11,"schedstat":false,
        "samples":[[0,1,0,1],[1,1,2,1],[1,1,2,4]],"digest":[1,0,2,0],"callback":[0,0,0,3]});
    let receipt = |v: &Value| json!({"guest_job":v,"http_guest_uptime_s":[1.0,1.2,2.0]});
    let e = receipt(&c);
    assert!(verify(&e, &c)?["fin_to_syn_us"].is_null());
    c["pid"] = json!(123);
    assert!(verify(&e, &c).is_err());
    for (key, bad) in [
        ("schedstat", json!(true)),
        ("samples", json!([])),
        ("digest", json!([1, 0, 2, 1])),
        ("callback", Value::Null),
    ] {
        let mut altered = c.clone();
        altered[key] = bad;
        assert!(verify(&receipt(&altered), &altered).is_err());
    }
    c["samples"][1][1] = json!(0);
    assert!(verify(&receipt(&c), &c).is_err());
    Ok(())
}

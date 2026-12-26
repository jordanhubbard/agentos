// Host receipt time includes scheduling, polling, debug output and batch checks.
use super::*;

#[derive(Default)]
pub(super) struct Timing(Vec<Duration>);

impl Timing {
    pub(super) fn observe(&mut self, log: &str, time: Duration) -> Result<()> {
        let mut n = 0;
        for line in log
            .split_inclusive('\n')
            .filter(|l| l.starts_with("audit-cost ") && l.ends_with('\n'))
        {
            let expected = match n {
                24 => "audit-cost end",
                0..=23 if matches!(n % 4, 0 | 3) => "audit-cost off",
                0..=23 => "audit-cost on!",
                _ => bail!("excess batch"),
            };
            ensure!(line.trim_end() == expected, "unexpected batch order");
            n += 1;
        }
        ensure!(
            (self.0.len()..=self.0.len() + 1).contains(&n),
            "lost or coalesced timing boundary"
        );
        if n > self.0.len() {
            self.0.push(time);
        }
        Ok(())
    }

    pub(super) fn report(&self) -> Result<Value> {
        ensure!(self.0.len() == 25, "incomplete cost run");
        let mut pairs = Vec::new();
        let mut delta = Vec::new();
        for i in 0..12 {
            let t = &self.0[2 * i..];
            let mut ns = [
                (t[1] - t[0]).as_nanos() as i64,
                (t[2] - t[1]).as_nanos() as i64,
            ];
            if i % 2 != 0 {
                ns.reverse();
            }
            pairs.push(ns);
            delta.push(ns[1] - ns[0]);
        }
        delta.sort_unstable();
        Ok(
            json!({"audit_cost":{"calls_per_batch":20000,"host_ns_off_on":pairs,
            "median_difference_ns_per_call":(delta[5]+delta[6]) as f64 / 40000.0}}),
        )
    }
}

#[test]
fn order_and_signed_cost() {
    let mut timing = Timing::default();
    assert!(timing
        .observe("audit-cost off\naudit-cost on!\n", Duration::ZERO)
        .is_err());
    assert!(timing.observe("audit-cost on!\n", Duration::ZERO).is_err());
    assert!(timing.report().is_err());
    let mut log = String::new();
    let mut time = Duration::ZERO;
    for label in ["off", "on!", "on!", "off"]
        .into_iter()
        .cycle()
        .take(24)
        .chain(["end"])
    {
        log.push_str(&format!("audit-cost {label}\r\n"));
        timing.observe(&log, time).unwrap();
        time += Duration::from_micros(if label == "off" { 60 } else { 20 });
    }
    assert_eq!(
        timing.report().unwrap()["audit_cost"]["median_difference_ns_per_call"],
        -2.0
    );
}

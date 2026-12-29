// SPDX-License-Identifier: BSD-2-Clause
//! Evidence from the optional early-wake Arm pressure image.
use anyhow::{ensure, Context, Result};
pub(super) const FINAL: &str = "[child-spawn-parent] paired trace publication 100 final signals";
pub(super) const LAB: &str = "[child-spawn-parent] lab early notification v1";
pub(super) fn counts(serial: &str) -> Result<(usize, usize)> {
    ensure!(
        serial
            .lines()
            .filter(|l| {
                l.starts_with("[child-spawn-parent] lab ")
                    || super::receipt_fragment(l, "lab", "early", "notification")
            })
            .eq([LAB]),
        "wrong early-wake marker"
    );
    let fields = ["peer-ticks", "batch-ticks", "early-wake", "peer-drain"];
    let ordered = serial.lines().filter_map(|line| {
        let field = line.split_once(' ')?.0;
        fields.contains(&field).then_some(field)
    });
    ensure!(ordered.eq(fields.into_iter().cycle().take(400)));
    let (_, batch) = super::timing_rows(serial, "batch-ticks ")?;
    let mut drains = serial.lines().filter_map(|l| l.strip_prefix("peer-drain "));
    let wakes = serial
        .lines()
        .filter(|l| l.trim_start().starts_with("early-wake"));
    let (mut signals, mut consumed) = (0, 0);
    for (i, line) in wakes.enumerate() {
        let [generation, next, age, resumed, observed]: [u32; 5] = line
            .strip_prefix("early-wake ")
            .context("malformed early wake")?
            .split(' ')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| anyhow::anyhow!("bad wake width"))?;
        ensure!(line == format!("early-wake {generation} {next} {age} {resumed} {observed}"));
        let (id, end) = drains
            .next()
            .and_then(|r| r.split_once(' '))
            .context("missing drain")?;
        ensure!(generation as usize == i + 1 && id.parse::<u32>()? == generation);
        let end = end.parse::<u32>()?;
        let start = end.checked_sub(batch[i]).context("short drain")?;
        ensure!(end < 62_500_000 && (start..=end).contains(&age));
        if next == 0 {
            // An unrelated wake can already have consumed the record.
            ensure!(resumed == 0 && (age < 6_250_000 || observed != 0));
        } else {
            ensure!(matches!(next, 1 | 17 | 33 | 49) && age >= 6_250_000);
            ensure!((age..=end).contains(&resumed));
            signals += 1;
        }
        if observed != 0 {
            ensure!((age.max(resumed)..=end).contains(&observed));
            consumed += usize::from(next != 0);
        }
    }
    Ok((signals, consumed))
}

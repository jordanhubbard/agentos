// Linux EL0 workload records. The console transports five big-endian
// hex words so the qualification guest needs no binary decoding tools.
use super::*;

pub(super) fn enabled() -> bool {
    std::env::var("AOS_FP_WORKLOAD").as_deref() == Ok("clock") || supervised()
}

pub(super) fn supervised() -> bool {
    std::env::var("AOS_RECOVERY_TIMER").as_deref() == Ok("250us-clock") || paced()
}

pub(super) fn paced() -> bool {
    std::env::var("AOS_RECOVERY_TIMER").as_deref() == Ok("250us-paced") || pages()
}

pub(super) fn live() -> bool {
    std::env::var("AOS_LIVE_MIGRATION").as_deref() == Ok("pages")
}

pub(super) fn pages() -> bool {
    std::env::var("AOS_RECOVERY_TIMER").as_deref() == Ok("250us-pages") || background() || live()
}

pub(super) fn background() -> bool {
    std::env::var("AOS_RECOVERY_TIMER").as_deref() == Ok("250us-background") || workers()
}

pub(super) fn workers() -> bool {
    std::env::var("AOS_RECOVERY_TIMER").as_deref() == Ok("250us-workers")
}

pub(super) fn parse(text: &str) -> Result<Value> {
    let mut lines = text.lines().filter_map(|l| l.trim().strip_prefix("clock-"));
    let raw = lines.next().context("missing clock record")?;
    ensure!(
        lines.next().is_none() && raw.len() == 80 && raw.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid clock record"
    );
    let mut words = [0u64; 5];
    for (i, word) in words.iter_mut().enumerate() {
        *word = u64::from_str_radix(&raw[i * 16..i * 16 + 16], 16)?;
    }
    let [first, last, count, gap, backwards] = words;
    Ok(
        json!({"first_ns":first,"last_ns":last,"samples":count,"max_gap_ns":gap,"backwards":backwards}),
    )
}

pub(super) fn baseline(initial: &Value) -> Result<()> {
    ensure!(initial["samples"] == 256, "unexpected clock baseline");
    validate_stats(initial)
}

fn number(v: &Value, k: &str) -> Result<u64> {
    v[k].as_u64()
        .with_context(|| format!("missing clock statistic {k}"))
}

fn validate_stats(v: &Value) -> Result<()> {
    let first = number(v, "first_ns")?;
    let last = number(v, "last_ns")?;
    let gap = number(v, "max_gap_ns")?;
    let count = number(v, "samples")?;
    ensure!(
        number(v, "backwards")? == 0
            && last > first
            && count >= 256
            && gap <= last - first
            && gap.saturating_mul(count - 1) >= last - first,
        "inconsistent or regressing monotonic clock"
    );
    Ok(())
}

pub(super) fn validate(initial: &Value, current: &Value) -> Result<()> {
    baseline(initial)?;
    validate_stats(current)?;
    let start = number(initial, "last_ns")?;
    let last = number(current, "last_ns")?;
    let count = number(current, "samples")?;
    let gap = number(current, "max_gap_ns")?;
    let old_gap = number(initial, "max_gap_ns")?;
    ensure!(
        current["first_ns"] == initial["first_ns"]
            && count > 512
            && last > start
            && gap >= old_gap
            && (gap == old_gap || gap <= last - start)
            && gap.saturating_mul(count - 256) >= last - start,
        "no clock progress or reset counters"
    );
    Ok(())
}

#[test]
fn monotonic_snapshot_pair() -> Result<()> {
    let input = format!(
        "clock-{:016x}{:016x}{:016x}{:016x}{:016x}\r\n",
        10, 265, 256, 1, 0
    );
    let start = parse(&input)?;
    let end = json!({"first_ns":10,"last_ns":810,"samples":700,"max_gap_ns":10,"backwards":0});
    validate(&start, &end)?;
    for text in [
        input.repeat(2),
        input.replace('0', "g"),
        input[..75].to_owned(),
    ] {
        assert!(parse(&text).is_err());
    }
    for (field, value) in [
        ("first_ns", 11),
        ("backwards", 1),
        ("samples", 512),
        ("max_gap_ns", 1),
        ("max_gap_ns", 801),
        ("last_ns", 265),
    ] {
        let mut bad = end.clone();
        bad[field] = json!(value);
        assert!(validate(&start, &bad).is_err());
    }
    Ok(())
}

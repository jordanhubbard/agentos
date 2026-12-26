//! Descriptive only. Preserve the original 100-pair gate and expose how
//! each arm fares when it runs first vs second on the same boot.
use super::TimingKey;
use serde_json::{json, Value};

fn ranks(mut samples: Vec<(u64, usize)>) -> Value {
    samples.sort_unstable(); // break tick ties by generation
    let point = |i: usize| {
        let (ticks, generation) = samples[i];
        json!({"ticks": ticks, "generation": generation})
    };
    json!({"middle":[point(24),point(25)], "max":point(49),
           "total_ticks":samples.iter().map(|s| s.0).sum::<u64>()})
}

// Called after long_pairs checks both arms have exactly 100 samples.
pub(super) fn report(key: &TimingKey) -> Value {
    let [(p, t), (bp, bt)] = key;
    let mut data = json!({});
    for (start, order) in ["traced_first", "plain_first"].into_iter().enumerate() {
        for scope in ["direct", "batch", "combined"] {
            let mut plain = Vec::new();
            let mut traced = Vec::new();
            let mut slower = 0;
            let mut faster = 0;
            for i in (start..100).step_by(2) {
                let ticks = |direct: u32, batch: u32| match scope {
                    "direct" => u64::from(direct),
                    "batch" => u64::from(batch),
                    _ => u64::from(direct) + u64::from(batch),
                };
                let a = ticks(p[i], bp[i]);
                let b = ticks(t[i], bt[i]);
                plain.push((a, i + 1));
                traced.push((b, i + 1));
                slower += i32::from(b > a);
                faster += i32::from(b < a);
            }
            data[order][scope] = json!({"plain":ranks(plain), "traced":ranks(traced),
                "traced_slower":slower, "traced_faster":faster, "equal":50-slower-faster});
        }
    }
    data
}

#[test]
fn order_preserves_pairing_and_widens_before_combining() {
    let mut key = [(vec![1; 100], vec![2; 100]), (vec![2; 100], vec![1; 100])];
    key[0].0[99] = u32::MAX;
    key[1].0[99] = u32::MAX;
    let data = report(&key);
    let odd = &data["traced_first"];
    assert_eq!(odd["direct"]["traced_slower"], 50);
    assert_eq!(odd["batch"]["traced_faster"], 50);
    assert_eq!(odd["combined"]["equal"], 50);
    assert_eq!(
        odd["combined"]["plain"]["middle"],
        json!([
        {"ticks":3,"generation":49},{"ticks":3,"generation":51}])
    );
    let even = &data["plain_first"]["combined"];
    assert_eq!(even["traced_faster"], 1);
    assert_eq!(
        even["plain"]["max"],
        json!({"ticks":8589934590u64,"generation":100})
    );
    assert_eq!(even["plain"]["total_ticks"], 8589934737u64);
}

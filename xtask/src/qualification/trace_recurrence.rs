// SPDX-License-Identifier: BSD-2-Clause
//! Descriptive recurrence of within-boot p99 tails. Never pool boots,
//! break ties by index or omit the identities of failed launches.
use super::{Launch, TimingKey};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Serialize)]
pub(super) struct Tail {
    threshold: u64,
    generations: Vec<usize>,
}

pub(super) type Tails = BTreeMap<&'static str, Tail>;

// Input has passed the fixed 100-generation paired protocol checks.
fn tail(ticks: Vec<u64>) -> Tail {
    let mut ranked = ticks.clone();
    let threshold = *ranked.select_nth_unstable(98).1;
    let generations = ticks
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (v >= threshold).then_some(i + 1))
        .collect();
    Tail {
        threshold,
        generations,
    }
}

pub(super) fn collect(key: &TimingKey) -> Tails {
    let [(plain, traced), (control, batch)] = key;
    let mut data = Tails::new();
    for (a, b, names) in [
        (
            plain,
            control,
            ["plain_direct", "plain_batch", "plain_combined"],
        ),
        (
            traced,
            batch,
            ["traced_direct", "traced_batch", "traced_combined"],
        ),
    ] {
        let direct = a.iter().copied().map(u64::from);
        let group = b.iter().copied().map(u64::from);
        data.insert(names[0], tail(direct.clone().collect()));
        data.insert(names[1], tail(group.clone().collect()));
        data.insert(
            names[2],
            tail(direct.zip(group).map(|(x, y)| x + y).collect()),
        );
    }
    data
}

pub(super) fn report(launches: &[Launch]) -> Value {
    let mut counts = BTreeMap::new();
    let mut boots = Vec::new();
    for l in launches {
        if let Some(tails) = &l.tails {
            for (&name, rank) in tails {
                let row = counts.entry(name).or_insert_with(|| vec![0usize; 100]);
                for &generation in &rank.generations {
                    row[generation - 1] += 1;
                }
            }
        }
        boots.push(json!({"boot":l.boot,"log_sha256":l.log_sha256,"tails":l.tails}));
    }
    json!({"boots":boots,"sampled":launches.iter().filter(|l|l.tails.is_some()).count(),
           "counts_by_generation":counts})
}

#[test]
fn preserve_ties_missing_boot_and_generation_pairing() {
    let mut a = vec![1; 100];
    let mut b = a.clone();
    a[0] = u32::MAX;
    a[1] = 9;
    a[2] = 9;
    b[0] = u32::MAX;
    b[3] = 10;
    let key = [(a, b), (vec![2; 100], vec![u32::MAX; 100])];
    let mut second = key.clone();
    second[0].0[1] = 1;
    let data = report(&[
        Launch {
            boot: 1,
            tails: Some(collect(&key)),
            ..Default::default()
        },
        Launch {
            boot: 2,
            ..Default::default()
        },
        Launch {
            boot: 3,
            tails: Some(collect(&second)),
            ..Default::default()
        },
    ]);
    assert_eq!(data["sampled"], 2);
    assert!(data["boots"][1]["tails"].is_null());
    let first = &data["boots"][0]["tails"];
    assert_eq!(first["plain_direct"]["generations"], json!([1, 2, 3]));
    assert_eq!(
        first["traced_combined"],
        json!({"threshold":4294967305u64,"generations":[1,4]})
    );
    let counts = &data["counts_by_generation"];
    assert_eq!(counts["plain_direct"][1], 1);
    assert_eq!(counts["plain_direct"][2], 2);
    assert_eq!(counts["traced_batch"][99], 2);
    assert_eq!(counts["plain_combined"][3], 0);
}

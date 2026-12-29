// SPDX-License-Identifier: BSD-2-Clause
//! Account for overlapping paired cost misses without dropping failed launches.
use super::{ensure, json, Launch, Result, TimingKey, Value, BOOTS};

const SCOPES: [&str; 3] = ["publication", "batch", "combined"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Miss {
    rate: bool,
    latency: bool,
}

pub(super) fn classify(key: &TimingKey, row: &Value) -> Result<[Miss; 3]> {
    // Sum by generation before ranking. Use doubled medians to keep half ticks.
    let [(plain, traced), (control, batch)] = key;
    ensure!([plain, traced, control, batch]
        .iter()
        .all(|v| v.len() == 100));
    let ranks = |direct: &[u32], group: &[u32]| {
        let mut pairs: Vec<_> = direct
            .iter()
            .zip(group)
            .map(|(&a, &b)| [u64::from(a), u64::from(b), u64::from(a) + u64::from(b)])
            .collect();
        [0, 1, 2].map(|i| {
            pairs.sort_unstable_by_key(|p| p[i]);
            (pairs[49][i] + pairs[50][i], pairs[98][i])
        })
    };
    let base = ranks(plain, control);
    let actual = ranks(traced, batch);
    let misses = [0, 1, 2].map(|i| Miss {
        rate: 19 * actual[i].0 >= 20 * base[i].0,
        latency: 10 * actual[i].1 >= 11 * base[i].1,
    });
    for (scope, m) in SCOPES.iter().zip(misses) {
        ensure!(
            row[*scope]["within_cost_target"] == !(m.rate || m.latency),
            "{scope} costs disagree with paired ranks"
        );
    }
    Ok(misses)
}

pub(super) fn report(launches: &[Launch]) -> Value {
    let mut incomplete = Vec::new();
    let mut within = Vec::new();
    let mut scopes = json!({});
    for (i, scope) in SCOPES.iter().enumerate() {
        let mut rate = Vec::new();
        let mut latency = Vec::new();
        let mut both = Vec::new();
        for l in launches {
            let Some(misses) = l.costs else { continue };
            if misses[i].rate {
                rate.push(l.boot);
            }
            if misses[i].latency {
                latency.push(l.boot);
            }
            if !misses[i].rate && !misses[i].latency {
                both.push(l.boot);
            }
        }
        scopes[*scope] = json!({"rate_misses":rate,"p99_misses":latency,"within_both":both});
    }
    for l in launches {
        match l.costs {
            None => incomplete.push(l.boot),
            Some(m) if m.iter().all(|x| !x.rate && !x.latency) => within.push(l.boot),
            _ => (),
        }
    }
    // Cost evidence alone cannot certify authority, scheduling or launch identity.
    json!({"required":BOOTS,"missing_costs":incomplete,"within_all_costs":within,"scopes":scopes})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_limits_and_generation_alignment() -> Result<()> {
        let mut key = [
            (vec![95; 100], vec![100; 100]),
            (vec![105; 100], vec![100; 100]),
        ];
        key[0].1[0] = 120;
        key[1].1[1] = 120;
        let mut row = json!({"publication":{"within_cost_target":false},
            "batch":{"within_cost_target":true},"combined":{"within_cost_target":false}});
        let m = classify(&key, &row)?;
        assert!(m[0].rate && !m[0].latency);
        assert!(m[2].latency && !m[2].rate);
        key[1].1.swap(0, 1);
        assert!(classify(&key, &row).is_err());
        row["combined"]["within_cost_target"] = true.into();
        assert!(!classify(&key, &row)?[2].latency);
        key[0].0[50..].fill(96);
        row["publication"]["within_cost_target"] = true.into();
        assert!(!classify(&key, &row)?[0].rate);
        Ok(())
    }

    #[test]
    fn preserve_unmeasured_and_overlapping_misses() {
        let ok = Miss {
            rate: false,
            latency: false,
        };
        let fail = Miss {
            rate: true,
            latency: true,
        };
        let boots = [
            Launch {
                boot: 1,
                costs: Some([ok; 3]),
                ..Default::default()
            },
            Launch {
                boot: 2,
                ..Default::default()
            },
            Launch {
                boot: 3,
                costs: Some([fail, ok, fail]),
                ..Default::default()
            },
        ];
        let r = report(&boots);
        assert_eq!(r["missing_costs"], json!([2]));
        assert_eq!(r["within_all_costs"], json!([1]));
        assert_eq!(r["scopes"]["combined"]["rate_misses"], json!([3]));
        assert_eq!(r["scopes"]["combined"]["p99_misses"], json!([3]));
        assert_eq!(r["scopes"]["batch"]["within_both"], json!([1, 3]));
    }
}

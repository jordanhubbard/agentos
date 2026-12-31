// SPDX-License-Identifier: BSD-2-Clause
//! Exact coordinator transcript after the disposable Linux link barrier.
use std::fs;

fn main() {
    let raw = fs::read_to_string("6.log").unwrap();
    let mut lines = raw.lines().skip_while(|s| *s != "CM5_LINKS_READY");
    assert_eq!(lines.next(), Some("CM5_LINKS_READY"));
    let mut next = || lines.next().expect("truncated recovery receipt");
    let mut job = "";
    for replay in [false, true] {
        let port = if replay { 5308 } else { 5306 };
        assert_eq!(next(), format!(r#"{{"port":{port}}}"#));
        let mut expected: Vec<_> = (0..6).map(|i| format!("joined {i} after map 0")).collect();
        if !replay {
            expected.extend(["reject binary".into(), "reject identity".into()]);
        }
        let mut actual: Vec<_> = (0..expected.len()).map(|_| next()).collect();
        actual.sort();
        assert_eq!(actual, expected);
        let id = next()
            .strip_prefix(r#"{"checkpoint_job":""#)
            .unwrap()
            .strip_suffix(r#""}"#)
            .unwrap();
        assert!(id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        if replay {
            assert_eq!(id, job);
        } else {
            job = id;
        }
        let sums = [4086378, 4076451, 4068403, 4058480, 4045088, 4031247];
        for (step, sum) in (1..=6).zip(sums) {
            let restored = if replay {
                [24, 24, 24, 24, 3, 0][step - 1]
            } else {
                0
            };
            let pending = 24 - restored;
            assert_eq!(
                next(),
                format!(r#"{{"resume":{step},"restored":{restored},"pending":{pending}}}"#)
            );
            if !replay && step == 5 {
                assert_eq!(next(), "CM5_RESUME coordinator killed");
                assert_eq!(next(), "checkpoint rejected !strcmp(expected, id)");
                assert_eq!(next(), "CM5_RESUME wrong job denied");
                break;
            }
            let prefix = format!(r#"{{"map":{step},"tiles":24,"retries":0,"completed":["#);
            let counts = next()
                .strip_prefix(&prefix)
                .unwrap()
                .strip_suffix("]}")
                .unwrap();
            let credits: Vec<_> = counts
                .split(',')
                .map(|s| s.parse::<u8>().unwrap())
                .collect();
            assert_eq!(credits.len(), 6);
            assert_eq!(credits.iter().map(|&c| u32::from(c)).sum::<u32>(), pending);
            if pending == 24 {
                assert!(!credits.contains(&0));
            }
            assert_eq!(
                next(),
                format!(r#"{{"step":{step},"points":32771,"sum":{sum},"verified":true}}"#)
            );
        }
    }
    assert_eq!(next(), r#"{"backend":"software","maps":6,"status":0}"#);
    assert_eq!(next(), "CM5_EXIT 0");
    assert_eq!(lines.next(), None);
    for i in 0..6 {
        let log = fs::read_to_string(format!("{i}.log")).unwrap();
        let events: Vec<_> = log
            .lines()
            .filter(|s| s.starts_with("CM5_RESUME") || s.starts_with("CM5_EXIT"))
            .collect();
        assert_eq!(events, ["CM5_RESUME disconnected", "CM5_EXIT 0"]);
    }
    println!("PASS: pinned restart, 99 restored, 45 fresh credits, six verified steps");
}

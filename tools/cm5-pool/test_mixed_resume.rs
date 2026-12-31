// SPDX-License-Identifier: BSD-2-Clause
//! Exact coordinator transcript after the disposable Linux link barrier.
use std::fs;

fn cold_boots(crash: bool) -> String {
    if crash {
        assert_eq!(
            fs::read_to_string("cut.json").unwrap().trim(),
            r#"{"slot":6,"signal":9,"after_save":"5/3"}"#
        );
        for (phase, dirty) in [("before", true), ("after", false)] {
            let info = fs::read_to_string(format!("{phase}.ext4")).unwrap();
            let flags = info
                .lines()
                .find(|s| s.starts_with("Filesystem features:"))
                .unwrap();
            assert_eq!(
                flags.split_whitespace().any(|s| s == "needs_recovery"),
                dirty
            );
        }
    }
    let mut boots = std::collections::HashSet::new();
    let mut transcript = String::new();
    let mut volume = String::new();
    let mut originals = std::collections::HashSet::new();
    for dir in [".", "cold"] {
        let kernel = fs::read_to_string(format!("{dir}/6.kernel")).unwrap();
        let mounts: Vec<_> = kernel
            .lines()
            .filter_map(|s| {
                s.split_once("EXT4-fs (vda): mounted filesystem ")?
                    .1
                    .split_whitespace()
                    .next()
            })
            .collect();
        assert_eq!(mounts.len(), 1);
        assert_eq!(mounts[0].len(), 36);
        let killed = crash && dir == ".";
        if killed {
            for phase in ["before", "after"] {
                let info = fs::read_to_string(format!("{phase}.ext4")).unwrap();
                let uuid = info
                    .lines()
                    .find_map(|s| s.strip_prefix("Filesystem UUID:"))
                    .unwrap();
                assert_eq!(uuid.trim(), mounts[0]);
            }
            assert!(!kernel.contains("unmounting filesystem"));
        }
        assert_eq!(
            kernel.contains(&format!(
                "EXT4-fs (vda): unmounting filesystem {}.",
                mounts[0]
            )),
            !killed
        );
        let records = fs::read_to_string(format!("{dir}/records.sha256")).unwrap();
        let hashes: std::collections::HashSet<_> = records.lines().map(str::to_owned).collect();
        assert_eq!(hashes.len(), records.lines().count());
        assert!(hashes.iter().any(|line| line.ends_with("  members.job.v1")));
        if dir == "." {
            volume = mounts[0].to_owned();
            assert_eq!(hashes.len(), 100);
            originals = hashes;
        } else {
            assert_eq!(mounts[0], volume);
            assert_eq!(hashes.len(), 145);
            assert!(originals.is_subset(&hashes));
        }
        for i in 0..=6 {
            let raw = fs::read_to_string(format!("{dir}/{i}.log")).unwrap();
            let arch = if [0, 2, 4].contains(&i) {
                "aarch64"
            } else {
                "x86_64"
            };
            assert!(raw.lines().any(|s| s == format!("CM5_ARCH {arch}")));
            let ids: Vec<_> = raw
                .lines()
                .filter_map(|s| s.strip_prefix(&format!("CM5_BOOT {i} ")))
                .collect();
            assert_eq!(ids.len(), 1);
            assert_eq!(ids[0].len(), 36);
            assert!(boots.insert(ids[0].to_owned()));
            let mut lines = raw.lines().skip_while(|s| *s != "CM5_LINKS_READY");
            assert_eq!(lines.next(), Some("CM5_LINKS_READY"));
            if i < 6 {
                let events: Vec<_> = lines
                    .filter(|s| {
                        s.starts_with("CM5_RESUME")
                            || s.starts_with("CM5_EXIT")
                            || s.starts_with("CM5_ATTEMPT")
                    })
                    .collect();
                let mut expected = vec![];
                if i == 0 {
                    expected.extend(["CM5_ATTEMPT wrong-binary", "CM5_ATTEMPT wrong-slot"]);
                }
                if dir == "." {
                    expected.push("CM5_RESUME disconnected");
                }
                expected.push("CM5_EXIT 0");
                assert_eq!(events, expected);
                if i % 2 == 0 {
                    assert!(raw.lines().last().unwrap().ends_with("reboot: Power down"));
                    assert!(
                        !raw.contains("Kernel panic")
                            && !raw.contains("Oops:")
                            && !raw.contains("BUG: soft lockup")
                    );
                }
            } else {
                let mut rows: Vec<_> = lines.collect();
                if !killed {
                    assert_eq!(rows.pop(), Some("CM5_EXIT 0"));
                    let end = if dir == "." {
                        "CM5_COLD cut unmounted"
                    } else {
                        "CM5_COLD recovered unmounted"
                    };
                    assert_eq!(rows.pop(), Some(end));
                }
                if dir == "." {
                    transcript.push_str("CM5_LINKS_READY\n");
                }
                transcript.push_str(&rows.join("\n"));
                transcript.push('\n');
            }
        }
    }
    transcript.push_str("CM5_EXIT 0\n");
    transcript
}

fn main() {
    let mode = std::env::args().nth(1);
    let crash = mode.as_deref() == Some("crash");
    let cold = crash || mode.as_deref() == Some("cold");
    let raw = if cold {
        cold_boots(crash)
    } else {
        fs::read_to_string("6.log").unwrap()
    };
    let mut lines = raw.lines().skip_while(|s| *s != "CM5_LINKS_READY");
    assert_eq!(lines.next(), Some("CM5_LINKS_READY"));
    let mut next = || lines.next().expect("truncated recovery receipt");
    let mut job = "";
    for replay in [false, true] {
        let port = if replay && !cold { 5308 } else { 5306 };
        assert_eq!(next(), format!(r#"{{"port":{port}}}"#));
        let mut expected: Vec<_> = (0..6).map(|i| format!("joined {i} after map 0")).collect();
        if !replay || cold {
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
                assert_eq!(
                    next(),
                    if crash {
                        "CM5_CRASH saved 5/3"
                    } else {
                        "CM5_RESUME coordinator killed"
                    }
                );
                if cold {
                    assert_eq!(next(), "checkpoint rejected !strcmp(formats[i], roster_name) || absent(dir, formats[i])");
                    assert_eq!(next(), "CM5_COLD default scope denied");
                }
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
    if cold {
        println!("PASS: 14 distinct boots, pinned job, 99 restored, 45 fresh credits");
        return;
    }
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

// SPDX-License-Identifier: BSD-2-Clause
//! Three real deployments. Bind restored offsets to the surviving files
//! and require exactly the complementary Vulkan dispatches on recovery.
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
};
fn read(dir: &str, name: &str) -> String {
    fs::read_to_string(format!("{dir}/{name}")).unwrap()
}
fn records(dir: &str) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for row in read(dir, "records.sha256").lines() {
        let (hash, name) = row.split_once("  ").unwrap();
        assert!(hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()));
        assert!(files.insert(name.to_owned(), hash.to_owned()).is_none());
    }
    files
}
fn check_crash(volume: &str, kernel: &str) {
    assert_eq!(
        read(".", "cut.json"),
        "{\"slot\":6,\"signal\":9,\"after_save\":\"2/3\"}\n"
    );
    assert!(!kernel.contains("EXT4-fs (vda): unmounting filesystem"));
    for (name, dirty) in [("before.ext4", true), ("after.ext4", false)] {
        let info = read(".", name);
        let feature = |prefix| {
            let mut lines = info.lines().filter_map(|s| s.strip_prefix(prefix));
            let value = lines.next().unwrap().trim();
            assert_eq!(lines.next(), None);
            value
        };
        assert_eq!(feature("Filesystem UUID:"), volume);
        let features = feature("Filesystem features:");
        assert!(features.split_whitespace().any(|s| s == "has_journal"));
        assert_eq!(
            features.split_whitespace().any(|s| s == "needs_recovery"),
            dirty
        );
        if !dirty {
            assert_eq!(feature("Filesystem state:"), "clean");
        }
    }
}
// Separate host implementation of the fixed-point field. Use signed
// division (truncating toward zero), not a shift on negative values.
fn reference(index: usize) -> u32 {
    let col = (index % 512) as i64;
    let row = (index / 512) as i64;
    let (mut x, mut y) = (0i64, 0i64);
    for n in 0..128 {
        if x * x + y * y > 8192 * 8192 {
            return n;
        }
        (x, y) = (
            24 * col - 8192 + (x * x - y * y) / 4096,
            24 * row - 4608 + (x * y) / 2048,
        );
    }
    128
}

// Check all output bytes from the offline disk, independent of the live
// program's verification, accounting and terminal success message.
fn pixels(dir: &str) {
    for map in 1..=2 {
        let mut capped = 0;
        for off in (0..196608).step_by(8192) {
            let tile = fs::read(format!("{dir}/map-{map}-offset-{off}.tile")).unwrap();
            assert_eq!(tile.len(), 32 + 8192 * 4);
            for (i, bytes) in tile[32..].chunks_exact(4).enumerate() {
                let value = u32::from_le_bytes(bytes.try_into().unwrap());
                let index = off + i;
                let expected = reference(index);
                assert!(
                    value == expected,
                    "map {map} pixel {index} got {value} expected {expected}"
                );
                capped += usize::from(value == 128);
            }
        }
        assert_eq!(capped, 44979);
        println!("PASS: offline map {map} verified 196608 pixels, {capped} capped");
    }
}
fn main() {
    let (crash, retry) = match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => (false, false),
        [s] if s == "crash" => (true, false),
        [s] if s == "retry" => (true, true),
        [s, dir] if s == "pixels" => return pixels(dir),
        [s, offset] if s == "challenge" => {
            let index = offset.parse::<usize>().unwrap();
            assert!(index < 196608 && index % 8192 == 0);
            let expected = format!("map 2 pixel {index} got 255 expected {}", reference(index));
            let challenge = read(".", "challenge");
            assert!(challenge
                .lines()
                .filter(|s| s.starts_with("map "))
                .eq([expected.as_str()]));
            assert!(challenge
                .lines()
                .filter(|s| s.starts_with("PASS: offline"))
                .eq(["PASS: offline map 1 verified 196608 pixels, 44979 capped"]));
            return;
        }
        _ => panic!("expected optional crash or retry"),
    };
    let original = records(".");
    let mut damaged = records("bad");
    let recovered = records("cold");
    let offsets: Vec<_> = (0..24).map(|i| i * 8192).collect();
    let saved: Vec<_> = offsets
        .iter()
        .copied()
        .filter(|o| original.contains_key(&format!("map-2-offset-{o}.tile")))
        .collect();
    assert_eq!(saved.len(), 3);
    assert_eq!(original.len(), 28);
    assert!(original.contains_key("members.job.v1"));
    assert_eq!(recovered.len(), 49);
    for off in &offsets {
        assert!(original.contains_key(&format!("map-1-offset-{off}.tile")));
        assert!(recovered.contains_key(&format!("map-2-offset-{off}.tile")));
    }
    for (name, hash) in &original {
        assert_eq!(&recovered[name], hash);
    }
    let victim = format!("map-2-offset-{}.tile", saved[0]);
    assert_ne!(
        damaged
            .insert(victim.clone(), original[&victim].clone())
            .unwrap(),
        original[&victim]
    );
    assert_eq!(damaged, original);
    let mut ids = BTreeSet::new();
    let mut job = String::new();
    let mut volume = String::new();
    for dir in [".", "bad", "cold"] {
        let first = dir == ".";
        let kernel = read(dir, "6.kernel");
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
        if first {
            volume = mounts[0].to_owned();
        }
        assert_eq!(volume, mounts[0]);
        if first && crash {
            check_crash(&volume, &kernel);
        } else {
            assert!(kernel.contains(&format!("EXT4-fs (vda): unmounting filesystem {volume}.")));
        }
        let bad = dir == "bad";
        let mut work = BTreeSet::new();
        let mut credits = [0; 6];
        let retrying = retry && dir == "cold";
        // First assignments to slots 0, 1 and 2 follow the pending queue.
        let lost = *offsets
            .iter()
            .filter(|o| !saved.contains(o))
            .nth(2)
            .unwrap();
        let mut replacement = None;
        for i in 0..=6 {
            let log = read(dir, &format!("{i}.log"));
            let id = log
                .lines()
                .find_map(|s| s.strip_prefix(&format!("CM5_BOOT {i} ")))
                .unwrap();
            let arch = if [0, 2, 4].contains(&i) {
                "aarch64"
            } else {
                "x86_64"
            };
            assert!(log.lines().any(|s| s == format!("CM5_ARCH {arch}")));
            assert_eq!(id.len(), 36);
            assert!(ids.insert(id.to_owned()));
            if i < 6 {
                if i % 2 == 0 {
                    assert!(log.lines().last().unwrap().ends_with("reboot: Power down"));
                    for marker in ["Oops:", "Kernel panic", "BUG: soft lockup"] {
                        assert!(!log.contains(marker));
                    }
                }
                let mut probes = 0;
                let required = if i == 0 { 3 } else { 1 };
                let mut events = vec![];
                let victim = retrying && i == 2;
                let original = format!("CM5_DISPATCH 2 {lost} 8192 0");
                let partial = format!("cut slot 2 map 2 offset {lost} after 16384 of 32768 bytes");
                let mut retried = false;
                for s in log.lines() {
                    if s.starts_with("CM5_SHADER_READY") {
                        assert_eq!(s, "CM5_SHADER_READY 65535");
                        probes += 1;
                        events.push(s);
                    }
                    if s.starts_with("cut slot") {
                        assert!(victim);
                        events.push(s);
                    }
                    if s.starts_with("CM5_DISPATCH") {
                        if victim {
                            events.push(s);
                            continue;
                        }
                        let (tile, attempt) = s
                            .strip_prefix("CM5_DISPATCH 2 ")
                            .unwrap()
                            .split_once(" 8192 ")
                            .unwrap();
                        let offset = tile.parse::<usize>().unwrap();
                        assert!(!retried, "retry must be the last queued dispatch");
                        if retrying && offset == lost {
                            assert_eq!(attempt, "1");
                            assert!(replacement.replace(i).is_none());
                            retried = true;
                        } else {
                            assert_eq!(attempt, "0");
                        }
                        assert!(
                            probes == required && offsets.contains(&offset) && work.insert(offset)
                        );
                        credits[i] += 1;
                    }
                    if ["CM5_ATTEMPT", "CM5_EXIT", "CM5_FIELD", "CM5_RESUME"]
                        .iter()
                        .any(|p| s.starts_with(p))
                    {
                        events.push(s);
                    }
                }
                let mut expected = vec![];
                if i == 0 {
                    expected.extend([
                        "CM5_ATTEMPT wrong-program",
                        "CM5_SHADER_READY 65535",
                        "CM5_ATTEMPT wrong-binary",
                        "CM5_SHADER_READY 65535",
                        "CM5_ATTEMPT wrong-slot",
                    ]);
                }
                expected.push("CM5_SHADER_READY 65535");
                if first {
                    expected.push("CM5_RESUME disconnected");
                }
                if bad {
                    assert_eq!(
                        log.lines()
                            .filter(|s| s.starts_with("worker "))
                            .collect::<Vec<_>>(),
                        [format!("worker {i} lost request stream after map 0")]
                    );
                    expected.push("CM5_FIELD damaged disconnect");
                }
                if victim {
                    expected.extend([
                        original.as_str(),
                        partial.as_str(),
                        "CM5_FIELD killed partial supervisor 2",
                    ]);
                }
                expected.push("CM5_EXIT 0");
                assert_eq!(events, expected);
                assert_eq!(probes, required);
            }
        }
        let raw = read(dir, "6.log");
        let mut rows = raw.lines().skip_while(|s| *s != "CM5_LINKS_READY");
        let mut next = || rows.next().unwrap();
        assert_eq!(next(), "CM5_LINKS_READY");
        if !first {
            assert_eq!(
                next(),
                "checkpoint rejected !strcmp(formats[i], roster_name) || absent(dir, formats[i])"
            );
            assert_eq!(next(), "CM5_COLD default scope denied");
            assert_eq!(next(), "checkpoint rejected !strcmp(expected, id)");
            assert_eq!(next(), "CM5_RESUME wrong job denied");
        }
        assert_eq!(next(), r#"{"port":5306}"#);
        let mut joins: Vec<_> = (0..9).map(|_| next()).collect();
        joins.sort();
        let mut expected: Vec<_> = (0..6).map(|i| format!("joined {i} after map 0")).collect();
        expected.extend([
            "reject binary".into(),
            "reject identity".into(),
            "reject profile".into(),
        ]);
        assert_eq!(joins, expected);
        let id = next()
            .strip_prefix(r#"{"checkpoint_job":""#)
            .unwrap()
            .strip_suffix(r#""}"#)
            .unwrap();
        assert!(id.len() == 64 && id.bytes().all(|b| b.is_ascii_hexdigit()));
        if first {
            job = id.to_owned();
        } else {
            assert_eq!(id, job);
        }
        if first {
            assert_eq!(next(), r#"{"resume":1,"restored":0,"pending":24}"#);
        } else {
            for off in offsets.iter().rev() {
                assert_eq!(next(), format!("CM5_RESTORED 1 {off}"));
            }
            assert_eq!(next(), r#"{"resume":1,"restored":24,"pending":0}"#);
        }
        let counts: Vec<u32> = next()
            .strip_prefix(r#"{"map":1,"tiles":24,"retries":0,"completed":["#)
            .unwrap()
            .strip_suffix("]}")
            .unwrap()
            .split(',')
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(counts.len(), 6);
        assert!(counts.iter().all(|&c| c <= 24 && (c > 0) == first));
        assert_eq!(counts.iter().sum::<u32>(), if first { 24 } else { 0 });
        assert_eq!(
            next(),
            r#"{"field":"mandelbrot","stage":"cpu","pixels":196608,"capped":44979,"errors":0,"verified":true}"#
        );
        if first {
            assert!(saved.iter().all(|off| work.contains(off)));
            assert_eq!(next(), r#"{"resume":2,"restored":0,"pending":24}"#);
            if crash {
                assert_eq!(next(), "CM5_CRASH saved 2/3");
                assert_eq!(rows.next(), None);
                continue;
            }
            assert_eq!(next(), "CM5_RESUME coordinator killed");
            assert_eq!(next(), "CM5_COLD cut unmounted");
        } else {
            for off in saved[usize::from(bad)..].iter().rev() {
                assert_eq!(next(), format!("CM5_RESTORED 2 {off}"));
            }
            if bad {
                assert!(work.is_empty());
                assert_eq!(next(), format!("checkpoint rejected digest {victim}"));
                assert_eq!(next(), "CM5_UNTOUCHED 196608");
                assert_eq!(next(), "CM5_FIELD damaged rejected");
            } else {
                assert_eq!(
                    work,
                    offsets
                        .iter()
                        .copied()
                        .filter(|n| !saved.contains(n))
                        .collect()
                );
                assert_eq!(next(), r#"{"resume":2,"restored":3,"pending":21}"#);
                if retrying {
                    let slot = replacement.unwrap();
                    assert_ne!(slot, 2);
                    assert_eq!(credits[2], 0);
                    let done = next()
                        .strip_prefix("discarded 16404 partial bytes at ")
                        .unwrap()
                        .strip_suffix(" completed tiles")
                        .unwrap()
                        .parse::<usize>()
                        .unwrap();
                    assert!((3..24).contains(&done));
                    assert_eq!(next(), format!("lost 2 map 2 offset {lost}"));
                    assert_eq!(next(), format!("CM5_FIELD retry {slot} 2 {lost} 1"));
                }
                let retries = usize::from(retrying);
                let list = credits.map(|c| c.to_string()).join(",");
                assert_eq!(
                    next(),
                    format!(r#"{{"map":2,"tiles":24,"retries":{retries},"completed":[{list}]}}"#)
                );
                assert_eq!(
                    next(),
                    r#"{"field":"mandelbrot","stage":"compute","pixels":196608,"capped":44979,"errors":0,"verified":true}"#
                );
                assert_eq!(next(), r#"{"backend":"software","maps":2,"status":0}"#);
                assert_eq!(next(), "CM5_COLD recovered unmounted");
            }
        }
        assert_eq!(next(), "CM5_EXIT 0");
        assert_eq!(rows.next(), None);
    }
    println!(
        "PASS: 21 boots, refused {victim}, untouched output, 27 restored and 21 fresh Vulkan tiles"
    );
}

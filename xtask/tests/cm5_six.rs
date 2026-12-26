// SPDX-License-Identifier: BSD-2-Clause
//! Cross-check trusted lab receipts. These logs are not attestation.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{collections::BTreeSet, fs, path::Path};

fn receipt(dir: &Path, name: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
}

fn one<'a>(log: &'a str, prefix: &str) -> Result<&'a str> {
    let mut lines = log.lines().filter(|s| s.starts_with(prefix));
    let line = lines.next().with_context(|| format!("missing {prefix}"))?;
    ensure!(lines.next().is_none(), "duplicate {prefix}");
    Ok(line)
}

fn check_map(row: &Value, map: usize, cut: Option<usize>) -> Result<()> {
    let counts = row["completed"].as_array().context("credits")?;
    ensure!(counts.len() == 6);
    let mut total = 0;
    for (slot, credit) in counts.iter().enumerate() {
        let n = credit.as_u64().context("credit count")?;
        ensure!(n <= 24 && (n == 0) == (slot == 2 && cut.is_some_and(|m| map >= m)));
        total += n;
    }
    ensure!(total == 24);
    ensure!(
        *row == json!({"map":map,"tiles":24,"retries":usize::from(cut == Some(map)), "completed":counts})
    );
    Ok(())
}

fn check_case(dir: &Path, field: bool, failed: bool, boots: &mut BTreeSet<String>) -> Result<()> {
    let case = dir
        .file_name()
        .and_then(|s| s.to_str())
        .context("case name")?;
    let app = if field { "mandelbrot" } else { "stencil" };
    ensure!(
        receipt(dir, "result.json")?
            == json!({"scenario":format!("arm-{app}-{case}"),"boots":7,"workers":6,"passed":true})
    );
    let cut = failed.then_some(if field { 2 } else { 5 });
    let consoles = read_consoles(dir, failed, 0, boots)?;
    let root = &consoles[6];
    ensure!(root.contains("reboot: Power down"));
    let rejections = root.lines().filter(|line| line.starts_with("reject "));
    let attempts = consoles
        .iter()
        .flat_map(|s| s.lines())
        .filter(|line| line.starts_with("CM5_ATTEMPT "));
    ensure!(rejections.eq(field
        .then_some("reject profile")
        .into_iter()
        .chain(["reject identity"])));
    ensure!(attempts.eq(field
        .then_some("CM5_ATTEMPT wrong-program")
        .into_iter()
        .chain(["CM5_ATTEMPT wrong-slot"])));
    one(&consoles[0], "CM5_ATTEMPT wrong-slot")?;
    if field {
        one(&consoles[0], "CM5_ATTEMPT wrong-program")?;
    }
    ensure!(root.lines().filter(|s| s.starts_with("joined ")).count() == 6);
    for slot in 0..6 {
        ensure!(one(root, &format!("joined {slot} "))? == format!("joined {slot} after map 0"));
    }
    let rows = root
        .lines()
        .filter(|s| s.starts_with('{'))
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    let maps = if field { 2 } else { 6 };
    ensure!(rows.len() == 2 * maps + 2 && rows[0] == json!({"port":5306}));
    let sums = [4086378, 4076451, 4068403, 4058480, 4045088, 4031247];
    for map in 1..=maps {
        check_map(&rows[2 * map - 1], map, cut)?;
        let expected = if field {
            json!({"field":"mandelbrot","stage":(["cpu","compute"][map-1]),"pixels":196608,"capped":44979,"errors":0,"verified":true})
        } else {
            json!({"step":map,"points":32771,"sum":sums[map-1],"verified":true})
        };
        ensure!(rows[2 * map] == expected);
    }
    ensure!(rows[2 * maps + 1] == json!({"backend":"software","maps":maps,"status":0}));
    let retries: Vec<_> = consoles
        .iter()
        .flat_map(|s| s.lines())
        .filter(|s| s.starts_with("CM5_RETRY "))
        .collect();
    if let Some(map) = cut {
        let (offset, words, bytes) = if field {
            (16384, 8192, 16404)
        } else {
            (2732, 1366, 2752)
        };
        ensure!(
            one(&consoles[2], "cut slot ")?
                == format!(
                    "cut slot 2 map {map} offset {offset} after {} of {} bytes",
                    words * 2,
                    words * 4
                )
        );
        ensure!(one(root, "CM5_PENDING ")? == format!("CM5_PENDING 2 {map} {offset} {bytes} 23"));
        ensure!(one(root, "lost ")? == format!("lost 2 map {map} offset {offset}"));
        ensure!(
            one(root, "discarded ")?
                == format!("discarded {bytes} partial bytes at 23 completed tiles")
        );
        let retry = format!("CM5_RETRY 0 {map} {offset} {words}");
        ensure!(retries == [retry.as_str()] && one(&consoles[0], "CM5_RETRY ")? == retry);
    } else {
        ensure!(
            retries.is_empty()
                && !root.contains("CM5_PENDING ")
                && !root.contains("lost ")
                && !root.contains("discarded ")
        );
    }
    Ok(())
}

#[test]
fn reject_invalid_credits() {
    let mut row = json!({"map":5,"tiles":24,"retries":1,"completed":[4,5,0,5,5,5]});
    assert!(check_map(&row, 5, Some(5)).is_ok());
    for counts in [[5, 5, 0, 5, 5, 5], [4, 5, 1, 4, 5, 5], [4, 0, 5, 5, 5, 5]] {
        row["completed"] = json!(counts);
        assert!(check_map(&row, 5, Some(5)).is_err());
    }
}

#[test]
#[ignore = "requires six-VMM captures"]
fn replay_six() -> Result<()> {
    let root = std::env::var("CM5_SIX_CAPTURE")?;
    let mut boots = BTreeSet::new();
    for case in ["six", "six-cut", "six-vulkan", "six-vulkan-cut"] {
        check_case(
            &Path::new(&root).join(case),
            case.contains("vulkan"),
            case.ends_with("-cut"),
            &mut boots,
        )
        .context(case)?;
    }
    ensure!(boots.len() == 28);
    ensure!(check_case(&Path::new(&root).join("six"), false, false, &mut boots).is_err());
    Ok(())
}

#[test]
#[ignore = "requires six-VMM captures"]
fn reject_changed_receipts() -> Result<()> {
    let source = Path::new(&std::env::var("CM5_SIX_CAPTURE")?).join("six-cut");
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path().join("six-cut");
    fs::create_dir(&dir)?;
    for item in fs::read_dir(source)? {
        let path = item?.path();
        if matches!(
            path.extension().and_then(|v| v.to_str()),
            Some("log" | "json")
        ) {
            fs::copy(&path, dir.join(path.file_name().context("filename")?))?;
        }
    }
    let check = || check_case(&dir, false, true, &mut BTreeSet::new());
    check()?;
    for (name, from, to) in [
        ("cut.json", "137", "0"),
        ("6.log", "lost 2 map 5", "lost 0 map 5"),
        ("6.log", "4031247", "4031246"),
        ("6.log", "joined 1 after map 0", "joined 2 after map 0"),
        (
            "sel4-2.log",
            "guest_vmm|INFO: starting guest at",
            "guest_vmm|INFO: Stopped guest",
        ),
        ("0.log", "CM5_RETRY 0 5 2732", "CM5_RETRY 0 5 2733"),
        ("console-1.json", "434d35", "434d36"),
    ] {
        let path = dir.join(name);
        let original = fs::read_to_string(&path)?;
        let altered = original.replacen(from, to, 1);
        ensure!(altered != original);
        fs::write(&path, altered)?;
        ensure!(check().is_err(), "accepted changed {name} {from}");
        fs::write(&path, original)?;
    }
    check()
}

fn read_consoles(
    dir: &Path,
    failed: bool,
    exit: u8,
    boots: &mut BTreeSet<String>,
) -> Result<Vec<String>> {
    let mut consoles = Vec::new();
    for slot in 0..=6 {
        let guest = fs::read_to_string(dir.join(format!("{slot}.log")))?;
        let boot = one(&guest, "CM5_BOOT ")?;
        let id = boot
            .strip_prefix(&format!("CM5_BOOT {slot} "))
            .context("slot")?;
        ensure!(
            id.len() == 36
                && id.bytes().enumerate().all(|(i, byte)| match i {
                    8 | 13 | 18 | 23 => byte == b'-',
                    _ => byte.is_ascii_hexdigit(),
                })
                && boots.insert(id.to_owned()),
            "duplicate or malformed boot"
        );
        ensure!(one(&guest, "CM5_ARCH ")? == "CM5_ARCH aarch64");
        ensure!(one(&guest, "CM5_LINKS_READY")? == "CM5_LINKS_READY");
        ensure!(!["Kernel panic", "Oops:", "BUG: soft lockup"]
            .iter()
            .any(|s| guest.contains(s)));
        let victim = failed && slot == 2;
        if victim {
            ensure!(!guest.contains("CM5_EXIT") && guest.contains("CM5_WAIT_BOARD_LOSS"));
            ensure!(receipt(dir, "cut.json")? == json!({"slot":2,"signal":"SIGKILL","status":137}));
        } else {
            ensure!(one(&guest, "CM5_EXIT")? == format!("CM5_EXIT {exit}"));
        }
        if slot < 6 {
            let response = receipt(dir, &format!("console-{slot}.json"))?;
            ensure!(response["mr"] == json!([0, guest.len(), 0, 0]));
            let hex: String = guest.bytes().map(|b| format!("{b:02x}")).collect();
            ensure!(response["data_hex"] == hex);
            ensure!(one(&guest, "CM5_LINK ")? == format!("CM5_LINK eth0 10.90.{}.2", slot + 1));
            let board = fs::read_to_string(dir.join(format!("sel4-{slot}.log")))?;
            one(&board, "guest_vmm|INFO: starting guest at")?;
            ensure!(board.contains("emulated virtio-net: attached to net_virt"));
            ensure!(
                board.contains("HOST_TX: QEMU bus.16 completion observed")
                    && board.contains("frame(s) from net_virt")
            );
            ensure!(board.contains("guest_vmm|INFO: Stopped guest") != victim);
        }
        consoles.push(guest);
    }
    Ok(consoles)
}

fn denied(logs: &[String]) -> Result<()> {
    ensure!(logs.len() == 7);
    let server = &logs[6];
    let mut admission = server
        .lines()
        .skip_while(|s| *s != "CM5_LINKS_READY")
        .skip(1);
    ensure!(admission.next() == Some(r#"{"port":5306}"#));
    let mut joined = BTreeSet::new();
    let mut refused = 0;
    for line in admission.by_ref().take(7) {
        if line.starts_with("joined ") {
            ensure!(joined.insert(line));
        } else if line.starts_with("reject ") {
            ensure!(line == "reject identity");
            refused += 1;
        } else {
            anyhow::bail!("unexpected admission event {line}");
        }
    }
    ensure!(refused == 2 && joined.len() == 5);
    ensure!(admission.next() == Some("initial admission denied live=5 rejected=2 map=0"));
    ensure!(admission.next() == Some("pool stopped at !initial && live >= POOL_NODES - 1"));
    ensure!(admission.next() == Some("CM5_EXIT 2"));
    ensure!(admission
        .next()
        .is_some_and(|line| line.starts_with('[') && line.ends_with("] reboot: Power down")));
    ensure!(admission.next().is_none());
    let welcome =
        "pool stopped at transfer(s, &welcome, 4, false, until) && welcome == identity.version";
    for (slot, log) in logs[..6].iter().enumerate() {
        let mut events = log.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
        if slot == 0 || slot == 2 {
            ensure!(events.next() == Some(welcome));
        }
        if slot == 0 {
            ensure!(events.next() == Some("CM5_ATTEMPT wrong-slot"));
        }
        if slot != 2 {
            ensure!(joined.contains(format!("joined {slot} after map 0").as_str()));
            ensure!(
                events.next().context("missing worker termination")?
                    == format!("worker {slot} lost request stream after map 0")
            );
        }
        ensure!(events.next() == Some("CM5_EXIT 2") && events.next().is_none());
    }
    Ok(())
}

#[test]
#[ignore = "requires six-deny captures"]
fn replay_denial() -> Result<()> {
    let dir = std::env::var("CM5_DENIED_CAPTURE")?;
    let logs = read_consoles(Path::new(&dir), false, 2, &mut BTreeSet::new())?;
    denied(&logs)?;
    for (i, from, to) in [
        (6, "joined 3", "joined 2"),
        (6, "reject identity", "reject timeout"),
        (6, "initial admission", "missing admission"),
        (3, "after map 0", "after map 1"),
        (6, "CM5_EXIT", "{\"map\":1}\nCM5_EXIT"),
        (2, "pool stopped", "CM5_DISPATCH 1"),
    ] {
        let mut changed = logs.clone();
        changed[i] = changed[i].replacen(from, to, 1);
        ensure!(denied(&changed).is_err(), "accepted {to}");
    }
    Ok(())
}

#[test]
#[ignore = "requires six-deny and six captures"]
fn replay_denial_pair() -> Result<()> {
    let path = std::env::var("CM5_SIX_CAPTURE")?;
    let root = Path::new(&path);
    let negative = root.join("six-deny");
    let mut boots = BTreeSet::new();
    ensure!(
        receipt(&negative, "result.json")?
            == json!({"scenario":"six-deny","boots":7,"admitted":5,"maps":0,"passed":true})
    );
    denied(&read_consoles(&negative, false, 2, &mut boots)?)?;
    check_case(&root.join("six"), false, false, &mut boots)?;
    ensure!(boots.len() == 14);
    Ok(())
}

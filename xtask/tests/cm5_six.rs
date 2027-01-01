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
    if case == "six-sync" {
        policy_sync(&consoles, false)?;
    }
    if case == "six-refresh" {
        refresh(&consoles, false)?;
    }
    if case == "six-current" {
        check_lists(&consoles, false)?;
    }
    check_job(&consoles, field, cut, case == "six-vulkan-late")
}

fn check_job(consoles: &[String], field: bool, cut: Option<usize>, late: bool) -> Result<()> {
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
        check_map(&rows[2 * map - 1], map, cut.or(late.then_some(2)))?;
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
        if late {
            ensure!(field);
            check_expiry(consoles)?;
        } else {
            ensure!(consoles.iter().all(|s| !s.contains("CM5_RETIRE ")));
        }
    }
    Ok(())
}

// The dispatch checker validates all tile ranges and compares per-slot
// credits. Here bind the expiry and its retry to their respective boots.
fn check_expiry(logs: &[String]) -> Result<()> {
    let mut retry = None;
    for (slot, log) in logs.iter().enumerate() {
        ensure!(!log.contains("CM5_WAIT_BOARD_LOSS") && !log.contains("cut slot "));
        ensure!(slot == 6 || !log.contains("CM5_RETIRE"));
        let mut events = log.lines().filter(|s| {
            s.starts_with("reaped expired")
                || s.starts_with("discarded late")
                || s.starts_with("CM5_EXIT")
                || s.starts_with("CM5_DISPATCH")
        });
        ensure!(events.next_back() == Some("CM5_EXIT 0"));
        if slot == 2 {
            ensure!(events.next() == Some("CM5_DISPATCH 2 16384 8192 0"));
            let ms = events
                .next()
                .and_then(|s| s.strip_prefix("reaped expired tile after "))
                .and_then(|s| s.strip_suffix(" ms"))
                .context("missing tile expiry")?;
            let elapsed = ms.parse::<u64>()?;
            ensure!(elapsed >= 15_000 && ms == elapsed.to_string());
            ensure!(events.next() == Some("discarded late tile") && events.next().is_none());
        } else {
            for row in events {
                ensure!(row.starts_with("CM5_DISPATCH "));
                if row == "CM5_DISPATCH 2 16384 8192 1" {
                    ensure!(slot < 6 && retry.replace(slot).is_none());
                }
            }
        }
    }
    let peer = retry.context("missing retry dispatch")?;
    let root = &logs[6];
    let mut records = root
        .lines()
        .filter(|line| line.starts_with("CM5_RETIRE") || line.starts_with('{'));
    let expired = "CM5_RETIRE expired 2 2 16384 8192 0";
    let credited = format!("CM5_RETIRE credited {peer} 2 16384 8192 1");
    // The CPU field must be published before the expiry. Both retirements
    // must precede compute publication.
    for _ in 0..3 {
        ensure!(records.next().is_some_and(|s| s.starts_with('{')));
    }
    ensure!(records.next() == Some(expired) && records.next() == Some(credited.as_str()));
    ensure!(records.all(|s| s.starts_with('{')));
    Ok(())
}

#[test]
#[ignore = "requires six-VMM Vulkan expiry and control captures"]
fn replay_late_pair() -> Result<()> {
    let path = std::env::var("CM5_SIX_CAPTURE")?;
    let root = Path::new(&path);
    let mut boots = BTreeSet::new();
    let late = root.join("six-vulkan-late");
    check_case(&late, true, false, &mut boots)?;
    check_case(&root.join("six-control"), true, false, &mut boots)?;
    ensure!(boots.len() == 14);
    let logs = read_consoles(&late, false, 0, &mut BTreeSet::new())?;
    let expiry = one(&logs[2], "reaped expired")?;
    let peer = logs
        .iter()
        .position(|s| s.contains("CM5_DISPATCH 2 16384 8192 1"))
        .context("missing worker")?;
    for (slot, from, to) in [
        (2, expiry, "reaped expired tile after 14999 ms"),
        (2, expiry, "reaped expired tile after 015000 ms"),
        (2, "discarded late tile", "accepted late tile"),
        (2, "CM5_DISPATCH 2 16384", "CM5_DISPATCH 2 16385"),
        (
            peer,
            "CM5_DISPATCH 2 16384 8192 1",
            "CM5_DISPATCH 2 16384 8192 0",
        ),
        (6, "CM5_RETIRE expired", "CM5_RETIRE credited"),
        (
            6,
            one(&logs[6], "CM5_RETIRE credited")?,
            "CM5_RETIRE credited 2 2 16384 8192 1",
        ),
        (6, "\"retries\":1", "\"retries\":0"),
        (6, "\"pixels\":196608", "\"pixels\":196607"),
    ] {
        let mut altered = logs.clone();
        altered[slot] = logs[slot].replacen(from, to, 1);
        ensure!(
            altered != logs && check_job(&altered, true, None, true).is_err(),
            "accepted {from}"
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

fn check_worker_schedule(board: &str, split: bool) -> Result<()> {
    let mut rows = board.lines().filter(|s| s.contains("[rt] CM5 "));
    if split {
        ensure!(rows.next() == Some("[rt] CM5 monitor 15000/100000"));
        ensure!(rows.next() == Some("[rt] CM5 guest 35000/100000"));
    }
    ensure!(rows.next().is_none());
    Ok(())
}

#[test]
fn reject_mixed_worker_schedules() -> Result<()> {
    let pair = "[rt] CM5 monitor 15000/100000\n[rt] CM5 guest 35000/100000\n";
    check_worker_schedule(pair, true)?;
    check_worker_schedule("", false)?;
    ensure!(check_worker_schedule(pair, false).is_err());
    for bad in [
        String::new(),
        pair.repeat(2),
        pair.replace("35000", "25000"),
        pair.replace("15000/", "25000/"),
        pair.lines().last().unwrap().to_owned(),
    ] {
        ensure!(check_worker_schedule(&bad, true).is_err());
    }
    Ok(())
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
            let split = match std::env::var("CM5_WORKER_SPLIT").as_deref() {
                Ok("1") => true,
                Ok("0") | Err(std::env::VarError::NotPresent) => false,
                _ => anyhow::bail!("invalid worker schedule"),
            };
            check_worker_schedule(&board, split).with_context(|| format!("schedule {slot}"))?;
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

fn check_lists(logs: &[String], revoked: bool) -> Result<()> {
    for (slot, log) in logs.iter().enumerate() {
        let expected = if revoked && slot == 2 {
            "CM5_CRL_ACCEPTED 16"
        } else {
            "CM5_CRL_ACCEPTED 17"
        };
        let mut events = log.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
        ensure!(events.next() == Some(expected), "slot {slot} list");
        let mut lists = log.lines().filter(|s| s.starts_with("CM5_CRL_ACCEPTED"));
        ensure!(lists.next() == Some(expected));
        if slot == 0 {
            ensure!(events.any(|s| s == "CM5_ATTEMPT wrong-slot"));
            ensure!(events.next() == Some(expected));
            ensure!(lists.next() == Some(expected));
        }
        ensure!(lists.next().is_none());
    }
    Ok(())
}

fn denied(logs: &[String], revoked: bool) -> Result<()> {
    ensure!(logs.len() == 7);
    if revoked {
        check_lists(logs, true)?;
    }
    let application = |line: &&str| !revoked || !line.starts_with("CM5_CRL_ACCEPTED ");
    let server = &logs[6];
    let mut admission = server
        .lines()
        .filter(application)
        .skip_while(|s| *s != "CM5_LINKS_READY")
        .skip(1);
    ensure!(admission.next() == Some(r#"{"port":5306}"#));
    let mut joined = BTreeSet::new();
    let mut refused = 0;
    let mut withdrawals = 0;
    for line in admission.by_ref().take(7) {
        if line.starts_with("joined ") {
            ensure!(joined.insert(line));
        } else if line.starts_with("reject ") {
            match line {
                "reject identity" => (),
                "reject revocation" => withdrawals += 1,
                _ => anyhow::bail!("unexpected rejection {line}"),
            }
            refused += 1;
        } else {
            anyhow::bail!("unexpected admission event {line}");
        }
    }
    ensure!(refused == 2 && withdrawals == usize::from(revoked) && joined.len() == 5);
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
        let mut events = log
            .lines()
            .filter(application)
            .skip_while(|s| *s != "CM5_LINKS_READY")
            .skip(1);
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
    let revoked = Path::new(&dir).ends_with("six-revoked");
    denied(&logs, revoked)?;
    if revoked {
        for (slot, from, to) in [
            (6, "reject revocation", "reject identity"),
            (6, "CM5_CRL_ACCEPTED 17", "CM5_CRL_ACCEPTED 16"),
            (2, "CM5_CRL_ACCEPTED 16", "CM5_CRL_ACCEPTED 17"),
        ] {
            let mut changed = logs.clone();
            changed[slot] = changed[slot].replacen(from, to, 1);
            ensure!(denied(&changed, true).is_err(), "accepted {to}");
        }
    }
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
        ensure!(denied(&changed, revoked).is_err(), "accepted {to}");
    }
    Ok(())
}

#[test]
#[ignore = "requires six-deny and six captures"]
fn replay_denial_pair() -> Result<()> {
    let path = std::env::var("CM5_SIX_CAPTURE")?;
    let root = Path::new(&path);
    let case = std::env::var("CM5_DENIAL_CASE")?;
    ensure!(matches!(case.as_str(), "six-deny" | "six-revoked"));
    let revoked = case == "six-revoked";
    let negative = root.join(&case);
    let mut boots = BTreeSet::new();
    ensure!(
        receipt(&negative, "result.json")?
            == json!({"scenario":case,"boots":7,"admitted":5,"maps":0,"passed":true})
    );
    denied(&read_consoles(&negative, false, 2, &mut boots)?, revoked)?;
    let control = root.join(if revoked { "six-current" } else { "six" });
    check_case(&control, false, false, &mut boots)?;
    ensure!(boots.len() == 14);
    Ok(())
}

fn cpu_field<'a>(records: &mut impl Iterator<Item = &'a str>) -> Result<()> {
    ensure!(records.next() == Some(r#"{"port":5306}"#));
    let admission: Vec<_> = records.by_ref().take(8).collect();
    ensure!(admission
        .iter()
        .copied()
        .filter(|s| s.starts_with("reject "))
        .eq(["reject profile", "reject identity"]));
    for slot in 0..6 {
        ensure!(admission.contains(&format!("joined {slot} after map 0").as_str()));
    }
    check_map(
        &serde_json::from_str(records.next().context("CPU map")?)?,
        1,
        None,
    )?;
    let row: Value = serde_json::from_str(records.next().context("CPU output")?)?;
    ensure!(
        row == json!({"field":"mandelbrot","stage":"cpu","pixels":196608,"capped":44979,"errors":0,"verified":true})
    );
    Ok(())
}

fn damaged(logs: &[String]) -> Result<()> {
    let root = &logs[6];
    let bad = "invalid result slot 2 map 2 offset 16384 attempt 0";
    ensure!(one(root, "invalid result")? == bad);
    ensure!(
        root.lines()
            .filter(|s| s.trim_start().starts_with('{'))
            .count()
            == 3
    );
    let mut records = root.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
    cpu_field(&mut records)?;
    ensure!(records.next() == Some(bad) && records.next() == Some("CM5_EXIT 2"));
    ensure!(records
        .next()
        .is_some_and(|line| line.starts_with('[') && line.ends_with("] reboot: Power down")));
    ensure!(records.next().is_none());
    let damage = "CM5_DAMAGE 2 2 16384 8192 0";
    ensure!(logs
        .iter()
        .flat_map(|s| s.lines())
        .filter(|s| s.starts_with("CM5_DAMAGE"))
        .eq([damage]));
    for (i, log) in logs[..6].iter().enumerate() {
        ensure!(!log.contains("CM5_RETRY"));
        if i == 2 {
            let events = log.lines().filter(|s| {
                ["CM5_SHADER_READY", "CM5_DISPATCH", "CM5_DAMAGE", "CM5_EXIT"]
                    .iter()
                    .any(|tag| s.starts_with(tag))
            });
            ensure!(events.eq([
                "CM5_SHADER_READY 65535",
                "CM5_DISPATCH 2 16384 8192 0",
                damage,
                "CM5_EXIT 2"
            ]));
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a complete damaged Vulkan tile"]
fn replay_damage() -> Result<()> {
    let dir = std::env::var("CM5_DAMAGE_CAPTURE")?;
    let logs = read_consoles(Path::new(&dir), false, 2, &mut BTreeSet::new())?;
    damaged(&logs)?;
    for (i, from, to) in [
        (2, "CM5_DAMAGE 2", "CM5_DAMAGE 3"),
        (
            2,
            "CM5_DISPATCH",
            "CM5_DISPATCH 2 16384 8192 0\nCM5_DISPATCH",
        ),
        (6, "CM5_LINKS_READY", "{\"status\":0}\nCM5_LINKS_READY"),
        (2, "CM5_DISPATCH 2 16384", "CM5_DISPATCH 2 8192"),
        (6, "offset 16384", "offset 8192"),
        (6, "invalid result", "lost"),
        (6, "CM5_EXIT", "{\"map\":2}\nCM5_EXIT"),
        (6, "44979", "44978"),
        (6, "joined 1", "joined 2"),
        (6, "CM5_EXIT", "  {\"status\":0}\nCM5_EXIT"),
    ] {
        let mut changed = logs.clone();
        changed[i] = changed[i].replacen(from, to, 1);
        ensure!(
            changed[i] != logs[i] && damaged(&changed).is_err(),
            "accepted {to}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires damaged and clean Vulkan captures"]
fn replay_damage_pair() -> Result<()> {
    let path = std::env::var("CM5_SIX_CAPTURE")?;
    let root = Path::new(&path);
    let negative = root.join("six-damage");
    let mut boots = BTreeSet::new();
    ensure!(
        receipt(&negative, "result.json")?
            == json!({"scenario":"six-damage","boots":7,"rejected_slot":2,"passed":true})
    );
    damaged(&read_consoles(&negative, false, 2, &mut boots)?)?;
    let control = root.join("six-control");
    check_case(&control, true, false, &mut boots)?;
    for slot in 0..6 {
        ensure!(!fs::read_to_string(control.join(format!("{slot}.log")))?.contains("CM5_DAMAGE"));
    }
    ensure!(boots.len() == 14);
    Ok(())
}

fn probe_sequence(events: &mut std::str::Lines<'_>, missing: bool) -> Result<()> {
    let mut last = 0;
    for stage in [
        "begin",
        "reference",
        "instance",
        "device",
        "pipeline",
        "fence",
        "verified",
    ] {
        if missing && stage == "instance" {
            ensure!(events.next() == Some("compute rejected (vkCreateInstance(&create, ((void *)0), &instance)) == VK_SUCCESS"));
            ensure!(
                events.next()
                    == Some("pool stopped at worker_ready(identity.mode, shader, shader_bytes)")
            );
            return Ok(());
        }
        let raw = events
            .next()
            .and_then(|s| s.strip_prefix(&format!("CM5_PROBE_STEP {stage} ")))
            .with_context(|| format!("missing {stage} checkpoint"))?;
        let time = raw.parse::<u64>()?;
        ensure!(time >= last && time.to_string() == raw);
        last = time;
    }
    ensure!(events.next() == Some("CM5_SHADER_READY 65535"));
    let raw = events
        .next()
        .and_then(|s| s.strip_prefix("CM5_PROBE_REAP_MS "))
        .context("missing reap")?;
    let elapsed = raw.parse::<u64>()?;
    ensure!(elapsed > 0 && elapsed.to_string() == raw);
    Ok(())
}

fn missing_icd(logs: &[String]) -> Result<()> {
    ensure!(logs.len() == 7);
    for (slot, log) in logs.iter().enumerate() {
        let (start, _) = log
            .split_once("CM5_LINKS_READY")
            .context("missing rendezvous")?;
        ensure!(start
            .lines()
            .all(|line| ["CM5_CLOCK ", "CM5_ARCH ", "CM5_BOOT ", "CM5_LINK "]
                .iter()
                .any(|prefix| line.starts_with(prefix))));
        ensure!(
            !log.contains("CM5_DISPATCH") && !log.contains("CM5_RETRY") && !log.contains("\"map\"")
        );
        let mut events = log.lines();
        ensure!(events.any(|s| s == "CM5_LINKS_READY"));
        if slot == 6 {
            ensure!(events.next() == Some(r#"{"port":5306}"#));
            let mut expected: BTreeSet<_> = [0, 1, 3, 4, 5]
                .map(|i| format!("joined {i} after map 0"))
                .into_iter()
                .collect();
            let mut rejects = ["reject profile", "reject identity"].into_iter();
            for line in events.by_ref().take(7) {
                if line.starts_with("reject ") {
                    ensure!(rejects.next() == Some(line));
                } else {
                    ensure!(expected.remove(line), "unexpected admission {line}");
                }
            }
            ensure!(expected.is_empty() && rejects.next().is_none());
            ensure!(events.next() == Some("initial admission denied live=5 rejected=2 map=0"));
            ensure!(events.next() == Some("pool stopped at !initial && live >= POOL_NODES - 1"));
        } else {
            if slot == 0 {
                let reject = "pool stopped at transfer(s, &welcome, 4, false, until) && welcome == identity.version";
                ensure!(events.next() == Some(reject));
                ensure!(events.next() == Some("CM5_ATTEMPT wrong-program"));
                probe_sequence(&mut events, false)?;
                ensure!(events.next() == Some(reject));
                ensure!(events.next() == Some("CM5_ATTEMPT wrong-slot"));
            }
            probe_sequence(&mut events, slot == 2).with_context(|| format!("slot {slot}"))?;
            if slot != 2 {
                ensure!(
                    events.next().context("missing disconnect")?
                        == format!("worker {slot} lost request stream after map 0")
                );
            }
        }
        ensure!(events.next() == Some("CM5_EXIT 2"));
        if slot == 6 {
            ensure!(events
                .next()
                .is_some_and(|s| s.starts_with('[') && s.ends_with("] reboot: Power down")));
        }
        ensure!(events.next().is_none());
    }
    Ok(())
}

#[test]
#[ignore = "requires missing Vulkan manifest captures"]
fn replay_icd() -> Result<()> {
    let dir = std::env::var("CM5_ICD_CAPTURE")?;
    let logs = read_consoles(Path::new(&dir), false, 2, &mut BTreeSet::new())?;
    missing_icd(&logs)?;
    for (slot, from, to) in [
        (2, "vkCreateInstance", "vkCreateDevice"),
        (2, "CM5_EXIT", "CM5_SHADER_READY 65535\nCM5_EXIT"),
        (1, "CM5_EXIT", "CM5_DISPATCH 2 0 8192 0\nCM5_EXIT"),
        (1, "CM5_PROBE_STEP fence", "CM5_PROBE_STEP device"),
        (6, "joined 3", "joined 2"),
        (6, "live=5", "live=6"),
        (6, "CM5_LINKS_READY", "{\"map\":1}\nCM5_LINKS_READY"),
    ] {
        let mut changed = logs.clone();
        changed[slot] = changed[slot].replacen(from, to, 1);
        ensure!(
            changed != logs && missing_icd(&changed).is_err(),
            "accepted {to}"
        );
    }
    Ok(())
}

#[test]
#[ignore = "requires absent and restored Vulkan manifest captures"]
fn replay_icd_pair() -> Result<()> {
    let path = std::env::var("CM5_SIX_CAPTURE")?;
    let root = Path::new(&path);
    let negative = root.join("six-no-icd");
    let mut boots = BTreeSet::new();
    ensure!(
        receipt(&negative, "result.json")?
            == json!({"scenario":"six-no-icd","boots":7,"admitted":5,"maps":0,"passed":true})
    );
    missing_icd(&read_consoles(&negative, false, 2, &mut boots)?)?;
    check_case(&root.join("six-control"), true, false, &mut boots)?;
    ensure!(boots.len() == 14);
    Ok(())
}

fn refresh(logs: &[String], withdraw: bool) -> Result<()> {
    ensure!(logs.len() == 7);
    for (i, log) in logs.iter().enumerate() {
        let mut start = log.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
        ensure!(start.next() == Some("CM5_CRL_ACCEPTED 16"));
        if i == 0 {
            ensure!(start.any(|s| s == "CM5_ATTEMPT wrong-slot"));
            ensure!(start.next() == Some("CM5_CRL_ACCEPTED 16"));
        }
        ensure!(
            log.lines()
                .filter(|s| s.starts_with("CM5_CRL_ACCEPTED"))
                .count()
                == 1 + usize::from(i == 0)
        );
        ensure!(!log.contains("CM5_RETRY") && !log.contains("CM5_PENDING"));
        if i < 6 {
            ensure!(!log.contains("CM5_REFRESH"));
            if withdraw && i == 2 {
                ensure!(start.next() == Some("worker 2 lost request stream after map 1"));
                ensure!(start.next() == Some("CM5_EXIT 2") && start.next().is_none());
            }
        }
    }
    let root = &logs[6];
    let mut rows = root.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(2);
    ensure!(rows.next() == Some(r#"{"port":5306}"#));
    let mut expected = (0..6)
        .map(|i| format!("joined {i} after map 0"))
        .collect::<BTreeSet<_>>();
    expected.insert("reject identity".to_owned());
    for _ in 0..7 {
        ensure!(expected.remove(rows.next().context("missing admission")?));
    }
    ensure!(
        root.lines()
            .filter(|s| s.starts_with("CM5_REFRESH"))
            .count()
            == 2
    );
    ensure!(rows.next() == Some("CM5_REFRESH verified 2 1 2732 1366"));
    if withdraw {
        ensure!(rows.next() == Some("CM5_REFRESH denied 17"));
        ensure!(rows.next() == Some("revocation policy denied before acceptance"));
        ensure!(rows.next() == Some("CM5_EXIT 2"));
        ensure!(rows
            .next()
            .is_some_and(|s| s.starts_with('[') && s.ends_with("] reboot: Power down")));
        ensure!(rows.next().is_none());
        ensure!(root.lines().filter(|s| s.starts_with('{')).count() == 1);
    } else {
        ensure!(rows.next() == Some("CM5_REFRESH accepted 2 1 2732 1366 17"));
        ensure!(!root.contains("revocation policy denied"));
    }
    Ok(())
}

#[test]
#[ignore = "requires in-flight withdrawal captures"]
fn replay_withdraw() -> Result<()> {
    let path = std::env::var("CM5_WITHDRAW_CAPTURE")?;
    let logs = read_consoles(Path::new(&path), false, 2, &mut BTreeSet::new())?;
    refresh(&logs, true)?;
    for (slot, from, to) in [
        (2, "CM5_CRL_ACCEPTED 16", "CM5_CRL_ACCEPTED 17"),
        (6, "joined 2", "joined 3"),
        (6, "verified 2", "verified 1"),
        (6, "denied 17", "denied 16"),
        (6, "before acceptance", "before receipt"),
        (2, "after map 1", "after map 0"),
        (6, "CM5_EXIT", "{\"map\":1}\nCM5_EXIT"),
        (1, "CM5_EXIT", "CM5_RETRY 1\nCM5_EXIT"),
    ] {
        let mut bad = logs.clone();
        bad[slot] = bad[slot].replacen(from, to, 1);
        ensure!(refresh(&bad, true).is_err(), "accepted {to}");
    }
    Ok(())
}

#[test]
#[ignore = "requires paired list refresh captures"]
fn replay_rotate_pair() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("CM5_SIX_CAPTURE")?);
    let denied = root.join("six-withdraw");
    ensure!(
        receipt(&denied, "result.json")?
            == json!({"scenario":"six-withdraw","boots":7,"admitted":6,"maps":0,"passed":true})
    );
    let mut boots = BTreeSet::new();
    refresh(&read_consoles(&denied, false, 2, &mut boots)?, true)?;
    check_case(&root.join("six-refresh"), false, false, &mut boots)?;
    ensure!(boots.len() == 14);
    let mut control = read_consoles(&root.join("six-refresh"), false, 0, &mut BTreeSet::new())?;
    control[6] = control[6].replace("1366 17", "1366 16");
    ensure!(refresh(&control, false).is_err());
    Ok(())
}

fn policy_sync(logs: &[String], stale: bool) -> Result<()> {
    ensure!(logs.len() == 7);
    for (slot, log) in logs.iter().enumerate() {
        let number = match slot {
            6 => 17,
            2 if stale => 18,
            _ => 16,
        };
        let start = format!("CM5_CRL_ACCEPTED {number}");
        let mut lines = log.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
        ensure!(lines.next() == Some(start.as_str()));
        if slot == 0 {
            ensure!(lines.any(|s| s == "CM5_ATTEMPT wrong-slot"));
            ensure!(lines.next() == Some(start.as_str()));
        }
        ensure!(
            log.lines()
                .filter(|s| s.starts_with("CM5_CRL_ACCEPTED"))
                .count()
                == 1 + usize::from(slot == 0)
        );
        ensure!(!log.contains("CM5_RETRY") && !log.contains("CM5_PENDING"));
        let updates = log
            .lines()
            .filter(|s| s.starts_with("CM5_POLICY"))
            .collect::<Vec<_>>();
        if stale {
            if slot == 2 {
                ensure!(lines.next() == Some("policy rejected slot 2 map 1 local 18 received 17"));
                ensure!(lines.next() == Some("CM5_EXIT 2") && lines.next().is_none());
                ensure!(updates.is_empty());
            } else if slot < 6 {
                ensure!(
                    updates.len() <= 1
                        && updates
                            .iter()
                            .all(|s| **s == format!("CM5_POLICY applied 1 17 {slot}"))
                );
                ensure!(!log.contains("after map 1"));
            } else {
                ensure!(updates.is_empty());
                ensure!(lines.next() == Some(r#"{"port":5306}"#));
                let mut expected = (0..6)
                    .map(|i| format!("joined {i} after map 0"))
                    .collect::<BTreeSet<_>>();
                expected.insert("reject identity".to_owned());
                for _ in 0..7 {
                    ensure!(expected.remove(lines.next().context("missing admission")?));
                }
                ensure!(lines.next() == Some("policy acknowledgement failed slot 2 map 1"));
                ensure!(lines.next() == Some("CM5_EXIT 2"));
                ensure!(lines
                    .next()
                    .is_some_and(|s| s.ends_with("] reboot: Power down")));
                ensure!(lines.next().is_none());
                ensure!(log.lines().filter(|s| s.starts_with('{')).count() == 1);
            }
        } else {
            ensure!(updates.len() == 6);
            let role = if slot == 6 { "ready" } else { "applied" };
            for (i, line) in updates.iter().enumerate() {
                let map = i + 1;
                let rev = if map == 1 { 17 } else { 18 };
                ensure!(**line == format!("CM5_POLICY {role} {map} {rev} {slot}"));
            }
            if slot == 6 {
                let mut map = 0;
                for line in log.lines() {
                    if line.starts_with("CM5_POLICY ") {
                        ensure!(map % 2 == 0);
                        map += 1;
                    } else if line.starts_with("{\"map\":") {
                        ensure!(map % 2 == 1);
                        map += 1;
                    }
                }
                ensure!(map == 12);
            }
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires stale policy captures"]
fn replay_stale() -> Result<()> {
    let dir = std::env::var("CM5_STALE_CAPTURE")?;
    let logs = read_consoles(Path::new(&dir), false, 2, &mut BTreeSet::new())?;
    policy_sync(&logs, true)?;
    for (i, from, to) in [
        (2, "ACCEPTED 18", "ACCEPTED 17"),
        (2, "received 17", "received 18"),
        (6, "failed slot 2", "failed slot 3"),
        (6, "CM5_EXIT", "{\"map\":1}\nCM5_EXIT"),
        (6, "joined 2", "joined 1"),
    ] {
        let mut bad = logs.clone();
        bad[i] = bad[i].replacen(from, to, 1);
        ensure!(policy_sync(&bad, true).is_err(), "accepted {to}");
    }
    Ok(())
}

#[test]
#[ignore = "requires paired signed list distribution captures"]
fn replay_sync_pair() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("CM5_SIX_CAPTURE")?);
    let denied = root.join("six-stale");
    ensure!(
        receipt(&denied, "result.json")?
            == json!({"scenario":"six-stale","boots":7,"admitted":6,"maps":0,"passed":true})
    );
    let mut boots = BTreeSet::new();
    policy_sync(&read_consoles(&denied, false, 2, &mut boots)?, true)?;
    let control = root.join("six-sync");
    check_case(&control, false, false, &mut boots)?;
    ensure!(boots.len() == 14);
    let logs = read_consoles(&control, false, 0, &mut BTreeSet::new())?;
    for (i, from, to) in [
        (1, "applied 2 18", "applied 2 17"),
        (6, "ready 2 18 6", "ready 2 18 5"),
        (4, "applied 6 18 4", "applied 6 18 3"),
    ] {
        let mut bad = logs.clone();
        bad[i] = bad[i].replacen(from, to, 1);
        ensure!(policy_sync(&bad, false).is_err(), "accepted {to}");
    }
    Ok(())
}

// These are independent QEMU boots. File hashes come from offline
// filesystem reads, never from the worker that reported the revision.
#[derive(Clone, Copy, PartialEq)]
enum DiskBoot {
    Initial,
    Stale,
    Recovery,
}

fn disk_round(dir: &Path, boot: DiskBoot, boots: &mut BTreeSet<String>) -> Result<Vec<String>> {
    let cold = boot == DiskBoot::Stale;
    let logs = read_consoles(dir, false, if cold { 2 } else { 0 }, boots)?;
    for (slot, log) in logs[..6].iter().enumerate() {
        let board = fs::read_to_string(dir.join(format!("sel4-{slot}.log")))?;
        ensure!(board.contains("host media 0 ready sectors=32768 writable"));
        ensure!(board.contains("emulated virtio-blk: attached to blk_virt contract v5 client 0 media 0 hw=1 capacity 4096 blocks"));
        disk_worker(log, slot, boot)
            .with_context(|| format!("worker {slot} in {}", dir.display()))?;
    }
    let root = &logs[6];
    ensure!(
        one(root, "CM5_CRL_ACCEPTED ")?
            == if boot == DiskBoot::Recovery {
                "CM5_CRL_ACCEPTED 18"
            } else {
                "CM5_CRL_ACCEPTED 17"
            }
    );
    if cold {
        ensure!(!root.contains("CM5_POLICY") && !root.contains("CM5_RETRY"));
        let mut lines = root
            .lines()
            .skip_while(|s| *s != "CM5_CRL_ACCEPTED 17")
            .skip(1);
        ensure!(lines.next() == Some(r#"{"port":5306}"#));
        let mut joins = (0..6)
            .map(|i| format!("joined {i} after map 0"))
            .collect::<BTreeSet<_>>();
        joins.insert("reject identity".to_owned());
        for _ in 0..7 {
            ensure!(joins.remove(lines.next().context("missing cold admission")?));
        }
        ensure!(lines.next() == Some("policy acknowledgement failed slot 0 map 1"));
        ensure!(lines.next() == Some("CM5_EXIT 2"));
        ensure!(
            lines
                .next()
                .is_some_and(|s| s.ends_with("] reboot: Power down"))
                && lines.next().is_none()
        );
        ensure!(root.lines().filter(|line| line.starts_with('{')).count() == 1);
    } else {
        check_job(&logs, false, None, false)?;
        let mut ordered = root
            .lines()
            .filter(|l| l.starts_with("CM5_POLICY") || l.starts_with("{\"map\":"));
        for map in 1..=6 {
            let n = if map == 1 && boot == DiskBoot::Initial {
                17
            } else {
                18
            };
            ensure!(ordered.next() == Some(format!("CM5_POLICY ready {map} {n} 6").as_str()));
            ensure!(ordered.next().is_some_and(|l| l.starts_with("{\"map\":")));
        }
        ensure!(ordered.next().is_none());
    }
    Ok(logs)
}

fn disk_worker(log: &str, slot: usize, boot: DiskBoot) -> Result<()> {
    let cold = boot == DiskBoot::Stale;
    let received = if boot == DiskBoot::Initial { 16 } else { 18 };
    let state = format!("CM5_STATE restored local 16 received {received}");
    let mut lines = log.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
    ensure!(one(log, "CM5_DISK mounted ")? == format!("CM5_DISK mounted {slot}"));
    ensure!(lines.next() == Some(state.as_str()));
    ensure!(lines.next() == Some("CM5_CRL_ACCEPTED 16"));
    if slot == 0 {
        ensure!(lines
            .next()
            .is_some_and(|s| s.starts_with("pool stopped at transfer(s, &welcome,")));
        ensure!(lines.next() == Some("CM5_ATTEMPT wrong-slot"));
        ensure!(lines.next() == Some(state.as_str()));
        ensure!(lines.next() == Some("CM5_CRL_ACCEPTED 16"));
    }
    if cold {
        ensure!(!log.contains("CM5_POLICY") && !log.contains("CM5_RETRY"));
        ensure!(
            lines.next()
                == Some(format!("policy rejected slot {slot} map 1 local 16 received 18").as_str())
        );
    } else {
        for map in 1..=6 {
            let n = if map == 1 && boot == DiskBoot::Initial {
                17
            } else {
                18
            };
            ensure!(lines.next() == Some(format!("CM5_POLICY applied {map} {n} {slot}").as_str()));
        }
    }
    ensure!(lines.next() == Some(format!("CM5_DISK unmounted {slot}").as_str()));
    ensure!(
        lines.next() == Some(if cold { "CM5_EXIT 2" } else { "CM5_EXIT 0" })
            && lines.next().is_none()
    );
    Ok(())
}

#[test]
#[ignore = "requires three six-board boots with private worker disks"]
fn replay_disk() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("CM5_DISK_CAPTURE")?);
    let mut boots = BTreeSet::new();
    disk_round(&dir, DiskBoot::Initial, &mut boots)?;
    let cold = dir.join("cold");
    let logs = disk_round(&cold, DiskBoot::Stale, &mut boots)?;
    let recovery = dir.join("recovery");
    disk_round(&recovery, DiskBoot::Recovery, &mut boots)?;
    ensure!(boots.len() == 21);
    for (from, to) in [
        ("received 18", "received 16"),
        ("policy rejected", "CM5_POLICY applied"),
        ("unmounted", "mounted"),
    ] {
        let edited = logs[2].replacen(from, to, 1);
        ensure!(disk_worker(&edited, 2, DiskBoot::Stale).is_err());
    }
    let text = fs::read_to_string(dir.join("volumes"))?;
    ensure!(fs::read_to_string(cold.join("volumes"))? == text);
    ensure!(fs::read_to_string(recovery.join("volumes"))? == text);
    let inputs = fs::read_to_string(dir.join("inputs.sha256"))?;
    ensure!(fs::read_to_string(cold.join("inputs.sha256"))? == inputs);
    let restored = fs::read_to_string(recovery.join("inputs.sha256"))?;
    let mut pins = Vec::new();
    let mut names = (0..6)
        .map(|i| format!("{i}/agentos.img"))
        .collect::<Vec<_>>();
    names.extend(["6.cpio", "old.der", "new.der", "final.der"].map(String::from));
    ensure!(inputs.lines().count() == names.len() && restored.lines().count() == names.len());
    for ((a, b), name) in inputs.lines().zip(restored.lines()).zip(names) {
        let suffix = format!("  {name}");
        for row in [a, b] {
            let hash = row.strip_suffix(&suffix).context("bad input name")?;
            ensure!(hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()));
        }
        ensure!(
            (a != b) == (name == "6.cpio"),
            "unexpected change in {name}"
        );
        pins.push(&a[..64]);
    }
    ensure!(pins.iter().collect::<BTreeSet<_>>().len() == pins.len());
    let mut hashes = text.lines();
    let mut expected = [None, None];
    for slot in 0..6 {
        for (index, name) in ["local", "received"].iter().enumerate() {
            let hash = hashes
                .next()
                .and_then(|s| s.strip_prefix(&format!("{slot} {name} ")))
                .context("missing disk digest")?;
            ensure!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            ensure!(*expected[index].get_or_insert(hash) == hash);
        }
    }
    ensure!(expected == [Some(pins[7]), Some(pins[9])] && hashes.next().is_none());
    Ok(())
}

// Reconcile private staging with all six worker consoles, even on denial
// where there must be no map-2 completion record.
fn publication(logs: &[String], deny: bool) -> Result<()> {
    ensure!(logs.len() == 7);
    let mut remaining = (0..24)
        .map(|i| format!("CM5_DISPATCH 2 {} 8192 0", i * 8192))
        .collect::<BTreeSet<_>>();
    let mut counts = [0usize; 6];
    for (i, log) in logs.iter().enumerate() {
        ensure!(log
            .lines()
            .filter(|s| s.starts_with("CM5_CRL"))
            .eq(std::iter::repeat_n(
                "CM5_CRL_ACCEPTED 16",
                if i == 0 { 3 } else { 1 }
            )));
        ensure!(!log.contains("CM5_RETRY") && !log.contains("CM5_RETIRE"));
        if i == 6 {
            break;
        }
        ensure!(
            !log.contains("CM5_PUBLISH")
                && !log.contains("CM5_STAGED")
                && !log.contains("CM5_UNTOUCHED")
        );
        ensure!(log.lines().filter(|s| s.starts_with("CM5_ATTEMPT")).eq([
            "CM5_ATTEMPT wrong-program",
            "CM5_ATTEMPT wrong-slot"
        ]
        .into_iter()
        .take(if i == 0 { 2 } else { 0 })));
        ensure!(log
            .lines()
            .filter(|s| s.starts_with("CM5_SHADER_READY"))
            .eq(std::iter::repeat_n(
                "CM5_SHADER_READY 65535",
                if i == 0 { 2 } else { 1 }
            )));
        let mut rows = log
            .lines()
            .skip_while(|s| !s.starts_with("CM5_DISPATCH"))
            .peekable();
        while let Some(row) = rows.next_if(|s| s.starts_with("CM5_DISPATCH")) {
            ensure!(remaining.remove(row));
            counts[i] += 1;
        }
        ensure!(counts[i] > 0);
        if deny {
            ensure!(
                rows.next() == Some(format!("worker {i} lost request stream after map 2").as_str())
            );
        }
        ensure!(
            rows.next() == Some(if deny { "CM5_EXIT 2" } else { "CM5_EXIT 0" })
                && rows.next().is_none()
        );
    }
    ensure!(remaining.is_empty());
    let root = &logs[6];
    one(root, "CM5_PUBLISH")?;
    one(root, "CM5_STAGED")?;
    ensure!(
        root.lines()
            .filter(|s| s.starts_with("CM5_UNTOUCHED"))
            .count()
            == usize::from(deny)
    );
    ensure!(!root.contains("CM5_DISPATCH"));
    let mut rows = root.lines().skip_while(|s| *s != "CM5_LINKS_READY").skip(1);
    ensure!(rows.next() == Some("CM5_CRL_ACCEPTED 16"));
    cpu_field(&mut rows)?;
    let credits = counts.map(|n| n.to_string()).join(" ");
    ensure!(rows.next() == Some(format!("CM5_STAGED 2 24 {credits}").as_str()));
    if deny {
        ensure!(
            root.lines()
                .filter(|s| s.trim_start().starts_with('{'))
                .count()
                == 3
        );
        for expected in [
            "CM5_PUBLISH denied 17",
            "revocation policy denied before publication",
            "CM5_UNTOUCHED 196608",
            "CM5_EXIT 2",
        ] {
            ensure!(rows.next() == Some(expected), "missing {expected}");
        }
    } else {
        check_job(logs, true, None, false)?;
        ensure!(rows.next() == Some("CM5_PUBLISH allowed 17"));
        let map: Value = serde_json::from_str(rows.next().context("compute map")?)?;
        ensure!(map["completed"] == json!(counts));
        ensure!(rows.next().context("compute field")?.starts_with('{'));
        ensure!(rows.next().context("backend")?.starts_with('{'));
        ensure!(rows.next() == Some("CM5_EXIT 0"));
    }
    ensure!(
        rows.next()
            .is_some_and(|s| s.starts_with('[') && s.ends_with("] reboot: Power down"))
            && rows.next().is_none()
    );
    Ok(())
}

#[test]
#[ignore = "requires publication withdrawal captures"]
fn replay_publish_deny() -> Result<()> {
    let path = std::env::var("CM5_PUBLISH_CAPTURE")?;
    let logs = read_consoles(Path::new(&path), false, 2, &mut BTreeSet::new())?;
    publication(&logs, true)
}

#[test]
#[ignore = "requires paired publication captures"]
fn replay_publish_pair() -> Result<()> {
    let root = std::path::PathBuf::from(std::env::var("CM5_SIX_CAPTURE")?);
    let mut boots = BTreeSet::new();
    for deny in [true, false] {
        let dir = root.join(if deny {
            "six-publish-deny"
        } else {
            "six-publish-allow"
        });
        let expected = if deny {
            json!({"scenario":"six-publish-deny","boots":7,"admitted":6,"maps":1,"passed":true})
        } else {
            json!({"scenario":"arm-mandelbrot-six-publish-allow","boots":7,"workers":6,"passed":true})
        };
        ensure!(receipt(&dir, "result.json")? == expected);
        let logs = read_consoles(&dir, false, if deny { 2 } else { 0 }, &mut boots)?;
        publication(&logs, deny)?;
        for (slot, from, to) in [
            (0, "CM5_DISPATCH 2", "CM5_DISPATCH 1"),
            (2, "CM5_CRL_ACCEPTED 16", "CM5_CRL_ACCEPTED 17"),
            (6, "CM5_STAGED 2 24", "CM5_STAGED 2 23"),
            (6, if deny { "denied 17" } else { "allowed 17" }, "stale 16"),
            (
                6,
                "CM5_LINKS_READY",
                "CM5_PUBLISH allowed 17\nCM5_LINKS_READY",
            ),
            (6, "CM5_STAGED 2 24 ", "CM5_STAGED 2 24 0 "),
            (6, "CM5_PUBLISH", "{\"map\":2}\nCM5_PUBLISH"),
            (
                6,
                if deny {
                    "CM5_UNTOUCHED 196608"
                } else {
                    "CM5_EXIT 0"
                },
                "absent",
            ),
        ] {
            let mut bad = logs.clone();
            bad[slot] = bad[slot].replacen(from, to, 1);
            ensure!(
                bad[slot] != logs[slot] && publication(&bad, deny).is_err(),
                "accepted {to}"
            );
        }
    }
    ensure!(boots.len() == 14);
    Ok(())
}

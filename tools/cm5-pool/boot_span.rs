// SPDX-License-Identifier: BSD-2-Clause
//! Offline Linux TCG diagnostics only. A silent interval is not proof of
//! a stopped vCPU. Guest clocks and host scheduler counters are separate.
use std::{env, fs::OpenOptions, io::Read, os::unix::fs::OpenOptionsExt};

type Row = [u64; 26];
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn read(path: &str) -> Result<String> {
    // Linux x86-64 O_NONBLOCK | O_NOFOLLOW. Check the opened descriptor.
    let f = OpenOptions::new()
        .read(true)
        .custom_flags(0o4000 | 0o400000)
        .open(path)?;
    let stat = f.metadata()?;
    if !stat.is_file() || stat.len() > 4 * 1024 * 1024 {
        return Err("invalid capture".into());
    }
    let mut text = String::new();
    f.take(stat.len() + 1).read_to_string(&mut text)?;
    if text.len() as u64 != stat.len() || text.contains('\0') {
        return Err("changed or binary capture".into());
    }
    Ok(text)
}

fn rows(input: &str, slot: u64, size: u64) -> Result<Vec<Row>> {
    if !input.ends_with('\n') {
        return Err("truncated samples".into());
    }
    let mut rows: Vec<Row> = Vec::new();
    for line in input.lines() {
        let mut r = [0u64; 26];
        let mut fields = line.split(' ');
        for v in &mut r {
            let f = fields.next().ok_or("short sample")?;
            *v = f.parse()?;
            if f != v.to_string() {
                return Err("bad number".into());
            }
        }
        if fields.next().is_some()
            || rows.len() >= 1500
            || r[0] != slot
            || r[1] != 1 + rows.len() as u64
            || r[2] == 0
            || r[3] < r[2]
            || r[4] > r[5]
            || r[5] > size
        {
            return Err("bad sample header".into());
        }
        for i in (6..26).step_by(4) {
            if r[i] == 0 || r[i] > i32::MAX as u64 || (6..i).step_by(4).any(|j| r[i] == r[j]) {
                return Err("invalid thread identity".into());
            }
            if let Some(p) = rows.last() {
                if p[3] >= r[2]
                    || p[5] > r[4]
                    || p[i] != r[i]
                    || (1..4).any(|k| p[i + k] > r[i + k])
                {
                    return Err("thread, time or counter discontinuity".into());
                }
            }
        }
        rows.push(r);
    }
    if rows.len() < 2 {
        return Err("insufficient coverage".into());
    }
    Ok(rows)
}

fn marker(text: &str, suffix: &str) -> Result<Option<(u64, u64)>> {
    let mut offset = 0;
    let mut found = None;
    for line in text.split_inclusive('\n') {
        let start = offset;
        offset += line.len() as u64;
        let Some((stamp, msg)) = line.split_once("] ") else {
            continue;
        };
        if line.ends_with('\n') && msg.trim_end() == suffix {
            let (s, us) = stamp
                .strip_prefix('[')
                .ok_or("missing timestamp")?
                .trim_start()
                .split_once('.')
                .ok_or("invalid timestamp")?;
            if s.is_empty()
                || us.len() != 6
                || !s.bytes().chain(us.bytes()).all(|b| b.is_ascii_digit())
                || found.is_some()
            {
                return Err("bad or duplicate boot marker".into());
            }
            found = Some((start, offset));
        }
    }
    Ok(found)
}

fn main() -> Result<()> {
    let mut args: Vec<_> = env::args().collect();
    let split = args.get(1).is_some_and(|s| s == "--split");
    let mut fixture = None;
    if split {
        if !matches!(args.len(), 7 | 9) {
            return Err("expected --split slot kernel samples fixture fixture-samples [server server-samples]".into());
        }
        args.remove(1);
        fixture = Some((args.remove(4), args.remove(4)));
    }
    if !matches!(args.len(), 4 | 6) || !matches!(args[1].as_str(), "1" | "3" | "5" | "6") {
        return Err("expected slot, serial, samples".into());
    }
    let log = read(&args[2])?;
    let slot = args[1].parse()?;
    let samples = rows(&read(&args[3])?, slot, log.len() as u64)?;
    let checked = marker(
        &log,
        "x86/mm: Checked W+X mappings: passed, no W+X pages found.",
    )?;
    let init = marker(&log, "Run /init as init process")?;
    let bound = init.map_or(log.len() as u64, |p| p.0);
    if init.is_some() && checked.is_none_or(|p| p.1 > bound) {
        return Err("inconsistent boot sequence".into());
    }
    let start = checked.map_or(u64::MAX, |p| p.1);
    let window: Vec<_> = samples
        .iter()
        .filter(|r| r[4] >= start && r[5] <= bound)
        .collect();
    print!(
        "slot={slot} samples={} checked={} init={} inside={}",
        samples.len(),
        checked.is_some(),
        init.is_some(),
        window.len()
    );
    report(&window);
    let (log, samples) = if let Some((path, trace)) = fixture {
        let user = read(&path)?;
        let paired = rows(&read(&trace)?, slot, user.len() as u64)?;
        if samples.len() != paired.len()
            || samples
                .iter()
                .zip(&paired)
                .any(|(a, b)| a[..4] != b[..4] || a[6..] != b[6..])
        {
            return Err("unpaired schedule".into());
        }
        (user, paired)
    } else {
        (log, samples)
    };
    if args.len() == 6 {
        if slot == 6 {
            return Err("expected worker".into());
        }
        let other = read(&args[4])?;
        let peer = rows(&read(&args[5])?, 6, other.len() as u64)?;
        let mut offset = 0;
        let mut dial = None;
        let mut until = None;
        for line in log.split_inclusive('\n') {
            let first = offset;
            offset += line.len() as u64;
            if !line.ends_with('\n') {
                continue;
            }
            if line.starts_with("CM5_LINKS_DIAL 1 ") {
                if dial.is_some() || init.is_none_or(|m| !split && m.1 > first) {
                    return Err("invalid dial boundary".into());
                }
                dial = Some(offset);
            }
            if line.trim_end() == "CM5_LINKS_CONNECTED" || line.starts_with("CM5_LINKS_FAILED ") {
                until.get_or_insert(first);
            }
        }
        if let Some(begin) = dial {
            let end = until.unwrap_or(log.len() as u64);
            if end < begin {
                return Err("incorrect dial order".into());
            }
            let w: Vec<_> = samples
                .iter()
                .filter(|r| r[4] >= begin && r[5] <= end)
                .collect();
            print!("slot={slot} dial={}", w.len());
            report(&w);
            if w.len() >= 2 {
                let lo = w[0][3];
                let hi = w[w.len() - 1][2];
                let inner: Vec<_> = peer.iter().filter(|p| p[2] >= lo && p[3] <= hi).collect();
                if peer[0][2] > hi || peer[peer.len() - 1][3] < lo {
                    return Err("unrelated host times".into());
                }
                print!("slot=6 worker={slot} inner={}", inner.len());
                report(&inner);
            }
        }
    }
    Ok(())
}
fn report(window: &[&Row]) {
    if window.len() >= 2 {
        let a = window[0];
        let b = window[window.len() - 1];
        print!(" lower_ns={} upper_ns={}", b[2] - a[3], b[3] - a[2]);
        for (name, i) in ["main", "cpu0", "cpu1", "cpu2", "cpu3"]
            .into_iter()
            .zip((6..26).step_by(4))
        {
            print!(
                " {name}={}/{}/{}",
                b[i + 1] - a[i + 1],
                b[i + 2] - a[i + 2],
                b[i + 3] - a[i + 3]
            );
        }
    }
    println!();
}

//! A bounded background writer on the experiment's private raw medium.
//! The host reconstructs both complete disks from the instance identity.
use super::*;

const OFFSET: u64 = 8 << 20;
const LIMIT: usize = 64;

pub(super) fn start(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
) -> Result<u32> {
    let text=node.challenge(cc,profile,
        ": >/tmp/seq; (n=0; while test $n -lt 64 && ! test -e /tmp/stop; do \
         echo $token-$n | dd of=/dev/vda bs=512 seek=$((16384+n)) 2>/dev/null && sync || exit 1; \
         read t z </proc/uptime; echo $n $t >>/tmp/seq; n=$((n+1)); sleep 1; done; touch /tmp/done) & \
         w=$!; while test $(wc -l </tmp/seq) -lt 3; do sleep 1; done; \
         kill -0 $w && printf 'worker-%s-%s\\n' $w running",
        "-running")?;
    fs::write(run.dir.join("worker.console"), &text)?;
    let pid: u32 = text
        .lines()
        .find_map(|l| {
            l.trim()
                .strip_prefix("worker-")?
                .strip_suffix("-running")?
                .parse()
                .ok()
        })
        .context("missing writer pid")?;
    ensure!(pid > 1, "invalid worker");
    run.event(json!({"writer_started":pid}))?;
    Ok(pid)
}

pub(super) fn stop(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    pid: u32,
    peer: &mut UnixStream,
) -> Result<()> {
    let text=node.challenge(cc,profile,&format!(
        "test \"$w\" = {pid} && kill -0 $w && prior=$(wc -l </tmp/seq) && sleep 3 && touch /tmp/stop && \
         while ! test -e /tmp/done; do sleep 1; done && test $(wc -l </tmp/seq) -ge $((prior+2)) && \
         cat /tmp/seq && printf 'worker-%s\\n' stopped"),
         "worker-stopped")?;
    fs::write(run.dir.join("stopped.console"), text)?;
    peer.set_nonblocking(true)?;
    match peer.read(&mut [0u8]) {
        Ok(0) => {}
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        _ => bail!("unexpected HTTP retry during writer transfer"),
    }
    Ok(())
}

fn records(file: &File, id: &str) -> Result<usize> {
    let mut count = 0;
    for n in 0..LIMIT {
        let mut block = [0; 512];
        file.read_exact_at(&mut block, OFFSET + 512 * n as u64)?;
        if block == [0; 512] {
            continue;
        }
        let record = format!("{id}-{n}\n");
        ensure!(
            n == count
                && block.starts_with(record.as_bytes())
                && block[record.len()..].iter().all(|&v| v == 0),
            "invalid sector {n}"
        );
        count += 1;
    }
    Ok(count)
}

pub(super) fn times(run: &Run, after: usize) -> Result<Vec<f64>> {
    let log = fs::read_to_string(run.dir.join("stopped.console"))?;
    let mut times = Vec::new();
    for line in log.lines() {
        let mut fields = line.split_whitespace();
        if let Some(n) = fields.next().and_then(|n| n.parse::<usize>().ok()) {
            let t: f64 = fields.next().context("no time")?.parse()?;
            ensure!(
                fields.next().is_none()
                    && n == times.len()
                    && t.is_finite()
                    && t > times.last().copied().unwrap_or(0.),
                "bad sequence or clock regression"
            );
            times.push(t);
        }
    }
    ensure!(times.len() == after, "clock and disk counts differ");
    Ok(times)
}

pub(super) fn verify_source(dir: &Path, id: &str) -> Result<usize> {
    let source = dir.join("source.raw");
    let before = records(&File::open(&source)?, id)?;
    ensure!((3..LIMIT).contains(&before), "invalid source record count");
    let path = dir.join("writer-expected.raw");
    let pristine = File::create_new(&path)?;
    pristine.set_len(64 << 20)?;
    pristine.write_all_at(format!("{id}\n").as_bytes(), 1 << 20)?;
    for n in 0..before {
        pristine.write_all_at(format!("{id}-{n}\n").as_bytes(), OFFSET + 512 * n as u64)?;
    }
    ensure!(
        sha256_file(&path)? == sha256_file(&source)?,
        "unexpected source writes"
    );
    Ok(before)
}

pub(super) fn verify(
    run: &Run,
    dir: &Path,
    disk: &Path,
    expected: &Path,
    id: &str,
    pid: u32,
) -> Result<Value> {
    let before = verify_source(dir, id)?;
    let after = records(&File::open(disk)?, id)?;
    ensure!(
        after >= before + 2 && after < LIMIT,
        "writer did not span migration: {before} -> {after}"
    );
    let times = times(run, after)?;
    let target = File::options().write(true).open(expected)?;
    for n in before..after {
        target.write_all_at(format!("{id}-{n}\n").as_bytes(), OFFSET + 512 * n as u64)?;
    }
    Ok(
        json!({"worker":pid,"source":before,"target":after,"uptime_s":times,"http_retry_seen":false}),
    )
}

#[test]
fn reject_torn_and_noncontiguous_records() {
    let f = tempfile::tempfile().unwrap();
    f.set_len(OFFSET + 512 * LIMIT as u64).unwrap();
    f.write_all_at(b"id-1\n", OFFSET + 512).unwrap();
    assert!(records(&f, "id").is_err());
    f.write_all_at(b"id-0\n", OFFSET).unwrap();
    assert_eq!(records(&f, "id").unwrap(), 2);
    f.write_all_at(b"x", OFFSET + 511).unwrap();
    assert!(records(&f, "id").is_err());
}

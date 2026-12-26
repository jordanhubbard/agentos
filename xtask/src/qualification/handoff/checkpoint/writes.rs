//! A bounded background writer on the experiment's private raw medium.
//! The host reconstructs both complete disks from the instance identity.
use super::*;

const OFFSET: u64 = 8 << 20;
const LIMIT: usize = 64;

// Read only the private workload sectors. The initial sample is synchronous
// so a slow observer thread cannot miss the zero before guest activation.
pub(super) struct Window {
    pub index: usize,
    absent: Instant,
    present: Instant,
}

pub(super) struct Observer {
    stop: Option<std::sync::mpsc::Sender<()>>,
    task: Option<std::thread::JoinHandle<Result<Window>>>,
}

impl Observer {
    pub fn start(path: &Path, id: &str, first: usize) -> Result<Self> {
        let disk = File::open(path)?;
        let mut absent = Instant::now();
        ensure!(
            first < LIMIT && records(&disk, id)? == first,
            "unexpected initial prefix"
        );
        let id = id.to_owned();
        let (stop, rx) = std::sync::mpsc::channel();
        let task = std::thread::Builder::new()
            .name("writer-watch".into())
            .spawn(move || {
                let mut index = first;
                let mut last = None;
                loop {
                    let done = !matches!(
                        rx.recv_timeout(Duration::from_millis(5)),
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                    );
                    let mut data = [0u8; LIMIT * 512];
                    let sample = Instant::now();
                    disk.read_exact_at(&mut data, OFFSET)?;
                    let present = Instant::now();
                    while index < LIMIT {
                        let sector = &data[index * 512..][..512];
                        if sector == [0; 512] {
                            absent = sample;
                            break;
                        }
                        let record = format!("{id}-{index}\n");
                        // A concurrent torn read is inconclusive. Only narrow
                        // the interval on an all-zero or a complete sector.
                        if !sector.starts_with(record.as_bytes())
                            || sector[record.len()..].iter().any(|&b| b != 0)
                        {
                            break;
                        }
                        let window = Window {
                            index,
                            absent,
                            present,
                        };
                        if first != 0 {
                            return Ok(window);
                        }
                        last = Some(window);
                        index += 1;
                    }
                    if done {
                        return last.context("no complete write observed");
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            task: Some(task),
        })
    }

    pub fn finish(mut self) -> Result<Window> {
        self.stop.take();
        self.task
            .take()
            .context("missing observer")?
            .join()
            .map_err(|_| anyhow::anyhow!("writer observer panicked"))?
    }
}

impl Drop for Observer {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

pub(super) fn visibility(source: Window, target: Window, before: usize) -> Result<Value> {
    ensure!(
        source.index + 1 == before && target.index == before && source.present <= target.absent,
        "observer disagrees with frozen prefix"
    );
    Ok(json!({
        "source_index": source.index, "target_index": target.index,
        "min_ns": (target.absent - source.present).as_nanos(),
        "max_ns": (target.present - source.absent).as_nanos(),
        "source_uncertainty_ns": (source.present - source.absent).as_nanos(),
        "target_uncertainty_ns": (target.present - target.absent).as_nanos()
    }))
}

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
        "test \"$w\" = {pid} && kill -0 $w && prior=$(wc -l </tmp/seq) && \
         for tick in a b c d e f; do sleep 1; if test $(wc -l </tmp/seq) -ge $((prior+2)); then break; fi; done && \
         touch /tmp/stop && while ! test -e /tmp/done; do sleep 1; done && \
         cat /tmp/seq && printf 'progress-%s %s %s\\n' count $prior $(wc -l </tmp/seq) && printf 'worker-%s\\n' stopped"),
         "worker-stopped")?;
    fs::write(run.dir.join("stopped.console"), &text)?;
    let (prior, total) = progress(&text)?;
    run.event(json!({"phase":"writer-stopped","prior":prior,"total":total}))?;
    check_peer(peer)
}

fn progress(text: &str) -> Result<(usize, usize)> {
    let mut lines = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("progress-count "));
    let mut fields = lines
        .next()
        .context("missing writer counts")?
        .split_whitespace();
    let prior = fields
        .next()
        .context("missing prior count")?
        .parse::<usize>()?;
    let total = fields
        .next()
        .context("missing final count")?
        .parse::<usize>()?;
    ensure!(
        lines.next().is_none()
            && fields.next().is_none()
            && total <= LIMIT
            && total.saturating_sub(prior) >= 2
            && parse_times(text)?.len() == total,
        "insufficient or inconsistent writer progress from {prior} to {total}"
    );
    Ok((prior, total))
}

#[test]
fn stop_requires_two_fresh_records_and_consistent_counts() -> Result<()> {
    let seq = "0 1.0\n1 2.0\n2 3.0\n";
    assert_eq!(progress(&format!("{seq}progress-count 1 3"))?, (1, 3));
    for bad in ["2 3", "1 4", "1 3 x", "1 3\nprogress-count 0 3", "4 3"] {
        assert!(progress(&format!("{seq}progress-count {bad}")).is_err());
    }
    Ok(())
}

// Capture the guest's acknowledged prefix without requesting shutdown.
// More writes may reach the medium between the report and SIGKILL.
pub(super) fn still_running(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    pid: u32,
    peer: &mut UnixStream,
) -> Result<()> {
    let text = node.challenge(
        cc,
        profile,
        &format!(
            "test \"$w\" = {pid} && kill -0 $w && prior=$(wc -l </tmp/seq) && sleep 3 && \
         ack=$(wc -l </tmp/seq) && test $ack -ge $((prior+2)) && head -n $ack /tmp/seq && \
         printf 'synced-%s\\n' $ack && \
         test ! -e /tmp/done && kill -0 $w && printf 'active-%s\\n' writer"
        ),
        "active-writer",
    )?;
    fs::write(run.dir.join("active.console"), text)?;
    check_peer(peer)
}

fn check_peer(peer: &mut UnixStream) -> Result<()> {
    peer.set_nonblocking(true)?;
    match peer.read(&mut [0u8]) {
        Ok(0) => {}
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        _ => bail!("unexpected HTTP retry during writer transfer"),
    }
    Ok(())
}

pub(super) fn records(file: &File, id: &str) -> Result<usize> {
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
    let times = parse_times(&log)?;
    ensure!(times.len() == after, "clock and disk counts differ");
    Ok(times)
}

fn parse_times(log: &str) -> Result<Vec<f64>> {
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
    Ok(times)
}

fn acknowledged(log: &str, before: usize, after: usize) -> Result<Vec<f64>> {
    let times = parse_times(log)?;
    let mut counts = log.lines().filter_map(|s| s.trim().strip_prefix("synced-"));
    let count: usize = counts.next().context("missing sync count")?.parse()?;
    ensure!(
        counts.next().is_none() && times.len() == count && count >= before + 2 && count <= after,
        "missing post-transfer progress or acknowledged record"
    );
    Ok(times)
}

pub(in super::super::super) fn fenced_records(
    source: &File,
    target: &File,
    id: &str,
    log: &str,
) -> Result<Value> {
    let before = records(source, id)?;
    let after = records(target, id)?;
    ensure!(before >= 3 && after < LIMIT, "invalid fenced counts");
    let seen = acknowledged(log, before, after)?;
    Ok(json!({"source":before,"target":after,"acknowledged":seen.len()}))
}

pub(super) fn verify_source(dir: &Path, id: &str) -> Result<usize> {
    verify_journal(dir, &dir.join("source.raw"), id)
}

pub(in super::super::super) fn verify_journal(
    dir: &Path,
    source: &Path,
    id: &str,
) -> Result<usize> {
    let before = records(&File::open(source)?, id)?;
    ensure!((3..LIMIT).contains(&before), "invalid source record count");
    let path = dir.join("writer-expected.raw");
    let pristine = File::create_new(&path)?;
    pristine.set_len(64 << 20)?;
    pristine.write_all_at(format!("{id}\n").as_bytes(), 1 << 20)?;
    for n in 0..before {
        pristine.write_all_at(format!("{id}-{n}\n").as_bytes(), OFFSET + 512 * n as u64)?;
    }
    ensure!(
        sha256_file(&path)? == sha256_file(source)?,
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
    crashed: bool,
) -> Result<Value> {
    let before = verify_source(dir, id)?;
    let after = records(&File::open(disk)?, id)?;
    ensure!(
        after >= before + 2 && after < LIMIT,
        "writer did not span migration: {before} -> {after}"
    );
    let times = if crashed {
        acknowledged(
            &fs::read_to_string(run.dir.join("active.console"))?,
            before,
            after,
        )?
    } else {
        times(run, after)?
    };
    let target = File::options().write(true).open(expected)?;
    for n in before..after {
        target.write_all_at(format!("{id}-{n}\n").as_bytes(), OFFSET + 512 * n as u64)?;
    }
    Ok(
        json!({"worker":pid,"source":before,"target":after,"acknowledged":times.len(),
               "crashed_while_active":crashed,"uptime_s":times,"http_retry_seen":false}),
    )
}

#[test]
fn require_progress_and_preserve_acknowledged_prefix() {
    let log = "0 1.0\n1 2.0\n2 3.0\n3 4.0\n4 5.0\nsynced-5\n";
    assert!(acknowledged(log, 3, 5).is_ok());
    assert!(acknowledged(log, 3, 6).is_ok());
    assert!(acknowledged(log, 3, 4).is_err());
    assert!(acknowledged(log, 4, 6).is_err());
    assert!(acknowledged(&log.replace("synced-5", "synced-6"), 3, 6).is_err());
    assert!(acknowledged(&format!("{log}synced-5\n"), 3, 6).is_err());
    assert!(acknowledged(&format!("{log}5 4.0\n"), 3, 6).is_err());
    assert!(acknowledged(&format!("{log}6 7.0\n"), 3, 7).is_err());
}

#[test]
fn observe_only_new_complete_sectors() -> Result<()> {
    let disk = tempfile::NamedTempFile::new()?;
    let file = disk.as_file();
    file.set_len(OFFSET + 512 * LIMIT as u64)?;
    assert!(Observer::start(disk.path(), "id", 1).is_err());
    let source = Observer::start(disk.path(), "id", 0)?;
    file.write_all_at(b"id-0\n", OFFSET)?;
    file.write_all_at(b"id-1\n", OFFSET + 512)?;
    let last = source.finish()?;
    assert_eq!(last.index, 1);
    assert!(Observer::start(disk.path(), "id", 0).is_err());
    assert!(Observer::start(disk.path(), "id", 2)?.finish().is_err());
    let target = Observer::start(disk.path(), "id", 2)?;
    file.write_all_at(b"id-2\n", OFFSET + 1024)?;
    file.write_all_at(b"id-3\n", OFFSET + 1536)?;
    let first = target.finish()?;
    assert_eq!(first.index, 2);
    let gap = visibility(last, first, 2)?;
    assert!(gap["max_ns"].as_u64().unwrap() >= gap["min_ns"].as_u64().unwrap());
    let torn = Observer::start(disk.path(), "id", 4)?;
    file.write_all_at(b"id-", OFFSET + 2048)?;
    assert!(torn.finish().is_err());
    Ok(())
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

#[test]
fn recovered_journal_checks_unrelated_sectors() -> Result<()> {
    let scratch = private_dir().tempdir()?;
    let path = scratch.path().join("disk");
    let disk = File::create_new(&path)?;
    disk.set_len(64 << 20)?;
    disk.write_all_at(b"id\n", 1 << 20)?;
    for n in 0..4 {
        disk.write_all_at(format!("id-{n}\n").as_bytes(), OFFSET + 512 * n)?;
    }
    let verify = || verify_journal(private_dir().tempdir()?.path(), &path, "id");
    assert_eq!(verify()?, 4);
    disk.write_all_at(b"x", (64 << 20) - 1)?;
    assert!(verify()
        .unwrap_err()
        .to_string()
        .contains("unexpected source writes"));
    Ok(())
}

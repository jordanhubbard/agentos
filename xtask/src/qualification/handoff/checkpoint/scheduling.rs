//! Linux host counters for the sole destination TCG CPU. No procfs reads
//! on the relay threads, and no guest memory or TCP payloads in this trace.
use super::*;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread::JoinHandle;

const LIMIT: usize = 4096;

// Only narrow the two trusted QEMU threads within the inherited lab mask.
pub(in super::super) fn place_vcpu(
    run: &Run,
    monitor: &mut Monitor,
    vm: &mut Process,
    board: &str,
) -> Result<()> {
    let mode = std::env::var("AOS_LIVE_VCPU_PAIR")?;
    let plan = super::super::super::vcpu_placement::Plan::parse(&mode)?;
    let core = plan.core(board)?;
    let tid = cpu_id(&monitor.call("query-cpus-fast", json!({}))?)?;
    let pid = vm.0.id();
    ensure!(
        pid != tid && vm.0.try_wait()?.is_none(),
        "need a separate live TCG thread"
    );
    let status = format!("/proc/{pid}/task/{tid}/status");
    let allowed = || -> Result<String> {
        Ok(fs::read_to_string(&status)?
            .lines()
            .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
            .context("no CPU affinity")?
            .trim()
            .to_owned())
    };
    let before = allowed()?;
    let mut event = json!({"phase":"vcpu-placement","board":board,"pid":pid,"tid":tid,"before":before,"mode":mode});
    if plan.check_siblings {
        let mut pairs = Vec::new();
        for cpu in 8..=11 {
            let path = format!("/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list");
            pairs.push(fs::read_to_string(path)?.trim().to_owned());
        }
        event["siblings"] = json!(pairs);
    }
    plan.verify_pool(&event)?;
    if let Some(index) = core {
        let thread = libc::pid_t::try_from(tid)?;
        // SAFETY: the initialized mask contains only a fixed in-range CPU.
        // QMP supplied this live child's TID, checked in its task directory.
        let rc = unsafe {
            let mut mask: libc::cpu_set_t = std::mem::zeroed();
            libc::CPU_SET(index, &mut mask);
            libc::sched_setaffinity(thread, std::mem::size_of_val(&mask), &mask)
        };
        if rc != 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    let after = allowed()?;
    ensure!(
        after == core.map_or_else(|| before.clone(), |v| v.to_string())
            && tid == cpu_id(&monitor.call("query-cpus-fast", json!({}))?)?,
        "vCPU placement changed"
    );
    event["after"] = json!(after);
    run.event(event)
}

fn cpu_id(cpus: &Value) -> Result<u32> {
    let [cpu] = cpus.as_array().context("expected QMP CPU list")?.as_slice() else {
        bail!("expected one receiver CPU")
    };
    ensure!(cpu["cpu-index"] == 0, "unexpected CPU index");
    let tid = u32::try_from(cpu["thread-id"].as_u64().context("missing CPU thread")?)?;
    ensure!(tid > 0, "invalid CPU thread");
    Ok(tid)
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
struct Reading {
    before_us: u128,
    after_us: u128,
    counters: [u64; 3],
}

fn parse(line: &str) -> Result<[u64; 3]> {
    let mut it = line.split_whitespace();
    let mut counters = [0; 3];
    for v in &mut counters {
        *v = it.next().context("short schedstat")?.parse()?;
    }
    ensure!(it.next().is_none(), "unknown schedstat layout");
    Ok(counters)
}

fn sample(file: &File, start: Instant) -> Result<Reading> {
    let mut buf = [0; 128];
    let before_us = start.elapsed().as_micros();
    let size = file.read_at(&mut buf, 0)?;
    let after_us = start.elapsed().as_micros();
    ensure!(
        size < buf.len() && buf[..size].ends_with(b"\n"),
        "incomplete schedstat"
    );
    Ok(Reading {
        before_us,
        after_us,
        counters: parse(std::str::from_utf8(&buf[..size])?)?,
    })
}

fn delta(a: Reading, b: Reading) -> Result<[u64; 3]> {
    let mut result = [0; 3];
    for (i, x) in result.iter_mut().enumerate() {
        *x = b.counters[i]
            .checked_sub(a.counters[i])
            .context("schedstat regressed")?;
    }
    Ok(result)
}

// Report counter deltas between samples outside the interval. Scheduler
// updates may be deferred. This is not an exact CPU-time decomposition.
fn window(samples: &[Reading], begin: u128, end: u128) -> Result<Value> {
    ensure!(begin <= end, "reversed interval");
    let a = *samples
        .iter()
        .rev()
        .find(|s| s.after_us <= begin)
        .context("no preceding sample")?;
    let b = *samples
        .iter()
        .find(|s| s.before_us >= end)
        .context("no following sample")?;
    let [run, wait, slices] = delta(a, b)?;
    Ok(
        json!({"from_us":begin,"to_us":end,"early_us":begin-a.before_us,"late_us":b.after_us-end,
        "cpu_ns":run,"runqueue_ns":wait,"timeslices":slices}),
    )
}

fn thread_ns() -> Result<u64> {
    let mut ts = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: ts is writable for this synchronous syscall.
    ensure!(
        unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut ts) } == 0,
        "thread clock unavailable"
    );
    Ok(ts.tv_sec as u64 * 1_000_000_000 + ts.tv_nsec as u64)
}

pub(super) struct Probe {
    stop: Option<Sender<()>>,
    task: Option<JoinHandle<Result<(Vec<Reading>, u64)>>>,
    pid: u32,
    tid: u32,
    allowed: String,
}

impl Probe {
    pub fn start(dst: &mut Node, start: Instant) -> Result<Self> {
        let tid = cpu_id(&dst.monitor.call("query-cpus-fast", json!({}))?)?;
        let pid = dst.vm.0.id();
        let path = PathBuf::from(format!("/proc/{pid}/task/{tid}"));
        let file = File::open(path.join("schedstat"))?;
        let allowed = fs::read_to_string(path.join("status"))?
            .lines()
            .find_map(|s| s.strip_prefix("Cpus_allowed_list:"))
            .context("no vCPU affinity")?
            .trim()
            .to_owned();
        ensure!(dst.vm.0.try_wait()?.is_none(), "receiver exited");
        let first = sample(&file, start)?;
        let (stop, rx) = channel();
        let task = std::thread::Builder::new()
            .name("receiver-cpu".into())
            .spawn(move || {
                let begin = thread_ns()?;
                let mut rows = Vec::with_capacity(LIMIT);
                rows.push(first);
                loop {
                    let done = !matches!(
                        rx.recv_timeout(Duration::from_millis(5)),
                        Err(RecvTimeoutError::Timeout)
                    );
                    ensure!(rows.len() < LIMIT, "receiver CPU trace full");
                    let next = sample(&file, start)?;
                    delta(*rows.last().unwrap(), next)?;
                    rows.push(next);
                    if done {
                        return Ok((rows, thread_ns()? - begin));
                    }
                }
            })?;
        Ok(Self {
            stop: Some(stop),
            task: Some(task),
            pid,
            tid,
            allowed,
        })
    }
    pub fn finish(mut self, run: &Run) -> Result<Trace> {
        self.stop.take();
        let (rows, cost) = self
            .task
            .take()
            .unwrap()
            .join()
            .map_err(|_| anyhow::anyhow!("CPU observer panicked"))??;
        fs::write(
            run.dir.join("receiver-cpu.json"),
            serde_json::to_vec(&rows)?,
        )?;
        Ok(Trace {
            rows,
            cost,
            pid: self.pid,
            tid: self.tid,
            allowed: self.allowed.clone(),
        })
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(task) = self.task.take() {
            let _ = task.join();
        }
    }
}

pub(super) struct Trace {
    rows: Vec<Reading>,
    cost: u64,
    pid: u32,
    tid: u32,
    allowed: String,
}
// Recompute timing windows from retained schedstat readings. PID, mask
// and sampler overhead are reported metadata, not attested measurements.
pub(in super::super::super) fn replay_cpu(dir: &Path, e: &Value) -> Result<Value> {
    let path = dir.join("receiver-cpu.json");
    let cpu = &e["receiver_cpu"];
    if cpu.is_null() {
        ensure!(!path.try_exists()?, "unreported receiver CPU trace");
        return Ok(Value::Null);
    }
    let file = File::open(path)?;
    ensure!(
        file.metadata()?.len() <= (LIMIT * 256) as u64,
        "oversized receiver CPU trace"
    );
    let rows: Vec<Reading> = serde_json::from_reader(file)?;
    ensure!(
        (2..=LIMIT).contains(&rows.len()),
        "invalid receiver CPU sample count"
    );
    for row in &rows {
        ensure!(row.before_us <= row.after_us, "reversed CPU sample");
    }
    for pair in rows.windows(2) {
        ensure!(
            pair[0].after_us <= pair[1].before_us,
            "overlapping CPU samples"
        );
        delta(pair[0], pair[1])?;
    }
    let trace = Trace {
        rows,
        cost: serde_json::from_value(cpu["observer_cpu_ns"].clone())?,
        pid: serde_json::from_value(cpu["pid"].clone())?,
        tid: serde_json::from_value(cpu["tid"].clone())?,
        allowed: cpu["allowed_at_start"]
            .as_str()
            .context("missing affinity")?
            .to_owned(),
    };
    ensure!(
        trace.pid > 0 && trace.tid > 0 && !trace.allowed.is_empty(),
        "invalid receiver CPU metadata"
    );
    let actual = trace.report(
        e["relay"]["submit_us"]
            .as_u64()
            .context("missing submission")?
            .into(),
        e["application_us"]
            .as_u64()
            .context("missing callback")?
            .into(),
        &e["relay"]["intervals_us"],
    )?;
    ensure!(actual == *cpu, "receiver CPU windows changed");
    Ok(actual)
}

impl Trace {
    pub fn report(&self, submit: u128, arrival: u128, intervals: &Value) -> Result<Value> {
        let interval = |s: &str| {
            intervals[s]
                .as_u64()
                .map(u128::from)
                .context("incomplete receiver intervals")
        };
        let first = submit + interval("submit_to_data")?;
        let last = first + interval("data_span")?;
        let syn = last + interval("last_data_to_syn")?;
        let ack = first + interval("first_data_to_ack")?;
        ensure!(ack <= syn && syn <= arrival, "invalid receiver boundaries");
        let tail = &intervals["download_tail"];
        let breakdown = if tail.is_null() {
            Value::Null
        } else {
            let span = |key: &str| {
                tail[key]
                    .as_u64()
                    .map(u128::from)
                    .context("invalid download interval")
            };
            let complete = last + span("last_to_ack")?;
            let fin = complete + span("ack_to_fin")?;
            ensure!(
                complete >= ack && fin + span("fin_to_syn")? == syn,
                "inconsistent download timeline"
            );
            json!({"last_ack":window(&self.rows,last,complete)?,
                   "ack_fin":window(&self.rows,complete,fin)?,
                   "fin_syn":window(&self.rows,fin,syn)?})
        };
        let gap = self
            .rows
            .windows(2)
            .map(|w| w[1].after_us - w[0].before_us)
            .max()
            .context("no probe readings")?;
        Ok(
            json!({"pid":self.pid,"tid":self.tid,"allowed_at_start":self.allowed,"samples":self.rows.len(),"observer_cpu_ns":self.cost,
            "max_sample_gap_us":gap,"submit_callback":window(&self.rows,submit,arrival)?,
            "data_ack":window(&self.rows,first,ack)?,"data_span":window(&self.rows,first,last)?,
            "last_syn":window(&self.rows,last,syn)?,"download_tail":breakdown,
            "syn_callback":window(&self.rows,syn,arrival)?}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_ambiguous_cpu_and_corrupt_readings() {
        let cpu = json!({"cpu-index":0,"thread-id":34});
        assert_eq!(cpu_id(&json!([cpu])).unwrap(), 34);
        for bad in [
            json!([]),
            json!([cpu, cpu]),
            json!([{"cpu-index":1,"thread-id":34}]),
            json!([{"cpu-index":0,"thread-id":0}]),
            json!([{"cpu-index":0,"thread-id":4294967296u64}]),
        ] {
            assert!(cpu_id(&bad).is_err());
        }
        assert_eq!(parse("23 1 7\n").unwrap(), [23, 1, 7]);
        for line in ["", "1 2", "1 2 -1", "1 2 3 4", "1 x 2"] {
            assert!(parse(line).is_err());
        }
    }

    #[test]
    fn use_outer_samples_and_reject_uncovered_or_regressing_counters() -> Result<()> {
        let row = |t: u64| Reading {
            before_us: t.into(),
            after_us: (t + 2).into(),
            counters: [100 * t, 5 * t, t],
        };
        let samples = [row(0), row(5), row(10), row(15)];
        let w = window(&samples, 6, 11)?;
        assert_eq!(
            w,
            json!({"from_us":6,"to_us":11,"early_us":6,"late_us":6,
            "cpu_ns":1500,"runqueue_ns":75,"timeslices":15})
        );
        assert!(window(&samples, 1, 9).is_err());
        assert!(window(&samples, 5, 16).is_err());
        assert!(window(&samples, 10, 5).is_err());
        for i in 0..3 {
            let mut bad = row(9);
            bad.counters[i] = 0;
            assert!(delta(row(5), bad).is_err());
        }
        let trace = Trace {
            rows: samples.into(),
            cost: 1,
            pid: 1,
            tid: 2,
            allowed: "0".into(),
        };
        let mut intervals =
            json!({"submit_to_data":1,"data_span":2,"first_data_to_ack":1,"last_data_to_syn":3});
        let report = trace.report(3, 14, &intervals)?;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("receiver-cpu.json");
        let mut evidence = json!({"receiver_cpu":report,"application_us":14,"relay":{"submit_us":3,"intervals_us":intervals}});
        assert!(replay_cpu(dir.path(), &evidence).is_err());
        fs::write(&path, serde_json::to_vec(&trace.rows)?)?;
        assert_eq!(replay_cpu(dir.path(), &evidence)?, report);
        evidence["receiver_cpu"]["last_syn"]["cpu_ns"] = json!(0);
        assert!(replay_cpu(dir.path(), &evidence).is_err());
        evidence["receiver_cpu"] = report.clone();
        let mut unordered = trace.rows.clone();
        unordered.swap(0, 1);
        fs::write(path, serde_json::to_vec(&unordered)?)?;
        assert!(replay_cpu(dir.path(), &evidence).is_err());
        assert_eq!(report["last_syn"]["from_us"], 6);
        assert_eq!(report["last_syn"]["to_us"], 9);
        assert!(report["download_tail"].is_null());
        intervals["download_tail"] = json!({"last_to_ack":1,"ack_to_fin":0,"fin_to_syn":2});
        let split = trace.report(3, 14, &intervals)?;
        assert_eq!(split["download_tail"]["fin_syn"]["from_us"], 7);
        assert_eq!(split["download_tail"]["fin_syn"]["to_us"], 9);
        intervals["download_tail"]["fin_to_syn"] = json!(3);
        assert!(trace.report(3, 14, &intervals).is_err());
        intervals["data_span"] = json!(10);
        assert!(trace.report(3, 14, &intervals).is_err());
        assert!(trace.report(3, 14, &Value::Null).is_err());
        Ok(())
    }
}

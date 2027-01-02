// SPDX-License-Identifier: BSD-2-Clause
//! Sample host CPU telemetry around the paired release disk's wire interval.
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Set {
    Shared,
    Split,
}
impl Set {
    pub(super) fn mask(self) -> &'static str {
        match self {
            Self::Shared => "16-23",
            Self::Split => "8,10,12,14",
        }
    }
    fn allows(self, cpu: u64) -> bool {
        match self {
            Self::Shared => (16..=23).contains(&cpu),
            Self::Split => matches!(cpu, 8 | 10 | 12 | 14),
        }
    }
}

fn masks(pid: u32, tid: u64) -> Result<Value> {
    Ok(
        json!({"leader":topology::affinity(&format!("/proc/{pid}/status"))?,
        "vcpu":topology::affinity(&format!("/proc/{pid}/task/{tid}/status"))?,
        "harness":topology::affinity("/proc/thread-self/status")?}),
    )
}

fn last_cpu(path: &Path) -> Result<u32> {
    // /proc/PID/task/TID/stat field 39, relative to state (field 3).
    Ok(fs::read_to_string(path)?
        .rsplit_once(')')
        .context("stat comm")?
        .1
        .split_whitespace()
        .nth(36)
        .context("last processor")?
        .parse()?)
}

pub(super) struct Probe {
    pid: u32,
    tid: u64,
    before: Value,
    rows: Vec<Value>,
}
impl Probe {
    pub(super) fn start(pid: u32) -> Result<Self> {
        let tid = installed_pair::arm_cpu(pid).context("TCG task")?["tid"]
            .as_u64()
            .context("tid")?;
        Ok(Self {
            pid,
            tid,
            before: masks(pid, tid)?,
            rows: vec![],
        })
    }
    pub(super) fn sample(&mut self, start: Instant) -> Result<()> {
        let now = start.elapsed().as_nanos();
        if self
            .rows
            .last()
            .is_some_and(|r| now < r["end"].as_u64().unwrap() as u128 + 8_000_000)
        {
            return Ok(());
        }
        let stat = PathBuf::from(format!("/proc/{}/task/{}/stat", self.pid, self.tid));
        let cpu = last_cpu(&stat)?;
        let khz = fs::read_to_string(format!(
            "/sys/devices/system/cpu/cpu{cpu}/cpufreq/cpuinfo_avg_freq"
        ))?
        .trim()
        .parse::<u64>()?;
        let next = last_cpu(&stat)?;
        self.rows.push(
            json!({"begin":now,"cpu":cpu,"khz":khz,"next":next,"end":start.elapsed().as_nanos()}),
        );
        Ok(())
    }
    pub(super) fn finish(self, out: &Path) -> Result<()> {
        fs::write(
            out.join("clock.json"),
            serde_json::to_vec_pretty(&json!({"pid":self.pid,"tid":self.tid,
            "before":self.before,"after":masks(self.pid,self.tid)?,"rows":self.rows}))?,
        )?;
        Ok(())
    }
}

#[test]
#[ignore = "paired release disk on Linux with CPU frequency telemetry"]
fn placement() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let set = match env::var("ARM_DISK_PROFILE")?.as_str() {
            "shared" => Set::Shared,
            "split" => Set::Split,
            _ => anyhow::bail!("unknown mask"),
        };
        ensure!(env::var_os("AOS_TEST_ADDRESS").is_none());
        fs::write(out.join("mode"), "disk-pc")?;
        trial(
            out,
            "release-uart",
            Some(topology::Trial {
                disk: true,
                paired: true,
                cpu: None,
                clocks: Some(set),
            }),
        )
    })
}

fn validate(set: Set, job: &Value, samples: &Value, clock: &Value) -> Result<Value> {
    let mask = set.mask();
    let expected = json!({"leader":mask,"vcpu":mask,"harness":Set::Shared.mask()});
    ensure!(
        clock["pid"] == job["arm_pid"]
            && clock["tid"] == job["before"]["tid"]
            && clock["tid"] == job["after"]["tid"]
    );
    ensure!(clock["before"] == expected && clock["after"] == expected);
    let rows = clock["rows"].as_array().context("frequency samples")?;
    let mut stable = vec![];
    let mut last = samples[0]["end_ns"].as_u64().context("third")?;
    let stop = samples[1]["sample_ns"].as_u64().context("fourth")?;
    for (i, row) in rows.iter().enumerate() {
        let get = |key: &str| row[key].as_u64().context("frequency field");
        let begin = get("begin")?;
        let end = get("end")?;
        ensure!(
            begin >= last && (i == 0 || begin - last >= 8_000_000) && end >= begin && end <= stop
        );
        last = end;
        let (cpu, next, khz) = (get("cpu")?, get("next")?, get("khz")?);
        ensure!(set.allows(cpu) && set.allows(next) && (1..=10_000_000).contains(&khz));
        if cpu == next {
            stable.push(khz);
        }
    }
    ensure!(stable.len() >= 10);
    stable.sort_unstable();
    Ok(
        json!({"stable":stable.len(),"moved":rows.len()-stable.len(),"median_khz":stable[stable.len()/2]}),
    )
}

fn evaluate_clock(root: &Path) -> Result<Value> {
    let order = [
        "shared", "split", "split", "shared", "split", "shared", "shared", "split",
    ];
    let mut report =
        topology::series_for(root, false, &["disk-pc"; 8], Some(&["release-uart"; 8]))?;
    for (i, label) in order.iter().enumerate() {
        let dir = root.join(format!("{}-release-uart", i + 1));
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let set = if *label == "shared" {
            Set::Shared
        } else {
            Set::Split
        };
        report["rows"][i]["frequency"] = validate(
            set,
            &read("arm-submission.json")?,
            &read("samples.json")?,
            &read("clock.json")?,
        )?;
    }
    disk::summarize(report, &order, ["shared", "split"])
}

#[test]
#[ignore = "eight fresh paired release disk trials"]
fn screen() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let summary = evaluate_clock(&root)?;
    fs::write(
        root.join("screen.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    ensure!(summary["passed"] == true, "paired placement screen missed");
    Ok(())
}

#[test]
fn replay_paired_clock() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/arm-disk-clock/live");
    let report = evaluate_clock(&root)?;
    ensure!(report == serde_json::from_slice::<Value>(&fs::read(root.join("screen.json"))?)?);
    let status = if report["passed"] == true {
        "0\n"
    } else {
        "2\n"
    };
    ensure!(fs::read_to_string(root.join("series.rc"))? == status);
    for (index, set, opposite) in [(1, Set::Shared, Set::Split), (2, Set::Split, Set::Shared)] {
        let dir = root.join(format!("{index}-release-uart"));
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let job = read("arm-submission.json")?;
        let samples = read("samples.json")?;
        let clock = read("clock.json")?;
        let check = |data: &Value| validate(set, &job, &samples, data);
        check(&clock)?;
        ensure!(validate(opposite, &job, &samples, &clock).is_err());
        for key in ["pid", "tid", "before", "after"] {
            let mut bad = clock.clone();
            bad[key] = Value::Null;
            ensure!(check(&bad).is_err());
        }
        for key in ["cpu", "next", "khz", "begin", "end"] {
            let mut bad = clock.clone();
            bad["rows"][0][key] = json!(0);
            ensure!(check(&bad).is_err());
        }
        let mut bad = clock.clone();
        bad["rows"][1]["begin"] = clock["rows"][0]["end"].clone();
        ensure!(check(&bad).is_err());
        let mut bad = clock.clone();
        bad["rows"].as_array_mut().unwrap().truncate(9);
        ensure!(check(&bad).is_err());
    }
    Ok(())
}

#[test]
fn stat_cpu_uses_processor_after_parenthesized_name() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let stat = dir.path().join("stat");
    let fields = (4..39).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    fs::write(&stat, format!("72 (CPU ) 0/TCG) R {fields} 17 40 41\n"))?;
    ensure!(last_cpu(&stat)? == 17);
    fs::write(&stat, format!("72 (short) R {fields}"))?;
    ensure!(last_cpu(&stat).is_err());
    Ok(())
}

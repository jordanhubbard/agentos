// SPDX-License-Identifier: BSD-2-Clause
//! A fresh manager and target for each topology. Never resume an installed journal.
use super::*;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy)]
pub(super) struct Trial {
    pub disk: bool,
    pub paired: bool,
    pub cpu: Option<u32>,
    pub clocks: Option<clock::Set>,
}
pub(super) fn affinity(path: &str) -> Result<String> {
    fs::read_to_string(path)?
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))
        .map(|s| s.trim().to_owned())
        .context("CPU mask")
}
fn first_allowed(mask: &str) -> Result<u32> {
    Ok(mask
        .split([',', '-'])
        .next()
        .context("empty affinity")?
        .parse()?)
}

#[test]
#[ignore = "private Arm and PC99 QEMU topology comparison"]
fn placement() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let mode = env::var("ARM_TOPOLOGY")?;
        let (disk, paired) = match mode.as_str() {
            "direct" => (false, false),
            "disk" => (true, false),
            "direct-pc" => (false, true),
            "disk-pc" => (true, true),
            _ => anyhow::bail!("unknown topology"),
        };
        ensure!(env::var_os("AOS_TEST_ADDRESS").is_none());
        fs::write(out.join("mode"), mode)?;
        let cpu = match env::var("ARM_TOPOLOGY_AFFINITY")?.as_str() {
            "first" => Some(first_allowed(&affinity("/proc/thread-self/status")?)?),
            "inherit" => None,
            _ => anyhow::bail!("unknown CPU mode"),
        };
        trial(
            out,
            "stock",
            Some(Trial {
                disk,
                paired,
                cpu,
                clocks: None,
            }),
        )
    })
}

pub(super) fn observe(
    out: &Path,
    dir: &Path,
    pid: u32,
    trial: Trial,
    submit: impl FnOnce() -> Result<()>,
) -> Result<()> {
    if let Some(core) = trial.cpu {
        let sample = installed_pair::arm_cpu(pid).context("TCG affinity unavailable")?;
        let tid = sample["tid"].as_u64().context("TCG tid")?;
        let inherited = affinity("/proc/thread-self/status")?;
        let effective = affinity(&format!("/proc/{pid}/task/{tid}/status"))?;
        ensure!(first_allowed(&inherited)? == core && effective == core.to_string());
        fs::write(
            out.join("affinity.json"),
            serde_json::to_vec_pretty(
                &json!({"pid":pid,"tid":tid,"allowed":inherited,"effective":effective}),
            )?,
        )?;
    }
    let mut clocks = trial.clocks.map(|_| clock::Probe::start(pid)).transpose()?;
    let tx = File::open(dir.join("control.tx"))?;
    ensure!(tx.metadata()?.len() == 0);
    let done = AtomicBool::new(false);
    let start = Instant::now();
    let (result, samples) = std::thread::scope(|scope| {
        let observer = scope.spawn(|| -> Result<Vec<Value>> {
            let mut rows = vec![];
            for threshold in [3 * 39, 4 * 39] {
                let mut last = 0;
                loop {
                    let time = start.elapsed().as_nanos();
                    let bytes = tx.metadata()?.len();
                    if bytes >= threshold {
                        let cpu = installed_pair::arm_cpu(pid);
                        rows.push(json!({
                            "previous_ns":last, "sample_ns":time,
                            "end_ns":start.elapsed().as_nanos(),"bytes":bytes,"cpu":cpu
                        }));
                        break;
                    }
                    if done.load(Ordering::Acquire) || start.elapsed().as_secs() >= 90 {
                        return Ok(rows);
                    }
                    if let Some(probe) =
                        clocks.as_mut().filter(|_| bytes == 117 && threshold == 156)
                    {
                        probe.sample(start)?;
                    }
                    last = time;
                    sleep(Duration::from_millis(2));
                }
            }
            Ok(rows)
        });
        let result = submit();
        done.store(true, Ordering::Release);
        (result, observer.join().unwrap())
    });
    let rows = samples?;
    if let Some(probe) = clocks {
        probe.finish(out)?;
    }
    fs::write(out.join("samples.json"), serde_json::to_vec_pretty(&rows)?)?;
    result?;
    ensure!(rows.len() == 2, "missing wire observations");
    Ok(())
}

pub(super) fn paired_result(out: &Path) -> Result<Value> {
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(out.join(name))?)?) };
    let pc = read("pc.json")?;
    let job = read("placement.json")?;
    let receipt = &job["receipt"];
    let arm = job["manager"].as_str().context("Arm manager")?;
    let submit = read("arm-submission.json")?;
    ensure!(pc["revoked"] == true && pc["duplicate_refused"] == true && pc["arm_manager"] == arm);
    ensure!(
        pc["placement"]["receipt"]["calls"] == 32 && pc["placement"]["receipt"]["retired"] == true
    );
    let pc_lookup = read("reconciled.json")?;
    ensure!(
        pc["placement"]["receipt"] == pc_lookup["receipt"]
            && pc["placement"]["manager"] == pc_lookup["manager"]
    );
    let request = receipt["request"].as_str().context("Arm request")?;
    ensure!(request.len() == 32 && request.bytes().all(|c| c.is_ascii_hexdigit()));
    ensure!(
        submit["diagnostic"]
            == format!("Arm submission MGMT_MANAGER={arm} MGMT_REQUEST={request}\n")
            && submit["stdout_bytes"] == fs::metadata(out.join("placement.json"))?.len()
    );
    ensure!(submit["boot"] == arm && submit["arm_pid"] == pc["arm_pid"] && submit["status"] == 0);
    ensure!(job["job"] == "arm-progress" && job["members"] == 2);
    ensure!(
        read("arm-reconciled.json")?
            == json!({"job":"arm-reconcile","manager":arm,"members":2,"receipt":receipt})
    );
    let wire = fs::read(out.join("control.tx"))?;
    ensure!(wire.len() == 234);
    primary::verify_progress(out, &wire)?;
    Ok(
        json!({"passed":true,"manager":arm,"pc":pc["placement"]["manager"],"after":receipt["after"],"before":receipt["before"],"elapsed_ns":submit["elapsed_ns"],"physical":false}),
    )
}

fn window(rows: &Value, submission: &Value) -> Result<Value> {
    let samples = rows.as_array().context("samples")?;
    ensure!(samples.len() == 2);
    let mut prior = 0;
    for (i, row) in samples.iter().enumerate() {
        let previous = row["previous_ns"].as_u64().context("previous poll")?;
        let sample = row["sample_ns"].as_u64().context("poll")?;
        let end = row["end_ns"].as_u64().context("sample end")?;
        ensure!(previous >= prior && previous < sample && sample <= end);
        ensure!(row["bytes"].as_u64().context("wire bytes")? == 117 + 39 * i as u64);
        prior = end;
    }
    let a = &samples[0]["cpu"];
    let b = &samples[1]["cpu"];
    let thread = a["tid"].as_u64().context("TCG thread")?;
    let mut delta = json!({});
    for key in ["cpu_ns", "wait_ns", "slices"] {
        let mut previous = 0;
        for r in [&submission["before"], a, b, &submission["after"]] {
            ensure!(r["thread"] == "CPU 0/TCG" && r["tid"] == thread);
            let value = r[key].as_u64().context("missing schedstat")?;
            ensure!(value >= previous);
            previous = value;
        }
        delta[key] = json!(b[key].as_u64().unwrap() - a[key].as_u64().unwrap());
    }
    delta["span_ns"] = json!(
        samples[1]["sample_ns"].as_u64().unwrap() - samples[0]["sample_ns"].as_u64().unwrap()
    );
    Ok(delta)
}

const ORDER: [&str; 8] = [
    "direct",
    "disk-pc",
    "disk",
    "direct-pc",
    "direct-pc",
    "disk",
    "disk-pc",
    "direct",
];

fn series(root: &Path, pinned: bool) -> Result<Value> {
    series_for(root, pinned, &ORDER, None)
}

pub(super) fn series_for(
    root: &Path,
    pinned: bool,
    order: &[&str],
    profiles: Option<&[&str]>,
) -> Result<Value> {
    if let Some(p) = profiles {
        ensure!(p.len() == order.len());
    }
    let mut managers = std::collections::BTreeSet::new();
    let mut rows = vec![];
    for (i, mode) in order.iter().enumerate() {
        let profile = profiles.map_or("stock", |p| p[i]);
        let name = format!(
            "{}-{}",
            i + 1,
            if profiles.is_some() { profile } else { *mode }
        );
        let dir = root.join(&name);
        ensure!(fs::read_to_string(dir.join("mode"))? == *mode);
        let paired = mode.ends_with("-pc");
        let serial = if dir.join("console.gz").try_exists()? {
            ensure!(!dir.join("console").try_exists()?);
            String::from_utf8(read_gzip_64k(&dir, "console.gz")?)?
        } else {
            fs::read_to_string(dir.join("console"))?
        };
        if profiles.is_none() {
            let (prior, _) = serial
                .split_once("AOS node management UART ready")
                .context("UART marker")?;
            ensure!(
                prior.matches("AOS payload matched").count()
                    == usize::from(mode.starts_with("disk"))
            );
        }
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let job = read("arm-submission.json")?;
        if profiles.is_some() {
            disk::verify(&serial, profile, &job, &read("launch.json")?)?;
        }
        if pinned {
            let mask = read("affinity.json")?;
            ensure!(mask["pid"] == job["arm_pid"] && mask["tid"] == job["before"]["tid"]);
            let first = first_allowed(mask["allowed"].as_str().context("allowed")?)?;
            ensure!(mask["effective"] == first.to_string());
        } else {
            ensure!(!dir.join("affinity.json").try_exists()?);
        }
        let boot = job["boot"].as_str().context("Arm boot")?;
        ensure!(boot.len() == 36 && managers.insert(boot.to_owned()));
        let result = read("result.json")?;
        let rc = fs::read_to_string(root.join(format!("{name}.rc")))?;
        let passed = rc == "0\n";
        let measured = if passed {
            let row = if paired {
                paired_result(&dir)?
            } else {
                measurement(&dir, "stock")?
            };
            ensure!(result == row);
            row
        } else {
            let lookup = read("arm-refusal.json")?;
            let id = lookup["request"].as_str().context("request")?;
            ensure!(
                id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && (paired || id == ID)
            );
            rejected(&dir, profile, id, &rc, &result)?
        };
        if paired {
            let pc = read("reconciled.json")?;
            if profiles.is_some() {
                let snapshot = if dir.join("pc.serial.gz").try_exists()? {
                    ensure!(!dir.join("pc.serial").try_exists()?);
                    read_gzip_64k(&dir, "pc.serial.gz")?
                } else {
                    fs::read(dir.join("pc.serial"))?
                };
                installed_pc::check_admission_console(&snapshot, &pc)?;
            }
            let manager = pc["manager"].as_str().context("pc manager")?;
            ensure!(manager.len() == 36 && managers.insert(manager.to_owned()));
            ensure!(
                pc["job"] == "pc99-reconcile"
                    && pc["members"] == 2
                    && pc["receipt"]["calls"] == 32
                    && pc["receipt"]["retired"] == true
            );
        }
        rows.push(json!({"mode":mode,"passed":passed,"before":measured["before"],"after":measured["after"],"elapsed_ns":measured["elapsed_ns"],"window":window(&read("samples.json")?,&job)?}));
    }
    Ok(json!({"passed":rows.iter().all(|r|r["passed"]==true),"rows":rows}))
}

#[test]
#[ignore = "recheck fresh topology outcomes"]
fn summarize() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let pinned = match env::var("ARM_TOPOLOGY_AFFINITY")?.as_str() {
        "first" => true,
        "inherit" => false,
        _ => anyhow::bail!("unknown mode"),
    };
    let report = series(&root, pinned)?;
    fs::write(
        root.join("summary.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    ensure!(
        report["passed"] == true,
        "incomplete topology qualification"
    );
    Ok(())
}

fn compare(inherited: &Value, fixed: &Value) -> Result<Value> {
    let mut modes = vec![];
    for mode in &ORDER[..4] {
        let stats = |series: &Value| -> Result<(u64, u64)> {
            let rows: Vec<_> = series["rows"]
                .as_array()
                .context("series")?
                .iter()
                .filter(|r| r["mode"] == *mode)
                .collect();
            ensure!(rows.len() == 2);
            let metric = |i: usize, k: &str| rows[i][k].as_u64().context("missing metric");
            Ok((
                metric(0, "after")?.min(metric(1, "after")?),
                metric(0, "elapsed_ns")?.max(metric(1, "elapsed_ns")?),
            ))
        };
        let (a, b) = stats(inherited)?;
        let (c, d) = stats(fixed)?;
        modes.push(json!({"mode":mode,"minimum_after":[a,c],"maximum_elapsed_ns":[b,d],"improved":c>a && d<=b}));
    }
    Ok(
        json!({"passed":fixed["passed"]==true && modes.iter().all(|row|row["improved"]==true),"modes":modes}),
    )
}

#[test]
#[ignore = "compare two independently captured sets"]
fn comparison() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let verdict = compare(
        &series(&root.join("live"), false)?,
        &series(&root.join("fixed"), true)?,
    )?;
    println!("{}", serde_json::to_string(&verdict)?);
    ensure!(verdict["passed"] == true, "affinity criteria missed");
    Ok(())
}

#[test]
fn replay() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-progress-topology");
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(root.join(name))?)?) };
    let a = series(&root.join("live"), false)?;
    let b = series(&root.join("fixed"), true)?;
    ensure!(a == read("live/summary.json")? && b == read("fixed/summary.json")?);
    ensure!(
        series(&root.join("live"), true).is_err() && series(&root.join("fixed"), false).is_err()
    );
    let verdict = compare(&a, &b)?;
    ensure!(verdict == read("comparison.json")? && verdict["passed"] == false);
    let rows = read("live/1-direct/samples.json")?;
    let job = read("live/1-direct/arm-submission.json")?;
    for key in ["tid", "cpu_ns", "slices", "wait_ns"] {
        let mut altered = rows.clone();
        altered[1]["cpu"][key] = json!(0);
        ensure!(window(&altered, &job).is_err());
    }
    let mut late = rows.clone();
    late[0]["bytes"] = json!(156);
    ensure!(window(&late, &job).is_err());
    let mut reversed = rows;
    reversed.as_array_mut().unwrap().reverse();
    ensure!(window(&reversed, &job).is_err());
    Ok(())
}

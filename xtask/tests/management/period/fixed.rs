// SPDX-License-Identifier: BSD-2-Clause
//! Private CPU sets on the recorded Linux lab machine only.
use super::*;
pub(super) const MANAGER: &str = "0,2,4,6";

pub(super) fn minimum(profile: &str) -> Option<u32> {
    match profile {
        "util-0" => Some(0),
        "util-1024" => Some(1024),
        _ => None,
    }
}

pub(super) fn mask(profile: &str) -> Option<&'static str> {
    match profile {
        "set-a" => Some("16-19"),
        "set-b" | "tcg-multi" | "tcg-single" | "util-0" | "util-1024" => Some("8,10,12,14"),
        _ => None,
    }
}

fn effective(raw: &str, field: &str) -> Result<u32> {
    let mut values = raw
        .lines()
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim() == field);
    let value = values
        .next()
        .context("missing scheduler field")?
        .1
        .trim()
        .parse()?;
    ensure!(values.next().is_none(), "duplicate scheduler field");
    Ok(value)
}

fn tasks(pid: u32, observe: bool) -> Result<Value> {
    let mut tasks = serde_json::Map::new();
    let mut clamps = serde_json::Map::new();
    for entry in fs::read_dir(format!("/proc/{pid}/task"))? {
        let path = entry?.path();
        let tid = path.file_name().context("task")?.to_str().context("tid")?;
        let status = path.join("status");
        let allowed = topology::affinity(status.to_str().context("status")?)?;
        if observe {
            let sched = fs::read_to_string(path.join("sched"))?;
            clamps.insert(
                tid.into(),
                json!([
                    effective(&sched, "effective uclamp.min")?,
                    effective(&sched, "effective uclamp.max")?
                ]),
            );
        }
        tasks.insert(tid.into(), json!(allowed));
    }
    let mut row = json!({"pid":pid,"tasks":tasks});
    if observe {
        row["effective"] = Value::Object(clamps);
    }
    Ok(row)
}

pub(super) fn capture(
    out: &Path,
    manager: u32,
    target: u32,
    boot: &str,
    profile: &str,
    submit: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let snapshot = || -> Result<Value> {
        let observe = minimum(profile).is_some();
        Ok(
            json!({"manager":tasks(manager,observe)?,"target":tasks(target,observe)?,
            "harness":topology::affinity("/proc/thread-self/status")?}),
        )
    };
    let before = snapshot()?;
    let result = submit();
    let after = snapshot()?;
    fs::write(
        out.join("masks.json"),
        serde_json::to_vec_pretty(&json!({"boot":boot,"before":before,"after":after}))?,
    )?;
    result
}

fn validate(samples: &Value, job: &Value, profile: &str) -> Result<()> {
    let arm = mask(profile).context("profile")?;
    let pid = job["arm_pid"].as_u64().context("target pid")?;
    let tid = job["before"]["tid"].as_u64().context("TCG thread")?;
    ensure!(samples["boot"] == job["boot"] && tid > 1 && tid != pid && job["after"]["tid"] == tid);
    let admin = samples["before"]["manager"]["pid"]
        .as_u64()
        .context("manager PID")?;
    ensure!(admin > 1 && admin != pid && admin != tid);
    for phase in ["before", "after"] {
        let snapshot = &samples[phase];
        ensure!(snapshot["harness"] == MANAGER);
        for (name, leader, expected) in [("manager", admin, MANAGER), ("target", pid, arm)] {
            let node = &snapshot[name];
            let threads = node["tasks"].as_object().context("thread list")?;
            if let Some(min) = minimum(profile) {
                let expected = json!([if name == "target" { min } else { 0 }, 1024]);
                let clamps = node["effective"].as_object().context("missing clamps")?;
                ensure!(
                    clamps.len() == threads.len()
                        && threads.keys().all(|tid| clamps.get(tid) == Some(&expected)),
                    "unexpected {name} effective clamp {phase}"
                );
            }
            ensure!(
                node["pid"] == leader
                    && threads.len() >= 2
                    && threads.contains_key(&leader.to_string())
                    && threads.iter().all(|(id, m)| id
                        .parse::<u32>()
                        .is_ok_and(|n| n > 1 && n.to_string() == *id)
                        && m == expected),
                "unexpected {name} mask {phase}"
            );
        }
        let target = snapshot["target"]["tasks"].as_object().unwrap();
        ensure!(
            target.contains_key(&tid.to_string())
                && snapshot["manager"]["tasks"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .all(|k| !target.contains_key(k))
        );
    }
    Ok(())
}

pub(super) fn verify(dir: &Path, profile: &str, job: &Value) -> Result<()> {
    let samples = serde_json::from_slice(&fs::read(dir.join("masks.json"))?)?;
    validate(&samples, job, profile)
}

#[test]
fn replay_fixed_manager() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-fixed-manager/live");
    let summary = evaluate(&root, "set-b")?;
    let expected: Value = serde_json::from_slice(&fs::read(root.join("screen.json"))?)?;
    ensure!(summary == expected);
    let status = fs::read_to_string(root.join("series.rc"))?;
    ensure!(
        status
            == if summary["passed"] == true {
                "0\n"
            } else {
                "2\n"
            }
    );
    for (name, profile, opposite) in [("1-set-a", "set-a", "set-b"), ("2-set-b", "set-b", "set-a")]
    {
        let read = |file: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(
                root.join(name).join(file),
            )?)?)
        };
        let job = read("arm-submission.json")?;
        let samples = read("masks.json")?;
        validate(&samples, &job, profile)?;
        ensure!(validate(&samples, &job, opposite).is_err());
        let tid = job["before"]["tid"].to_string();
        for phase in ["before", "after"] {
            let mut changed = samples.clone();
            changed[phase]["harness"] = json!("0-3");
            ensure!(validate(&changed, &job, profile).is_err());
            let mut changed = samples.clone();
            changed[phase]["target"]["tasks"][&tid] = json!(MANAGER);
            ensure!(validate(&changed, &job, profile).is_err());
            let mut changed = samples.clone();
            changed[phase]["target"]["tasks"]
                .as_object_mut()
                .unwrap()
                .remove(&tid);
            ensure!(validate(&changed, &job, profile).is_err());
            for role in ["manager", "target"] {
                let mut changed = samples.clone();
                let leader = changed[phase][role]["pid"].to_string();
                changed[phase][role]["tasks"][leader] = json!("0-31");
                ensure!(validate(&changed, &job, profile).is_err());
            }
        }
        let mut stale = samples;
        stale["boot"] = Value::Null;
        ensure!(validate(&stale, &job, profile).is_err());
    }
    Ok(())
}

#[test]
fn scheduler_fields_require_one_effective_value() -> Result<()> {
    let field = "effective uclamp.min";
    let raw = "uclamp.min : 0\n effective uclamp.min : 1024\n";
    ensure!(effective(raw, field)? == 1024);
    for bad in [
        "uclamp.min : 0",
        "effective uclamp.min : unknown",
        &raw.repeat(2),
    ] {
        ensure!(effective(bad, field).is_err());
    }
    Ok(())
}

#[test]
fn replay_util() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan02/arm-tcg-util/live");
    let read = |file: &Path| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(file)?)?) };
    let summary = evaluate(&root, "util-1024")?;
    ensure!(summary == read(&root.join("screen.json"))?);
    ensure!(summary["passed"] == false && summary["passes"] == json!([0, 0]));
    ensure!(fs::read_to_string(root.join("series.rc"))? == "2\n");
    for (name, profile, opposite) in [
        ("1-util-0", "util-0", "util-1024"),
        ("2-util-1024", "util-1024", "util-0"),
    ] {
        let dir = root.join(name);
        let job = read(&dir.join("arm-submission.json"))?;
        let samples = read(&dir.join("masks.json"))?;
        ensure!(validate(&samples, &job, opposite).is_err());
        for phase in ["before", "after"] {
            for role in ["manager", "target"] {
                let id = if role == "manager" {
                    samples[phase][role]["pid"].to_string()
                } else {
                    job[phase]["tid"].to_string()
                };
                for field in 0..2 {
                    let mut changed = samples.clone();
                    changed[phase][role]["effective"][&id][field] = json!(512);
                    ensure!(validate(&changed, &job, profile).is_err());
                }
                let mut changed = samples.clone();
                let map = changed[phase][role]["effective"].as_object_mut().unwrap();
                let removed = map.remove(&id).unwrap();
                ensure!(validate(&changed, &job, profile).is_err());
                changed[phase][role]["effective"]["99999999"] = removed;
                ensure!(validate(&changed, &job, profile).is_err());
            }
        }
    }
    Ok(())
}

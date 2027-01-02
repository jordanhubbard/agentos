// SPDX-License-Identifier: BSD-2-Clause
//! Cold boot after both managers die. Only the operator journal outlives the jobs.
use super::*;
use anyhow::Context;
use serde_json::Value;

pub(super) struct Prior<'a> {
    pub root: &'a Path,
    pub source: Previous<'a>,
}

pub(super) enum Previous<'a> {
    InProcess {
        keys: &'a Path,
    },
    Saved {
        last: &'a Path,
        output: &'a Path,
        runtime: Option<Duration>,
    },
}

fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_str(&saved::text(path)?)?)
}

pub(super) fn place(root: &Path, pool: &Value, job: &str) -> Command {
    place_command(
        Command::new(env!("CARGO_BIN_EXE_agentos-place")),
        root,
        pool,
        job,
    )
}

pub(super) fn place_command(mut cmd: Command, root: &Path, pool: &Value, job: &str) -> Command {
    cmd.arg(job)
        .env_remove("MGMT_ENROLLMENT")
        .env_remove("MGMT_HOST_SHA256")
        .env_remove("MGMT_LOOPBACK_PORT")
        .env("MGMT_POOL", pool.to_string())
        .env_remove("MGMT_MANAGER")
        .env_remove("MGMT_REQUEST")
        .env("MGMT_JOURNAL", root.join("journal"));
    cmd
}

// A fenced short job has a reservation, never a completion receipt.
pub(super) struct Witness {
    pub manager: String,
    pub request: String,
    pub receipt: Option<Value>,
}

pub(super) fn witness(dir: &Path, name: &str) -> Result<Witness> {
    let (manager, request, receipt) =
        if name == "arm-reconciled.json" && saved::progress::present(dir)? {
            let fence = saved::progress::receipt(dir)?;
            let refusal = &fence["refusal"];
            (refusal["boot"].clone(), refusal["request"].clone(), None)
        } else {
            let entry = read_json(&dir.join(name))?;
            (
                entry["manager"].clone(),
                entry["receipt"]["request"].clone(),
                Some(entry["receipt"].clone()),
            )
        };
    Ok(Witness {
        manager: manager.as_str().context("manager")?.into(),
        request: request.as_str().context("request")?.into(),
        receipt,
    })
}

impl Witness {
    fn challenges(&self, dir: &Path, pending: &str) -> Result<Vec<(String, &'static str)>> {
        let completed = if self.receipt.is_some() {
            self.request.clone()
        } else {
            // Keep testing a real completed ID even after consecutive failures.
            let initial = read_json(
                &dir.parent()
                    .context("pair root")?
                    .join("arm-reconciled.json"),
            )?;
            initial["receipt"]["request"]
                .as_str()
                .context("installation request")?
                .to_owned()
        };
        let mut cases = vec![
            (self.request.clone(), "stale manager boot"),
            (completed, "request already completed"),
            (pending.repeat(32), "request reservation unavailable"),
        ];
        if self.receipt.is_none() {
            cases.push((self.request.clone(), "request reservation unavailable"));
        }
        Ok(cases)
    }
}

impl Prior<'_> {
    pub fn challenge(&self, pool: &Value, pc: &Client, arm: &Client) -> Result<()> {
        let (last, output) = match self.source {
            Previous::InProcess { .. } => (self.root, self.root),
            Previous::Saved { last, output, .. } => (last, output),
        };
        let mut events = File::create_new(output.join("challenges.jsonl"))?;
        for (index, node, key, name, job, pending) in [
            (
                0,
                arm,
                "arm-runtime.key",
                "arm-reconciled.json",
                "arm-progress",
                "a",
            ),
            (
                1,
                pc,
                "runtime.key",
                "reconciled.json",
                "pc99-survivor",
                "b",
            ),
        ] {
            if let Previous::InProcess { keys } = self.source {
                node.deny(&keys.join(key), "Permission denied")?;
            }
            let prior = witness(last, name)?;
            let retired = &prior.manager;
            ensure!(pool[0]["boot"] != *retired && pool[1]["boot"] != *retired);
            let mut stale = pool.clone();
            stale[index]["boot"] = json!(retired);
            for (i, (request, reason)) in prior.challenges(last, pending)?.into_iter().enumerate() {
                let members = if i == 0 { &stale } else { pool };
                let reply = place(self.root, members, job)
                    .env("MGMT_REQUEST", &request)
                    .output()?;
                let error = String::from_utf8(reply.stderr)?;
                ensure!(
                    reply.status.code() == Some(1)
                        && reply.stdout.is_empty()
                        && error.contains(reason),
                    "{job} expected {reason}, got {error}"
                );
                writeln!(
                    events,
                    "{}",
                    json!({"job":job,"retired":retired,"current":pool[index]["boot"],"presented":members[index]["boot"],"request":request,"reason":reason,"stderr":error})
                )?;
            }
        }
        Ok(())
    }
}

fn validate(root: &Path, rows: &Value) -> Result<()> {
    let old = read_json(&root.join("inventory.json"))?;
    let old = old.as_array().context("missing original inventory")?;
    let rows = rows.as_array().context("missing recovered inventory")?;
    ensure!(old.len() == 4 && rows.len() == 6 && old.iter().all(|item| rows.contains(item)));
    let mut managers = std::collections::BTreeSet::new();
    for (job, witness) in [
        ("arm-progress", "arm-reconciled.json"),
        ("pc99-survivor", "reconciled.json"),
    ] {
        for dir in [root.to_owned(), root.join("restart")] {
            let live = read_json(&dir.join(witness))?;
            let boot = live["manager"].as_str().context("manager")?;
            let id = live["receipt"]["request"].as_str().context("request")?;
            ensure!(managers.insert(boot.to_owned()));
            let record = json!({"historical":true,"intent":{"version":1,"job":job,"manager":boot,"request":id},"receipt":live["receipt"]});
            ensure!(
                rows.contains(&record) && old.contains(&record) == (dir == root),
                "lost or reused {job} record"
            );
        }
    }
    Ok(())
}

pub(super) fn finish(root: &Path) -> Result<()> {
    let output = place(root, &Value::Null, "journal-list")
        .env_remove("MGMT_POOL")
        .output()?;
    let rows: Value = serde_json::from_str(&ok(output)?)?;
    validate(root, &rows)?;
    fs::write(
        root.join("restart/inventory.json"),
        serde_json::to_vec_pretty(&rows)?,
    )?;
    Ok(())
}

fn check_challenges(root: &Path, events: &[Value]) -> Result<()> {
    verify_challenges(root, &root.join("restart"), events)
}
pub(super) fn verify_challenges(root: &Path, next: &Path, events: &[Value]) -> Result<()> {
    let mut events = events.iter();
    for (job, name, pending) in [
        ("arm-progress", "arm-reconciled.json", "a"),
        ("pc99-survivor", "reconciled.json", "b"),
    ] {
        let old = witness(root, name)?;
        let new = witness(next, name)?;
        for (i, (id, why)) in old.challenges(root, pending)?.into_iter().enumerate() {
            let event = events.next().context("missing challenge")?;
            ensure!(
                event["job"] == job
                    && event["reason"] == why
                    && event["stderr"]
                        .as_str()
                        .is_some_and(|msg| msg.contains(why))
                    && event["retired"] == old.manager
                    && event["current"] == new.manager
                    && event["presented"]
                        == if i == 0 {
                            old.manager.as_str()
                        } else {
                            new.manager.as_str()
                        }
                    && event["request"] == id,
                "bad {job} restart challenge {i}"
            );
        }
    }
    ensure!(events.next().is_none());
    Ok(())
}

#[test]
fn replay() -> Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/usb-restart");
    let mut boots = std::collections::BTreeSet::new();
    for name in ["cold", "plain", "../arm-control-queue/fence"] {
        let root = base.join(name);
        for stage in ["arm-runtime", "pc-runtime"] {
            ensure!(read_json(&root.join(format!("{stage}.exit")))?["signal"] == libc::SIGKILL);
        }
        let disks = fs::read_to_string(root.join("disk-identity.jsonl"))?;
        let phases = ["before", "after", "restart-before", "restart-after"];
        usb_boot::check_disk_phases(&disks, &phases)?;
        ensure!(
            usb_boot::check_disk_phases(&disks.replace("restart-after", "after"), &phases).is_err()
        );
        let mut events: Vec<Value> = fs::read_to_string(root.join("challenges.jsonl"))?
            .lines()
            .map(serde_json::from_str)
            .collect::<std::result::Result<_, _>>()?;
        check_challenges(&root, &events)?;
        events[1]["presented"] = events[1]["retired"].clone();
        ensure!(check_challenges(&root, &events).is_err());

        let scratch = tempfile::tempdir()?;
        let dir = scratch.path().join("journal");
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        history::copy_records(&root, &dir)?;
        let listing = || {
            place(scratch.path(), &Value::Null, "journal-list")
                .env_remove("MGMT_POOL")
                .output()
        };
        let mut rows: Value = serde_json::from_str(&ok(listing()?)?)?;
        ensure!(rows == read_json(&root.join("restart/inventory.json"))?);
        validate(&root, &rows)?;
        for item in rows.as_array().context("missing inventory")? {
            if item["historical"] == true {
                ensure!(boots.insert(
                    item["intent"]["manager"]
                        .as_str()
                        .context("missing boot")?
                        .to_owned()
                ));
            }
        }
        let id = rows
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["historical"] == true)
            .context("missing receipt")?["intent"]["request"]
            .as_str()
            .context("missing id")?;
        fs::write(dir.join(format!("{id}.done")), b"{}")?;
        let bad = listing()?;
        ensure!(bad.status.code() == Some(1) && bad.stdout.is_empty());
        rows[0]["intent"]["manager"] = Value::Null;
        ensure!(validate(&root, &rows).is_err());
    }
    ensure!(boots.len() == 12);
    Ok(())
}

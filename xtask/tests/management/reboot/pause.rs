// SPDX-License-Identifier: BSD-2-Clause
//! Separate coordinated VM suspension from an abrupt process stall.
//! Observe only after the normal STATUS verdict. Never replay a request.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::io::Read;

pub(super) struct Trial {
    dir: PathBuf,
    coordinated: bool,
    pub(super) stopped: Option<Instant>,
    pub(super) resume: Option<Instant>,
    states: Vec<Value>,
}

impl Trial {
    pub(super) fn mode(observe: bool) -> Result<Option<bool>> {
        let Some(mode) = env::var_os("AOS_PAUSE_TRIAL") else {
            return Ok(None);
        };
        ensure!(
            observe && (mode == "abrupt" || mode == "coordinated"),
            "requires Arm flags and explicit suspension mode"
        );
        Ok(Some(mode == "coordinated"))
    }

    pub(super) fn new(cmd: &Command, observe: bool) -> Result<Option<Self>> {
        let Some(coordinated) = Self::mode(observe)? else {
            return Ok(None);
        };
        Ok(Some(Self {
            dir: cmd
                .get_current_dir()
                .context("no private VM directory")?
                .to_owned(),
            coordinated,
            stopped: None,
            resume: None,
            states: Vec::new(),
        }))
    }

    fn transition(&mut self, action: &str, from: &str, to: &str) -> Result<()> {
        if !self.coordinated {
            return Ok(());
        }
        let mut read = qmp_reader(&self.dir, true)?;
        for state in [from, to] {
            if state == to {
                read(Some(json!({"execute":action})))?;
            }
            let status = read(Some(json!({"execute":"query-status"})))?;
            ensure!(
                status["status"] == state && status["running"] == (state == "running"),
                "unexpected VM state {status}"
            );
            self.states.push(status);
        }
        Ok(())
    }

    pub(super) fn before_stop(&mut self) -> Result<()> {
        self.transition("stop", "running", "paused")
    }
    pub(super) fn after_resume(&mut self) -> Result<()> {
        self.transition("cont", "paused", "running")
    }

    pub(super) fn finish(&self, out: &Path) -> Result<()> {
        let resume = self.resume.context("no SIGCONT")?;
        let stopped = self.stopped.context("not stopped")?;
        let held = resume.duration_since(stopped).as_micros();
        let verdict = fs::read(out.join("control.tx"))?;
        let count = tx::compare(out, &verdict)?;
        let mut last_missing = None;
        let mut completed = None;
        if count == 0 {
            let log = self.dir.join("control.tx");
            let deadline = resume + Duration::from_secs(105);
            while Instant::now() < deadline {
                let before = resume.elapsed().as_micros();
                let mut sent = Vec::new();
                File::open(&log)?.take(625).read_to_end(&mut sent)?;
                let after = resume.elapsed().as_micros();
                ensure!(sent.starts_with(&verdict));
                if tx::compare(out, &sent)? == 39 {
                    completed = Some(after);
                    fs::write(out.join("delayed.tx"), sent)?;
                    break;
                }
                last_missing = Some(before);
                sleep(Duration::from_millis(100));
            }
        }
        fs::write(
            out.join("pause.json"),
            serde_json::to_vec_pretty(&json!({
                "coordinated":self.coordinated,"states":self.states,
                "held_us":held,"at_verdict":count,"last_incomplete_us":last_missing,
                "complete_by_us":completed
            }))?,
        )?;
        Ok(())
    }
}

#[cfg(test)]
pub(super) fn check(row: &Value, coordinated: bool, expected: usize) -> Result<()> {
    ensure!(row["coordinated"] == coordinated && row["at_verdict"] == expected);
    let held = row["held_us"].as_u64().context("missing interval")?;
    ensure!(held >= 4_000_000 && held < 8_000_000);
    let states = row["states"].as_array().context("missing state sequence")?;
    if coordinated {
        ensure!(states.len() == 4);
        for (s, expected) in states
            .iter()
            .zip(["running", "paused", "paused", "running"])
        {
            ensure!(s["status"] == expected && s["running"] == (expected == "running"));
        }
    } else {
        ensure!(states.is_empty())
    }
    if expected == 39 {
        ensure!(
            row.get("last_incomplete_us") == Some(&Value::Null)
                && row.get("complete_by_us") == Some(&Value::Null)
        );
    } else {
        let lower = row["last_incomplete_us"]
            .as_u64()
            .context("missing lower sample")?;
        let upper = row["complete_by_us"]
            .as_u64()
            .context("missing upper sample")?;
        ensure!(expected == 0 && lower >= 3_000_000 && lower < upper && upper <= 105_000_000);
    }
    Ok(())
}

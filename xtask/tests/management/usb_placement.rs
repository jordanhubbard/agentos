// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::os::unix::fs::DirBuilderExt;

#[test]
#[ignore = "one Arm job via private SSH setup and operator journal"]
fn submit() -> Result<()> {
    exercise_mode(Mode::Submit)
}

#[test]
#[ignore = "interrupt journal publication after the real Arm submission"]
fn interrupted() -> Result<()> {
    exercise_mode(Mode::Interrupt)
}

#[test]
#[ignore = "submit directly from private installer enrollment"]
fn enrolled() -> Result<()> {
    exercise_mode(Mode::Enrolled)
}

#[test]
#[ignore = "external client kit and private setup without COM1"]
fn portable() -> Result<()> {
    exercise_mode(Mode::Portable)
}

#[test]
#[ignore = "external client kit and interrupted journal without COM1"]
fn recovery() -> Result<()> {
    exercise_mode(Mode::Recovery)
}

fn station(dir: &Path, c: &Client, out: &Path) -> Result<String> {
    ensure!(dir.is_absolute() && dir.canonicalize()? == dir);
    let manifest = ok(Command::new("/usr/bin/sha256sum")
        .current_dir(dir)
        .args(["--strict", "-c", "SHA256SUMS"])
        .output()?)?;
    ensure!(manifest == "LICENSE: OK\nSTART.md: OK\nagentos-place: OK\nagentos-ssh: OK\n");
    fs::copy(dir.join("SHA256SUMS"), out.join("clients.sha256"))?;
    let status = ok(Command::new("/usr/bin/timeout")
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .args(["12", "./agentos-ssh", "--loopback", &c.port.to_string()])
        .arg(env::var("INSTALLER_OUT")?)
        .arg(env::var("INSTALLER_HOST_SHA256")?)
        .arg("status")
        .output()?)?;
    ensure!(
        status == format!("{}\n", management_boot(c)?),
        "operator boot mismatch"
    );
    fs::write(out.join("status"), &status)?;
    Ok(status.trim_end().to_owned())
}

pub(super) struct Session<'a> {
    out: &'a Path,
    boot: String,
    pool: Value,
    enrolled: bool,
    tools: Option<PathBuf>,
}

fn refused(cmd: &mut Command, reason: &str) -> Result<()> {
    let r = cmd.output()?;
    ensure!(
        r.status.code() == Some(1)
            && r.stdout.is_empty()
            && String::from_utf8_lossy(&r.stderr).contains(reason),
        "{reason}: {r:?}"
    );
    println!("refused {reason}");
    Ok(())
}

impl<'a> Session<'a> {
    pub(super) fn new(out: &'a Path, c: &Client, mode: Mode) -> Result<Self> {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(out.join("journal"))?;
        let tools = if matches!(mode, Mode::Portable | Mode::Recovery) {
            Some(PathBuf::from(env::var("OPERATOR_DIR")?))
        } else {
            None
        };
        let enrolled = tools.is_some() || mode == Mode::Enrolled;
        let boot = match &tools {
            Some(dir) => station(dir, c, out)?,
            None => management_boot(c)?,
        };
        let member = addressed::member(None, c, &boot);
        let mut offline = member.clone();
        offline["boot"] = json!("00000000-0000-0000-0000-000000000000");
        offline["port"] = json!(1);
        // Named dispatch must never consult or fall back to the first member.
        Ok(Self {
            out,
            boot,
            pool: json!([offline, member]),
            enrolled,
            tools,
        })
    }

    fn pool_command(&self, job: &str) -> Command {
        let mut cmd = match &self.tools {
            None => restart::place(self.out, &self.pool, job),
            Some(dir) => {
                let mut cmd = Command::new(dir.join("agentos-place"));
                cmd.current_dir(dir)
                    .env_clear()
                    .env("PATH", "/usr/bin:/bin");
                restart::place_command(cmd, self.out, &self.pool, job)
            }
        };
        cmd.env("MGMT_MANAGER", &self.boot)
            .env("MGMT_REQUEST", ID)
            .env("MGMT_USB_SERIAL", "AOS-LAB");
        cmd
    }

    fn command(&self, job: &str) -> Command {
        let mut cmd = self.pool_command(job);
        if self.enrolled && matches!(job, "usb-progress" | "usb-reconcile") {
            cmd.env_remove("MGMT_POOL")
                .env("MGMT_ENROLLMENT", env::var("INSTALLER_OUT").unwrap())
                .env(
                    "MGMT_HOST_SHA256",
                    env::var("INSTALLER_HOST_SHA256").unwrap(),
                )
                .env("MGMT_LOOPBACK_PORT", self.pool[1]["port"].to_string());
        }
        cmd
    }

    fn check_enrollment(&self) -> Result<()> {
        let cmd = || self.command("usb-progress");
        refused(
            cmd().env("MGMT_POOL", self.pool.to_string()),
            "ambiguous USB inventory",
        )?;
        refused(
            cmd().env_remove("MGMT_HOST_SHA256"),
            "MGMT_HOST_SHA256 required",
        )?;
        refused(
            cmd().env_remove("MGMT_ENROLLMENT"),
            "MGMT_ENROLLMENT required",
        )?;
        refused(
            cmd().env("MGMT_HOST_SHA256", "0".repeat(64)),
            "host.pub digest mismatch",
        )?;
        refused(cmd().env("MGMT_LOOPBACK_PORT", "0"), "invalid port")?;
        refused(
            cmd().env("MGMT_MANAGER", "77777777-7777-7777-7777-777777777777"),
            "stale manager boot",
        )?;
        ensure!(self.inventory()? == json!([]));
        Ok(())
    }

    fn intent(&self) -> Value {
        json!({"version":2,"manager":self.boot,"job":"usb-progress","serial":"AOS-LAB","request":ID,"manager_request":self.lookup()})
    }

    pub(super) fn lookup(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        for field in ["usb-progress-v2", &self.boot, "AOS-LAB", ID] {
            h.update(field);
            h.update(b"\n");
        }
        format!("{:x}", h.finalize())[..32].into()
    }

    fn inventory(&self) -> Result<Value> {
        let rows = ok(self
            .command("journal-list")
            .env_remove("MGMT_POOL")
            .output()?)?;
        Ok(serde_json::from_str(&rows)?)
    }

    fn pending(&self) -> Result<()> {
        ensure!(self.inventory()? == json!([{"intent":self.intent(),"unconfirmed":true}]));
        Ok(())
    }

    pub(super) fn submit(&self) -> Result<Vm> {
        if self.enrolled {
            self.check_enrollment()?;
        }
        refused(
            self.pool_command("usb-progress")
                .env("MGMT_USB_SERIAL", "bad;exit"),
            "invalid USB serial",
        )?;
        refused(
            self.command("usb-progress").env_remove("MGMT_JOURNAL"),
            "MGMT_JOURNAL required",
        )?;
        let mut stale = self.pool[1].clone();
        let old = "77777777-7777-7777-7777-777777777777";
        stale["boot"] = json!(old);
        refused(
            self.pool_command("usb-progress")
                .env("MGMT_MANAGER", old)
                .env("MGMT_POOL", json!([stale]).to_string()),
            "stale manager boot",
        )?;
        refused(
            self.command("arm-progress")
                .env("MGMT_POOL", json!([self.pool[1]]).to_string()),
            "unexpected management role",
        )?;
        ensure!(self.inventory()? == json!([]));
        let child = ready(Vm(self
            .command("usb-progress")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?))?;
        self.pending()?;
        fs::write(
            self.out.join("reserved.json"),
            serde_json::to_vec_pretty(&self.inventory()?)?,
        )?;
        Ok(child)
    }

    pub(super) fn reconcile(&self, data: &[u8]) -> Result<Vec<u8>> {
        // A second workstation can reuse the same operator request ID
        // with another cable. Its refused dispatch must never reconcile
        // against the first workstation's successful claim.
        let other = self.out.join("second");
        fs::DirBuilder::new().mode(0o700).create(&other)?;
        let second = |job: &str| {
            let mut cmd = self.command(job);
            cmd.env("MGMT_JOURNAL", &other)
                .env("MGMT_USB_SERIAL", "other");
            cmd
        };
        refused(
            &mut second("usb-progress"),
            "progress admission unavailable",
        )?;
        refused(&mut second("usb-reconcile"), "Arm claim unconfirmed")?;
        refused(&mut second("usb-history"), "completion unconfirmed")?;
        let interrupted = data.is_empty();
        if interrupted {
            self.pending()?;
            refused(
                &mut self.command("usb-progress"),
                "request reservation unavailable",
            )?;
        }
        refused(
            self.command("usb-reconcile")
                .env("MGMT_USB_SERIAL", "other"),
            "manager, request or job mismatch",
        )?;
        refused(
            self.command("usb-reconcile")
                .env("MGMT_REQUEST", "aabbccddeeff00112233445566778899"),
            "No such file",
        )?;
        let result: Value = serde_json::from_str(&ok(self.command("usb-reconcile").output()?)?)?;
        let receipt = &result["receipt"];
        ensure!(
            result
                == json!({"job":"usb-reconcile","members":if self.enrolled {1} else {2},"manager":self.boot,"serial":"AOS-LAB","request":ID,"receipt":receipt})
        );
        if !interrupted {
            let mut submitted: Value = serde_json::from_slice(data)?;
            ensure!(submitted["job"] == "usb-progress");
            submitted["job"] = json!("usb-reconcile");
            ensure!(submitted == result);
            fs::write(self.out.join("submitted.json"), data)?;
        }
        refused(
            &mut self.command("usb-progress"),
            "request already completed",
        )?;
        fs::write(
            self.out.join("reconciled.json"),
            serde_json::to_vec_pretty(&result)?,
        )?;
        let mut bytes = serde_json::to_vec(receipt)?;
        bytes.push(b'\n');
        Ok(bytes)
    }

    pub(super) fn offline(&self, receipt: &Value) -> Result<()> {
        let mut history = self.command("usb-history");
        history.env_remove("MGMT_POOL");
        let row: Value = serde_json::from_str(&ok(history.output()?)?)?;
        ensure!(row == json!({"historical":true,"intent":self.intent(),"receipt":receipt}));
        ensure!(self.inventory()? == json!([row]));
        refused(
            history.env("MGMT_USB_SERIAL", "other"),
            "manager, request or job mismatch",
        )?;
        refused(
            &mut self.command("arm-history"),
            "manager, request or job mismatch",
        )?;
        fs::write(
            self.out.join("history.json"),
            serde_json::to_vec_pretty(&row)?,
        )?;
        Ok(())
    }
}

// Reopen the recorded journals with the shipping CLI and compare the
// recovered claims with the six independently captured UART replies.
#[test]
fn replay() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/usb-placement");
    let mut lookups = std::collections::BTreeSet::new();
    for run in ["before", "normal", "loss", "installed"] {
        let source = if run == "installed" {
            base.with_file_name("installed-usb-pair").join("live/usb")
        } else {
            base.join(run)
        };
        let tmp = tempfile::tempdir()?;
        let out = tmp.path();
        let journal = out.join("journal");
        fs::DirBuilder::new().mode(0o700).create(&journal)?;
        history::copy_records(&source, &journal)?;
        let read = |file: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(source.join(file))?)?)
        };
        if run == "before" {
            // Even the first, correct cable's legacy unbound USB record
            // is invalid. No partial offline inventory is allowed.
            refused(
                &mut restart::place(out, &Value::Null, "journal-list"),
                "invalid journal intent",
            )?;
            continue;
        }
        let result = read("result.json")?;
        ensure!(
            result["passed"] == true
                && result["physical"] == false
                && result["pi_executed"] == false
                && result["replies"] == 6
        );
        let row = read("history.json")?;
        let session = Session {
            out,
            boot: row["intent"]["manager"].as_str().unwrap().into(),
            pool: Value::Null,
            enrolled: false,
            tools: None,
        };
        ensure!(lookups.insert(session.lookup()) && row["receipt"]["request"] == session.lookup());
        ensure!(read("reserved.json")? == json!([{"intent":session.intent(),"unconfirmed":true}]));
        ensure!(read("placement.json")? == json!({"receipt":row["receipt"]}));
        ensure!(session.inventory()? == json!([row]));
        session.offline(&row["receipt"])?;
        let result = read("reconciled.json")?;
        ensure!(
            result
                == json!({"job":"usb-reconcile","manager":session.boot,"request":ID,"serial":"AOS-LAB","members":2,"receipt":row["receipt"]})
        );
        if matches!(run, "normal" | "installed") {
            let mut sent = read("submitted.json")?;
            ensure!(sent["job"] == "usb-progress");
            sent["job"] = json!("usb-reconcile");
            ensure!(sent == result);
        } else {
            ensure!(
                !source.join("submitted.json").try_exists()?
                    && fs::read_to_string(source.join("interruption.txt"))?
                        .contains("journal writer unavailable")
            );
        }
        verify(&source, &fs::read(source.join("wire.tx"))?)?;
        let crossed = source.join("second").join(format!("{ID}.intent"));
        fs::write(journal.join(format!("{ID}.intent")), fs::read(crossed)?)?;
        refused(
            &mut session.command("journal-list"),
            "invalid progress receipt",
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "kill only the private USB manager during active work"]
fn manager_loss() -> Result<()> {
    exercise_mode(Mode::ManagerLoss)
}

fn admission(wire: &[u8]) -> Result<()> {
    let end = wire.len().checked_sub(3 * 39).context("short admission")?;
    let console = &wire[..end];
    ensure!(console.windows(19).any(|w| w == b"AOS payload matched"));
    primary::loss::validate_cut(wire, console)
}

impl Session<'_> {
    pub(super) fn cut(
        &self,
        machine: &mut Vm,
        arm: &mut Vm,
        child: &mut Vm,
        wire: &Path,
    ) -> Result<Value> {
        use std::os::unix::process::ExitStatusExt;
        let guard = xtask::manager_fence::arm(&mut machine.0, &mut arm.0)?;
        arm.0.stdin.as_mut().unwrap().write_all(b"cont\n")?;
        let start = Instant::now();
        let before = loop {
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "missed admission"
            );
            ensure!(child.0.try_wait()?.is_none(), "submission ended before cut");
            if wire.exists() {
                let bytes = fs::read(wire)?;
                if admission(&bytes).is_ok() {
                    break bytes;
                }
            }
            sleep(Duration::from_millis(5));
        };
        ensure!(arm.0.try_wait()?.is_none());
        let injected = Instant::now();
        history::kill_manager(machine, self.out, "usb-menu")?;
        while !guard.is_finished() {
            ensure!(injected.elapsed() < Duration::from_secs(2), "fence timeout");
            sleep(Duration::from_millis(1));
        }
        let exit = guard
            .join()
            .map_err(|_| anyhow::anyhow!("guard panicked"))??
            .context("target exited independently")?;
        ensure!(exit >= injected && arm.0.wait()?.signal() == Some(libc::SIGKILL));
        let elapsed = injected.elapsed();
        ensure!(elapsed < Duration::from_secs(2));
        let after = fs::read(wire)?;
        fs::write(self.out.join("observed.tx"), &before)?;
        fs::write(self.out.join("wire.tx"), &after)?;
        ensure!(before == after, "traffic after admission");
        let status = child.0.wait()?;
        let mut err = String::new();
        child.0.stderr.take().unwrap().read_to_string(&mut err)?;
        fs::write(self.out.join("interruption.txt"), &err)?;
        ensure!(
            status.code() == Some(1)
                && child.0.stdout.take().unwrap().read(&mut [0])? == 0
                && err.contains("placement unconfirmed, fence and reconcile before reuse")
                && err.contains("management SSH failed"),
            "{status} {err}"
        );
        self.pending()?;
        refused(&mut self.command("usb-history"), "completion unconfirmed")?;
        // The dead manager fails eligibility before journal reservation.
        for job in ["usb-progress", "usb-reconcile"] {
            refused(&mut self.command(job), "management SSH failed")?;
        }
        self.pending()?;
        fs::write(
            self.out.join("after.json"),
            serde_json::to_vec_pretty(&self.inventory()?)?,
        )?;
        Ok(
            json!({"passed":true,"physical":false,"pi_executed":false,"automatic_fence":true,
            "manager":self.boot,"manager_pid":machine.0.id(),"target_pid":arm.0.id(),
            "target_signal":libc::SIGKILL,"reap_us":elapsed.as_micros(),"replies":3,"unconfirmed":true}),
        )
    }
}

#[test]
fn active_usb_window() -> Result<()> {
    let full = fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/jan01/usb-placement/normal/wire.tx"),
    )?;
    let end = full.len() - 3 * 39;
    admission(&full[..end])?;
    for delta in [1, 39] {
        ensure!(admission(&full[..end - delta]).is_err());
        ensure!(admission(&full[..end + delta]).is_err());
    }
    // Forge a non-running third reply while preserving its checksum.
    let mut bad = full[..end].to_vec();
    bad[end - 39 + 3] ^= 1;
    bad[end - 1] ^= 1;
    ensure!(admission(&bad).is_err());
    Ok(())
}

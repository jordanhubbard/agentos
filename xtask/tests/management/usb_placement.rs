// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use serde_json::Value;
use std::os::unix::fs::DirBuilderExt;

#[test]
#[ignore = "one Arm job via private SSH setup and operator journal"]
fn submit() -> Result<()> {
    exercise_mode(Some(false))
}

#[test]
#[ignore = "interrupt journal publication after the real Arm submission"]
fn interrupted() -> Result<()> {
    exercise_mode(Some(true))
}

pub(super) struct Session<'a> {
    out: &'a Path,
    boot: String,
    pool: Value,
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
    pub(super) fn new(out: &'a Path, c: &Client) -> Result<Self> {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(out.join("journal"))?;
        let boot = management_boot(c)?;
        let member = addressed::member(None, c, &boot);
        let mut offline = member.clone();
        offline["boot"] = json!("00000000-0000-0000-0000-000000000000");
        offline["port"] = json!(1);
        // Named dispatch must never consult or fall back to the first member.
        Ok(Self {
            out,
            boot,
            pool: json!([offline, member]),
        })
    }

    fn command(&self, job: &str) -> Command {
        let mut cmd = restart::place(self.out, &self.pool, job);
        cmd.env("MGMT_MANAGER", &self.boot)
            .env("MGMT_REQUEST", ID)
            .env("MGMT_USB_SERIAL", "AOS-LAB");
        cmd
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
        refused(
            self.command("usb-progress")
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
            self.command("usb-progress")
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
                == json!({"job":"usb-reconcile","members":2,"manager":self.boot,"serial":"AOS-LAB","request":ID,"receipt":receipt})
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
    for run in ["before", "normal", "loss"] {
        let source = base.join(run);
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
        if run == "normal" {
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

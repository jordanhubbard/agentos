// SPDX-License-Identifier: BSD-2-Clause
//! Private IPv4 SSH managers. Fixed diagnostic jobs, no failover.
#[path = "console_io/enrollment.rs"]
mod enrollment;
#[path = "place/inventory.rs"]
mod inventory;
#[cfg(test)]
use inventory::loopback;
use inventory::{inventory, valid_boot, Member};
#[path = "place/journal.rs"]
mod journal;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env,
    io::{Read, Write},
    process::{Command, Stdio},
};

fn usb_inventory(boot: &str) -> Result<(Vec<Member>, Option<tempfile::NamedTempFile>)> {
    if ["MGMT_ENROLLMENT", "MGMT_HOST_SHA256", "MGMT_LOOPBACK_PORT"]
        .iter()
        .all(|key| env::var_os(key).is_none())
    {
        return Ok((inventory(&env::var("MGMT_POOL")?)?, None));
    }
    ensure!(
        env::var_os("MGMT_POOL").is_none(),
        "ambiguous USB inventory"
    );
    let (key, text) = enrollment::credentials(
        &env::var("MGMT_ENROLLMENT").context("MGMT_ENROLLMENT required")?,
        &env::var("MGMT_HOST_SHA256").context("MGMT_HOST_SHA256 required")?,
    )?;
    let local = env::var_os("MGMT_LOOPBACK_PORT")
        .map(|_| env::var("MGMT_LOOPBACK_PORT"))
        .transpose()?
        .map(|p| p.parse())
        .transpose()?;
    let (address, port) = enrollment::endpoint(local)?;
    let hosts = endpoint_hosts(&key, &text, address, port)?;
    let node = Member {
        boot: boot.to_owned(),
        address: address.parse()?,
        port,
        identity: key.to_str().context("invalid operator path")?.to_owned(),
        known_hosts: hosts
            .path()
            .to_str()
            .context("invalid host path")?
            .to_owned(),
    };
    Ok((inventory::validated(vec![node])?, Some(hosts)))
}

impl Member {
    fn ssh(&self, command: &str) -> Result<String> {
        self.ssh_bounded(command, "16")
    }

    fn ssh_bounded(&self, command: &str, seconds: &str) -> Result<String> {
        let mut child = Command::new("timeout")
            .args([
                "-k",
                "2",
                seconds,
                "ssh",
                "-T",
                "-F",
                "/dev/null",
                "-oBatchMode=yes",
                "-oConnectTimeout=3",
                "-oIdentitiesOnly=yes",
                "-oIdentityAgent=none",
                "-oStrictHostKeyChecking=yes",
                "-oGlobalKnownHostsFile=/dev/null",
                "-oUpdateHostKeys=no",
            ])
            .arg(format!("-oUserKnownHostsFile={}", self.known_hosts))
            .arg("-i")
            .arg(&self.identity)
            .arg("-p")
            .arg(self.port.to_string())
            .arg(format!("root@{}", self.address))
            .arg(command)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()?;
        let mut output = String::new();
        let read = child
            .stdout
            .take()
            .unwrap()
            .take(1025)
            .read_to_string(&mut output);
        let status = child.wait()?;
        ensure!(status.success() && read? <= 1024, "management SSH failed");
        Ok(output)
    }

    fn eligible(&self, expected: &str) -> Result<bool> {
        let reply = self.ssh("cat /proc/sys/kernel/random/boot_id /etc/stage")?;
        let (boot, role) = reply.split_once('\n').context("missing role")?;
        ensure!(boot == self.boot, "stale manager boot");
        match role {
            "usb-menu\n" if expected == "usb-menu" => Ok(true),
            "runtime\n" => Ok(false),
            "arm-runtime\n" | "pc-runtime\n" => Ok(role.strip_suffix('\n') == Some(expected)),
            _ => anyhow::bail!("unexpected management role"),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    request: String,
    before: u64,
    after: u64,
    stopped: [u64; 4],
    seq: u8,
    epoch: u8,
    retired: u8,
}
fn receipt(text: &str, request: &str) -> Result<Receipt> {
    let r: Receipt = serde_json::from_str(text)?;
    ensure!(
        r.request == request
            && r.seq == 6
            && r.epoch == 2
            && r.retired == 1
            && xtask::arm_progress::completed(r.before, r.after, r.stopped),
        "invalid progress receipt"
    );
    Ok(r)
}

fn pc_receipt(text: &str, request: &str) -> Result<serde_json::Value> {
    #[derive(Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    struct Pc {
        request: String,
        challenge: u64,
        calls: u32,
        retired: bool,
    }
    let r: Pc = serde_json::from_str(text)?;
    ensure!(
        r.request == request && r.challenge > 0 && r.calls == 32 && r.retired,
        "invalid PC receipt"
    );
    Ok(serde_json::to_value(r)?)
}

fn parse_receipt(text: &str, request: &str, pc: bool) -> Result<serde_json::Value> {
    if pc {
        pc_receipt(text, request)
    } else {
        Ok(serde_json::to_value(receipt(text, request)?)?)
    }
}

fn request_id() -> Result<String> {
    let id = match env::var("MGMT_REQUEST") {
        Ok(s) => s,
        Err(env::VarError::NotPresent) => {
            let mut bytes = [0u8; 16];
            std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
            format!("{:032x}", u128::from_be_bytes(bytes))
        }
        Err(e) => return Err(e.into()),
    };
    validate_request(&id)?;
    Ok(id)
}

fn validate_request(id: &str) -> Result<()> {
    ensure!(
        id.len() == 32
            && id
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
        "expected 32 lowercase hexadecimal digits in MGMT_REQUEST"
    );
    Ok(())
}

// A dedicated setup manager is never selected by runtime discovery.
// Its single cable and current boot must be explicitly named, even when
// the configured inventory has only one entry.
fn usb_job(job: &str, root: &std::path::Path) -> Result<()> {
    let boot = env::var("MGMT_MANAGER")?;
    let request = env::var("MGMT_REQUEST")?;
    let serial = env::var("MGMT_USB_SERIAL")?;
    let journal = journal::Journal::usb(root, &boot, &request, &serial)?;
    let lookup = journal.manager_request();
    if job == "usb-history" {
        writeln!(std::io::stdout().lock(), "{}", journal.history()?)?;
        return Ok(());
    }
    let submit = job == "usb-progress";
    if !submit {
        journal.check_intent()?;
    }
    let (pool, _hosts) = usb_inventory(&boot)?;
    let node = pool
        .iter()
        .find(|n| n.boot == boot)
        .context("unknown manager")?;
    ensure!(node.eligible("usb-menu")?, "wrong manager role");
    let guard = format!(
        r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{boot}' && test "$(cat /etc/stage)" = usb-menu && test -x /bin/aos-usb-progress"#
    );
    let (args, timeout) = if submit {
        // Option 4 also reports usb-menu. Reject it before reserving work.
        node.ssh(&guard).context("control helper unavailable")?;
        journal.reserve()?;
        // This helper waits up to 30 s for a fresh boot before its 10 s job.
        (format!("--start {lookup} {serial}"), "50")
    } else {
        (format!("--inspect {lookup}"), "16")
    };
    let result = node
        .ssh_bounded(
            &format!("{guard} && exec /bin/aos-usb-progress {args}"),
            timeout,
        )
        .and_then(|s| parse_receipt(&s, lookup, false))
        .context("placement unconfirmed, fence and reconcile before reuse")?;
    journal
        .complete(&result)
        .context("journal completion unconfirmed, do not resubmit")?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({
            "job": job, "manager": boot, "serial": serial, "request":request, "members":pool.len(), "receipt": result
        })
    )
    .context("receipt output failed, do not resubmit")?;
    Ok(())
}

fn main() -> Result<()> {
    let job = env::args()
        .nth(1)
        .context("expected journal-list, arm-progress, pc99-survivor, arm-reconcile, pc99-reconcile, arm-history, pc99-history, usb-progress, usb-reconcile or usb-history")?;
    ensure!(env::args().count() == 2, "expected a single job");
    let storage = env::var_os("MGMT_JOURNAL").map(std::path::PathBuf::from);
    if matches!(
        job.as_str(),
        "usb-progress" | "usb-reconcile" | "usb-history"
    ) {
        return usb_job(&job, storage.as_deref().context("MGMT_JOURNAL required")?);
    }
    if job == "journal-list" {
        let rows = journal::list(storage.as_deref().context("MGMT_JOURNAL required")?)?;
        writeln!(std::io::stdout().lock(), "{rows}")?;
        return Ok(());
    }
    if matches!(job.as_str(), "arm-history" | "pc99-history") {
        let journal = journal::Journal::open(
            storage.as_deref().context("MGMT_JOURNAL required")?,
            &env::var("MGMT_MANAGER")?,
            &env::var("MGMT_REQUEST")?,
            job == "pc99-history",
        )?;
        writeln!(std::io::stdout().lock(), "{}", journal.history()?)?;
        return Ok(());
    }
    let inspect = job == "pc99-reconcile" || job == "arm-reconcile";
    let role = match job.as_str() {
        "arm-progress" | "arm-reconcile" => "arm-runtime",
        "pc99-survivor" | "pc99-reconcile" => "pc-runtime",
        _ => anyhow::bail!("unsupported job"),
    };
    let pc = role == "pc-runtime";
    let pool = inventory(&env::var("MGMT_POOL")?)?;
    let node = if inspect {
        // A failed peer must neither block a read nor become a fallback.
        let boot = env::var("MGMT_MANAGER")?;
        let node = pool
            .iter()
            .find(|node| node.boot == boot)
            .context("unknown manager")?;
        ensure!(node.eligible(role)?, "wrong manager role");
        node
    } else {
        let mut selected = None;
        for node in &pool {
            if node.eligible(role)? && selected.is_none() {
                selected = Some(node);
            }
        }
        selected.context(if pc {
            "no eligible PC runtime"
        } else {
            "no eligible Arm runtime"
        })?
    };
    let request = if inspect {
        let id = env::var("MGMT_REQUEST")?;
        validate_request(&id)?;
        id
    } else {
        request_id()?
    };
    let (name, helper, submit) = if pc {
        ("PC", "aos-pc", "submit")
    } else {
        ("Arm", "aos-node", "progress")
    };
    let journal = storage
        .as_deref()
        .map(|root| journal::Journal::open(root, &node.boot, &request, pc))
        .transpose()?;
    let operation = if inspect {
        "inspect"
    } else {
        writeln!(
            std::io::stderr().lock(),
            "{name} submission MGMT_MANAGER={} MGMT_REQUEST={request}",
            node.boot
        )?;
        if let Some(j) = &journal {
            j.reserve()?;
        }
        submit
    };
    let helper = format!("{helper} {operation} {request}");
    // boot has already passed the UUID syntax check. Recheck in the same
    // pinned session as dispatch. Never retry or redirect on any failure.
    let command = format!(
        r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{}' && test "$(cat /etc/stage)" = {role} && exec /bin/{helper}"#,
        node.boot
    );
    let result = node
        .ssh(&command)
        .and_then(|s| parse_receipt(&s, &request, pc))
        .context("placement unconfirmed, fence and reconcile before reuse")?;
    if let Some(j) = &journal {
        j.complete(&result)
            .context("journal completion unconfirmed, do not resubmit")?;
    }
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({"job":job,"manager":node.boot,"members":pool.len(),"receipt":result})
    )
    .context("receipt output failed, do not resubmit")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn bind_inventory_to_address_and_port() {
        let arm = json!({"address":"10.77.0.11","port":22,"boot":"abababab-1111-1111-1111-111111111111","identity":"/lab/key","known_hosts":"/lab/known"});
        let mut pc = arm.clone();
        pc["boot"] = json!("12345678-abcd-1234-aaaa-123456789abc");
        let pair = |pc: &serde_json::Value| inventory(&json!([arm, pc]).to_string());
        assert!(pair(&pc).is_err());
        pc["address"] = json!("10.77.0.12");
        let parsed = pair(&pc).unwrap();
        assert_eq!(parsed[0].port, parsed[1].port);
        assert_ne!(parsed[0].address, parsed[1].address);
        pc["boot"] = json!("ABABABAB-1111-1111-1111-111111111111");
        assert!(pair(&pc).is_err());
        let mut single = arm.clone();
        single.as_object_mut().unwrap().remove("address");
        assert_eq!(
            inventory(&json!([single]).to_string()).unwrap()[0].address,
            loopback()
        );
        for value in [
            json!(null),
            json!("127.1"),
            json!("localhost"),
            json!("10.0.1.2:22"),
            json!("10.1.2.3\n"),
            json!("-oProxyCommand=bad"),
            json!("::1"),
            json!([10, 77, 0, 11]),
            json!("8.8.8.8"),
            json!("169.254.169.254"),
        ] {
            single["address"] = value;
            assert!(inventory(&json!([single]).to_string()).is_err(), "{single}");
        }
    }
    #[test]
    fn validate_request_argument() {
        let valid = "0123456789abcdef0123456789abcdef";
        assert!(validate_request(valid).is_ok());
        for bad in [
            valid.to_uppercase(),
            valid[1..].into(),
            format!("{valid}0"),
            valid.replace("a", ";"),
            valid.replace("a", " "),
        ] {
            assert!(validate_request(&bad).is_err());
        }
    }
    #[test]
    fn reject_ambiguous_inventory() {
        let member = json!({"boot":"12345678-abcd-1234-aaaa-123456789abc","port":5001,"identity":"/tmp/a","known_hosts":"/tmp/b"});
        assert!(inventory(&json!([member]).to_string()).is_ok());
        for (field, value) in [
            ("boot", json!("'; echo unsafe")),
            ("port", json!(0)),
            ("known_hosts", json!("/a /b")),
            ("identity", json!("/x%h")),
        ] {
            let mut bad = member.clone();
            bad[field] = value;
            assert!(inventory(&json!([bad]).to_string()).is_err());
        }
        assert!(inventory(&json!([member, member]).to_string()).is_err());
    }
    #[test]
    fn require_progress_and_retirement() {
        let good = json!({"request":"test","seq":6,"epoch":2,"retired":1,"before":4095,"after":4096,"stopped":[4900,0,4903,0]});
        assert!(receipt(&good.to_string(), "test").is_ok());
        for (field, value) in [
            ("before", json!(4096)),
            ("request", json!("other")),
            ("after", json!(4095)),
            ("seq", json!(5)),
            ("retired", json!(0)),
            ("epoch", json!(1)),
            ("stopped", json!([4095, 0, 4098, 0])),
            ("stopped", json!([4900, 1, 4903, 0])),
            ("stopped", json!([4900, 0, 4900, 0])),
            ("stopped", json!([4900, 0, 4905, 0])),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(receipt(&bad.to_string(), "test").is_err());
        }
    }
    #[test]
    fn reject_incomplete_pc_receipts() {
        let good = json!({"request":"test","challenge":42,"calls":32,"retired":true});
        assert_eq!(pc_receipt(&good.to_string(), "test").unwrap(), good);
        for (field, value) in [
            ("challenge", json!(0)),
            ("request", json!("other")),
            ("calls", json!(31)),
            ("retired", json!(false)),
            ("unexpected", json!(true)),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(pc_receipt(&bad.to_string(), "test").is_err());
            bad.as_object_mut().unwrap().remove("challenge");
            assert!(pc_receipt(&bad.to_string(), "test").is_err());
        }
    }
}
fn endpoint_hosts(
    key: &std::path::Path,
    text: &str,
    address: &str,
    port: u16,
) -> Result<tempfile::NamedTempFile> {
    let name = if port == 22 {
        address.to_owned()
    } else {
        format!("[{address}]:{port}")
    };
    enrollment::known_hosts(key, text, &name)
}

#[test]
fn pinned_destination_lifetime() -> Result<()> {
    use enrollment::endpoint;
    use std::{fs, os::unix::fs::MetadataExt};
    let mut key = tempfile::NamedTempFile::new()?;
    key.write_all(b"test")?;
    let data = "A".repeat(68);
    let text = format!("ssh-ed25519 {data} comment\n");
    assert!(endpoint(Some(0)).is_err());
    for (local, expected) in [
        (None, "10.0.2.15"),
        (Some(22), "127.0.0.1"),
        (Some(8022), "[127.0.0.1]:8022"),
    ] {
        let (address, port) = endpoint(local)?;
        let file = endpoint_hosts(key.path(), &text, address, port)?;
        let path = file.path().to_owned();
        assert_eq!(
            fs::read_to_string(&path)?,
            format!("{expected} ssh-ed25519 {data}\n")
        );
        assert_eq!(fs::metadata(&path)?.mode() & 0o077, 0);
        drop(file);
        assert!(!path.try_exists()?);
    }
    Ok(())
}

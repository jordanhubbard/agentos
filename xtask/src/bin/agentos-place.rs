// SPDX-License-Identifier: BSD-2-Clause
//! Private loopback SSH managers. Fixed diagnostic jobs, no failover.
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    env,
    io::Read,
    process::{Command, Stdio},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    boot: String,
    port: u16,
    identity: String,
    known_hosts: String,
}

fn inventory(raw: &str) -> Result<Vec<Member>> {
    let nodes: Vec<Member> = serde_json::from_str(raw)?;
    ensure!((1..=16).contains(&nodes.len()), "expected 1..16 managers");
    for (i, node) in nodes.iter().enumerate() {
        ensure!(
            node.port != 0
                && node.boot.len() == 36
                && node.boot.bytes().enumerate().all(|(j, b)| {
                    if matches!(j, 8 | 13 | 18 | 23) {
                        b == b'-'
                    } else {
                        b.is_ascii_hexdigit()
                    }
                }),
            "invalid manager identity"
        );
        ensure!(
            nodes[..i]
                .iter()
                .all(|p| p.port != node.port && p.boot != node.boot),
            "duplicate manager"
        );
        for path in [&node.identity, &node.known_hosts] {
            ensure!(
                path.starts_with('/')
                    && path
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)),
                "unsafe credential path"
            );
        }
    }
    Ok(nodes)
}

impl Member {
    fn ssh(&self, command: &str) -> Result<String> {
        let mut child = Command::new("timeout")
            .args([
                "-k",
                "2",
                "16",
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
            .args(["root@127.0.0.1", command])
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
            "runtime\n" => Ok(false),
            "arm-runtime\n" | "pc-runtime\n" => Ok(role.strip_suffix('\n') == Some(expected)),
            _ => anyhow::bail!("unexpected management role"),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    before: u64,
    after: u64,
    stopped: [u64; 4],
    seq: u8,
    epoch: u8,
    retired: u8,
}
fn receipt(text: &str) -> Result<Receipt> {
    let r: Receipt = serde_json::from_str(text)?;
    ensure!(
        r.seq == 6
            && r.epoch == 2
            && r.retired == 1
            && r.before < r.after
            && r.after >= 4096
            && r.after <= r.stopped[0]
            && r.stopped[1] == 0
            && r.stopped[3] == 0,
        "invalid progress receipt"
    );
    Ok(r)
}

fn pc_receipt(text: &str) -> Result<serde_json::Value> {
    #[derive(Deserialize, Serialize)]
    #[serde(deny_unknown_fields)]
    struct Pc {
        challenge: u64,
        calls: u32,
        retired: bool,
    }
    let r: Pc = serde_json::from_str(text)?;
    ensure!(
        r.challenge > 0 && r.calls == 32 && r.retired,
        "invalid PC receipt"
    );
    Ok(serde_json::to_value(r)?)
}

fn main() -> Result<()> {
    let job = env::args()
        .nth(1)
        .context("expected arm-progress or pc99-survivor")?;
    ensure!(env::args().count() == 2, "expected a single job");
    let (role, helper) = match job.as_str() {
        "arm-progress" => ("arm-runtime", "aos-node progress"),
        "pc99-survivor" => ("pc-runtime", "aos-pc"),
        _ => anyhow::bail!("unsupported job"),
    };
    let pc = job == "pc99-survivor";
    let pool = inventory(&env::var("MGMT_POOL")?)?;
    let mut selected = None;
    for node in &pool {
        if node.eligible(role)? && selected.is_none() {
            selected = Some(node);
        }
    }
    let node = selected.context(if pc {
        "no eligible PC runtime"
    } else {
        "no eligible Arm runtime"
    })?;
    // boot has already passed the UUID syntax check. Recheck in the same
    // pinned session as dispatch. Never retry or redirect on any failure.
    let command = format!(
        r#"test "$(cat /proc/sys/kernel/random/boot_id)" = '{}' && test "$(cat /etc/stage)" = {role} && exec /bin/{helper}"#,
        node.boot
    );
    let result = node
        .ssh(&command)
        .and_then(|s| {
            if pc {
                pc_receipt(&s)
            } else {
                Ok(serde_json::to_value(receipt(&s)?)?)
            }
        })
        .context("placement unconfirmed, fence and reconcile before reuse")?;
    println!(
        "{}",
        serde_json::json!({"job":job,"manager":node.boot,"members":pool.len(),"receipt":result})
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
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
        let good = json!({"seq":6,"epoch":2,"retired":1,"before":4095,"after":4096,"stopped":[4900,0,4900,0]});
        assert!(receipt(&good.to_string()).is_ok());
        for (field, value) in [
            ("before", json!(4096)),
            ("after", json!(4095)),
            ("seq", json!(5)),
            ("retired", json!(0)),
            ("epoch", json!(1)),
            ("stopped", json!([4095, 0, 4900, 0])),
            ("stopped", json!([4900, 1, 4900, 0])),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(receipt(&bad.to_string()).is_err());
        }
    }
    #[test]
    fn reject_incomplete_pc_receipts() {
        let good = json!({"challenge":42,"calls":32,"retired":true});
        assert_eq!(pc_receipt(&good.to_string()).unwrap(), good);
        for (field, value) in [
            ("challenge", json!(0)),
            ("calls", json!(31)),
            ("retired", json!(false)),
            ("unexpected", json!(true)),
        ] {
            let mut bad = good.clone();
            bad[field] = value;
            assert!(pc_receipt(&bad.to_string()).is_err());
            bad.as_object_mut().unwrap().remove("challenge");
            assert!(pc_receipt(&bad.to_string()).is_err());
        }
    }
}

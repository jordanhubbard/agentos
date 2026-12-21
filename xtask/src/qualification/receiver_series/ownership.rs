// Replay the independent-v1 commitment from recorded inputs. Host frame
// addresses and extent layout are deliberately local to each machine.
use super::*;
use sha2::{Digest, Sha256};

#[derive(Default)]
pub(super) struct Ownership {
    image: Option<String>,
    labelled: Option<bool>,
    source: Option<u64>,
    destination: Option<u64>,
    revoked_disk: Option<String>,
    writer: bool,
    intent: bool,
    dispatched: bool,
}

fn digest(v: &Value) -> Result<&str> {
    v.as_str()
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("invalid migration digest")
}

fn pid(v: &Value) -> Result<u64> {
    v.as_u64()
        .filter(|n| (2..=i32::MAX as u64).contains(n))
        .context("bad migration PID")
}

impl Ownership {
    pub(super) fn observe(&mut self, v: &Value, e: &Value) -> Result<()> {
        if let Some(image) = v.get("receiver_image") {
            ensure!(
                self.image.is_none() && self.source.is_none() && v["execute"] == true,
                "missing execution flag or repeated/late receiver image"
            );
            self.image = Some(digest(image)?.to_owned());
        }
        let phase = v["phase"].as_str().unwrap_or_default();
        if matches!(phase, "fp-armed" | "fp-result") {
            let label = v.get("job_profile").is_some();
            ensure!(
                *self.labelled.get_or_insert(label) == label,
                "inconsistent FP job labels"
            );
        }
        match phase {
            "storage-revoked" => self.source = Some(pid(&v["source_pid"])?),
            "qemu-write-denied" if self.image.is_some() => {
                let actor = pid(&v["pid"])?;
                let ok = match v["stage"].as_str() {
                    Some("source-revoked") => {
                        Some(actor) == self.source && v["disk"] == e["disk_sha256"]
                    }
                    Some("target-early") => {
                        self.destination = Some(actor);
                        Some(actor) != self.source && v["disk"] == e["disk_sha256"]
                    }
                    Some("target-revoked") => {
                        Some(actor) == self.destination
                            && Some(digest(&v["disk"])?) == self.revoked_disk.as_deref()
                    }
                    _ => false,
                };
                ensure!(ok, "write denial has wrong process or disk");
            }
            "commit" => ensure!(
                v["epoch"] == 2 && v["activated"] == false,
                "premature activation"
            ),
            "committed-disk-verified" => {
                let target = pid(&v["pid"])?;
                ensure!(Some(target) != self.source, "reused source writer");
                ensure!(
                    self.image.is_none() || self.destination == Some(target),
                    "wrong early receiver"
                );
                self.destination = Some(target);
            }
            "destination-writer" | "dispatch-intent" | "destination-revoked" => {
                ensure!(
                    Some(pid(&v["pid"])?) == self.destination,
                    "destination identity changed"
                );
                if phase == "destination-writer" {
                    self.writer = true;
                } else if phase == "dispatch-intent" {
                    ensure!(
                        self.writer
                            && !self.intent
                            && !self.dispatched
                            && v["epoch"] == 2
                            && v["cut"] == e["cut"],
                        "invalid dispatch intent"
                    );
                    self.intent = true;
                } else if self.image.is_some() {
                    self.revoked_disk = Some(digest(&v["disk"])?.to_owned());
                }
            }
            "dispatched" => self.dispatched = true,
            _ => {}
        }
        Ok(())
    }

    pub(super) fn finish(self, e: &Value) -> Result<bool> {
        let guest = &e["export"];
        for field in [
            "ram_sha256",
            "cpu_sha256",
            "devices_sha256",
            "interrupts_sha256",
            "fp_sha256",
        ] {
            digest(&guest[field]).with_context(|| format!("bad export {field}"))?;
        }
        for field in [
            "ram_sha256",
            "cpu_sha256",
            "devices_sha256",
            "interrupts_sha256",
            "fp_sha256",
            "format",
            "counter_hz",
            "virtual_ticks",
            "carrier",
            "mac",
            "net_status_negotiated",
            "gpa",
            "ram_bytes",
            "user_words",
            "vcpu_words",
        ] {
            ensure!(
                !guest[field].is_null() && guest[field] == e["readback"][field],
                "receiver state differs at {field}"
            );
        }
        let counter = e["clock"]["receiver_counter"]
            .as_u64()
            .context("missing receiver counter")?;
        let offset = e["clock"]["cntvoff"]
            .as_u64()
            .context("missing timer offset")?;
        ensure!(
            guest["virtual_ticks"] == counter.wrapping_sub(offset)
                && guest["counter_hz"].as_u64().unwrap_or(0) > 0
                && e["clock"]["frequency_mismatch_rejected"] == true,
            "inconsistent translated clock"
        );
        let Some(image) = self.image else {
            ensure!(
                self.labelled != Some(true) && e.get("fp_plain").is_none(),
                "missing receiver image"
            );
            return Ok(false);
        };
        ensure!(self.intent && self.dispatched, "missing dispatch intent");
        let disk = digest(&e["disk_sha256"])?;
        let fields = json!([
            "independent-v1",
            e["instance"],
            image,
            disk,
            guest["format"],
            guest["ram_sha256"],
            guest["cpu_sha256"],
            guest["devices_sha256"],
            guest["interrupts_sha256"],
            guest["counter_hz"],
            guest["virtual_ticks"],
            guest["fp_sha256"]
        ]);
        let computed = format!("{:x}", Sha256::digest(serde_json::to_vec(&fields)?));
        ensure!(
            e["cut"] == computed,
            "guest state does not match ownership cut"
        );
        Ok(true)
    }
}

#[test]
fn dispatch_belongs_to_the_committed_writer() -> Result<()> {
    let mut proof = Ownership::default();
    let e = json!({"cut":"recorded"});
    let intent = json!({"phase":"dispatch-intent","epoch":2,"cut":"recorded","pid":23});
    assert!(proof.observe(&intent, &e).is_err());
    proof.observe(&json!({"phase":"storage-revoked","source_pid":18}), &e)?;
    assert!(proof
        .observe(&json!({"phase":"committed-disk-verified","pid":18}), &e)
        .is_err());
    proof.observe(&json!({"phase":"committed-disk-verified","pid":23}), &e)?;
    assert!(proof.observe(&intent, &e).is_err());
    proof.observe(&json!({"phase":"destination-writer","pid":23}), &e)?;
    for (key, bad) in [
        ("pid", json!(18)),
        ("cut", json!("wrong")),
        ("epoch", json!(1)),
    ] {
        let mut changed = intent.clone();
        changed[key] = bad;
        assert!(proof.observe(&changed, &e).is_err());
    }
    proof.observe(&intent, &e)?;
    assert!(proof.observe(&intent, &e).is_err());
    Ok(())
}

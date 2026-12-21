// One fixed pair of logical hosts. Keep the complete reservation vector
// together so capacity readers never combine rows from different moves.
use super::*;

pub(super) const KEY: &str = "capacity/pair";

#[derive(Debug)]
pub(super) struct Retained {
    pub(super) owner: u64,
    pub(super) inventory: u64,
}
impl std::fmt::Display for Retained {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("stale capacity at released")
    }
}
impl std::error::Error for Retained {}

#[derive(Clone, Copy)]
pub(super) struct Pin {
    inventory: u64,
    owner: u64,
    rewrite: Option<&'static str>,
}

fn vector(phase: &str) -> Result<&'static str> {
    Ok(match phase {
        "admitted-1" => "4096:0",
        // Until the source is fenced both sides are charged.
        "reserved-1" | "reverse-3" => "4096:2048",
        "target-2" => "2048:2048",
        // Both QEMUs have exited before this release.
        "released" => "0:0",
        _ => bail!("unsupported capacity transition"),
    })
}

pub(super) fn row(id: &str, phase: &str) -> Result<String> {
    Ok(format!("v1:{id}:{phase}:{}", vector(phase)?))
}

impl Cluster {
    pub(super) fn checked_key(&self, key: &str, value: Option<&str>) -> Result<u64> {
        let raw =
            output(
                self.ctl("controller")
                    .args(["get", key, "--consistency=l", "-w", "json"]),
            )?;
        let reply: Value = serde_json::from_str(&raw)?;
        let Some(expected) = value else {
            ensure!(
                (reply.get("kvs").is_none() || reply["kvs"] == json!([]))
                    && reply.get("count").is_none_or(|n| n == 0)
                    && reply["header"]["revision"].is_u64(),
                "unexpected key {key}"
            );
            return Ok(0);
        };
        let kv = &reply["kvs"][0];
        ensure!(
            reply["count"] == 1
                && reply["kvs"].as_array().is_some_and(|v| v.len() == 1)
                && kv["key"] == openssl::base64::encode_block(key.as_bytes())
                && kv["value"] == openssl::base64::encode_block(expected.as_bytes())
                && kv.get("lease").is_none_or(|l| l == 0),
            "capacity record mismatch at {key}"
        );
        kv["mod_revision"]
            .as_u64()
            .filter(|r| *r > 0)
            .context("missing capacity revision")
    }

    pub(in super::super) fn bind_capacity(
        &mut self,
        run: &Run,
        load: placement::Load,
        rewrite: Option<&'static str>,
    ) -> Result<()> {
        ensure!(
            self.capacity.is_none()
                && !self.spare
                && load.moving == 2048
                && load.other == [2048, 0],
            "unsupported host inventory"
        );
        let id = self.instance.clone();
        let owner = self.checked_key(&format!("audit/{id}/admitted-1"), Some("running-1"))?;
        let value = row(&id, "admitted-1")?;
        let audit = format!("audit/{id}/inventory");
        self.transition(run,Some("admitted-1"),Some("inventory"),true,
            &format!("mod(\"owner\") = \"{owner}\"\nvalue(\"owner\") = \"{id}-admitted-1\"\nversion(\"{KEY}\") = \"0\"\nversion(\"{audit}\") = \"0\""),
            &format!("put {KEY} {value}\nput {audit} {value}"))?;
        let inventory = self.checked_key(KEY, Some(&value))?;
        ensure!(
            inventory == self.checked_key(&audit, Some(&value))?,
            "inventory changed during bind"
        );
        self.capacity = Some(Pin {
            inventory,
            owner,
            rewrite,
        });
        run.event(json!({"phase":"inventory-bound","owner_revision":owner,"inventory_revision":inventory,"row":value}))
    }

    pub(super) fn capacity_transition(
        &mut self,
        run: &Run,
        old: &str,
        new: &str,
        expected: bool,
        mut compare: String,
        mut op: String,
    ) -> Result<()> {
        let pin = self.capacity.context("missing capacity pin")?;
        ensure!(
            matches!(
                (old, new),
                ("admitted-1", "reserved-1")
                    | ("reserved-1", "target-2")
                    | ("target-2", "released")
            ) || (!expected && (old, new) == ("target-2", "reverse-3")),
            "unsupported capacity transition"
        );
        let id = self.instance.clone();
        let current = row(&id, old)?;
        let next = row(&id, new)?;
        compare.push_str(&format!(
            "\nmod(\"owner\") = \"{}\"\nmod(\"{KEY}\") = \"{}\"\nvalue(\"{KEY}\") = \"{current}\"",
            pin.owner, pin.inventory
        ));
        op.push_str(&format!("\nput {KEY} {next}"));
        let rewrite = expected && pin.rewrite == Some(new);
        if rewrite {
            // Fresh client, identical bytes. Only the revision invalidates the plan.
            ensure!(
                output(self.ctl("controller").args(["put", KEY, &current]))? == "OK",
                "inventory injection failed"
            );
        }
        self.transition(
            run,
            Some(old),
            (new != "released").then_some(new),
            expected && !rewrite,
            &compare,
            &op,
        )?;
        if !expected {
            return Ok(());
        }
        let audit = format!("audit/{id}/{new}");
        if rewrite {
            let changed = self.checked_key(KEY, Some(&current))?;
            ensure!(
                changed > pin.inventory
                    && self.checked_key("owner", Some(&format!("{id}-{old}")))? == pin.owner,
                "stale plan changed ownership"
            );
            self.checked_key(&audit, None)?;
            let cooldown = format!("cooldown/{id}");
            if new == "released" {
                ensure!(
                    output(
                        self.ctl("controller")
                            .args(["get", &cooldown, "--print-value-only"])
                    )? == "target-2",
                    "cooldown lost"
                );
            } else {
                self.checked_key(&cooldown, None)?;
            }
            run.event(json!({"phase":"inventory-rewrite-denied","attempt":new,"owner":old,"owner_revision":pin.owner,"old_revision":pin.inventory,"new_revision":changed,"audit":false,"cooldown":new=="released"}))?;
            if new == "released" {
                return Err(Retained {
                    owner: pin.owner,
                    inventory: changed,
                }
                .into());
            }
            bail!("stale capacity at {new}");
        }
        let revision = self.checked_key(KEY, Some(&next))?;
        let owned = format!("{id}-{new}");
        let owner = self.checked_key("owner", (new != "released").then_some(owned.as_str()))?;
        ensure!(
            revision > pin.inventory
                && revision == self.checked_key(&audit, Some(old))?
                && (new == "released" || revision == owner),
            "split capacity transition"
        );
        self.capacity = Some(Pin {
            inventory: revision,
            owner,
            ..pin
        });
        // A separate client with the previous inventory cannot overbook.
        self.transition(
            run,
            None,
            Some("capacity-contender"),
            false,
            &format!("mod(\"{KEY}\") = \"{}\"", pin.inventory),
            &format!("put {KEY} competitor"),
        )?;
        run.event(json!({"phase":"inventory-advanced","transition":new,"revision":revision,"owner_revision":owner,"row":next,"stale_writer":false}))
    }
}

#[test]
fn capacity_charges_overlap() {
    assert_eq!(row("i", "reserved-1").unwrap(), "v1:i:reserved-1:4096:2048");
    assert_eq!(vector("target-2").unwrap(), "2048:2048");
    assert_eq!(vector("released").unwrap(), "0:0");
    assert!(vector("unknown").is_err());
}

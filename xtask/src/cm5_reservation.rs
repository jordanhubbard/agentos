// SPDX-License-Identifier: BSD-2-Clause
//! Trusted issuer for a six-board v4 pool. The caller submits the
//! complete transaction with its existing authenticated etcdctl client.
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub board: String,
    pub leaf: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Reservation {
    pub tenant: String,
    pub job: String,
    pub epoch: String,
    pub coordinator: String,
    pub crl: String,
    pub slots: [Slot; 6],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Reserve,
    Cancel,
    Retire,
    Inspect,
}

impl Reservation {
    // Use fixed-width fields in slot order. Never interpolate user-provided
    // paths or unvalidated values into the etcdctl transaction language.
    pub fn id(&self) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(b"agentos-cm5-v4-six-new-v1\0");
        let mut add = |value: &str, size| -> Result<()> {
            ensure!(
                value.len() == size
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "invalid fixed-width lowercase hex"
            );
            hash.update(value.as_bytes());
            Ok(())
        };
        add(&self.tenant, 64)?;
        add(&self.job, 64)?;
        add(&self.epoch, 32)?;
        add(&self.coordinator, 64)?;
        add(&self.crl, 64)?;
        let mut boards = BTreeSet::new();
        let mut leaves = BTreeSet::from([&self.coordinator]);
        for slot in &self.slots {
            add(&slot.board, 64)?;
            add(&slot.leaf, 64)?;
            ensure!(
                boards.insert(&slot.board) && leaves.insert(&slot.leaf),
                "duplicate board or participant"
            );
        }
        Ok(format!("{:x}", hash.finalize()))
    }

    pub fn transaction(&self, action: Action) -> Result<String> {
        self.build(action, None)
    }

    fn build(&self, action: Action, handoff: Option<&Handoff>) -> Result<String> {
        let id = match handoff {
            Some(h) => h.id()?,
            None => self.id()?,
        };
        let (mode, local) = match handoff {
            Some(h) => ("resume", &h.source.crl),
            None => ("new", &self.crl),
        };
        let job = &self.job;
        let epoch = &self.epoch;
        let tenant = &self.tenant;
        let record = format!("cm5/pool/job/{job}");
        let fence = format!("cm5/pool/fence/{job}");
        let mut conditions = Vec::new();
        let mut writes = Vec::new();
        let (holds, grants) = self.bindings(&id, mode, local);
        let mut held = holds;
        if matches!(action, Action::Reserve | Action::Inspect) {
            for slot in &self.slots {
                conditions.push(format!(
                    "value(\"cm5/pool/inventory/{}\") = \"{}\"",
                    slot.board, slot.leaf
                ));
            }
        }
        for (scope, value) in grants {
            if action != Action::Retire {
                conditions.push(format!("version(\"{scope}/start/{epoch}\") = \"0\""));
            }
            held.push((format!("{scope}/grant"), value));
        }
        // Read both branches. Only SUCCESS identifies this exact pre-start
        // allocation. A matching job value by itself is insufficient.
        if action == Action::Inspect {
            conditions.push(format!("value(\"{record}\") = \"active-{id}\""));
            conditions.push(format!("value(\"cm5/pool/quota/{tenant}\") = \"six-v4\""));
            if let Some(h) = handoff {
                conditions.push(format!("value(\"{fence}\") = \"{}\"", h.source.id()?));
                for (scope, _) in h.source.bindings(&h.source.id()?, "new", &h.source.crl).1 {
                    conditions.push(format!(
                        "version(\"{scope}/start/{}\") = \"1\"",
                        h.source.epoch
                    ));
                }
            } else {
                conditions.push(format!("version(\"{fence}\") = \"0\""));
            }
            for (key, value) in held {
                conditions.push(format!("value(\"{key}\") = \"{value}\""));
            }
            return Ok(format!(
                "{}\n\nget {record}\n\nget {record}\n\n",
                conditions.join("\n")
            ));
        }
        if action == Action::Reserve {
            conditions.push(format!("value(\"cm5/pool/quota/{tenant}\") = \"six-v4\""));
            if let Some(h) = handoff {
                h.compare_source(&mut conditions)?;
            } else {
                conditions.push(format!("version(\"{record}\") = \"0\""));
                conditions.push(format!("version(\"{fence}\") = \"0\""));
            }
            writes.push(format!("put {record} active-{id}"));
            for (key, value) in held {
                if handoff.is_none() {
                    conditions.push(format!("version(\"{key}\") = \"0\""));
                }
                writes.push(format!("put {key} {value}"));
            }
        } else {
            conditions.push(format!("value(\"{record}\") = \"active-{id}\""));
            if action == Action::Retire {
                // This assertion comes from a separate fencing principal.
                // A timeout, missing worker or END receipt cannot supply it.
                conditions.push(format!("value(\"{fence}\") = \"{id}\""));
            }
            let state = if action == Action::Cancel {
                "cancelled"
            } else {
                "retired"
            };
            writes.push(format!("put {record} {state}-{id}"));
            for (key, value) in held {
                conditions.push(format!("value(\"{key}\") = \"{value}\""));
                writes.push(format!("del {key}"));
            }
        }
        Ok(format!(
            "{}\n\n{}\n\nget {record}\n\n",
            conditions.join("\n"),
            writes.join("\n")
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Reservation {
        Reservation {
            tenant: "a".repeat(64),
            job: "b".repeat(64),
            epoch: "c".repeat(32),
            coordinator: "d".repeat(64),
            crl: "e".repeat(64),
            slots: std::array::from_fn(|i| Slot {
                board: format!("{i:064x}"),
                leaf: format!("{:064x}", 10 + i),
            }),
        }
    }
    #[test]
    fn reject_aliases_and_transaction_injection() -> Result<()> {
        let r = sample();
        let mut s = r.clone();
        s.slots.swap(1, 2);
        ensure!(r.id()? != s.id()?);
        for kind in 0..6 {
            let mut s = r.clone();
            match kind {
                0 => s.slots[1].board = s.slots[0].board.clone(),
                1 => s.slots[1].leaf = s.slots[0].leaf.clone(),
                2 => s.slots[5].leaf = s.coordinator.clone(),
                3 => s.epoch.push('a'),
                4 => s.crl.replace_range(0..1, "\n"),
                _ => s.job.replace_range(0..1, "A"),
            }
            for op in [
                Action::Reserve,
                Action::Cancel,
                Action::Retire,
                Action::Inspect,
            ] {
                ensure!(s.transaction(op).is_err());
            }
        }
        let mut value = serde_json::to_value(&r)?;
        value["slots"].as_array_mut().unwrap().pop();
        ensure!(serde_json::from_value::<Reservation>(value).is_err());
        Ok(())
    }
}

type Bindings = Vec<(String, String)>;
impl Reservation {
    fn bindings(&self, id: &str, mode: &str, local: &str) -> (Bindings, Bindings) {
        let Self {
            tenant,
            epoch,
            coordinator,
            job,
            crl,
            slots,
        } = self;
        let mut holds = vec![(format!("cm5/pool/tenant/{tenant}"), id.into())];
        let mut grants = vec![(format!("cm5/{job}"), format!("{mode}-v4-{epoch}-crl-{crl}"))];
        for Slot { board, leaf } in slots {
            holds.push((format!("cm5/pool/board/{board}"), id.into()));
            grants.push((
                format!("cm5/worker/{leaf}"),
                format!("worker-v4-{epoch}-{coordinator}-{job}-lists-{local}-{crl}"),
            ));
        }
        (holds, grants)
    }
}

/// One confirmed checkpoint handoff, retaining the same board and certificate set.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    pub source: Reservation,
    pub epoch: String,
    pub crl: String,
    pub checkpoint: String,
}

impl Handoff {
    fn next(&self) -> Reservation {
        Reservation {
            epoch: self.epoch.clone(),
            crl: self.crl.clone(),
            ..self.source.clone()
        }
    }

    pub fn id(&self) -> Result<String> {
        ensure!(self.epoch != self.source.epoch, "reused epoch");
        ensure!(
            self.checkpoint.len() == 64
                && self
                    .checkpoint
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "invalid checkpoint digest"
        );
        let hash = Sha256::new()
            .chain_update(b"agentos-cm5-v4-six-resume-v1\0")
            .chain_update(self.source.id()?)
            .chain_update(self.next().id()?)
            .chain_update(&self.checkpoint);
        Ok(format!("{:x}", hash.finalize()))
    }

    fn compare_source(&self, conditions: &mut Vec<String>) -> Result<()> {
        let old = &self.source;
        let id = old.id()?;
        let job = &old.job;
        conditions.push(format!("value(\"cm5/pool/job/{job}\") = \"active-{id}\""));
        conditions.push(format!("value(\"cm5/pool/fence/{job}\") = \"{id}\""));
        let (holds, grants) = old.bindings(&id, "new", &old.crl);
        for (key, value) in holds {
            conditions.push(format!("value(\"{key}\") = \"{value}\""));
        }
        for (scope, value) in grants {
            conditions.push(format!("value(\"{scope}/grant\") = \"{value}\""));
            conditions.push(format!("version(\"{scope}/start/{}\") = \"1\"", old.epoch));
        }
        Ok(())
    }

    pub fn inspect(&self) -> Result<String> {
        self.next().build(Action::Inspect, Some(self))
    }
    pub fn resume(&self) -> Result<String> {
        self.next().build(Action::Reserve, Some(self))
    }
    pub fn retire(&self) -> Result<String> {
        self.next().build(Action::Retire, Some(self))
    }
}

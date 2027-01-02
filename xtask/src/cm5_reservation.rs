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
    InspectRetired,
    InspectStarts,
}

enum Release {
    Cancelled,
    Retired,
}

// The operator has already established exclusion. Publish that assertion
// only for its exact active allocation and expected fence history.
fn fence_transaction(job: &str, id: &str, previous: Option<&str>) -> String {
    let record = format!("cm5/pool/job/{job}");
    let fence = format!("cm5/pool/fence/{job}");
    let prior = match previous {
        Some(old) => format!(r#"value("{fence}") = "{old}""#),
        None => format!(r#"version("{fence}") = "0""#),
    };
    format!(
        "value(\"{record}\") = \"active-{id}\"\n{prior}\n\nput {fence} {id}\n\nget {record}\n\n"
    )
}

// A matching fence alone can outlive the active allocation. Compare both
// keys in the same snapshot and return the fence only on exact agreement.
fn inspect_fence(job: &str, id: &str) -> String {
    let record = format!("cm5/pool/job/{job}");
    let fence = format!("cm5/pool/fence/{job}");
    format!(
        "value(\"{record}\") = \"active-{id}\"\nvalue(\"{fence}\") = \"{id}\"\n\nget {fence}\n\nget {record}\n\n"
    )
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

    pub fn record_fence(&self) -> Result<String> {
        Ok(fence_transaction(&self.job, &self.id()?, None))
    }

    /// Cancellation is confined to an unstarted original reservation.
    pub fn inspect_fence(&self) -> Result<String> {
        Ok(inspect_fence(&self.job, &self.id()?))
    }

    pub fn inspect_cancelled(&self) -> Result<String> {
        self.inspect_release(&self.id()?, Release::Cancelled)
    }

    fn inspect_release(&self, id: &str, release: Release) -> Result<String> {
        let record = format!("cm5/pool/job/{}", self.job);
        let fence = format!("cm5/pool/fence/{}", self.job);
        // Only key names matter once the holds and grants have been removed.
        let (holds, grants) = self.bindings(id, "new", &self.crl);
        let mut conditions = Vec::new();
        match release {
            Release::Cancelled => {
                for (scope, _) in &grants {
                    conditions.push(format!("version(\"{scope}/start/{}\") = \"0\"", self.epoch));
                }
                conditions.push(format!("value(\"{record}\") = \"cancelled-{id}\""));
                conditions.push(format!("version(\"{fence}\") = \"0\""));
            }
            Release::Retired => {
                conditions.push(format!("value(\"{record}\") = \"retired-{id}\""));
                conditions.push(format!("value(\"{fence}\") = \"{id}\""));
            }
        }
        // Reuse makes this snapshot inconclusive, even with a matching tombstone.
        let keys = holds.into_iter().map(|(key, _)| key).chain(
            grants
                .into_iter()
                .map(|(scope, _)| format!("{scope}/grant")),
        );
        for key in keys {
            conditions.push(format!("version(\"{key}\") = \"0\""));
        }
        Ok(format!(
            "{}\n\nget {record}\n\nget {record}\n\n",
            conditions.join("\n")
        ))
    }

    fn build(&self, action: Action, handoff: Option<&Handoff>) -> Result<String> {
        let id = match handoff {
            Some(h) => h.id()?,
            None => self.id()?,
        };
        if action == Action::InspectRetired {
            return self.inspect_release(&id, Release::Retired);
        }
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
        if matches!(
            action,
            Action::Reserve | Action::Inspect | Action::InspectStarts
        ) {
            for slot in &self.slots {
                conditions.push(format!(
                    "value(\"cm5/pool/inventory/{}\") = \"{}\"",
                    slot.board, slot.leaf
                ));
            }
        }
        let mut reads = Vec::new();
        for (scope, value) in grants {
            if action == Action::InspectStarts {
                conditions.push(format!("version(\"{scope}/start/{epoch}\") < \"2\""));
                reads.push(format!("get {scope}/start/{epoch} --keys-only"));
            } else if action != Action::Retire {
                conditions.push(format!("version(\"{scope}/start/{epoch}\") = \"0\""));
            }
            held.push((format!("{scope}/grant"), value));
        }
        // Read both branches. Only SUCCESS identifies this exact pre-start
        // allocation. A matching job value by itself is insufficient.
        if matches!(action, Action::Inspect | Action::InspectStarts) {
            conditions.push(format!("value(\"{record}\") = \"active-{id}\""));
            conditions.push(format!("value(\"cm5/pool/quota/{tenant}\") = \"six-v4\""));
            if let Some(h) = handoff {
                let (previous, old) = h.predecessor()?;
                conditions.push(format!("value(\"{fence}\") = \"{previous}\""));
                for (participant, (scope, _)) in old
                    .bindings(&previous, "resume", &h.source.crl)
                    .1
                    .into_iter()
                    .enumerate()
                {
                    h.compare_starts(&mut conditions, &scope, participant);
                }
            } else {
                conditions.push(format!("version(\"{fence}\") = \"0\""));
            }
            for (key, value) in held {
                conditions.push(format!("value(\"{key}\") = \"{value}\""));
            }
            reads.push(format!("get {record}"));
            return Ok(format!(
                "{}\n\n{}\n\nget {record}\n\n",
                conditions.join("\n"),
                reads.join("\n")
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
                Action::InspectRetired,
                Action::InspectStarts,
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

fn coordinator_default() -> bool {
    true
}
fn coordinator_present(started: &bool) -> bool {
    *started
}
fn all_workers() -> u8 {
    0x3f
}
fn full_start(mask: &u8) -> bool {
    *mask == all_workers()
}

// Each predecessor keeps the same six boards, worker-local list and
// identities. Only the delivered list, epoch and checkpoint may change.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(
        default = "coordinator_default",
        skip_serializing_if = "coordinator_present"
    )]
    pub started_coordinator: bool,
    #[serde(default = "all_workers", skip_serializing_if = "full_start")]
    pub started_workers: u8,
    pub epoch: String,
    pub crl: String,
    pub checkpoint: String,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Handoff {
    pub source: Reservation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous: Vec<Step>,
    pub epoch: String,
    pub crl: String,
    pub checkpoint: String,
}

impl Handoff {
    /// Prepare a new request only. A fresh fence and comparison of all
    /// starts in resume() remain mandatory even when nothing was launched.
    pub fn retry_unstarted(&self, epoch: String) -> Result<Self> {
        self.id()?;
        let mut next = self.clone();
        next.previous.push(Step {
            started_coordinator: false,
            started_workers: 0,
            epoch: self.epoch.clone(),
            checkpoint: self.checkpoint.clone(),
            crl: self.crl.clone(),
        });
        next.epoch = epoch;
        next.id()?;
        Ok(next)
    }

    fn at(&self, epoch: &str, crl: &str) -> Reservation {
        Reservation {
            epoch: epoch.into(),
            crl: crl.into(),
            ..self.source.clone()
        }
    }

    fn next(&self) -> Reservation {
        self.at(&self.epoch, &self.crl)
    }

    // Preserve the original first-handoff digest exactly. Each later
    // allocation commits to its predecessor, not just its launch fields.
    fn predecessor(&self) -> Result<(String, Reservation)> {
        ensure!(self.previous.len() < 8, "handoff limit reached");
        let mut epochs = BTreeSet::from([&self.source.epoch, &self.epoch]);
        ensure!(epochs.len() == 2, "reused epoch");
        let mut id = self.source.id()?;
        let mut old = self.source.clone();
        let mut mask = Some(all_workers());
        for (index, step) in self.previous.iter().enumerate() {
            ensure!(step.started_workers <= all_workers(), "invalid worker mask");
            ensure!(
                step.started_coordinator || step.started_workers == 0,
                "worker starts require coordinator start"
            );
            if !full_start(&step.started_workers) {
                let successor = self
                    .previous
                    .get(index + 1)
                    .map_or(&self.checkpoint, |s| &s.checkpoint);
                ensure!(
                    successor == &step.checkpoint,
                    "partial recovery changed checkpoint"
                );
            }
            ensure!(epochs.insert(&step.epoch), "reused epoch");
            old = self.at(&step.epoch, &step.crl);
            id = Self::link(id, &old, &step.checkpoint, mask)?;
            mask = step.started_coordinator.then_some(step.started_workers);
        }
        Ok((id, old))
    }

    pub fn id(&self) -> Result<String> {
        Self::link(
            self.predecessor()?.0,
            &self.next(),
            &self.checkpoint,
            self.previous.last().map_or(Some(all_workers()), |step| {
                step.started_coordinator.then_some(step.started_workers)
            }),
        )
    }

    fn link(id: String, next: &Reservation, checkpoint: &str, mask: Option<u8>) -> Result<String> {
        ensure!(
            checkpoint.len() == 64
                && checkpoint
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "invalid checkpoint digest"
        );
        // Observed starts belong to the transition out of an allocation.
        // They cannot change the ID that was issued before its workers ran.
        // None distinguishes an unstarted coordinator from one that has
        // consumed its grant but has no workers. Preserve existing domains.
        let hash = match mask {
            None => Sha256::new().chain_update(b"agentos-cm5-v4-unstarted-resume-v1\0"),
            Some(m) if full_start(&m) => {
                Sha256::new().chain_update(b"agentos-cm5-v4-six-resume-v1\0")
            }
            Some(m) => Sha256::new()
                .chain_update(b"agentos-cm5-v4-partial-resume-v1\0")
                .chain_update([m]),
        };
        let hash = hash
            .chain_update(id)
            .chain_update(next.id()?)
            .chain_update(checkpoint);
        Ok(format!("{:x}", hash.finalize()))
    }

    fn compare_source(&self, conditions: &mut Vec<String>) -> Result<()> {
        let (id, old) = self.predecessor()?;
        let job = &old.job;
        conditions.push(format!("value(\"cm5/pool/job/{job}\") = \"active-{id}\""));
        conditions.push(format!("value(\"cm5/pool/fence/{job}\") = \"{id}\""));
        let mode = if self.previous.is_empty() {
            "new"
        } else {
            "resume"
        };
        let (holds, grants) = old.bindings(&id, mode, &self.source.crl);
        for (key, value) in holds {
            conditions.push(format!("value(\"{key}\") = \"{value}\""));
        }
        for (participant, (scope, value)) in grants.into_iter().enumerate() {
            conditions.push(format!("value(\"{scope}/grant\") = \"{value}\""));
            self.compare_starts(conditions, &scope, participant);
        }
        Ok(())
    }

    fn compare_starts(&self, conditions: &mut Vec<String>, scope: &str, participant: usize) {
        let initial = &self.source.epoch;
        conditions.push(format!("version(\"{scope}/start/{initial}\") = \"1\""));
        for step in &self.previous {
            // bindings() lists the coordinator first, then worker slots 0..5.
            let present = if participant == 0 {
                step.started_coordinator
            } else {
                step.started_workers & (1 << (participant - 1)) != 0
            };
            conditions.push(format!(
                "version(\"{scope}/start/{}\") = \"{}\"",
                step.epoch,
                u8::from(present)
            ));
        }
    }
    pub fn record_fence(&self) -> Result<String> {
        Ok(fence_transaction(
            &self.source.job,
            &self.id()?,
            Some(&self.predecessor()?.0),
        ))
    }
    pub fn inspect_fence(&self) -> Result<String> {
        Ok(inspect_fence(&self.source.job, &self.id()?))
    }
    pub fn inspect(&self) -> Result<String> {
        self.next().build(Action::Inspect, Some(self))
    }
    pub fn inspect_starts(&self) -> Result<String> {
        self.next().build(Action::InspectStarts, Some(self))
    }
    pub fn inspect_retired(&self) -> Result<String> {
        self.next().build(Action::InspectRetired, Some(self))
    }
    pub fn resume(&self) -> Result<String> {
        self.next().build(Action::Reserve, Some(self))
    }
    pub fn retire(&self) -> Result<String> {
        self.next().build(Action::Retire, Some(self))
    }
}
/// Consumption of one-use grants in a single active quorum snapshot.
/// A key does not prove a live process, a completed tile or a fence.
#[derive(Debug, Serialize)]
pub struct StartSnapshot {
    pub allocation: String,
    pub epoch: String,
    pub started_coordinator: bool,
    pub started_workers: u8,
}

impl Reservation {
    pub fn check_starts(&self, reply: &[u8]) -> Result<StartSnapshot> {
        self.decode_starts(self.id()?, reply)
    }

    fn decode_starts(&self, id: String, reply: &[u8]) -> Result<StartSnapshot> {
        use anyhow::Context;
        // etcdctl 3.5.16 emits one separator per range, including absent
        // keys. Fetch keys only so values cannot forge response framing.
        let mut rows = std::str::from_utf8(reply)?
            .strip_prefix("SUCCESS\n")
            .context("start snapshot not confirmed")?;
        let mut mask = 0u8;
        for (i, (scope, _)) in self
            .bindings(&id, "new", &self.crl)
            .1
            .into_iter()
            .enumerate()
        {
            rows = rows.strip_prefix('\n').context("missing range separator")?;
            let key = format!("{scope}/start/{}\n\n", self.epoch);
            if let Some(rest) = rows.strip_prefix(&key) {
                mask |= 1 << i;
                rows = rest;
            }
        }
        ensure!(
            rows == format!("\ncm5/pool/job/{}\nactive-{id}\n", self.job),
            "mismatched start snapshot"
        );
        Ok(StartSnapshot {
            allocation: id,
            epoch: self.epoch.clone(),
            started_coordinator: mask & 1 != 0,
            started_workers: mask >> 1,
        })
    }
}

impl Handoff {
    pub fn check_starts(&self, reply: &[u8]) -> Result<StartSnapshot> {
        self.next().decode_starts(self.id()?, reply)
    }
}

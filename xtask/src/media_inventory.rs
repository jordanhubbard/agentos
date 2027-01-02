// SPDX-License-Identifier: BSD-2-Clause
//! Capacity hints for the build host. No disk access or authorization.
use crate::media_capacity::{valid_capacity, PC99_MIN, PI5B_MIN, SETUP_MIN};
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Disk {
    pub path: String,
    pub bytes: u64,
    pub sequence: u64,
    pub serial: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    schema: u8,
    inventory_only: bool,
    pub pc99: Disk,
    pub pi5b: Disk,
    pub setup: Disk,
}

pub fn device(path: &str) -> Result<&str> {
    let name = path.strip_prefix("/dev/").context("expected /dev/sdX")?;
    ensure!(
        matches!(name.as_bytes(), [b's', b'd', b'a'..=b'z']),
        "expected whole /dev/sdX"
    );
    Ok(name)
}

pub fn check_serial(serial: &str) -> Result<()> {
    ensure!(
        (1..128).contains(&serial.len())
            && serial
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "unexpected USB serial"
    );
    Ok(())
}

impl Inventory {
    pub fn new([pc99, pi5b, setup]: [Disk; 3]) -> Result<Self> {
        let this = Self {
            schema: 1,
            inventory_only: true,
            pc99,
            pi5b,
            setup,
        };
        this.validate()?;
        Ok(this)
    }

    pub(crate) fn parse(input: &[u8]) -> Result<Self> {
        // Unknown JSON keys can contain terminal control sequences. Only
        // report the location to the operator, never the parser's raw text.
        let location = |e: serde_json::Error| {
            anyhow::anyhow!(
                "invalid USB inventory at line {} column {}",
                e.line(),
                e.column()
            )
        };
        let this: Self = serde_json::from_slice(input).map_err(location)?;
        // Serde also accepts positional tuples for structs. Require named roles.
        ensure!(
            serde_json::from_slice::<serde_json::Value>(input).map_err(location)?
                == serde_json::to_value(&this)?,
            "expected named inventory fields"
        );
        this.validate()?;
        Ok(this)
    }

    fn validate(&self) -> Result<()> {
        ensure!(
            self.schema == 1 && self.inventory_only,
            "expected USB inventory v1"
        );
        let disks = [&self.pc99, &self.pi5b, &self.setup];
        for (i, (disk, min)) in disks
            .iter()
            .zip([PC99_MIN, PI5B_MIN, SETUP_MIN])
            .enumerate()
        {
            device(&disk.path)?;
            check_serial(&disk.serial)?;
            ensure!(
                disk.sequence != 0 && valid_capacity(disk.bytes, min),
                "invalid disk sequence or capacity"
            );
            ensure!(
                disks[..i].iter().all(|d| d.path != disk.path
                    && d.sequence != disk.sequence
                    && d.serial != disk.serial),
                "ambiguous USB identity"
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn malformed_inventory_never_echoes_terminal_commands() {
        let err = Inventory::parse(br#"{"\u001b[2J":0}"#).unwrap_err();
        assert!(format!("{err:#}").starts_with("invalid USB inventory at line 1 column "));
        assert!(!format!("{err:#}").contains('\x1b'));
    }
}

// SPDX-License-Identifier: BSD-2-Clause
//! Shared frame bounds and decoding for both SSH console readers.
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::io::Read;
pub(super) const SEG: u64 = 1 << 20;
const LIMIT: u64 = SEG * 2 + 512;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Capture {
    pub(super) rotations: u64,
    pub(super) target_start: u64,
    pub(super) discarded_bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub(super) schema: u8,
    pub(super) boot_id: String,
    pub(super) capture: Capture,
    pub(super) length: u64,
    pub(super) offset: Option<u64>,
    pub(super) skipped: Option<u64>,
}

impl Frame {
    pub(super) fn first(&self) -> u64 {
        self.offset.unwrap_or(self.capture.discarded_bytes)
    }
    pub(super) fn end(&self) -> u64 {
        self.first() + self.length
    }
}

pub(super) fn parse(data: &[u8]) -> Result<Frame> {
    let split = data
        .iter()
        .position(|b| *b == b'\n')
        .context("missing header")?;
    ensure!(split < 512);
    let f: Frame =
        serde_json::from_slice(&data[..split]).map_err(|_| anyhow::anyhow!("bad header"))?;
    ensure!(valid_boot(&f.boot_id));
    let c = &f.capture;
    ensure!(c.rotations.checked_mul(SEG) == Some(c.target_start));
    ensure!(c.discarded_bytes == c.target_start.saturating_sub(SEG));
    ensure!(f.length == (data.len() - split - 1) as u64 && f.length <= SEG * 2);
    match (f.schema, f.offset, f.skipped) {
        (1, None, None) => {}
        (2, Some(at), Some(loss)) => {
            ensure!(at >= c.discarded_bytes && loss <= at && (loss == 0 || at == c.discarded_bytes))
        }
        _ => anyhow::bail!("invalid cursor fields"),
    }
    let end = f.first().checked_add(f.length).context("offset overflow")?;
    ensure!(end >= c.target_start && end - c.target_start <= SEG);
    Ok(f)
}
pub(super) fn bounded(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= LIMIT as usize, "oversized frame");
    Ok(bytes)
}

// These IDs also become remote shell arguments. Accept only lowercase UUIDs.
pub(super) fn valid_boot(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => matches!(b, b'0'..=b'9' | b'a'..=b'f'),
        })
}

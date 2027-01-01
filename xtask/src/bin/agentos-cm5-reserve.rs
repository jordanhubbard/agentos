// SPDX-License-Identifier: BSD-2-Clause
use anyhow::{bail, ensure, Result};
use std::io::{Read, Write};
use xtask::cm5_reservation::{Action, Reservation};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let op = args.next();
    ensure!(args.next().is_none(), "expected one operation");
    let mut input = Vec::new();
    std::io::stdin().take(8193).read_to_end(&mut input)?;
    ensure!(input.len() <= 8192, "reservation too large");
    let r: Reservation = serde_json::from_slice(&input)?;
    let out = match op.as_deref() {
        Some("id") => format!("{}\n", r.id()?),
        Some("reserve") => r.transaction(Action::Reserve)?,
        Some("cancel") => r.transaction(Action::Cancel)?,
        Some("retire") => r.transaction(Action::Retire)?,
        _ => bail!("usage: agentos-cm5-reserve id|reserve|cancel|retire < request.json"),
    };
    std::io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

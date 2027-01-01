// SPDX-License-Identifier: BSD-2-Clause
use anyhow::{bail, ensure, Result};
use std::io::{Read, Write};
use xtask::cm5_reservation::{Action, Handoff, Reservation};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let op = args.next();
    ensure!(args.next().is_none(), "expected one operation");
    let mut input = Vec::new();
    std::io::stdin().take(8193).read_to_end(&mut input)?;
    ensure!(input.len() <= 8192, "reservation too large");
    let request = || serde_json::from_slice::<Reservation>(&input);
    let handoff = || serde_json::from_slice::<Handoff>(&input);
    let out = match op.as_deref() {
        Some("id") => format!("{}\n", request()?.id()?),
        Some("reserve") => request()?.transaction(Action::Reserve)?,
        Some("cancel") => request()?.transaction(Action::Cancel)?,
        Some("retire") => request()?.transaction(Action::Retire)?,
        Some("handoff-id")=>format!("{}\n",handoff()?.id()?),Some("resume")=>handoff()?.resume()?,Some("retire-resumed")=>handoff()?.retire()?,
        _ => bail!("usage: agentos-cm5-reserve id|reserve|cancel|retire|handoff-id|resume|retire-resumed < request.json"),
    };
    std::io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

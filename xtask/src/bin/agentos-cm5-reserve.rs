// SPDX-License-Identifier: BSD-2-Clause
use anyhow::{bail, ensure, Result};
use std::io::{Read, Write};
use xtask::cm5_reservation::{Action, Handoff, Reservation};

fn read_reply(path: &str, limit: usize) -> Result<Vec<u8>> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(path)?;
    ensure!(
        file.metadata()?.is_file(),
        "expected regular inspection reply"
    );
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= limit, "oversized inspection reply");
    Ok(bytes)
}

// Require the exact 3.5.16 text reply, including blank line and final
// newline. This checks a trusted, freshly captured response, not freshness.
fn check_reply(path: &str, job: &str, id: String, prefix: &str) -> Result<String> {
    let observation = if prefix == "active" {
        "unstarted"
    } else {
        prefix
    };
    let expected = format!("SUCCESS\n\ncm5/pool/job/{job}\n{prefix}-{id}\n");
    let bytes = read_reply(path, expected.len())?;
    ensure!(bytes == expected.as_bytes(), "unconfirmed reservation");
    Ok(format!("observed-{observation} {id}\n"))
}

fn check_fence(path: &str, job: &str, id: String) -> Result<String> {
    let expected = format!("SUCCESS\n\ncm5/pool/fence/{job}\n{id}\n");
    // A normal failed comparison returns a longer job record. Report it
    // as unconfirmed while bounding input even for a corrupt transcript.
    ensure!(
        read_reply(path, 256)? == expected.as_bytes(),
        "unconfirmed fence record"
    );
    Ok(format!("observed-fence-record {id}\n"))
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let op = args.next();
    let mut reply = || -> Result<String> {
        args.next()
            .ok_or_else(|| anyhow::anyhow!("missing inspection reply path"))
    };
    let mut input = Vec::new();
    std::io::stdin().take(8193).read_to_end(&mut input)?;
    ensure!(input.len() <= 8192, "reservation too large");
    let request = || serde_json::from_slice::<Reservation>(&input);
    let handoff = || serde_json::from_slice::<Handoff>(&input);
    let original = |path: String, prefix: &str| {
        let r = request()?;
        check_reply(&path, &r.job, r.id()?, prefix)
    };
    let resumed = |path: String, prefix: &str| {
        let h = handoff()?;
        check_reply(&path, &h.source.job, h.id()?, prefix)
    };
    let out = match op.as_deref() {
        Some("id") => format!("{}\n", request()?.id()?),
        Some("reserve") => request()?.transaction(Action::Reserve)?,
        Some("record-fence") => request()?.record_fence()?,
        Some("record-fence-resumed") => handoff()?.record_fence()?,
        Some("inspect-fence") => request()?.inspect_fence()?,
        Some("inspect-fence-resumed") => handoff()?.inspect_fence()?,
        Some("check-inspect-fence") => {
            let r = request()?;
            check_fence(&reply()?, &r.job, r.id()?)?
        }
        Some("check-inspect-fence-resumed") => {
            let h = handoff()?;
            check_fence(&reply()?, &h.source.job, h.id()?)?
        }
        Some("check-inspect") => original(reply()?, "active")?,
        Some("check-inspect-retired") => original(reply()?, "retired")?,
        Some("check-inspect-cancelled") => original(reply()?, "cancelled")?,
        Some("check-inspect-resumed") => resumed(reply()?, "active")?,
        Some("check-inspect-retired-resumed") => resumed(reply()?, "retired")?,
        Some("check-inspect-starts" | "check-inspect-starts-resumed") => {
            let bytes = read_reply(&reply()?, 2048)?;
            let snapshot = if op.as_deref() == Some("check-inspect-starts") {
                request()?.check_starts(&bytes)?
            } else {
                handoff()?.check_starts(&bytes)?
            };
            format!("{}\n", serde_json::to_string(&snapshot)?)
        }
        Some("inspect-starts") => request()?.transaction(Action::InspectStarts)?,
        Some("inspect-starts-resumed") => handoff()?.inspect_starts()?,
        Some("inspect-cancelled") => request()?.inspect_cancelled()?,
        Some("inspect-retired") => request()?.transaction(Action::InspectRetired)?,
        Some("inspect-retired-resumed") => handoff()?.inspect_retired()?,
        Some("inspect") => request()?.transaction(Action::Inspect)?,
        Some("inspect-resumed") => handoff()?.inspect()?,
        Some("cancel") => request()?.transaction(Action::Cancel)?,
        Some("retire") => request()?.transaction(Action::Retire)?,
        Some("handoff-id") => format!("{}\n", handoff()?.id()?),
        Some("retry-unstarted") => {
            let epoch = args
                .next()
                .ok_or_else(|| anyhow::anyhow!("missing successor epoch"))?;
            let next = handoff()?.retry_unstarted(epoch)?;
            let encoded = serde_json::to_string(&next)?;
            ensure!(encoded.len() < 8192, "successor too large");
            format!("{encoded}\n")
        }
        Some("resume") => handoff()?.resume()?,
        Some("retire-resumed") => handoff()?.retire()?,
        _ => bail!("unknown or missing reservation operation"),
    };
    ensure!(args.next().is_none(), "unexpected extra arguments");
    std::io::stdout().write_all(out.as_bytes())?;
    Ok(())
}

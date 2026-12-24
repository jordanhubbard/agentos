// SPDX-License-Identifier: BSD-2-Clause
//! Replay the public subset of the two EFI storage trials.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{fs, path::Path};

fn verify(events: &[Value], bytes: u64) -> Result<()> {
    let mut rows = events.iter();
    let mut next = || rows.next().context("short handoff");
    let source = next()?;
    ensure!(source["stage"] == "session");
    let src = source["qemu_pid"].as_u64().context("source pid")?;
    let withdrawal = next()?;
    ensure!(withdrawal["withdrawn"] == "session" && withdrawal["qemu"] == src);
    let first = next()?;
    ensure!(first["old_efi_client_refused"] == 1 && first["read_write_flush_reconnect"] == true);
    let retirement = next()?;
    let digest = retirement["retired"]
        .as_str()
        .context("missing source digest")?;
    ensure!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()));
    ensure!(retirement["bytes"] == bytes && retirement["source_inode"].is_u64());
    ensure!(next()?["anonymous_refused"] == true);
    for failure in ["short disk at 1048576", "cold disk mismatch"] {
        let failed = next()?;
        ensure!(failed["rejected_transfer"] == failure && failed["published"] == false);
    }
    let transfer = next()?;
    ensure!(
        transfer["received"] == digest
            && transfer["bytes"] == bytes
            && transfer["destination_inode"].is_u64()
            && transfer["destination_inode"] != retirement["source_inode"]
    );
    let receiver = next()?;
    ensure!(receiver["stage"] == "restart");
    let dst = receiver["qemu_pid"].as_u64().context("receiver pid")?;
    ensure!(dst > 1 && src > 1 && dst != src);
    let stop = next()?;
    ensure!(stop["withdrawn"] == "restart" && stop["qemu"] == dst);
    for record in [withdrawal, stop] {
        ensure!(
            record["bytes"] == bytes && record["synced_writes"].as_u64().unwrap_or_default() > 0
        );
    }
    let last = next()?;
    ensure!(last["old_efi_client_refused"] == 2 && last["read_write_flush_reconnect"] == true);
    ensure!(next()?["retired_unchanged"] == digest);
    let end = next()?;
    ensure!(end["shutdowns"] == 2 && end["qemu_pids"][1] == src && end["qemu_pids"][2] == dst);
    ensure!(rows.next().is_none());
    Ok(())
}

#[test]
fn supervised_efi_withdrawal_precedes_transfer() -> Result<()> {
    for (name, bytes) in [("rocky", 8724152320), ("nixos", 8725200896)] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec24/efi-fence")
            .join(format!("{name}.jsonl"));
        let events = fs::read_to_string(path)?
            .lines()
            .map(serde_json::from_str)
            .collect::<serde_json::Result<Vec<Value>>>()?;
        verify(&events, bytes)?;
        for i in 0..events.len() {
            let mut missing = events.clone();
            missing.remove(i);
            assert!(verify(&missing, bytes).is_err());
        }
        for (index, key, bad) in [
            (1, "synced_writes", 0),
            (8, "qemu_pid", 1),
            (10, "old_efi_client_refused", 1),
        ] {
            let mut altered = events.clone();
            altered[index][key] = bad.into();
            assert!(verify(&altered, bytes).is_err());
        }
        let mut early = events;
        early.swap(2, 7);
        assert!(verify(&early, bytes).is_err());
    }
    Ok(())
}

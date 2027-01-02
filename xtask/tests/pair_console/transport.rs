// SPDX-License-Identifier: BSD-2-Clause
//! Break only a private TCP stream. Neither endpoint decodes SSH here.
use super::{current_boots, text, watcher, ROLES};
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    fs,
    io::{self, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Output,
    thread,
    time::{Duration, Instant},
};

const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;
const LIMIT: Duration = Duration::from_secs(6);

fn relay(listener: TcpListener, port: u16, cut: Option<u64>) -> Result<u64> {
    let deadline = Instant::now() + LIMIT;
    listener.set_nonblocking(true)?;
    let (mut client, peer) = loop {
        match listener.accept() {
            Ok(pair) => break pair,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(e) => return Err(e.into()),
        }
    };
    ensure!(peer.ip() == LOCAL);
    drop(listener);
    let mut server = TcpStream::connect_timeout(&(LOCAL, port).into(), LIMIT)?;
    for socket in [&client, &server] {
        socket.set_read_timeout(Some(LIMIT))?;
        socket.set_write_timeout(Some(LIMIT))?;
    }
    thread::scope(|scope| {
        let mut incoming = client.try_clone()?;
        let mut upstream = server.try_clone()?;
        let send = scope.spawn(move || {
            let result = io::copy(&mut incoming, &mut upstream);
            let _ = upstream.shutdown(Shutdown::Write);
            result
        });
        let received = io::copy(
            &mut (&mut server).take(cut.unwrap_or(u64::MAX)),
            &mut client,
        )?;
        if let Some(limit) = cut {
            ensure!(received == limit, "SSH stream ended before cut");
            // Require actual additional encrypted data beyond the chosen
            // boundary. Never save or examine the encrypted payload.
            server.read_exact(&mut [0])?;
        }
        let _ = client.shutdown(Shutdown::Both);
        let _ = server.shutdown(Shutdown::Both);
        let sent = send
            .join()
            .map_err(|_| anyhow::anyhow!("relay thread failed"))?;
        if cut.is_none() {
            sent?;
        }
        Ok(received)
    })
}

fn private_file(path: &Path, bytes: &[u8]) -> Result<()> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?
        .write_all(bytes)?;
    Ok(())
}

// Keep the real manifest unchanged. Put the transient hard link beside
// the key inside the disposable supervisor scratch so it cannot outlive it.
fn sample(root: &Path, index: usize, boot: &str, cut: Option<u64>) -> Result<(Output, u64)> {
    let path = PathBuf::from(std::env::var("PAIR_STATE")?).join("session.json");
    let manifest = fs::read(&path)?;
    let mut pool: Vec<Value> = serde_json::from_slice(&manifest)?;
    ensure!(pool.len() == 2 && pool[index]["boot"] == boot);
    let role = ROLES[index];
    let identity = PathBuf::from(pool[index]["identity"].as_str().context("identity")?);
    let parent = xtask::media_transfer::private_parent(&identity)?;
    ensure!(identity == parent.join(role) && fs::symlink_metadata(&identity)?.is_file());
    let shadow = tempfile::tempdir_in(parent)?;
    let selected = shadow.path();
    fs::set_permissions(selected, fs::Permissions::from_mode(0o700))?;
    xtask::media_transfer::private_parent(&selected.join("session.json"))?;
    let original = fs::read_to_string(identity.with_extension("pin"))?;
    let port = u16::try_from(pool[index]["port"].as_u64().context("port")?)?;
    let key = original
        .strip_prefix(&format!("[127.0.0.1]:{port} "))
        .context("loopback pin")?;
    let listener = TcpListener::bind((LOCAL, 0))?;
    let local = listener.local_addr()?.port();
    for (entry, name) in pool.iter_mut().zip(ROLES) {
        entry["identity"] = serde_json::to_value(selected.join(name))?;
        entry["known_hosts"] = serde_json::to_value(selected.join(name).with_extension("pin"))?;
    }
    pool[index]["port"] = local.into();
    private_file(
        &selected.join(role).with_extension("pin"),
        format!("[127.0.0.1]:{local} {key}").as_bytes(),
    )?;
    private_file(&selected.join("session.json"), &serde_json::to_vec(&pool)?)?;
    let links = fs::metadata(&identity)?.nlink();
    fs::hard_link(&identity, selected.join(role))?;
    let mut cmd = watcher(root, role, boot, 1)?;
    cmd.env("PAIR_STATE", selected).arg("--pair-watch");
    let result = thread::scope(|scope| -> Result<_> {
        let task = scope.spawn(move || relay(listener, port, cut));
        let out = cmd.output()?;
        let count = task.join().map_err(|_| anyhow::anyhow!("relay failed"))??;
        Ok((out, count))
    });
    shadow.close()?;
    ensure!(fs::metadata(&identity)?.nlink() == links);
    ensure!(fs::read(path)? == manifest, "live manifest changed");
    result
}

#[test]
#[ignore = "requires quiet installed QEMU pair and private loopback forwarding"]
fn cut() -> Result<()> {
    let boots = current_boots()?;
    let work = tempfile::tempdir()?;
    for (i, role) in ROLES.into_iter().enumerate() {
        let boot = &boots[i];
        let first = work.path().join(role);
        let (out, total) = sample(&first, i, boot, None)?;
        let row: Value = serde_json::from_str(&text(out)?)?;
        let payload = row["length"].as_u64().context("payload size")?;
        ensure!(
            row["boot_id"] == *boot && row["skipped"] == 0 && payload > 1024 && total > payload
        );
        let failed = first.with_extension("failed");
        let (out, forwarded) = sample(&failed, i, boot, Some(total - payload / 2))?;
        ensure!(
            out.status.code() == Some(1)
                && out.stdout.is_empty()
                && String::from_utf8_lossy(&out.stderr).contains("management SSH failed")
                && failed.read_dir()?.count() == 0,
            "cut published a frame or failed for a different reason"
        );
        let retry = first.with_extension("retry");
        let same: Value = serde_json::from_str(&text(
            watcher(&retry, role, boot, 1)?
                .arg("--pair-watch")
                .output()?,
        )?)?;
        ensure!(same == row && fs::read(first.join("000"))? == fs::read(retry.join("000"))?);
        println!("{role} control={total} cut={forwarded} more_data=true published=0 identical_retry={payload}");
    }
    Ok(())
}

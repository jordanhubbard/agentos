// SPDX-License-Identifier: BSD-2-Clause
//! Disposable loopback-only fault injection. No TLS termination.
use super::*;
use std::io::{ErrorKind, Read};
use std::net::SocketAddrV4;

fn committed(store: &Cluster, id: &str) -> Result<bool> {
    let key = format!("cm5/pool/fence/{JOB}");
    let reply = output(store.ctl("fencer").args(["get", &key]))?;
    Ok(reply == format!("{key}\n{id}"))
}

// Gate every return chunk, including handshake traffic, on a fresh
// linearizable read. In this quiescent fixture only this transaction
// can change the fence. A successful reply cannot precede its commit.
fn relay(
    store: &Cluster,
    id: &str,
    listener: &TcpListener,
    address: SocketAddrV4,
) -> Result<usize> {
    let start = Instant::now();
    listener.set_nonblocking(true)?;
    let (mut caller, _) = loop {
        ensure!(
            start.elapsed() < Duration::from_secs(5),
            "no fencer connection"
        );
        match listener.accept() {
            Ok(pair) => break pair,
            Err(e) if e.kind() == ErrorKind::WouldBlock => sleep(Duration::from_millis(2)),
            Err(e) => return Err(e.into()),
        }
    };
    let mut voter = TcpStream::connect_timeout(&address.into(), Duration::from_secs(2))?;
    for s in [&caller, &voter] {
        s.set_read_timeout(Some(Duration::from_millis(5)))?;
        s.set_write_timeout(Some(Duration::from_secs(2)))?;
    }
    let mut buf = [0; 16384];
    loop {
        for returning in [false, true] {
            ensure!(
                start.elapsed() < Duration::from_secs(5),
                "fencer relay timeout"
            );
            let (src, dst) = if returning {
                (&mut voter, &mut caller)
            } else {
                (&mut caller, &mut voter)
            };
            let n = match src.read(&mut buf) {
                Ok(0) => bail!("TLS stream closed before cut"),
                Ok(n) => n,
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    continue
                }
                Err(e) => return Err(e.into()),
            };
            if returning && committed(store, id)? {
                return Ok(n);
            }
            dst.write_all(&buf[..n])?;
        }
    }
}

pub(super) fn submit(run: &Run, store: &Cluster, txn: &str, name: &str, id: &str) -> Result<()> {
    ensure!(!committed(store, id)?, "fence already recorded");
    let address = store.endpoints[store.index]
        .strip_prefix("https://")
        .context("expected HTTPS voter")?
        .parse::<SocketAddrV4>()?;
    ensure!(*address.ip() == transport::address(store.index));
    // Preserve the voter's IP SAN and hold the port until client exit.
    // Only the initial connection is accepted.
    let listener = TcpListener::bind((*address.ip(), 0))?;
    let endpoint = format!("https://{}", listener.local_addr()?);
    let mut cmd = client(&endpoint, store.private.path(), "fencer");
    let mut process = launch_client(run, txn, name, &mut cmd)?;
    let withheld = relay(store, id, &listener, address)?;
    let status = process.finish_status(10)?;
    let err = fs::read_to_string(run.dir.join(format!("{name}.stderr")))?;
    ensure!(
        status.code() == Some(1)
            && fs::metadata(run.dir.join(format!("{name}.log")))?.len() == 0
            && err.lines().last()
                == Some(
                    "Error: rpc error: code = Unavailable desc = error reading from server: EOF"
                ),
        "expected failed client without verdict, got {status}"
    );
    println!(
        "{}",
        json!({"fence_cut":name,"withheld_bytes":withheld,"exit":status.code(),"stdout_bytes":0,"observed":id})
    );
    Ok(())
}

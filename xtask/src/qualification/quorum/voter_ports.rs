// SPDX-License-Identifier: BSD-2-Clause
//! Landlock TCP rules distinguish ports, not loopback addresses.
use super::{transport, TcpListener};
use anyhow::{ensure, Result};

pub(super) fn reserve() -> Result<Vec<TcpListener>> {
    allocate(|index| TcpListener::bind((transport::address(index), 0)))
}

fn allocate(
    mut bind: impl FnMut(usize) -> std::io::Result<TcpListener>,
) -> Result<Vec<TcpListener>> {
    let mut listeners = Vec::with_capacity(6);
    let mut ports = std::collections::BTreeSet::new();
    // Keep rejected sockets open so the kernel cannot immediately
    // return the same candidate on the next bind to that address.
    let mut collisions = Vec::new();
    while listeners.len() < 6 {
        let socket = bind(listeners.len())?;
        if ports.insert(socket.local_addr()?.port()) {
            listeners.push(socket);
        } else {
            collisions.push(socket);
            ensure!(collisions.len() < 32, "voter port collision limit");
        }
    }
    Ok(listeners)
}

#[cfg(target_os = "linux")]
pub(super) fn persisted(clients: &[String], peers: &[String]) -> Result<Vec<std::net::SocketAddr>> {
    use anyhow::Context;
    ensure!(
        clients.len() == 3 && peers.len() == 3,
        "incomplete endpoints"
    );
    let mut ports = std::collections::BTreeSet::new();
    clients
        .iter()
        .chain(peers)
        .enumerate()
        .map(|(i, url)| {
            let addr: std::net::SocketAddr = url
                .strip_prefix("https://")
                .context("expected TLS")?
                .parse()?;
            ensure!(
                addr.ip() == transport::address(i) && addr.port() != 0,
                "invalid persisted endpoint"
            );
            ensure!(ports.insert(addr.port()), "duplicate voter port");
            Ok(addr)
        })
        .collect()
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn restore_refuses_ambiguous_voter_ports() {
        let mut urls = [36901, 36901, 44249, 46241, 37621, 38383]
            .into_iter()
            .enumerate()
            .map(|(i, port)| format!("https://{}:{port}", transport::address(i)))
            .collect::<Vec<_>>();
        assert_eq!(
            persisted(&urls[..3], &urls[3..]).unwrap_err().to_string(),
            "duplicate voter port"
        );
        urls[1] = "https://127.0.0.2:36902".into();
        let restored = persisted(&urls[..3], &urls[3..]).unwrap();
        assert_eq!(restored.len(), 6);
        assert_eq!(restored[1].port(), 36902);
        urls[4] = "https://127.0.0.1:36902".into();
        assert!(persisted(&urls[..3], &urls[3..]).is_err());
    }

    #[test]
    fn numeric_collision_between_loopback_addresses_is_retried() {
        let mut port = 0;
        let mut forced = false;
        let listeners = allocate(|index| {
            let candidate = if index == 1 && !forced {
                forced = true;
                port
            } else {
                0
            };
            let socket = TcpListener::bind((transport::address(index), candidate))?;
            if index == 0 {
                port = socket.local_addr()?.port();
            }
            Ok(socket)
        })
        .unwrap();
        assert!(forced);
        assert_eq!(listeners.len(), 6);
        let mut ports = std::collections::BTreeSet::new();
        for (index, listener) in listeners.iter().enumerate() {
            let addr = listener.local_addr().unwrap();
            assert_eq!(addr.ip(), transport::address(index));
            assert!(ports.insert(addr.port()));
        }
        assert_eq!(listeners[0].local_addr().unwrap().port(), port);
        TcpListener::bind((transport::address(1), port)).unwrap();
    }

    #[test]
    fn exhaustion_drops_all_reservations() {
        let first = TcpListener::bind((transport::address(0), 0)).unwrap();
        let addr = first.local_addr().unwrap();
        let mut attempts = 0;
        let result = allocate(|_| {
            attempts += 1;
            first.try_clone()
        });
        drop(first);
        assert_eq!(
            result.unwrap_err().to_string(),
            "voter port collision limit"
        );
        assert_eq!(attempts, 33);
        TcpListener::bind(addr).unwrap();
    }
}

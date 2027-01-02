// SPDX-License-Identifier: BSD-2-Clause
//! Shared SSH manager identity and path checks. Consumers restrict topology.
use anyhow::{ensure, Result};
use serde::Deserialize;
#[path = "address.rs"]
mod address;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Member {
    #[serde(default = "loopback")]
    pub(super) address: std::net::Ipv4Addr,
    pub(super) boot: String,
    pub(super) port: u16,
    pub(super) identity: String,
    pub(super) known_hosts: String,
}

pub(super) fn loopback() -> std::net::Ipv4Addr {
    std::net::Ipv4Addr::LOCALHOST
}

pub(super) fn valid_boot(boot: &str) -> bool {
    boot.len() == 36
        && boot.bytes().enumerate().all(|(j, b)| {
            if matches!(j, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}

pub(super) fn inventory(raw: &str) -> Result<Vec<Member>> {
    validated(serde_json::from_str(raw)?)
}

pub(super) fn validated(nodes: Vec<Member>) -> Result<Vec<Member>> {
    ensure!((1..=16).contains(&nodes.len()), "expected 1..16 managers");
    for (i, node) in nodes.iter().enumerate() {
        address::validate(node.address)?;
        ensure!(
            node.port != 0 && valid_boot(&node.boot),
            "invalid manager identity"
        );
        ensure!(
            nodes[..i]
                .iter()
                .all(|p| (p.address, p.port) != (node.address, node.port)
                    && !p.boot.eq_ignore_ascii_case(&node.boot)),
            "duplicate manager"
        );
        for path in [&node.identity, &node.known_hosts] {
            ensure!(
                path.starts_with('/')
                    && path
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b)),
                "unsafe credential path"
            );
        }
    }
    Ok(nodes)
}

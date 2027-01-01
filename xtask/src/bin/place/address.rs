// SPDX-License-Identifier: BSD-2-Clause
//! Operator-supplied endpoints, with no resolver or shell syntax.
use anyhow::{ensure, Result};
use std::net::Ipv4Addr;

pub(super) fn validate(ip: Ipv4Addr) -> Result<Ipv4Addr> {
    ensure!(
        ip == Ipv4Addr::LOCALHOST || ip.is_private(),
        "expected 127.0.0.1 or a private IPv4 management address"
    );
    Ok(ip)
}

#[cfg(test)]
#[test]
fn management_addresses() {
    for ip in [
        "127.0.0.1",
        "192.168.0.1",
        "10.0.0.1",
        "172.16.0.1",
        "172.31.255.2",
    ] {
        assert!(validate(ip.parse().unwrap()).is_ok());
    }
    for ip in [
        "0.0.0.0",
        "127.0.0.2",
        "169.254.1.2",
        "172.15.0.1",
        "172.32.0.1",
        "192.169.0.1",
        "224.0.0.1",
        "255.255.255.255",
    ] {
        assert!(validate(ip.parse().unwrap()).is_err());
    }
}

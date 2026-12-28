// SPDX-License-Identifier: BSD-2-Clause
//! One QEMU Arm FreeBSD DVD boot, one console echo, one SSH ping -c 3.
//! These are trusted lab records. QEMU timestamps and guest RTTs use different clocks.
use anyhow::{ensure, Context, Result};
use serde_json::{json, Value};
use std::{fs, path::Path};

const CLIENT: [u8; 4] = [10, 0, 2, 16];
const GATEWAY: [u8; 4] = [10, 0, 2, 2];
const HOST_MAC: [u8; 6] = [2, 0, 0, 0, 0, 1];
const GW_MAC: [u8; 6] = [0x52, 0x55, 10, 0, 2, 2];

fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8]> {
    let (v, tail) = buf.split_at_checked(n).context("short pcap")?;
    *buf = tail;
    Ok(v)
}

fn checksum_ok(bytes: &[u8]) -> bool {
    let mut sum: u32 = bytes
        .chunks_exact(2)
        .map(|w| u16::from_be_bytes([w[0], w[1]]) as u32)
        .sum();
    while sum > 65535 {
        sum = (sum >> 16) + (sum & 65535);
    }
    sum == 65535
}

#[derive(Default)]
struct Echo {
    sent: Option<u64>,
    payload: Vec<u8>,
    reply: Option<u64>,
    guest_us: Option<u64>,
}

fn observe(mut bytes: &[u8], terminal: &str) -> Result<(Value, Vec<u8>)> {
    // Archive only the fixed-size gateway echo and ARP frames, never SSH or DNS.
    let header = take(&mut bytes, 24)?;
    ensure!(
        header[..8] == [0xd4, 0xc3, 0xb2, 0xa1, 2, 0, 4, 0] && header[20..] == [1, 0, 0, 0],
        "expected little-endian QEMU Ethernet pcap"
    );
    let mut filtered = header.to_vec();
    let mut ids = Vec::new();
    let mut arp = Vec::new();
    let mut samples: [Echo; 4] = Default::default();
    let mut last = 0;
    while !bytes.is_empty() {
        let rec = take(&mut bytes, 16)?;
        let word = |i| u32::from_le_bytes(rec[i..i + 4].try_into().unwrap());
        ensure!(word(4) < 1_000_000 && word(8) == word(12) && (14..=65536).contains(&word(8)));
        let at = u64::from(word(0)) * 1_000_000 + u64::from(word(4));
        ensure!(at >= last, "capture clock regressed");
        last = at;
        let f = take(&mut bytes, word(8) as usize)?;
        match &f[12..14] {
            [8, 6]
                if f.len() >= 42
                    && ((f[28..32] == CLIENT && f[38..42] == GATEWAY)
                        || (f[28..32] == GATEWAY && f[38..42] == CLIENT)) =>
            {
                ensure!(f[14..21] == [0, 1, 8, 0, 6, 4, 0]);
                let request = f[21] == 1;
                if request {
                    ensure!(
                        f.len() == 42
                            && f[28..32] == CLIENT
                            && f[22..28] == HOST_MAC
                            && f[6..12] == HOST_MAC
                    );
                } else {
                    ensure!(
                        f[21] == 2
                            && f.len() == 64
                            && f[28..32] == GATEWAY
                            && f[22..28] == GW_MAC
                            && f[6..12] == GW_MAC
                            && f[..6] == HOST_MAC
                            && f[32..38] == HOST_MAC
                            && f[42..].iter().all(|b| *b == 0)
                    );
                }
                arp.push(json!({"at_us":at,"request":request}));
            }
            [8, 0]
                if f.len() >= 34
                    && f[23] == 1
                    && ((f[26..30] == CLIENT && f[30..34] == GATEWAY)
                        || (f[26..30] == GATEWAY && f[30..34] == CLIENT)) =>
            {
                ensure!(
                    f.len() == 98
                        && f[14] == 0x45
                        && f[16..18] == [0, 84]
                        && checksum_ok(&f[14..34])
                        && checksum_ok(&f[34..]),
                    "invalid gateway echo"
                );
                let request = f[26..30] == CLIENT;
                if request {
                    ensure!(f[..6] == GW_MAC && f[6..12] == HOST_MAC && f[34..36] == [8, 0]);
                } else {
                    ensure!(f[..6] == HOST_MAC && f[6..12] == GW_MAC && f[34..36] == [0, 0]);
                }
                let id = u16::from_be_bytes([f[38], f[39]]);
                let seq = u16::from_be_bytes([f[40], f[41]]) as usize;
                if !ids.contains(&id) {
                    ensure!(request && ids.len() < 2);
                    ids.push(id);
                }
                let console = ids[0] == id;
                ensure!(if console {
                    seq == 0
                } else {
                    seq < 3 && samples[0].reply.is_some()
                });
                let row = &mut samples[if console { 0 } else { seq + 1 }];
                if request {
                    ensure!(row.sent.replace(at).is_none(), "duplicate echo request");
                    row.payload.extend_from_slice(&f[42..]);
                } else {
                    ensure!(
                        row.sent.is_some()
                            && row.reply.replace(at).is_none()
                            && f[42..] == row.payload,
                        "unmatched echo reply"
                    );
                }
            }
            _ => continue,
        }
        filtered.extend_from_slice(rec);
        filtered.extend_from_slice(f);
    }
    ensure!(
        arp.len() >= 2
            && arp[0]["request"] == true
            && arp[1]["request"] == false
            && arp[1]["at_us"].as_u64() <= samples[0].sent
            && samples[0].reply.is_some(),
        "missing gateway resolution or console echo"
    );
    let mut started = false;
    let mut summary = None;
    for line in terminal.lines() {
        if line.starts_with("PING ") {
            ensure!(!started && line == "PING 10.0.2.2 (10.0.2.2): 56 data bytes");
            started = true;
        } else if let Some(reply) = line.strip_prefix("64 bytes from 10.0.2.2: icmp_seq=") {
            ensure!(started && summary.is_none());
            let (seq, time) = reply.split_once(" ttl=255 time=").context("bad echo")?;
            let seq: usize = seq.parse()?;
            ensure!(seq < 3);
            let (ms, us) = time
                .strip_suffix(" ms")
                .and_then(|s| s.split_once('.'))
                .context("bad RTT")?;
            ensure!(us.len() == 3 && us.bytes().all(|b| b.is_ascii_digit()));
            let rtt = u64::from(ms.parse::<u32>()?) * 1000 + us.parse::<u64>()?;
            let row = &mut samples[seq + 1];
            ensure!(
                row.reply.is_some() && row.guest_us.replace(rtt).is_none(),
                "unmatched guest echo"
            );
        } else if line.contains("packets transmitted,") {
            ensure!(started && summary.replace(line).is_none());
        }
    }
    let count = samples[1..].iter().filter(|s| s.guest_us.is_some()).count();
    let loss = ["100.0", "66.7", "33.3", "0.0"][count];
    ensure!(
        summary.context("missing ping summary")?
            == format!("3 packets transmitted, {count} packets received, {loss}% packet loss"),
        "inconsistent guest summary"
    );
    let rows:Vec<_>=samples[1..].iter().enumerate().map(|(seq,s)|json!({
        "seq":seq,"tx_us":s.sent,"reply_us":s.reply,"guest_rtt_us":s.guest_us,
        "observation":if s.sent.is_none() {"no-uplink-request"} else if s.reply.is_none() {"no-gateway-reply"} else if s.guest_us.is_none() {"not-reported-by-guest"} else {"received"}
    })).collect();
    Ok((
        json!({"arp":arp,"console_id":ids[0],"ssh_id":ids.get(1),"ssh":rows,"received":count}),
        filtered,
    ))
}

fn single<'a>(output: &'a str, tag: &str) -> Result<&'a str> {
    let mut values = output.lines().filter_map(|s| s.strip_prefix(tag));
    let value = values.next().with_context(|| format!("missing {tag}"))?;
    ensure!(values.next().is_none(), "multiple {tag}");
    Ok(value)
}

#[test]
#[ignore = "requires a private FreeBSD live run"]
fn record_gateway_echo() -> Result<()> {
    let root = std::env::var("FREEBSD_ECHO_DIR")?;
    let root = Path::new(&root);
    let output = fs::read_to_string(root.join("output"))?;
    let capture = Path::new(single(
        &output,
        "[xtask:test] Capturing host-backed guest packets in ",
    )?);
    let session = Path::new(single(
        &output,
        "[xtask:test] freebsd-15-aarch64 functional SSH evidence: ",
    )?);
    ensure!(
        fs::metadata(capture)?.len() <= 64 << 20,
        "oversize packet capture"
    );
    let terminal = fs::read_to_string(session.join("terminal.log"))?;
    let (report, filtered) = observe(&fs::read(capture)?, &terminal)?;
    let nonce = session
        .file_name()
        .unwrap()
        .to_str()
        .context("session name")?;
    let marker = format!("agentos-{nonce}-network");
    let mut lines = terminal.lines().skip_while(|l| !l.starts_with("PING "));
    let mut probe = String::new();
    for line in lines.by_ref() {
        probe.push_str(line);
        probe.push('\n');
        if line.contains("packets transmitted,") {
            break;
        }
    }
    fs::write(root.join("echo.pcap"), filtered)?;
    fs::write(root.join("ping.txt"), probe)?;
    fs::write(
        root.join("echo.json"),
        serde_json::to_string_pretty(&report)? + "\n",
    )?;
    println!("GATEWAY {report}");
    ensure!(report["received"] == 3, "missing guest echo");
    ensure!(
        lines.any(|line| line == marker)
            && fs::read_to_string(session.join("result.txt"))? == "PASS\n"
    );
    ensure!(single(&output, "PASS [board=qemu_virt_aarch64]: ")?
        .contains("profile functional SSH session verified"));
    Ok(())
}

#[test]
fn replay_cold_boot_records() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec27/freebsd-icmp");
    for (name, received) in [
        ("first", 3),
        ("second", 2),
        ("third", 3),
        ("fourth", 3),
        ("fifth", 3),
    ] {
        let dir = root.join(name);
        let capture = fs::read(dir.join("echo.pcap"))?;
        let (report, filtered) = observe(&capture, &fs::read_to_string(dir.join("ping.txt"))?)?;
        assert_eq!(capture, filtered);
        assert_eq!(report["received"], received);
        assert_eq!(
            report,
            serde_json::from_slice::<Value>(&fs::read(dir.join("echo.json"))?)?
        );
    }
    Ok(())
}

#[test]
fn distinguish_missing_request_reply_and_terminal_delivery() -> Result<()> {
    let pcap = include_bytes!("../../docs/qualification/dec27/freebsd-icmp/first/echo.pcap");
    let ping = include_str!("../../docs/qualification/dec27/freebsd-icmp/first/ping.txt");
    let (report, filtered) = observe(pcap, ping)?;
    ensure!(filtered == pcap && report["received"] == 3);
    let partial = ping
        .lines()
        .filter(|s| !s.contains("icmp_seq=0"))
        .collect::<Vec<_>>()
        .join("\n");
    ensure!(observe(pcap, &partial).is_err());
    let partial = partial.replace("3 packets received, 0.0%", "2 packets received, 33.3%");
    let seq0 = |wire: &[u8]| -> Result<Value> {
        Ok(observe(wire, &partial)?.0["ssh"][0]["observation"].clone())
    };
    ensure!(seq0(pcap)? == "not-reported-by-guest");
    // Locate the SSH sequence zero pair in this capture. Remove complete
    // records so a short capture cannot masquerade as packet loss.
    let mut rest = &pcap[..];
    take(&mut rest, 24)?;
    let mut spans = Vec::new();
    while !rest.is_empty() {
        let start = pcap.len() - rest.len();
        let header = take(&mut rest, 16)?;
        let frame = take(
            &mut rest,
            u32::from_le_bytes(header[8..12].try_into()?) as usize,
        )?;
        if frame.len() == 98
            && frame[40..42] == [0, 0]
            && json!(u16::from_be_bytes([frame[38], frame[39]])) == report["ssh_id"]
        {
            spans.push(start..pcap.len() - rest.len());
        }
    }
    ensure!(spans.len() == 2);
    let mut altered = pcap.to_vec();
    altered.drain(spans[1].clone());
    ensure!(observe(&altered, ping).is_err());
    ensure!(seq0(&altered)? == "no-gateway-reply");
    altered.drain(spans[0].clone());
    ensure!(seq0(&altered)? == "no-uplink-request");
    let mut bad = pcap.to_vec();
    bad[spans[1].end - 1] ^= 1;
    ensure!(observe(&bad, ping).is_err());
    ensure!(observe(&pcap[..pcap.len() - 1], ping).is_err());
    ensure!(observe(pcap, &ping.replace("icmp_seq=1", "icmp_seq=2")).is_err());
    Ok(())
}

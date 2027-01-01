//! One host relay per QEMU stream. The switch receives only frames returned
//! by the authenticated publication service, never the original input.
use super::*;
use std::{
    os::unix::net::UnixListener,
    sync::{Arc, Mutex},
};

fn size(input: &mut UnixStream) -> Result<usize> {
    let mut word = [0; 4];
    input.read_exact(&mut word)?;
    let n = u32::from_be_bytes(word) as usize;
    ensure!(
        (14..=16384).contains(&n),
        "refused or malformed Ethernet frame ({n})"
    );
    Ok(n)
}
// The Buildroot probe sends three pings. Ignore Ethernet padding, but
// require a complete, unfragmented echo within the IPv4 datagram.
fn gateway_echo(frame: &[u8], inbound: bool) -> bool {
    let (guest, gateway) = ([10, 0, 2, 15], [10, 0, 2, 2]);
    let (src, dst, kind) = if inbound {
        (gateway, guest, 0)
    } else {
        (guest, gateway, 8)
    };
    frame.len() >= 42
        && frame[12..15] == [8, 0, 0x45]
        && (28..=frame.len() - 14)
            .contains(&usize::from(u16::from_be_bytes([frame[16], frame[17]])))
        && frame[23] == 1
        && frame[20] & 0xbf == 0
        && frame[21] == 0
        && frame[26..30] == src
        && frame[30..34] == dst
        && frame[34..36] == [kind, 0]
}

#[derive(Default)]
struct Probe {
    sent: [Option<[u8; 4]>; 3],
    matched: bool,
}
impl Probe {
    // Keep identifier and sequence private to this source stream. No
    // guest bytes or flow identifiers go to the controller transcript.
    fn observe(&mut self, frame: &[u8], inbound: bool) -> bool {
        if self.matched || !gateway_echo(frame, inbound) {
            return false;
        }
        let key = Some([frame[38], frame[39], frame[40], frame[41]]);
        if inbound {
            self.matched = self.sent.contains(&key);
            return self.matched;
        }
        if let Some(i) = self.sent.iter().position(Option::is_none) {
            self.sent[i] = key;
            return i == 0;
        }
        false
    }
}

// stdout and stderr from the worker share a file. Either relay thread
// may finish logging first. Require one probe and one console completion.
#[cfg(target_os = "linux")]
pub(in crate::cmd_test::qualification) fn source_probe(trace: &str, matched: bool) -> Result<()> {
    let mut start = false;
    let mut end = false;
    let mut outbound = false;
    let mut inbound = false;
    for line in trace.lines() {
        if line.starts_with("[xtask:test] console probe sent") {
            ensure!(
                !start
                    && line
                        == r#"[xtask:test] console probe sent; waiting for marker "agentos-net-roundtrip""#,
                "unexpected gateway probe"
            );
            start = true;
        } else if let Some(proof) = line.strip_prefix("[xtask:test] console proof_ms=") {
            let (elapsed, total) = proof
                .split_once(" total_ms=")
                .context("missing console time")?;
            ensure!(
                start && !end && elapsed.parse::<u64>()? <= total.parse::<u64>()?,
                "unexpected gateway proof"
            );
            end = true;
        } else if let Some(direction) = line.strip_prefix("source gateway echo forwarded ") {
            match direction {
                "outbound" if !outbound => outbound = true,
                s if !inbound
                    && s == if matched {
                        "inbound matched"
                    } else {
                        "inbound"
                    } =>
                {
                    inbound = true
                }
                _ => bail!("unexpected gateway relay evidence"),
            }
        } else if line.starts_with("FAIL [board=")
            || line.contains("refused or malformed Ethernet frame")
        {
            bail!("conflicting gateway failure");
        }
    }
    ensure!(end && outbound && inbound, "incomplete gateway evidence");
    Ok(())
}

fn forward(
    input: &mut UnixStream,
    output: &mut UnixStream,
    lane: &Mutex<(UnixStream, Probe)>,
    direction: Option<bool>,
) -> Result<()> {
    let mut frame = [0; 16384];
    let mut approved = [0; 16384];
    loop {
        let n = size(input)?;
        input.read_exact(&mut frame[..n])?;
        let word = (n as u32).to_be_bytes();
        let report = {
            let mut guard = lane
                .lock()
                .map_err(|_| anyhow::anyhow!("publication lane poisoned"))?;
            let (link, probe) = &mut *guard;
            link.write_all(&word)?;
            link.write_all(&frame[..n])?;
            ensure!(size(link)? == n, "wrong reply size");
            link.read_exact(&mut approved[..n])?;
            ensure!(frame[..n] == approved[..n], "changed Ethernet frame");
            direction.filter(|&v| probe.observe(&approved[..n], v))
        };
        output.write_all(&word)?;
        output.write_all(&approved[..n])?;
        if let Some(inbound) = report {
            eprintln!(
                "source gateway echo forwarded {}",
                if inbound {
                    "inbound matched"
                } else {
                    "outbound"
                }
            );
        }
    }
}
fn relay(listener: UnixListener, switch: PathBuf, worker: PathBuf, source: bool) -> Result<()> {
    let (mut board, _) = listener.accept()?;
    let link = UnixStream::connect(worker)?;
    link.set_read_timeout(Some(Duration::from_secs(6)))?;
    link.set_write_timeout(Some(Duration::from_secs(6)))?;
    let lane = Arc::new(Mutex::new((link, Probe::default())));
    let mut hub = UnixStream::connect(switch)?;
    let (mut other, mut client, channel) = (hub.try_clone()?, board.try_clone()?, lane.clone());
    std::thread::spawn(move || {
        if let Err(e) = forward(&mut other, &mut client, &channel, source.then_some(true)) {
            eprintln!("publication inbound: {e}");
        }
        let _ = client.shutdown(std::net::Shutdown::Both);
    });
    let result = forward(&mut board, &mut hub, &lane, source.then_some(false));
    let _ = hub.shutdown(std::net::Shutdown::Both);
    result
}
pub(super) fn attach(dir: &Path, base: &Path) -> Result<()> {
    for (node, worker) in [("source", "alpha"), ("target", "beta")] {
        let listener = UnixListener::bind(dir.join(node))?;
        let switch = dir.join(format!("{node}-uplink"));
        let channel = base.join(worker).join("guest-http");
        std::thread::spawn(move || {
            if let Err(e) = relay(listener, switch, channel, node == "source") {
                eprintln!("publication {node}: {e:#}");
            }
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gateway_matches_only_observed_requests() {
        let mut probe = Probe::default();
        let mut request = [0u8; 60];
        request[12..15].copy_from_slice(&[8, 0, 0x45]);
        request[17] = 28;
        request[23] = 1;
        request[26..36].copy_from_slice(&[10, 0, 2, 15, 10, 0, 2, 2, 8, 0]);
        let mut reply = request;
        reply[26..36].copy_from_slice(&[10, 0, 2, 2, 10, 0, 2, 15, 0, 0]);
        assert!(!probe.observe(&reply, true));
        for seq in 0..4 {
            request[41] = seq;
            assert_eq!(probe.observe(&request, false), seq == 0);
        }
        reply[41] = 3;
        assert!(!probe.observe(&reply, true));
        reply[41] = 2;
        reply[38] = 1;
        assert!(!probe.observe(&reply, true));
        reply[38] = 0;
        assert!(probe.observe(&reply, true));
        assert!(!probe.observe(&reply, true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn gateway_console_and_relay_required() -> Result<()> {
        let lines = [
            r#"[xtask:test] console probe sent; waiting for marker "agentos-net-roundtrip""#,
            "source gateway echo forwarded outbound",
            "source gateway echo forwarded inbound matched",
            "[xtask:test] console proof_ms=2938 total_ms=21069",
        ];
        let trace = lines.join("\n");
        source_probe(&trace, true)?;
        for line in lines {
            assert!(source_probe(&trace.replace(line, ""), true).is_err());
            assert!(source_probe(&format!("{trace}\n{line}"), true).is_err());
        }
        for bad in [
            "FAIL [board=qemu_virt_aarch64]",
            "publication source: refused or malformed Ethernet frame (0)",
        ] {
            assert!(source_probe(&format!("{bad}\n{trace}"), true).is_err());
        }
        assert!(source_probe(&trace.replace("2938", "21070"), true).is_err());
        Ok(())
    }

    #[test]
    fn gateway_probe_directions() {
        let mut frame = [0; 42];
        frame[12..15].copy_from_slice(&[8, 0, 0x45]);
        frame[17] = 28;
        frame[23] = 1;
        frame[26..36].copy_from_slice(&[10, 0, 2, 15, 10, 0, 2, 2, 8, 0]);
        assert!(gateway_echo(&frame, false));
        assert!(!gateway_echo(&frame, true));
        assert!(!gateway_echo(&frame[..41], false));
        frame[26..36].copy_from_slice(&[10, 0, 2, 2, 10, 0, 2, 15, 0, 0]);
        assert!(gateway_echo(&frame, true));
        for i in [12, 14, 16, 17, 20, 21, 23, 26, 30, 34, 35] {
            let mut bad = frame;
            bad[i] ^= 1;
            assert!(!gateway_echo(&bad, true));
        }
    }
    // Inject replies into a private socket. This checks the host decoder,
    // independently of the separate QEMU authorization test.
    #[test]
    fn publish_only_matching_frames() -> Result<()> {
        for (size, reply, ok) in [
            (14u32, vec![1; 14], true),
            (16384, vec![1; 16384], true),
            (0, vec![], false),
            (13, vec![1; 13], false),
            (16385, vec![], false),
            (14, vec![2; 14], false),
            (14, vec![1; 13], false),
            (15, vec![], false),
        ] {
            let (mut board, mut from) = UnixStream::pair()?;
            let (mut out, mut peer) = UnixStream::pair()?;
            let (lane, mut server) = UnixStream::pair()?;
            let n = if ok { size } else { 14 };
            let mut bytes = n.to_be_bytes().to_vec();
            bytes.extend(vec![1; n as usize]);
            board.write_all(&bytes)?;
            drop(board);
            server.write_all(&size.to_be_bytes())?;
            server.write_all(&reply)?;
            server.shutdown(std::net::Shutdown::Write)?;
            let guard = Mutex::new((lane, Probe::default()));
            assert!(forward(&mut from, &mut out, &guard, None).is_err());
            drop(out);
            let mut sent = Vec::new();
            peer.read_to_end(&mut sent)?;
            assert_eq!(sent, if ok { bytes.clone() } else { vec![] });
            let mut request = vec![0; bytes.len()];
            // A malicious response may have queued additional bytes.
            server.read_exact(&mut request)?;
            assert_eq!(request, bytes);
        }
        Ok(())
    }
}

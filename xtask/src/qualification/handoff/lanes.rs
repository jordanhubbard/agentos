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
// Only the first gateway echo in each direction is recorded. Do not
// expose guest payload, MAC addresses or unrelated flow metadata.
fn gateway_echo(frame: &[u8], inbound: bool) -> bool {
    let (guest, gateway) = ([10, 0, 2, 15], [10, 0, 2, 2]);
    let (src, dst, kind) = if inbound {
        (gateway, guest, 0)
    } else {
        (guest, gateway, 8)
    };
    frame.len() >= 42
        && frame[12..15] == [8, 0, 0x45]
        && frame[23] == 1
        && frame[20] & 0x3f == 0
        && frame[21] == 0
        && frame[26..30] == src
        && frame[30..34] == dst
        && frame[34..36] == [kind, 0]
}

fn forward(
    input: &mut UnixStream,
    output: &mut UnixStream,
    lane: &Mutex<UnixStream>,
    direction: Option<bool>,
) -> Result<()> {
    let mut frame = [0; 16384];
    let mut approved = [0; 16384];
    let mut trace = direction;
    loop {
        let n = size(input)?;
        input.read_exact(&mut frame[..n])?;
        let word = (n as u32).to_be_bytes();
        {
            let mut link = lane
                .lock()
                .map_err(|_| anyhow::anyhow!("publication lane poisoned"))?;
            link.write_all(&word)?;
            link.write_all(&frame[..n])?;
            ensure!(size(&mut link)? == n, "wrong reply size");
            link.read_exact(&mut approved[..n])?;
            ensure!(frame[..n] == approved[..n], "changed Ethernet frame");
        }
        output.write_all(&word)?;
        output.write_all(&approved[..n])?;
        if let Some(inbound) = trace.filter(|&v| gateway_echo(&approved[..n], v)) {
            eprintln!(
                "source gateway echo forwarded {}",
                if inbound { "inbound" } else { "outbound" }
            );
            trace = None;
        }
    }
}
fn relay(listener: UnixListener, switch: PathBuf, worker: PathBuf, source: bool) -> Result<()> {
    let (mut board, _) = listener.accept()?;
    let link = UnixStream::connect(worker)?;
    link.set_read_timeout(Some(Duration::from_secs(6)))?;
    link.set_write_timeout(Some(Duration::from_secs(6)))?;
    let lane = Arc::new(Mutex::new(link));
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
    fn gateway_probe_directions() {
        let mut frame = [0; 42];
        frame[12..15].copy_from_slice(&[8, 0, 0x45]);
        frame[23] = 1;
        frame[26..36].copy_from_slice(&[10, 0, 2, 15, 10, 0, 2, 2, 8, 0]);
        assert!(gateway_echo(&frame, false));
        assert!(!gateway_echo(&frame, true));
        assert!(!gateway_echo(&frame[..41], false));
        frame[26..36].copy_from_slice(&[10, 0, 2, 2, 10, 0, 2, 15, 0, 0]);
        assert!(gateway_echo(&frame, true));
        for i in [12, 14, 20, 21, 23, 26, 30, 34, 35] {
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
            let guard = Mutex::new(lane);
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

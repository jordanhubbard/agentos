// SPDX-License-Identifier: BSD-2-Clause
//! One bodyless BusyBox wget request on a private, single-use lab stream.
use super::*;

fn validate(bytes: &[u8], path: &str, authority: &str) -> Result<()> {
    let head = bytes.strip_suffix(b"\r\n\r\n").context("incomplete GET")?;
    ensure!(
        head.iter()
            .all(|b| matches!(b, b' '..=b'~' | b'\r' | b'\n' | b'\t')),
        "non-ASCII GET"
    );
    let mut lines = std::str::from_utf8(head)?.split("\r\n");
    let request = lines.next().context("missing GET")?;
    let version = request
        .strip_prefix(&format!("GET /{path} HTTP/"))
        .context("wrong download path")?;
    ensure!(matches!(version, "1.0" | "1.1"), "invalid GET version");
    let mut host = false;
    for line in lines {
        let (name, value) = line.split_once(':').context("invalid GET field")?;
        ensure!(
            !name.is_empty()
                && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
                && !value.contains(['\r', '\n']),
            "invalid GET header"
        );
        if name.eq_ignore_ascii_case("host") {
            ensure!(
                !host && value.trim() == authority,
                "ambiguous or foreign GET host"
            );
            host = true;
        }
        ensure!(
            !name.eq_ignore_ascii_case("content-length")
                && !name.eq_ignore_ascii_case("transfer-encoding"),
            "unexpected GET framing"
        );
    }
    ensure!(host || version == "1.0", "missing GET host");
    Ok(())
}

pub(super) fn receive(
    peer: &mut UnixStream,
    path: &str,
    authority: &str,
    limit: Duration,
    mut alive: impl FnMut() -> Result<bool>,
) -> Result<(Vec<u8>, Instant)> {
    let deadline = Instant::now() + limit;
    let previous = peer.read_timeout()?;
    let result = (|| {
        let mut bytes = [0; 4096];
        let mut n = 0;
        loop {
            ensure!(n < bytes.len(), "oversized GET");
            ensure!(alive()?, "GET sender exited");
            let remaining = deadline.saturating_duration_since(Instant::now());
            ensure!(!remaining.is_zero(), "GET deadline");
            peer.set_read_timeout(Some(remaining.min(Duration::from_secs(1))))?;
            let count = match peer.read(&mut bytes[n..]) {
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::Interrupted
                            | std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                other => other?,
            };
            let received = Instant::now();
            ensure!(received <= deadline, "GET deadline");
            ensure!(count > 0, "truncated GET");
            let from = n.saturating_sub(3);
            n += count;
            if bytes[from..n].windows(4).any(|w| w == b"\r\n\r\n") {
                validate(&bytes[..n], path, authority)?;
                return Ok((bytes[..n].to_vec(), received));
            }
        }
    })();
    peer.set_read_timeout(previous)?;
    result
}

#[test]
fn download_stream_boundaries() -> Result<()> {
    let (mut guest, mut host) = UnixStream::pair()?;
    let timeout = Some(Duration::from_secs(4));
    host.set_read_timeout(timeout)?;
    let good = b"GET /tag HTTP/1.1\r\nHost: 10.0.2.100:81\r\nUser-Agent: Wget\r\n\r\n";
    for split in 1..good.len() {
        let mut pieces = [&good[..split], &good[split..]].into_iter();
        let (seen, _) = receive(
            &mut host,
            "tag",
            "10.0.2.100:81",
            Duration::from_secs(1),
            || {
                guest.write_all(pieces.next().context("extra read")?)?;
                Ok(true)
            },
        )?;
        assert_eq!(seen, good);
        assert_eq!(host.read_timeout()?, timeout);
    }
    for bad in [
        "GET /tag HTTP/",
        "GET /tag HTTP/1.0 junk",
        "GET /tag HTTP/1.1",
        "GET /tag HTTP/1.1\r\nHost: 10.0.2.100:82",
        "GET /tag HTTP/1.0\r\nHost: 10.0.2.100:81\r\nhOst: 10.0.2.100:81",
        "GET /tag HTTP/1.0\r\nTransfer-Encoding: chunked",
        "GET /tag HTTP/1.0\r\nContent-Length: 2",
        "GET /tag HTTP/1.0\r\n\r\nGET /tag HTTP/1.0",
        "GET /tag HTTP/1.0\r\nX: A\nB",
        "GET /tag HTTP/1.0\r\n X: A",
        "GET /tag HTTP/1.0\r\nX: \0",
    ] {
        let (mut writer, mut reader) = UnixStream::pair()?;
        write!(writer, "{bad}\r\n\r\n")?;
        writer.shutdown(std::net::Shutdown::Write)?;
        assert!(
            receive(
                &mut reader,
                "tag",
                "10.0.2.100:81",
                Duration::from_secs(1),
                || Ok(true)
            )
            .is_err(),
            "{bad}"
        );
    }
    assert!(
        receive(&mut host, "tag", "host", Duration::from_millis(30), || Ok(
            true
        ))
        .unwrap_err()
        .to_string()
        .contains("deadline")
    );
    assert_eq!(host.read_timeout()?, timeout);
    assert!(
        receive(&mut host, "tag", "host", Duration::from_secs(1), || Ok(
            false
        ))
        .is_err()
    );
    guest.write_all(b"GET /tag HTTP/1.0\r\n")?;
    drop(guest);
    assert!(
        receive(&mut host, "tag", "host", Duration::from_secs(1), || Ok(
            true
        ))
        .unwrap_err()
        .to_string()
        .contains("truncated")
    );
    Ok(())
}

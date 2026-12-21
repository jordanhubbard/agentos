// Host-only AArch64 virt-10.2 source RAM, paused after storage revocation.
// The VMM layout validator supplies distinct frames in guest physical order.
use super::*;

pub(super) fn capture(
    file: &File,
    spans: &[(u64, u64)],
    output: &Path,
    id: &[u8],
    expected: u64,
    damage: bool,
) -> Result<(String, usize)> {
    const BASE: u64 = 0x40000000;
    const SIZE: u64 = 2 << 30;
    ensure!(
        file.metadata()?.len() == SIZE,
        "wrong source RAM backing length"
    );
    let mut out = File::create_new(output)?;
    let mut reader = File::open(output)?;
    std::thread::scope(|scope| {
        // Send only completed ranges. The worker rereads the output
        // independently while the producer hashes the next source span.
        let (tx, rx) = std::sync::mpsc::sync_channel::<(u64, usize)>(1);
        let verify =
            std::thread::Builder::new().spawn_scoped(scope, move || -> Result<String> {
                let mut digest = RamDigest::default();
                for (end, n) in rx {
                    digest.consume((&mut reader).take(n as u64), id)?;
                    ensure!(digest.bytes == end, "short backing readback");
                }
                digest.finish(expected)
            })?;
        let mut count = 0;
        let mut bytes = 0;
        let mut buf = vec![0; 4 << 20];
        let mut hash = Sha256::new();
        for &(address, length) in spans {
            let offset = address.checked_sub(BASE).context("below board RAM")?;
            ensure!(
                length > 0
                    && offset < SIZE
                    && length <= SIZE - offset
                    && length <= expected - bytes,
                "invalid backing extent"
            );
            let mut pos = 0;
            while pos < length {
                let n = (length - pos).min(buf.len() as u64) as usize;
                file.read_exact_at(&mut buf[..n], offset + pos)?;
                hash.update(&buf[..n]);
                bytes += n as u64;
                if damage && bytes == expected {
                    buf[n - 1] ^= 1;
                }
                out.write_all(&buf[..n])?;
                tx.send((bytes, n)).context("RAM readback exited early")?;
                pos += n as u64;
                count += 1;
            }
        }
        drop(tx);
        ensure!(bytes == expected && bytes > 0, "short source RAM");
        out.sync_all()?;
        ensure!(out.metadata()?.len() == expected, "wrong assembled length");
        let actual = verify
            .join()
            .map_err(|_| anyhow::anyhow!("backing worker failed"))??;
        ensure!(
            actual == format!("{:x}", hash.finalize()),
            "source RAM copy mismatch"
        );
        Ok((actual, count))
    })
}

#[test]
fn backing_order_bounds_and_readback() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = File::create_new(tmp.path().join("source"))?;
    let out = |name: &str| tmp.path().join(name);
    let spans = [(0xbffffffd, 3), (0x40000000, 3)];
    file.set_len(2 << 30)?;
    file.write_all_at(b"abc", (2 << 30) - 3)?;
    file.write_all_at(b"def", 0)?;
    let result = capture(&file, &spans, &out("ok"), b"cd", 6, false)?;
    assert_eq!(result, (format!("{:x}", Sha256::digest(b"abcdef")), 2));
    assert_eq!(fs::read(out("ok"))?, b"abcdef");
    assert!(capture(&file, &spans, &out("ok"), b"cd", 6, false).is_err());
    assert!(capture(&file, &spans, &out("bad"), b"cd", 6, true)
        .unwrap_err()
        .to_string()
        .contains("copy mismatch"));
    for (i, addr) in [0x3fffffff, 0xbffffffe, u64::MAX].into_iter().enumerate() {
        assert!(capture(&file, &[(addr, 3)], &out(&i.to_string()), b"ab", 3, false).is_err());
    }
    file.set_len(1)?;
    assert!(capture(&file, &spans, &out("short"), b"cd", 6, false).is_err());
    Ok(())
}

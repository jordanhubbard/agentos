// SPDX-License-Identifier: BSD-2-Clause
//! Private QEMU 10.2.1 diagnostic. PL011 events lack a UART ID.
//! Anchor on STATUS 13, require an exact final exchange, and reject
//! interleaved console events. Do not infer physical UART delivery.
use super::*;

fn tail(trace: &str, expected: &[u8]) -> Result<(usize, usize, usize)> {
    ensure!(expected.len() == 39);
    let mut pushed = 0;
    let mut read = 0;
    let mut written = 0;
    // Before the last two commands: a stale probe and 13 requests,
    // including the deliberate duplicate sequence 6.
    for line in trace.lines() {
        if line.starts_with("pl011_fifo_rx_put ") {
            ensure!(pushed < 128 && pushed - read < 16);
            if pushed >= 112 {
                let seq = if pushed < 120 { 13u8 } else { 14 };
                let byte = [1, seq, 3, 0, 0, 0, 0, seq ^ 2][pushed % 8];
                ensure!(written == if pushed < 120 { 0 } else { 39 });
                ensure!(
                    line == format!(
                        "pl011_fifo_rx_put RX FIFO push char [0x{byte:02x}] {}/16 depth used",
                        pushed - read + 1
                    )
                );
            }
            pushed += 1;
        } else if line.starts_with("pl011_read_fifo ") {
            ensure!(read < pushed);
            read += 1;
            ensure!(line == format!("pl011_read_fifo RX FIFO read, used {}/16", pushed - read));
        } else if pushed > 112 {
            ensure!(written < 78 && read == if written < 39 { 120 } else { 128 });
            // The two replies differ only in sequence and XOR.
            let mut byte = expected[written % 39];
            if written == 1 || written == 38 {
                byte ^= 13 ^ 14;
            }
            ensure!(line == format!("pl011_write addr 0x000 value 0x{byte:08x} reg DR"));
            written += 1;
        }
    }
    ensure!(
        pushed >= 120 && read >= 120 && written >= 39,
        "missing STATUS 13"
    );
    Ok((pushed - 120, read - 120, written - 39))
}

pub(super) fn compare(out: &Path, trace: &str) -> Result<()> {
    let expected = expected_late(out)?;
    let sample = tail(trace, &expected)?;
    println!(
        "UART14 pushed={} read={} written={}",
        sample.0, sample.1, sample.2
    );
    ensure!(sample == (8, 8, 39), "incomplete UART events");
    replay_late(out)?;
    verify_read(out, 0, &expected)
}

#[test]
#[ignore = "requires an explicit isolated Arm UART capture"]
fn replay() -> Result<()> {
    let out = PathBuf::from(env::var("MGMT_RESULT")?).join("arm-runtime-restart");
    compare(&out, &fs::read_to_string(out.join("target.qemu"))?)
}

#[test]
fn captures() -> Result<()> {
    use std::io::Read;
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/late-uart");
    for i in 1..=4 {
        let dir = base.join(format!("trace{i}"));
        let mut trace = String::new();
        flate2::read::GzDecoder::new(File::open(dir.join("target.qemu.gz"))?)
            .take(1 << 20)
            .read_to_string(&mut trace)?;
        ensure!(trace.len() < 1 << 20);
        compare(&dir, &trace)?;
        let expected = expected_late(&dir)?;
        let (prefix, status) = trace
            .rsplit_once("pl011_fifo_rx_put RX FIFO push char [0x01] 1/16 depth used")
            .unwrap();
        ensure!(tail(prefix, &expected)? == (0, 0, 0));
        // Use the first write after the last request even if the payload contains 1.
        let start = trace.len() - status.len();
        let first = start + status.find("pl011_write").unwrap();
        ensure!(tail(&trace[..first], &expected)? == (8, 8, 0));
        let last = trace.rfind("pl011_write").unwrap();
        ensure!(tail(&trace[..last], &expected)? == (8, 8, 38));
        ensure!(tail(&format!("{trace}{}", &trace[last..]), &expected).is_err());
        let bad = format!(
            "{}{}",
            &trace[..start],
            status.replacen("[0x0e]", "[0x0d]", 1)
        );
        ensure!(tail(&bad, &expected).is_err());
        let mut altered = expected;
        altered[8] ^= 1;
        altered[38] ^= 1;
        ensure!(tail(&trace, &altered).is_err());
    }
    Ok(())
}

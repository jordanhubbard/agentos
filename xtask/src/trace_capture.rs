// SPDX-License-Identifier: BSD-2-Clause
//! Limit diagnostic board output at the writer as well as at replay.
//! A full file is ambiguous even if a success marker arrived earlier.
use anyhow::{ensure, Result};
use std::{fs::File, io::Read, path::Path};

pub(super) const LIMIT: u64 = 1024 * 1024;

pub(super) fn read_chunk(file: &mut File, offset: u64, raw: &mut Vec<u8>) -> Result<usize> {
    let count = file.take(LIMIT.saturating_sub(offset)).read_to_end(raw)?;
    ensure!(
        offset < LIMIT && (count as u64) < LIMIT - offset,
        "trace serial capture reached {LIMIT} bytes"
    );
    Ok(count)
}

pub(super) fn read(path: &Path) -> Result<String> {
    let mut bytes = Vec::new();
    read_chunk(&mut File::open(path)?, 0, &mut bytes)?;
    Ok(String::from_utf8(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn cumulative_limit_includes_the_marker_prefix() -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new()?;
        tmp.write_all(b"PASS\n")?;
        let mut file = File::open(tmp.path())?;
        let n = read_chunk(&mut file, 0, &mut Vec::new())?;
        assert_eq!(n, 5);
        tmp.as_file().set_len(LIMIT - 1)?;
        assert_eq!(read(tmp.path())?.len() as u64, LIMIT - 1);
        tmp.as_file().set_len(LIMIT)?;
        assert!(read(tmp.path()).is_err());
        tmp.as_file().set_len(LIMIT * 8)?;
        let mut raw = Vec::new();
        assert!(read_chunk(&mut file, n as u64, &mut raw).is_err());
        assert_eq!(raw.len() + n, LIMIT as usize);
        Ok(())
    }

    #[test]
    fn writer_keeps_exact_prefix_and_rejects_a_full_file() -> Result<()> {
        for extra in [0, 1, 4096] {
            let mut remaining = 8;
            let mut dst = Vec::new();
            write_chunk(&mut dst, &mut remaining, b"head")?;
            assert!(write_chunk(&mut dst, &mut remaining, &vec![b'x'; 4 + extra]).is_err());
            assert_eq!(dst, b"headxxxx");
            assert_eq!(remaining, 0);
        }
        Ok(())
    }

    #[test]
    fn early_eof_and_io_failure_both_stop_live_checks() -> Result<()> {
        for failed in [false, true] {
            let (release, wait) = std::sync::mpsc::channel();
            let pump = Pump(Some(std::thread::spawn(move || {
                wait.recv().unwrap();
                if failed {
                    Err(std::io::Error::other("capture write failed"))
                } else {
                    Ok(())
                }
            })));
            pump.ensure_live()?;
            release.send(())?;
            let start = std::time::Instant::now();
            while pump.ensure_live().is_ok() {
                assert!(start.elapsed().as_secs() < 5);
                std::thread::yield_now();
            }
            if failed {
                assert_eq!(
                    pump.finish().unwrap_err().to_string(),
                    "capture write failed"
                );
            } else {
                pump.finish()?;
            }
        }
        Ok(())
    }
}

pub(super) fn write_chunk(
    file: &mut impl std::io::Write,
    remaining: &mut usize,
    buf: &[u8],
) -> std::io::Result<()> {
    let n = (*remaining).min(buf.len());
    file.write_all(&buf[..n])?;
    *remaining -= n;
    if *remaining == 0 {
        return Err(std::io::Error::other("trace serial capture full"));
    }
    Ok(())
}

#[derive(Default)]
pub(crate) struct Pump(pub(super) Option<std::thread::JoinHandle<std::io::Result<()>>>);

impl Pump {
    // EOF is expected after board teardown. While collecting evidence
    // it means we could miss a subsequent failure marker. Keep the
    // handle for finish() so a worker error still reaches the caller.
    pub(super) fn ensure_live(&self) -> Result<()> {
        let worker = self
            .0
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("missing serial capture worker"))?;
        ensure!(
            !worker.is_finished(),
            "serial capture ended before board shutdown"
        );
        Ok(())
    }

    pub(super) fn finish(self) -> Result<()> {
        if let Some(worker) = self.0 {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("serial capture thread panicked"))??;
        }
        Ok(())
    }
}

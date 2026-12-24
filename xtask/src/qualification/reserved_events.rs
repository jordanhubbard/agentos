// SPDX-License-Identifier: BSD-2-Clause
//! One fresh, private file for the lifetime of a single qualification
//! worker. The guardian owns the result file and never writes this stream.
use super::*;
use std::sync::{Mutex, OnceLock};

pub(super) const SIZE: usize = 256 * 1024;
static LOG: OnceLock<(PathBuf, Journal)> = OnceLock::new();

struct Journal(Mutex<Cursor>);
struct Cursor {
    file: File,
    used: usize,
    failed: bool,
}

impl Journal {
    fn create(path: &Path) -> Result<Self> {
        let mut file = File::create_new(path)?;
        let mut padding = vec![b' '; SIZE];
        padding[SIZE - 1] = b'\n';
        file.write_all(&padding)?;
        file.sync_all()?;
        File::open(path.parent().context("missing journal directory")?)?.sync_all()?;
        Ok(Self(Mutex::new(Cursor {
            file,
            used: 0,
            failed: false,
        })))
    }

    fn write(&self, bytes: Vec<u8>) -> Result<()> {
        use std::os::unix::fs::FileExt;
        self.write_using(bytes, File::write_at)
    }

    fn write_using(
        &self,
        mut bytes: Vec<u8>,
        write: impl FnOnce(&File, &[u8], u64) -> std::io::Result<usize>,
    ) -> Result<()> {
        let mut cursor = self
            .0
            .lock()
            .map_err(|_| anyhow::anyhow!("poisoned event file"))?;
        ensure!(!cursor.failed, "prior event write failed");
        cursor.failed = true;
        // The final newline is permanent. Until the next append, the unused
        // space is legal trailing JSON whitespace on the last record. Never
        // touch any byte of an earlier record, even if a write is short.
        if cursor.used != 0 {
            bytes.insert(0, b'\n');
        }
        ensure!(bytes.len() < SIZE - cursor.used, "event file full");
        let count = write(&cursor.file, &bytes, cursor.used as u64)?;
        ensure!(count == bytes.len(), "short event file write");
        cursor.file.sync_data()?;
        cursor.used += count;
        cursor.failed = false;
        Ok(())
    }
}

pub(super) fn enable(run: &Run) -> Result<()> {
    let path = run.dir.join("events.jsonl");
    let file = Journal::create(&path)?;
    LOG.set((path, file))
        .map_err(|_| anyhow::anyhow!("event file already active"))?;
    run.event(json!({"phase":"reserved-events","bytes":SIZE}))
}

pub(super) fn append(
    path: &Path,
    line: impl FnOnce() -> serde_json::Result<Vec<u8>>,
) -> Option<Result<()>> {
    LOG.get()
        .filter(|(name, _)| name == path)
        .map(|(_, log)| log.write(line()?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reserved_short_write_is_terminal() -> Result<()> {
        use std::os::unix::fs::FileExt;
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("events.jsonl");
        let log = Journal::create(&path)?;
        log.write(b"{}".to_vec())?;
        assert!(log
            .write_using(b"{}".to_vec(), |file, data, offset| file
                .write_at(&data[..2], offset))
            .is_err());
        assert!(log.write(b"{}".to_vec()).is_err());
        assert!(fs::read(path)?.starts_with(b"{}\n{ "));
        Ok(())
    }
    #[test]
    fn reserved_concurrent_stream_and_exhaustion() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("events.jsonl");
        let log = Journal::create(&path)?;
        assert!(Journal::create(&path).is_err());
        log.write(br#"{"start":true}"#.to_vec())?;
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(&path)?)?,
            json!({"start":true})
        );
        std::thread::scope(|scope| {
            for worker in 0..4 {
                let log = &log;
                scope.spawn(move || {
                    for seq in 0..8 {
                        log.write(
                            serde_json::to_vec(&json!([worker, seq, "quoted \"\n"])).unwrap(),
                        )
                        .unwrap();
                    }
                });
            }
        });
        let original = fs::read_to_string(&path)?;
        ensure!(original.ends_with('\n') && original.len() == SIZE);
        let mut seen = [0; 4];
        for line in original.lines().skip(1) {
            let (worker, seq, data): (usize, u32, String) = serde_json::from_str(line)?;
            assert_eq!(data, "quoted \"\n");
            assert_eq!(seen[worker], seq);
            seen[worker] += 1;
        }
        assert_eq!(seen, [8; 4]);
        assert!(log.write(vec![1; SIZE]).is_err());
        assert!(log.write(b"{}".to_vec()).is_err());
        assert_eq!(fs::read_to_string(&path)?, original);
        Ok(())
    }
}

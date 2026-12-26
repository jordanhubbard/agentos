//! Cold transfer only. Both guest launches are supervised by this Linux lab.
use super::*;
use handoff::volume::move_lab::tls;
use openssl::sha::Sha256;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::{MetadataExt, PermissionsExt};

pub(super) struct Receipt {
    retired: PathBuf,
    pub(super) destination: PathBuf,
    launch: PathBuf,
    digest: String,
}

fn fingerprint(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    let mut input = File::open(path)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finish().iter().map(|b| format!("{b:02x}")).collect())
}

impl Receipt {
    pub(super) fn verify_retired(self, run: &Run) -> Result<()> {
        ensure!(
            !self.launch.try_exists()?
                && self.retired.metadata()?.mode() & 0o222 == 0
                && fingerprint(&self.retired)? == self.digest,
            "cold source changed"
        );
        run.event(json!({"retired_unchanged":self.digest}))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    Cut,
    Corrupt,
    None,
}

fn receive(
    keys: &Path,
    source: &Path,
    target: &Path,
    size: u64,
    pin: &str,
    fault: Fault,
) -> Result<()> {
    let (mut tx, mut rx) = tls(keys, true)?;
    let parent = target.parent().context("missing receiver")?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    // Size and content pin are local admission data, never chosen by the stream.
    let sent = std::thread::scope(|scope| -> Result<u64> {
        let sender = scope.spawn(move || -> Result<u64> {
            let mut src = File::open(source)?;
            let mut buf = vec![0; 1 << 20];
            let mut sent = 0;
            while sent < size {
                let len = (size - sent).min(buf.len() as u64) as usize;
                src.read_exact(&mut buf[..len])?;
                tx.write_all(&buf[..len])?;
                sent += len as u64;
                if fault == Fault::Cut {
                    break;
                }
            }
            use openssl::ssl::ShutdownResult;
            if tx.shutdown()? == ShutdownResult::Sent {
                ensure!(
                    tx.shutdown()? == ShutdownResult::Received,
                    "missing receiver close"
                );
            }
            Ok(sent)
        });
        let mut buf = vec![0; 1 << 20];
        let mut count = 0;
        loop {
            let n = rx.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            ensure!(count <= size, "oversized disk");
            staged.write_all(&buf[..n])?;
        }
        rx.shutdown()?;
        ensure!(
            sender
                .join()
                .map_err(|_| anyhow::anyhow!("disk sender panic"))??
                == count,
            "disk counts differ"
        );
        Ok(count)
    })?;
    ensure!(sent == size, "short disk at {sent}");
    if fault == Fault::Corrupt {
        let mut byte = [0];
        staged.seek(SeekFrom::End(-1))?;
        staged.read_exact(&mut byte)?;
        staged.seek(SeekFrom::End(-1))?;
        staged.write_all(&[byte[0] ^ 1])?;
    }
    staged.as_file().sync_all()?;
    ensure!(fingerprint(staged.path())? == pin, "cold disk mismatch");
    staged.persist_noclobber(target)?;
    File::open(parent)?.sync_all()?;
    Ok(())
}

pub(super) fn transfer(run: &Run, disk: &Path) -> Result<Receipt> {
    let start = Instant::now();
    let source = disk.symlink_metadata()?;
    let size = source.len();
    ensure!(
        disk.parent() == Some(&run.dir)
            && source.is_file()
            && source.nlink() == 1
            && matches!(size, 8724152320 | 8725200896),
        "unexpected EFI source"
    );
    let sink = run.dir.join("receiver");
    fs::create_dir(&sink)?;
    let destination = sink.join("disk.raw");
    let retired = run.dir.join("retired.raw");
    ensure!(!retired.try_exists()?, "source already retired");
    fs::rename(disk, &retired)?;
    fs::set_permissions(&retired, fs::Permissions::from_mode(0o400))?;
    File::open(&retired)?.sync_all()?;
    File::open(&run.dir)?.sync_all()?;
    let digest = fingerprint(&retired)?;
    run.event(json!({"retired":digest,"bytes":size,"source_inode":source.ino()}))?;
    let keys = private_dir().tempdir()?;
    for name in ["sender", "sink"] {
        quorum::credentials(run, keys.path(), name)?;
    }
    let refusal = tls(keys.path(), false)
        .err()
        .context("anonymous disk sender accepted")?;
    ensure!(
        refusal
            .to_string()
            .contains("peer did not return a certificate"),
        "unexpected TLS failure {refusal}"
    );
    run.event(json!({"anonymous_refused":true}))?;
    for (fault, expected) in [
        (Fault::Cut, "short disk at 1048576"),
        (Fault::Corrupt, "cold disk mismatch"),
    ] {
        let failure = receive(keys.path(), &retired, &destination, size, &digest, fault)
            .err()
            .context("invalid transfer published")?;
        ensure!(
            failure.to_string() == expected && fs::read_dir(&sink)?.next().is_none(),
            "unexpected disk transfer outcome {failure}"
        );
        run.event(json!({"rejected_transfer":expected,"published":false}))?;
    }
    let send = Instant::now();
    receive(
        keys.path(),
        &retired,
        &destination,
        size,
        &digest,
        Fault::None,
    )?;
    let elapsed = send.elapsed();
    let copy = destination.metadata()?;
    ensure!(
        !disk.try_exists()? && copy.len() == size && copy.ino() != source.ino(),
        "invalid cold handoff"
    );
    run.event(json!({"received":digest,"destination_inode":copy.ino(),"bytes":size,"verified_transfer_ms":elapsed.as_millis(),"including_faults_ms":start.elapsed().as_millis()}))?;
    Ok(Receipt {
        retired,
        destination,
        launch: disk.to_owned(),
        digest,
    })
}

#[test]
fn private_copy_rejects_truncation_corruption_and_replacement() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let run = Run {
        root: dir.into(),
        dir: dir.into(),
        start: Instant::now(),
    };
    for name in ["sender", "sink"] {
        quorum::credentials(&run, dir, name)?;
    }
    let source = dir.join("source");
    let target = dir.join("received");
    let bytes = vec![0x73; (2 << 20) + 5];
    fs::write(&source, &bytes)?;
    let digest = fingerprint(&source)?;
    let copy = |fault| receive(dir, &source, &target, bytes.len() as u64, &digest, fault);
    assert_eq!(
        copy(Fault::Cut).unwrap_err().to_string(),
        "short disk at 1048576"
    );
    assert!(!target.exists());
    assert_eq!(
        copy(Fault::Corrupt).unwrap_err().to_string(),
        "cold disk mismatch"
    );
    assert!(!target.exists());
    copy(Fault::None)?;
    assert_eq!(fs::read(&target)?, bytes);
    fs::write(&target, b"busy")?;
    assert!(copy(Fault::None).is_err());
    assert_eq!(fs::read(&target)?, b"busy");
    Ok(())
}

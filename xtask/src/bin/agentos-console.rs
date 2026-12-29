// SPDX-License-Identifier: BSD-2-Clause
//! Fetch private console frames from the dedicated loopback manager.
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{
    env,
    ffi::OsStr,
    fs::File,
    io::{Read, Write},
    os::unix::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const SEG: u64 = 1 << 20;
const LIMIT: u64 = SEG * 2 + 512;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    rotations: u64,
    target_start: u64,
    discarded_bytes: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Frame {
    schema: u8,
    boot_id: String,
    capture: Capture,
    length: u64,
    offset: Option<u64>,
    skipped: Option<u64>,
}

impl Frame {
    fn first(&self) -> u64 {
        self.offset.unwrap_or(self.capture.discarded_bytes)
    }
    fn end(&self) -> u64 {
        self.first() + self.length
    }
}

fn parse(data: &[u8]) -> Result<Frame> {
    let split = data
        .iter()
        .position(|b| *b == b'\n')
        .context("missing header")?;
    ensure!(split < 512);
    let f: Frame =
        serde_json::from_slice(&data[..split]).map_err(|_| anyhow::anyhow!("bad header"))?;
    // The ID becomes a remote shell argument. Only canonical UUIDs can pass.
    ensure!(
        f.boot_id.len() == 36
            && f.boot_id.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => matches!(b,b'0'..=b'9'|b'a'..=b'f'),
            })
    );
    let c = &f.capture;
    ensure!(c.rotations.checked_mul(SEG) == Some(c.target_start));
    ensure!(c.discarded_bytes == c.target_start.saturating_sub(SEG));
    ensure!(f.length == (data.len() - split - 1) as u64 && f.length <= SEG * 2);
    match (f.schema, f.offset, f.skipped) {
        (1, None, None) => {}
        (2, Some(at), Some(loss)) => {
            ensure!(at >= c.discarded_bytes && loss <= at && (loss == 0 || at == c.discarded_bytes))
        }
        _ => anyhow::bail!("invalid cursor fields"),
    }
    let end = f.first().checked_add(f.length).context("offset overflow")?;
    ensure!(end >= c.target_start && end - c.target_start <= SEG);
    Ok(f)
}

fn validate(data: &[u8], previous: Option<&Frame>) -> Result<Frame> {
    let frame = parse(data)?;
    if let Some(p) = previous {
        let expected = p.end().max(frame.capture.discarded_bytes);
        ensure!(
            frame.schema == 2
                && frame.boot_id == p.boot_id
                && frame.first() == expected
                && frame.skipped == Some(expected - p.end())
                && frame.capture.rotations >= p.capture.rotations,
            "discontinuous cursor"
        );
    } else {
        ensure!(frame.schema == 1);
    }
    Ok(frame)
}

fn bounded(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= LIMIT as usize, "oversized frame");
    Ok(bytes)
}

fn watch_limits(count: &str, interval: &str) -> Result<(u16, std::time::Duration)> {
    let count = count.parse::<u16>()?;
    let seconds = interval.parse::<u64>()?;
    ensure!((1..=256).contains(&count), "expected 1 to 256 samples");
    ensure!(
        (1..=60).contains(&seconds),
        "expected 1 to 60 seconds between samples"
    );
    Ok((count, std::time::Duration::from_secs(seconds)))
}

// The operator controls the parent during admission. Keep the same directory
// open across SSH requests, staging, publication and temporary-file cleanup.
struct Archive<'a> {
    path: &'a Path,
    dir: File,
    private: bool,
}

impl<'a> Archive<'a> {
    fn open(path: &'a Path, private: bool) -> Result<Self> {
        let dir = File::options()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
            .open(path)?;
        let archive = Self { path, dir, private };
        archive.check()?;
        Ok(archive)
    }

    fn anchor(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.dir.as_raw_fd()))
    }

    fn check(&self) -> Result<()> {
        let held = self.dir.metadata()?;
        let current = self.path.symlink_metadata()?;
        ensure!(
            current.is_dir() && (current.dev(), current.ino()) == (held.dev(), held.ino()),
            "archive directory changed"
        );
        if self.private {
            ensure!(
                held.mode() & 0o077 == 0 && held.uid() == unsafe { libc::geteuid() },
                "watch directory must remain private"
            );
        }
        Ok(())
    }

    fn publish(&self, name: &OsStr, data: &[u8]) -> Result<()> {
        ensure!(Path::new(name).file_name() == Some(name));
        self.check()?;
        let mut out = tempfile::NamedTempFile::new_in(self.anchor())?;
        out.write_all(data)?;
        out.as_file().sync_all()?;
        self.check()?;
        self.install(out, name)
    }

    fn install(&self, out: tempfile::NamedTempFile, name: &OsStr) -> Result<()> {
        out.persist_noclobber(self.anchor().join(name))?;
        self.check()
    }
}

fn main() -> Result<()> {
    let mut args = env::args_os().skip(1);
    let watch = match args.next() {
        None => None,
        Some(arg) if arg == "--watch" && args.next().is_none() => Some(watch_limits(
            &env::var("MGMT_SAMPLES")?,
            &env::var("MGMT_INTERVAL_SECONDS")?,
        )?),
        _ => anyhow::bail!("usage: agentos-console [--watch]"),
    };
    let dest = PathBuf::from(env::var("MGMT_ARCHIVE")?);
    ensure!(
        dest.is_absolute() && !dest.try_exists()?,
        "use a new absolute archive path"
    );
    let mut previous = env::var_os("MGMT_PREVIOUS")
        .map(|p| {
            let mut opts = File::options();
            opts.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
            }
            let file = opts.open(p)?;
            ensure!(file.metadata()?.is_file(), "expected a regular prior frame");
            parse(&bounded(file)?)
        })
        .transpose()?;
    if let Some((count, delay)) = watch {
        let mut dir = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            dir.mode(0o700);
        }
        dir.create(&dest)?;
        let archive = Archive::open(&dest, true)?;
        for index in 0..count {
            if index != 0 {
                std::thread::sleep(delay);
            }
            previous = Some(
                fetch(
                    &archive,
                    OsStr::new(&format!("{index:03}")),
                    previous.as_ref(),
                )
                .with_context(|| format!("capture {index:03} failed"))?,
            );
        }
    } else {
        let archive = Archive::open(dest.parent().context("archive directory")?, false)?;
        fetch(
            &archive,
            dest.file_name().context("archive name")?,
            previous.as_ref(),
        )?;
    }
    Ok(())
}

fn fetch(archive: &Archive, name: &OsStr, previous: Option<&Frame>) -> Result<Frame> {
    archive.check()?;
    let request = match previous {
        Some(p) => format!("aos-capture {} {}", p.boot_id, p.end()),
        None => "aos-capture".into(),
    };
    let port = env::var("MGMT_PORT")?.parse::<u16>()?;
    ensure!(port > 0);
    let pin = env::var("MGMT_KNOWN_HOSTS")?;
    ensure!(
        pin.starts_with('/')
            && pin
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/_.-".contains(&b)),
        "use an absolute known_hosts path with simple components"
    );
    let mut child = Command::new("timeout")
        .args([
            "-k",
            "2",
            "15",
            "ssh",
            "-T",
            "-F",
            "/dev/null",
            "-oBatchMode=yes",
            "-oConnectTimeout=3",
            "-oIdentitiesOnly=yes",
            "-oIdentityAgent=none",
            "-oStrictHostKeyChecking=yes",
            "-oGlobalKnownHostsFile=/dev/null",
            "-oUpdateHostKeys=no",
        ])
        .arg(format!("-oUserKnownHostsFile={pin}"))
        .arg("-i")
        .arg(env::var("MGMT_IDENTITY")?)
        .arg("-p")
        .arg(port.to_string())
        .args(["root@127.0.0.1", &request])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let bytes = bounded(child.stdout.take().unwrap());
    ensure!(child.wait()?.success(), "management SSH failed");
    let data = bytes?;
    let f = validate(&data, previous)?;
    archive.publish(name, &data)?;
    writeln!(
        std::io::stdout().lock(),
        "{}",
        serde_json::json!({"boot_id":f.boot_id,"offset":f.first(),"length":f.length,
        "skipped":f.skipped.unwrap_or(f.first()),"next":f.end()})
    )?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "12345678-abcd-4321-8123-456789abcdef";
    #[test]
    fn renamed_after_final_check() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("archive");
        let saved = root.path().join("saved");
        std::fs::create_dir(&path)?;
        let archive = Archive::open(&path, false)?;
        let mut out = tempfile::NamedTempFile::new_in(archive.anchor())?;
        out.write_all(b"private")?;
        archive.check()?;
        std::fs::rename(&path, &saved)?;
        std::fs::create_dir(&path)?;
        assert!(archive.install(out, OsStr::new("001")).is_err());
        assert_eq!(std::fs::read(saved.join("001"))?, b"private");
        assert_eq!(path.read_dir()?.count(), 0);
        assert_eq!(saved.read_dir()?.count(), 1);
        Ok(())
    }

    #[test]
    fn private_archive_no_clobber() -> Result<()> {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir()?;
        let path = root.path();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
        let archive = Archive::open(path, true)?;
        archive.publish(OsStr::new("000"), b"original")?;
        symlink("000", path.join("001"))?;
        for name in ["000", "001", "../escape", "/absolute", "."] {
            assert!(archive.publish(OsStr::new(name), b"second").is_err());
        }
        assert_eq!(std::fs::read(path.join("000"))?, b"original");
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
        assert!(archive.publish(OsStr::new("002"), b"private").is_err());
        assert_eq!(path.read_dir()?.count(), 2);
        Ok(())
    }

    #[test]
    fn bounded_watch() {
        for (count, seconds) in [
            ("0", "1"),
            ("257", "1"),
            ("2", "0"),
            ("2", "61"),
            ("-1", "1"),
            ("2", ""),
        ] {
            assert!(watch_limits(count, seconds).is_err());
        }
        assert_eq!(watch_limits("256", "60").unwrap().0, 256);
        assert_eq!(watch_limits("1", "1").unwrap().1.as_secs(), 1);
    }

    fn frame(boot: &str, offset: u64, loss: u64, length: u64) -> Vec<u8> {
        let mut bytes = serde_json::to_vec(&serde_json::json!({
            "schema":2,"boot_id":boot,"offset":offset,"skipped":loss,"length":length,
            "capture":{"rotations":0,"target_start":0,"discarded_bytes":0}
        }))
        .unwrap();
        bytes.extend_from_slice(b"\n\0\xff");
        bytes
    }

    #[test]
    fn reject_discontinuity_and_unsafe_boot_arguments() {
        let prior = parse(&frame(ID, 0, 0, 2)).unwrap();
        let good = frame(ID, 2, 0, 2);
        assert_eq!(validate(&good, Some(&prior)).unwrap().end(), 4);
        for bad in [
            frame(ID, 1, 0, 2),
            frame(ID, 3, 0, 2),
            frame(ID, 2, 1, 2),
            frame(ID, 2, 0, 1),
            frame(ID, u64::MAX, 0, 2),
            frame(&ID.replace('a', ";"), 2, 0, 2),
            frame(&ID.replace('a', "b"), 2, 0, 2),
            good[..good.len() - 1].to_vec(),
        ] {
            assert!(validate(&bad, Some(&prior)).is_err());
        }
        assert!(validate(&good, None).is_err());
        assert!(bounded(std::io::repeat(0)).is_err());
    }
}

// SPDX-License-Identifier: BSD-2-Clause
//! Fetch private console frames from the dedicated loopback manager.
use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use std::{
    env,
    fs::File,
    io::{Read, Write},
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
        for index in 0..count {
            if index != 0 {
                std::thread::sleep(delay);
            }
            let path = dest.join(format!("{index:03}"));
            previous = Some(
                fetch(&path, previous.as_ref())
                    .with_context(|| format!("capture {index:03} failed"))?,
            );
        }
    } else {
        fetch(&dest, previous.as_ref())?;
    }
    Ok(())
}

fn fetch(dest: &Path, previous: Option<&Frame>) -> Result<Frame> {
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
    let mut out = tempfile::NamedTempFile::new_in(dest.parent().context("archive directory")?)?;
    out.write_all(&data)?;
    out.as_file().sync_all()?;
    out.persist_noclobber(dest)?;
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

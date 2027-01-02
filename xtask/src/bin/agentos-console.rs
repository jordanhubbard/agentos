// SPDX-License-Identifier: BSD-2-Clause
//! Fetch private console frames from the dedicated SSH manager.
#[path = "place/address.rs"]
mod address;
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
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

#[path = "console_io/display.rs"]
mod display;

#[path = "console_io/wire.rs"]
mod wire;
use wire::{bounded, parse, Frame, SEG};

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

fn samples(count: &str) -> Result<u16> {
    let count = count.parse::<u16>()?;
    ensure!((1..=256).contains(&count), "expected 1 to 256 samples");
    Ok(count)
}

fn watch_limits(count: &str, interval: &str) -> Result<(u16, std::time::Duration)> {
    let count = samples(count)?;
    let seconds = interval.parse::<u64>()?;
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

// Bind the exact prior frame (if any) and all complete frames, including
// binary payloads and headers. The operator retains the digest separately.
fn extend(hash: &mut Sha256, data: &[u8]) {
    hash.update((data.len() as u64).to_be_bytes());
    hash.update(data);
}

fn read_frame(path: &Path) -> Result<Vec<u8>> {
    let before = path.symlink_metadata()?;
    ensure!(before.is_file(), "expected regular console frame");
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    let held = file.metadata()?;
    ensure!(
        held.is_file() && (held.dev(), held.ino()) == (before.dev(), before.ino()),
        "console frame changed"
    );
    ensure!(
        held.uid() == unsafe { libc::geteuid() } && held.mode() & 0o077 == 0 && held.nlink() == 1,
        "expected private single-link frame"
    );
    bounded(file)
}

fn watch_hash(prior: Option<&[u8]>) -> Sha256 {
    let mut hash = Sha256::new_with_prefix(b"agentos-watch-v1\0");
    extend(&mut hash, prior.unwrap_or_default());
    hash
}

fn audit(
    dir: &Path,
    count: u16,
    prior: Option<&[u8]>,
    pin: Option<&str>,
) -> Result<serde_json::Value> {
    ensure!(dir.is_absolute() && (1..=256).contains(&count));
    let archive = Archive::open(dir, true)?;
    let anchor = archive.anchor();
    let mut entries = std::fs::read_dir(&anchor)?;
    for _ in 0..count {
        entries.next().context("missing console frame")??;
    }
    ensure!(entries.next().is_none(), "unexpected archive entry");
    let mut hash = watch_hash(prior);
    let mut last_sha256 = None;
    let mut previous = prior.map(parse).transpose()?;
    let start = previous.as_ref().map_or(0, Frame::end);
    let (mut captured, mut skipped) = (0u64, 0u64);
    for i in 0..count {
        let bytes = read_frame(&anchor.join(format!("{i:03}")))
            .with_context(|| format!("cannot read frame {i:03}"))?;
        let f =
            validate(&bytes, previous.as_ref()).with_context(|| format!("invalid frame {i:03}"))?;
        extend(&mut hash, &bytes);
        if i + 1 == count {
            last_sha256 = Some(format!("{:x}", Sha256::digest(&bytes)));
        }
        captured += f.length;
        skipped += f.skipped.unwrap_or(f.first());
        previous = Some(f);
    }
    archive.check()?;
    let last = previous.context("empty archive")?;
    ensure!(last.end() - start == captured + skipped);
    let digest = format!("{:x}", hash.finalize());
    if let Some(expected) = pin {
        ensure!(digest == expected, "watch digest mismatch");
    }
    Ok(
        serde_json::json!({"boot_id":last.boot_id,"samples":count,"start":start,
        "captured":captured,"skipped":skipped,"next":last.end(),"last":format!("{:03}",count-1),
        "archive_sha256":digest,"last_sha256":last_sha256,"pin_verified":pin.is_some()}),
    )
}

fn main() -> Result<()> {
    if env::args_os().count() == 2 {
        match env::args_os().nth(1).as_deref() {
            Some(arg) if arg == "--send-display" => return display::send(false),
            Some(arg) if arg == "--pack-display" => return display::send(true),
            Some(arg) if arg == "--extract-display" => return display::extract(),
            _ => {}
        }
    }
    let mut args = env::args_os().skip(1);
    let dest = PathBuf::from(env::var("MGMT_ARCHIVE")?);
    let prior = env::var_os("MGMT_PREVIOUS")
        .map(|p| read_frame(Path::new(&p)))
        .transpose()?;
    if let Some(pin) = env::var_os("MGMT_PREVIOUS_SHA256") {
        let bytes = prior.as_deref().context("missing pinned prior frame")?;
        ensure!(
            pin == OsStr::new(&format!("{:x}", Sha256::digest(bytes))),
            "prior frame digest mismatch"
        );
    }
    let mut pair = None;
    let watch = match args.next() {
        None => None,
        Some(arg) if arg == "--audit" && args.next().is_none() => {
            let pin = env::var_os("MGMT_ARCHIVE_SHA256")
                .map(|v| {
                    v.into_string()
                        .map_err(|_| anyhow::anyhow!("invalid watch digest"))
                })
                .transpose()?;
            let summary = audit(
                &dest,
                samples(&env::var("MGMT_SAMPLES")?)?,
                prior.as_deref(),
                pin.as_deref(),
            )?;
            writeln!(std::io::stdout().lock(), "{summary}")?;
            return Ok(());
        }
        Some(arg) if (arg == "--watch" || arg == "--pair-watch") && args.next().is_none() => {
            if arg == "--pair-watch" {
                pair = Some(PairWatch::load(prior.as_deref())?);
            }
            Some(watch_limits(&env::var("MGMT_SAMPLES")?, &env::var("MGMT_INTERVAL_SECONDS")?)?)
        }
        _ => anyhow::bail!(
            "usage: agentos-console [--watch|--pair-watch|--audit|--send-display|--pack-display|--extract-display]"
        ),
    };
    ensure!(
        dest.is_absolute() && !dest.try_exists()?,
        "use a new absolute archive path"
    );
    let mut previous = prior.as_deref().map(parse).transpose()?;
    if let Some((count, delay)) = watch {
        let mut hash = watch_hash(prior.as_deref());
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
                    Some(&mut hash),
                    pair.as_ref(),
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
            None,
            None,
        )?;
    }
    Ok(())
}

fn capture_request(selector: Option<&str>, previous: Option<&Frame>) -> Result<String> {
    let mut command = String::from("aos-capture");
    if let Some(selector) = selector {
        let (slot, serial) = selector
            .split_once(':')
            .context("expected MGMT_USB=slot:serial")?;
        // OpenSSH passes this string to the manager's root shell.
        ensure!(
            matches!(slot, "0" | "1")
                && (1..=64).contains(&serial.len())
                && serial
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
            "invalid MGMT_USB selector"
        );
        command.push_str(&format!(" --usb {slot} {serial}"));
    }
    if let Some(p) = previous {
        command.push_str(&format!(" {} {}", p.boot_id, p.end()));
    }
    Ok(command)
}

// Keep a fixed selection throughout the watch. The sibling client
// reopens the current private manifest for each fresh SSH connection.
struct PairWatch {
    state: PathBuf,
    role: String,
    boot: String,
}

impl PairWatch {
    fn load(prior: Option<&[u8]>) -> Result<Self> {
        let state = PathBuf::from(env::var("PAIR_STATE")?);
        let role = env::var("PAIR_ROLE")?;
        let boot = env::var("PAIR_BOOT")?;
        ensure!(
            state.is_absolute()
                && matches!(role.as_str(), "arm-runtime" | "pc-runtime")
                && wire::valid_boot(&boot),
            "invalid pair selection"
        );
        ensure!(
            env::var_os("PAIR_OFFSET").is_none() && env::var_os("MGMT_USB").is_none(),
            "pair watch takes its cursor from MGMT_PREVIOUS only"
        );
        if let Some(bytes) = prior {
            ensure!(
                env::var_os("MGMT_PREVIOUS_SHA256").is_some(),
                "pin the previous pair frame"
            );
            ensure!(parse(bytes)?.boot_id == boot, "different prior boot");
        }
        Ok(Self { state, role, boot })
    }

    fn command(&self, previous: Option<&Frame>) -> Result<Command> {
        let mut command = Command::new("/usr/bin/timeout");
        command
            .env_clear()
            .env("PAIR_BOOT", &self.boot)
            .args(["-k", "2", "15"])
            .arg(env::current_exe()?.with_file_name("agentos-ssh"))
            .arg("--pair")
            .arg(&self.state)
            .arg(&self.role)
            .arg("capture-reviewed");
        if let Some(frame) = previous {
            command.env("PAIR_OFFSET", frame.end().to_string());
        }
        Ok(command)
    }
}

fn management_command(previous: Option<&Frame>) -> Result<Command> {
    let usb = env::var_os("MGMT_USB");
    let request = capture_request(
        usb.as_deref()
            .map(|v| v.to_str().context("invalid MGMT_USB encoding"))
            .transpose()?,
        previous,
    )?;
    let address = match env::var("MGMT_ADDRESS") {
        Ok(ip) => address::validate(ip.parse()?)?,
        Err(env::VarError::NotPresent) => std::net::Ipv4Addr::LOCALHOST,
        Err(e) => return Err(e.into()),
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
    let mut command = Command::new("timeout");
    command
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
        .arg(format!("root@{address}"))
        .arg(&request);
    Ok(command)
}

fn fetch(
    archive: &Archive,
    name: &OsStr,
    previous: Option<&Frame>,
    hash: Option<&mut Sha256>,
    pair: Option<&PairWatch>,
) -> Result<Frame> {
    archive.check()?;
    let mut command = match pair {
        Some(session) => session.command(previous)?,
        None => management_command(previous)?,
    };
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()?;
    let bytes = bounded(child.stdout.take().unwrap());
    ensure!(child.wait()?.success(), "management SSH failed");
    let data = bytes?;
    let f = validate(&data, previous)?;
    if let Some(session) = pair {
        ensure!(f.boot_id == session.boot, "different pair boot");
    }
    archive.publish(name, &data)?;
    let mut row = serde_json::json!({"boot_id":f.boot_id,"offset":f.first(),"length":f.length,
        "skipped":f.skipped.unwrap_or(f.first()),"next":f.end()});
    if let Some(hash) = hash {
        extend(hash, &data);
        row["archive_sha256"] = format!("{:x}", hash.clone().finalize()).into();
    }
    writeln!(std::io::stdout().lock(), "{row}")?;
    Ok(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "12345678-abcd-4321-8123-456789abcdef";
    #[test]
    fn usb_selector() {
        assert_eq!(capture_request(None, None).unwrap(), "aos-capture");
        assert_eq!(
            capture_request(Some("1:PC-a_9"), None).unwrap(),
            "aos-capture --usb 1 PC-a_9"
        );
        for bad in [
            "",
            "2:x",
            "01:x",
            "1:",
            ":foo",
            "0:x;id",
            "0:$(id)",
            "1:x\n",
            "1:x:y",
            "1:/",
            "0:a b",
            "1:é",
            &format!("1:{}", "a".repeat(65)),
        ] {
            assert!(capture_request(Some(bad), None).is_err(), "{bad:?}");
        }
    }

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
    fn watch_digest_covers_raw_header_and_binary_bytes() -> Result<()> {
        // Independently framed with the v1 domain, an empty predecessor
        // and a big-endian u64 length of 140, then hashed with sha256sum.
        let raw = b"{\"schema\":1,\"boot_id\":\"12345678-abcd-4321-8123-456789abcdef\",\"length\":4,\"capture\":{\"rotations\":0,\"target_start\":0,\"discarded_bytes\":0}}\n\x1b\0\xffX";
        let root = tempfile::tempdir()?;
        std::fs::set_permissions(
            root.path(),
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )?;
        Archive::open(root.path(), true)?.publish(OsStr::new("000"), raw)?;
        let pin = "4efbec111371d51fbfa273f9921280f2b645d04d101e86cc227d0fabbf8a7ffa";
        let report = audit(root.path(), 1, None, Some(pin))?;
        ensure!(
            report["captured"] == 4
                && report["last_sha256"]
                    == "09e5eac01e80e89a80ee0cc46fe78e8c35d36c02427a70f8379ba7656c8afa57"
        );
        Ok(())
    }

    #[test]
    fn audit_binds_private_numbered_frames_and_prior() -> Result<()> {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let root = tempfile::tempdir()?;
        let path = root.path().join("archive");
        std::fs::create_dir(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))?;
        let archive = Archive::open(&path, true)?;
        let first = format!("{{\"schema\":1,\"boot_id\":\"{ID}\",\"length\":2,\"capture\":{{\"rotations\":0,\"target_start\":0,\"discarded_bytes\":0}}}}\nxy");
        archive.publish(OsStr::new("000"), first.as_bytes())?;
        let second = frame(ID, 2, 0, 2);
        archive.publish(OsStr::new("001"), &second)?;
        let report = audit(&path, 2, None, None)?;
        ensure!(
            report["next"] == 4
                && report["captured"] == 4
                && report["skipped"] == 0
                && report["last"] == "001"
                && report["pin_verified"] == false
        );
        let digest = report["archive_sha256"].as_str().unwrap();
        ensure!(audit(&path, 2, None, Some(digest))?["pin_verified"] == true);
        for count in [0, 1, 3, 257] {
            ensure!(audit(&path, count, None, None).is_err());
        }
        let end = path.join("001");
        for bad in [
            frame(&ID.replace('a', "b"), 2, 0, 2),
            frame(ID, 1, 0, 2),
            frame(ID, 3, 0, 2),
            frame(ID, 2, 0, 3),
        ] {
            std::fs::write(&end, bad)?;
            ensure!(audit(&path, 2, None, None).is_err());
        }
        std::fs::write(&end, &second)?;
        let away = root.path().join("outside");
        std::fs::rename(&end, &away)?;
        symlink(&away, &end)?;
        ensure!(audit(&path, 2, None, Some(digest)).is_err());
        std::fs::remove_file(&end)?;
        std::fs::hard_link(&away, &end)?;
        ensure!(audit(&path, 2, None, Some(digest)).is_err());
        std::fs::remove_file(&away)?;
        std::fs::set_permissions(&end, std::fs::Permissions::from_mode(0o644))?;
        ensure!(audit(&path, 2, None, Some(digest)).is_err());
        std::fs::set_permissions(&end, std::fs::Permissions::from_mode(0o600))?;
        std::fs::remove_file(path.join("000"))?;
        ensure!(audit(&path, 1, None, None).is_err());
        std::fs::rename(&end, path.join("000"))?;
        let report = audit(&path, 1, Some(first.as_bytes()), None)?;
        ensure!(report["start"] == 2 && report["next"] == 4);
        let changed = first.replace("xy", "zz");
        ensure!(audit(
            &path,
            1,
            Some(changed.as_bytes()),
            Some(report["archive_sha256"].as_str().unwrap())
        )
        .is_err());
        Ok(())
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

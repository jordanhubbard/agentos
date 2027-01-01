// SPDX-License-Identifier: BSD-2-Clause
//! Pin the two private Arm board inputs used by each trace-pressure boot.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::Path,
};

const BUILD: &str = "_build/qemu_virt_aarch64";
const LABEL: &str = "[xtask:test] trace-images-v1 ";
const SOCKET_LABEL: &str = "[xtask:test] trace-images-v2 bounded-pl011 ";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct Identity {
    #[serde(skip_serializing_if = "Option::is_none")]
    serial_limit: Option<u64>,
    loader_sha256: String,
    image_sha256: String,
}

impl Identity {
    #[cfg(test)]
    pub(super) fn matches_pilot(&self, loader: &str, image: &str) -> bool {
        self.serial_limit == Some(1_048_576)
            && self.loader_sha256 == loader
            && self.image_sha256 == image
    }

    #[cfg(test)]
    pub(super) fn image_digest(&self) -> &str {
        &self.image_sha256
    }

    pub(super) fn unchanged(&self, root: &Path) -> Result<bool> {
        let build = root.join(BUILD);
        Ok(self.loader_sha256 == digest(&build.join("loader.elf"))?
            && self.image_sha256 == digest(&build.join("agentos.img"))?)
    }

    pub(super) fn marker(&self) -> String {
        let prefix = match self.serial_limit {
            Some(limit) => format!("{SOCKET_LABEL}{limit} "),
            None => LABEL.to_owned(),
        };
        format!("{prefix}{} {}", self.loader_sha256, self.image_sha256)
    }
}

// Use the same opened file for type, length and bytes. Neither an unconnected
// FIFO nor a file growing during the read should hold up a board verdict.
fn transfer(path: &Path, out: &mut impl io::Write) -> Result<()> {
    let input = fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW | libc::O_NOCTTY)
        .open(path)
        .with_context(|| format!("open trace input {}", path.display()))?;
    let meta = input.metadata()?;
    let len = meta.len();
    ensure!(
        meta.is_file() && len > 0,
        "invalid trace input {}",
        path.display()
    );
    let limit = len.checked_add(1).context("trace input length overflow")?;
    ensure!(
        io::copy(&mut input.take(limit), out)? == len,
        "trace input length changed at {}",
        path.display()
    );
    Ok(())
}

fn digest(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    transfer(path, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

pub(super) fn stage(root: &Path) -> Result<(tempfile::TempDir, Identity)> {
    let dir = tempfile::Builder::new()
        .prefix("agentos-trace-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()?;
    ensure!(
        dir.path().to_str().is_some_and(|p| !p.contains(',')),
        "invalid QEMU loader path"
    );
    let build = dir.path().join(BUILD);
    fs::create_dir_all(&build)?;
    let copy = |name: &str| -> Result<String> {
        let src = root.join(BUILD).join(name);
        let dst = build.join(name);
        let mut output = fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o400)
            .open(&dst)?;
        transfer(&src, &mut output)?;
        drop(output);
        digest(&dst)
    };
    let identity = Identity {
        serial_limit: Some(super::trace_capture::LIMIT),
        loader_sha256: copy("loader.elf")?,
        image_sha256: copy("agentos.img")?,
    };
    Ok((dir, identity))
}

// A missing or invalid label leaves historical timing replay available,
// but cannot count toward a homogeneous series.
pub(super) fn parse(log: &str) -> Option<Identity> {
    let (head, _) = log.split_once("=== Serial output ===\n")?;
    if log.matches("trace-images-v").count() != 1
        || log.contains("[xtask:test] diagnostic Arm virt CPU")
        || log.matches("[xtask:test] Launching QEMU").count() != 1
        || log.matches("=== Serial output ===").count() != 1
    {
        return None;
    }
    let mut lines = head.lines();
    lines.find(|s| *s == "[xtask:test] Launching QEMU for board=qemu_virt_aarch64...")?;
    let marker = lines.next()?;
    let (serial_limit, hashes) = if let Some(old) = marker.strip_prefix(LABEL) {
        (None, old)
    } else {
        let limit = super::trace_capture::LIMIT;
        (
            Some(limit),
            marker.strip_prefix(&format!("{SOCKET_LABEL}{limit} "))?,
        )
    };
    let (loader, image) = hashes.split_once(' ')?;
    let digest = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    };
    let mut pids = head
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid = pids.next()?.parse::<u32>().ok()?;
    if !digest(loader)
        || !digest(image)
        || pid < 2
        || pids.next().is_some()
        || !lines.any(|l| l == format!("[xtask:test] QEMU pid={pid}"))
    {
        return None;
    }
    Some(Identity {
        serial_limit,
        loader_sha256: loader.into(),
        image_sha256: image.into(),
    })
}

pub(super) fn homogeneous(images: &[Option<Identity>], expected: usize) -> bool {
    images.len() == expected
        && matches!(images.first(), Some(Some(_)))
        && images.windows(2).all(|p| p[0] == p[1])
}

#[cfg(test)]
mod tests {
    use super::super::sha256_file;
    use super::*;
    #[test]
    fn reject_nonregular_trace_inputs_before_and_after_boot() -> Result<()> {
        for name in ["agentos.img", "loader.elf"] {
            let root = tempfile::tempdir()?;
            let src = root.path().join(BUILD);
            fs::create_dir_all(&src)?;
            fs::write(src.join("loader.elf"), "loader")?;
            fs::write(src.join("agentos.img"), "image")?;
            let (dir, id) = stage(root.path())?;
            let file = dir.path().join(BUILD).join(name);
            fs::remove_file(&file)?;
            // Same bytes via a symlink must not be accepted.
            std::os::unix::fs::symlink(src.join(name), &file)?;
            assert!(id.unchanged(dir.path()).is_err());
            fs::remove_file(&file)?;
            fs::remove_file(src.join(name))?;
            assert!(std::process::Command::new("mkfifo")
                .arg(&file)
                .arg(src.join(name))
                .status()?
                .success());
            assert!(id.unchanged(dir.path()).is_err());
            assert!(stage(root.path()).is_err());
        }
        Ok(())
    }

    #[test]
    fn trace_input_change_stops_at_original_length_plus_one() -> Result<()> {
        struct Resize(fs::File, u64, u64);
        impl io::Write for Resize {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.set_len(self.1)?;
                self.2 += buf.len() as u64;
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let file = tempfile::NamedTempFile::new()?;
        const LEN: u64 = 1 << 20;
        for new_len in [0, 2 * LEN] {
            file.as_file().set_len(LEN)?;
            let mut out = Resize(file.reopen()?, new_len, 0);
            let error = transfer(file.path(), &mut out).unwrap_err();
            assert!(error.to_string().contains("length changed"));
            if new_len == 0 {
                assert!(out.2 < LEN);
            } else {
                assert_eq!(out.2, LEN + 1);
            }
        }
        Ok(())
    }

    #[test]
    fn pilot_requires_both_inputs_and_bounded_capture() {
        let loader = "a".repeat(64);
        let image = "b".repeat(64);
        let mut identity = Identity {
            serial_limit: Some(1_048_576),
            loader_sha256: loader.clone(),
            image_sha256: image.clone(),
        };
        assert!(identity.matches_pilot(&loader, &image));
        assert!(!identity.matches_pilot(&image, &image));
        assert!(!identity.matches_pilot(&loader, &loader));
        for limit in [None, Some(1_048_575)] {
            identity.serial_limit = limit;
            assert!(!identity.matches_pilot(&loader, &image));
        }
    }

    #[test]
    fn independent_private_inputs() -> Result<()> {
        let root = tempfile::tempdir()?;
        let src = root.path().join(BUILD);
        fs::create_dir_all(&src)?;
        fs::write(src.join("loader.elf"), "loader")?;
        let img = src.join("agentos.img");
        assert!(stage(root.path()).is_err());
        fs::write(&img, "")?;
        assert!(stage(root.path()).is_err());
        fs::remove_file(&img)?;
        std::os::unix::fs::symlink(src.join("loader.elf"), &img)?;
        assert!(stage(root.path()).is_err());
        fs::remove_file(&img)?;
        fs::write(&img, "system")?;
        let (dir, id) = stage(root.path())?;
        let path = dir.path().to_owned();
        assert!(id.unchanged(&path)?);
        let old = id.clone();
        for (name, hash) in [
            ("loader.elf", id.loader_sha256),
            ("agentos.img", id.image_sha256),
        ] {
            assert_eq!(sha256_file(&src.join(name))?, hash);
            fs::write(src.join(name), "rebuilt")?;
            let pinned = path.join(BUILD).join(name);
            assert_eq!(sha256_file(&pinned)?, hash);
            assert_eq!(pinned.metadata()?.permissions().mode() & 0o777, 0o400);
        }
        assert!(old.unchanged(&path)?);
        let replaced = path.join(BUILD).join("agentos.img");
        fs::remove_file(&replaced)?;
        assert!(old.unchanged(&path).is_err());
        fs::write(&replaced, "substituted")?;
        assert!(!old.unchanged(&path)?);
        drop(dir);
        assert!(!path.exists());
        Ok(())
    }

    #[test]
    fn only_one_host_receipt_before_pid() {
        let launch = "[xtask:test] Launching QEMU for board=qemu_virt_aarch64...";
        let pid = "[xtask:test] QEMU pid=12";
        let serial = "=== Serial output ===";
        let id = Identity {
            serial_limit: Some(super::super::trace_capture::LIMIT),
            loader_sha256: "a".repeat(64),
            image_sha256: "b".repeat(64),
        };
        let marker = id.marker();
        let good = format!("{launch}\n{marker}\n{pid}\n{serial}\n");
        assert_eq!(parse(&good), Some(id.clone()));
        let old = Identity {
            serial_limit: None,
            ..id.clone()
        };
        let legacy = good.replace(&marker, &old.marker());
        assert_eq!(parse(&legacy), Some(old.clone()));
        assert!(!homogeneous(&[parse(&good), parse(&legacy)], 2));
        assert_eq!(
            parse(&good.replace(SOCKET_LABEL, "trace-images-v2 unknown ")),
            None
        );
        assert_eq!(
            parse(&good.replace("bounded-pl011 ", "bounded-pl011 0")),
            None
        );
        assert_eq!(parse(&format!("{good}{}", old.marker())), None);
        for bad in [
            good.replace(&marker, ""),
            format!("[xtask:test] diagnostic Arm virt CPU cortex-a76\n{good}"),
            good.replace("aaa", "AAA"),
            good.replace("bbb", ""),
            good.replace(pid, ""),
            good.replace("pid=12", "pid=0"),
            format!("{good}{marker}"),
            format!("{pid}\n{good}"),
            format!("{launch}\n{good}"),
            format!("{launch}\n{pid}\n{serial}\n{marker}\n"),
            format!("{marker}\n{launch}\n{pid}\n{serial}\n"),
        ] {
            assert_eq!(parse(&bad), None);
        }
        let mut batch = vec![Some(id.clone()); 30];
        assert!(homogeneous(&batch, 30));
        assert!(!homogeneous(&batch[1..], 30));
        for other in [
            None,
            Some(Identity {
                loader_sha256: "c".repeat(64),
                ..id.clone()
            }),
            Some(Identity {
                image_sha256: "c".repeat(64),
                ..id.clone()
            }),
        ] {
            batch[8] = other;
            assert!(!homogeneous(&batch, 30));
        }
    }
}

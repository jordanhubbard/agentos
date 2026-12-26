// SPDX-License-Identifier: BSD-2-Clause
//! Pin the two private Arm board inputs used by each trace-pressure boot.
use super::sha256_file;
use anyhow::{ensure, Result};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};

const BUILD: &str = "_build/qemu_virt_aarch64";
const LABEL: &str = "[xtask:test] trace-images-v1 ";

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub(super) struct Identity {
    loader_sha256: String,
    image_sha256: String,
}

impl Identity {
    pub(super) fn unchanged(&self, root: &Path) -> Result<bool> {
        let build = root.join(BUILD);
        Ok(
            self.loader_sha256 == sha256_file(&build.join("loader.elf"))?
                && self.image_sha256 == sha256_file(&build.join("agentos.img"))?,
        )
    }

    pub(super) fn marker(&self) -> String {
        format!("{LABEL}{} {}", self.loader_sha256, self.image_sha256)
    }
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
        ensure!(
            src.symlink_metadata()?.is_file(),
            "invalid trace input {name}"
        );
        let dst = build.join(name);
        ensure!(fs::copy(src, &dst)? != 0, "empty trace input {name}");
        fs::set_permissions(&dst, fs::Permissions::from_mode(0o400))?;
        sha256_file(&dst)
    };
    let identity = Identity {
        loader_sha256: copy("loader.elf")?,
        image_sha256: copy("agentos.img")?,
    };
    Ok((dir, identity))
}

// A missing or invalid label leaves historical timing replay available,
// but cannot count toward a homogeneous series.
pub(super) fn parse(log: &str) -> Option<Identity> {
    let (head, _) = log.split_once("=== Serial output ===\n")?;
    if log.matches("trace-images-v1").count() != 1
        || log.contains("[xtask:test] diagnostic Arm virt CPU")
        || log.matches("[xtask:test] Launching QEMU").count() != 1
        || log.matches("=== Serial output ===").count() != 1
    {
        return None;
    }
    let mut lines = head.lines();
    lines.find(|s| *s == "[xtask:test] Launching QEMU for board=qemu_virt_aarch64...")?;
    let (loader, image) = lines.next()?.strip_prefix(LABEL)?.split_once(' ')?;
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
    use super::*;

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
            loader_sha256: "a".repeat(64),
            image_sha256: "b".repeat(64),
        };
        let marker = id.marker();
        let good = format!("{launch}\n{marker}\n{pid}\n{serial}\n");
        assert_eq!(parse(&good), Some(id.clone()));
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

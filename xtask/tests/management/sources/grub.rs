// SPDX-License-Identifier: BSD-2-Clause
//! Reproduce the PC99 standalone EFI with a matching Ubuntu tool and module set.
use super::*;
#[test]
#[ignore = "fetches GRUB source and binary packages from Ubuntu snapshots"]
fn fetch() -> Result<()> {
    report("MGMT_RESULT", |out| collect(out, None, Review::Grub))
}

#[test]
#[ignore = "requires private GRUB bundle and PC boot files"]
fn build() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let source = PathBuf::from(env::var("GRUB_INPUTS")?);
        ensure!(source.symlink_metadata()?.is_dir());
        collect(out, Some(&source), Review::Grub)
    })
}

pub(super) fn rebuild(out: &Path, dir: &Path, packages: &BTreeMap<String, Value>) -> Result<()> {
    let work = tempfile::tempdir_in(out)?;
    let canonical = work.path().canonicalize()?;
    let stage = canonical.as_path();
    let notices = stage.join("notices");
    fs::create_dir(&notices)?;
    validate_trees(out, dir, packages, Some(&notices))?;
    finish_notices(
        &notices,
        packages,
        Path::new("/usr/share/common-licenses"),
        NoticeSet::Grub,
    )?;
    let root = stage.join("packages");
    for pkg in packages.values() {
        ok(Command::new("dpkg-deb")
            .arg("-x")
            .arg(dir.join(pkg["deb"].as_str().context("deb")?))
            .arg(&root)
            .output()?)?;
    }
    let inputs = PathBuf::from(env::var("PC_BUILD")?);
    fs::create_dir_all(stage.join("boot/grub"))?;
    let pins = include_str!("../../../../boards/installer/pc-rebuild.sha256");
    let check_file = |name: &str| -> Result<()> {
        let (hash, _) = pins
            .lines()
            .filter_map(|l| l.split_once("  "))
            .find(|(_, n)| *n == name)
            .context("PC pin")?;
        check(&stage.join(name), hash)
    };
    let mut cmd = Command::new(root.join("usr/bin/grub-mkstandalone"));
    cmd.current_dir(stage)
        .env("TZ", "UTC")
        .env("SOURCE_DATE_EPOCH", "1720396800")
        .args(["-O", "x86_64-efi", "-d"])
        .arg(root.join("usr/lib/grub/x86_64-efi"))
        .args(["--locales=", "--fonts=", "-o", "agentos-pc99.efi"]);
    for name in [
        "boot/grub/grub.cfg",
        "boot/sel4_32.elf",
        "boot/root_task.elf",
    ] {
        copy_input(&inputs.join(name), &stage.join(name), 64 << 20)?;
        check_file(name)?;
        cmd.arg(format!("{name}={name}"));
    }
    ok(cmd.output()?)?;
    check_file("agentos-pc99.efi")?;
    fs::rename(stage.join("agentos-pc99.efi"), out.join("agentos-pc99.efi"))?;
    fs::rename(notices, out.join("notices"))?;
    Ok(())
}

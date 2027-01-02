// SPDX-License-Identifier: BSD-2-Clause
//! Reproduce the PC99 standalone EFI with a matching Ubuntu tool and module set.
use super::*;

fn select<'a>(
    index: &'a str,
    source: &str,
    binary: &str,
    version: &str,
) -> Result<(&'a str, u64, &'a str)> {
    let mut found = None;
    for stanza in index.split("\n\n") {
        let field = |prefix: &str| stanza.lines().find_map(|line| line.strip_prefix(prefix));
        if field("Package: ") != Some(binary) || field("Version: ") != Some(version) {
            continue;
        }
        ensure!(
            found.is_none()
                && field("Architecture: ") == Some("amd64")
                && field("Source: ") == Some(source),
            "ambiguous or mismatched GRUB binary"
        );
        let path = field("Filename: ").context("binary path")?;
        ensure!(
            path == format!("pool/main/g/{source}/{binary}_{version}_amd64.deb"),
            "wrong GRUB package path"
        );
        found = Some((
            field("SHA256: ").context("binary checksum")?,
            field("Size: ").context("binary size")?.parse()?,
            path,
        ));
    }
    found.context("missing GRUB binary")
}

pub(super) fn binary(
    c: &mut Collector<'_>,
    release: &str,
    base: &str,
    suite: &str,
    source: &str,
    binary: &str,
    version: &str,
) -> Result<String> {
    let (hash, size, path) = checks(release, "\nSHA256:\n")?
        .into_iter()
        .find(|r| r.2 == "main/binary-amd64/Packages.xz")
        .context("binary index")?;
    let index = c.get(
        &format!("{suite}-amd64.xz"),
        &format!("{base}/dists/{suite}/{path}"),
        hash,
        size,
    )?;
    let packages = ok(Command::new("xz")
        .args(["-dc", "--memlimit=128MiB"])
        .arg(index)
        .output()?)?;
    let (hash, size, path) = select(&packages, source, binary, version)?;
    let file = path.rsplit('/').next().context("binary name")?;
    c.get(file, &format!("{base}/{path}"), hash, size)?;
    Ok(file.into())
}

#[test]
fn require_exact_binary() -> Result<()> {
    let row="Package: tool\nVersion: 1\nSource: grub2\nArchitecture: amd64\nFilename: pool/main/g/grub2/tool_1_amd64.deb\nSHA256: abc\nSize: 5";
    let parse = |text: &str| select(text, "grub2", "tool", "1").map(|(_, size, _)| size);
    ensure!(parse(row)? == 5);
    for bad in [
        format!("{row}\n\n{row}"),
        row.replace("Source: grub2", "Source: grub2-unsigned"),
        row.replace("amd64", "arm64"),
        row.replace("Version: 1", "Version: 2"),
        row.replace("pool/main", "pool/../main"),
        row.replace("Size: 5", "Size: x"),
    ] {
        ensure!(parse(&bad).is_err());
    }
    Ok(())
}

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

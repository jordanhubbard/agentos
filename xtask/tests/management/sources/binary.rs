// SPDX-License-Identifier: BSD-2-Clause
//! Select amd64 binaries for one source version from its authenticated snapshot.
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
            "ambiguous or mismatched amd64 binary"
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
    found.context("missing amd64 binary")
}

pub(super) fn fetch(
    c: &mut Collector<'_>,
    release: &str,
    base: &str,
    suite: &str,
    source: &str,
    binaries: &[&str],
    version: &str,
) -> Result<BTreeMap<String, String>> {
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
    let mut files = BTreeMap::new();
    for &binary in binaries {
        let (hash, size, path) = select(&packages, source, binary, version)?;
        let file = path.rsplit('/').next().context("binary name")?;
        c.get(file, &format!("{base}/{path}"), hash, size)?;
        ensure!(files.insert(binary.into(), file.into()).is_none());
    }
    Ok(files)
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

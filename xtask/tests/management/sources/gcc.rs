// SPDX-License-Identifier: BSD-2-Clause
//! Check GCC inputs and the separate base packages providing their notices.
use super::*;

pub(super) const PACKAGES: [(&str, &str, &[&str]); 2] = [
    (
        "gcc-15",
        "15.2.0-16ubuntu1",
        &["libgcc-15-dev", "libstdc++-15-dev", "gcc-15-base"],
    ),
    (
        "gcc-16",
        "16-20260322-1ubuntu1.1",
        &["libgcc-s1", "gcc-16-base"],
    ),
];
const LINK: &str = include_str!("../../../../docs/qualification/jan02/keyboard-link/packages.tsv");

#[test]
#[ignore = "downloads Ubuntu GCC sources and amd64 binaries"]
fn fetch() -> Result<()> {
    report("MGMT_RESULT", |out| collect(out, None, Review::Gcc))
}

#[test]
#[ignore = "requires private GCC source and binary bundle"]
fn verify() -> Result<()> {
    offline(Review::Gcc)
}

// Use only a regular member inside its own unpacked binary package.
// An absolute suffix would replace the package root in Path::join.
fn member(package: &Path, name: &str) -> Result<PathBuf> {
    let relative = name.strip_prefix('/').context("absolute inventory path")?;
    ensure!(relative.starts_with("usr/"));
    let path = package.join(relative);
    ensure!(
        path.canonicalize()? == path && path.is_file(),
        "unexpected member {name}"
    );
    Ok(path)
}

#[test]
fn package_member_stays_in_tree() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    fs::create_dir(root.join("usr"))?;
    let file = root.join("usr/archive");
    fs::write(&file, b"data")?;
    std::os::unix::fs::symlink(&file, root.join("usr/link"))?;
    ensure!(member(&root, "/usr/archive")? == file);
    for bad in [
        "usr/archive",
        "//usr/archive",
        "/usr/../usr/archive",
        "/usr/link",
        "/usr/",
    ] {
        ensure!(member(&root, bad).is_err());
    }
    Ok(())
}

pub(super) fn verify_inputs(
    out: &Path,
    dir: &Path,
    packages: &BTreeMap<String, Value>,
) -> Result<()> {
    validate_trees(out, dir, packages, None)?;
    let work = tempfile::tempdir_in(out)?;
    let root = work.path().canonicalize()?;
    for pkg in packages.values() {
        for (binary, file) in pkg["debs"].as_object().context("binary list")? {
            ok(Command::new("dpkg-deb")
                .arg("-x")
                .arg(dir.join(file.as_str().context("deb")?))
                .arg(root.join(binary))
                .output()?)?;
        }
    }
    let mut matched = BTreeMap::new();
    for row in LINK.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        ensure!(fields.len() == 7);
        let source = fields[4];
        if !source.starts_with("gcc-") {
            continue;
        }
        let binary = fields[2].strip_suffix(":amd64").context("architecture")?;
        let pkg = packages.get(source).context("unexpected GCC source")?;
        ensure!(
            pkg["source_version"] == fields[3]
                && fields[3] == fields[5]
                && pkg["debs"][binary].is_string()
        );
        check(&member(&root.join(binary), fields[0])?, fields[1])?;
        let base = format!("{source}-base");
        let notice = member(
            &root.join(&base),
            &format!("/usr/share/doc/{base}/copyright"),
        )?;
        check(&notice, fields[6])?;
        let entry = json!({
            "binary": binary, "source": source, "version": fields[5],
            "sha256": fields[1], "notice": base, "copyright_sha256": fields[6]
        });
        ensure!(matched.insert(fields[0], entry).is_none());
    }
    ensure!(matched.len() == 9);
    work.close()?;
    fs::write(
        out.join("matched.json"),
        serde_json::to_vec_pretty(&matched)?,
    )?;
    Ok(())
}

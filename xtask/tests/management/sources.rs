// SPDX-License-Identifier: BSD-2-Clause
//! Exact Ubuntu source inputs for the standard private keyboard kit.
//! Only unpack and notices extract packages. No system APT changes or builds.
use super::*;
use anyhow::Context;
use std::collections::BTreeMap;

// The security snapshot retains the superseded -48 kernel. Prefer the
// updates pocket for non-kernel sources that occur in both indexes.
const INDEXES: [(&str, &str, &str, u64); 3] = [
    (
        "resolute",
        "20270101T070000Z",
        "45f95ce276cdba3e41870516a130e03c58b8b7a79e9546b0efe9e526d255740c",
        135549,
    ),
    (
        "resolute-updates",
        "20270101T070000Z",
        "14456a7c452690bdca65cda46f8c0a200b94874c8a3ce900e54e7ff0f8c24633",
        137401,
    ),
    (
        "resolute-security",
        "20261210T120000Z",
        "3a8fcd22822506c619696b077a6568a56989cea758e6a11d465d905f61682976",
        137403,
    ),
];
const TABLE: &str = include_str!("../../../docs/qualification/jan01/usb-transfer/components.tsv");
const KEYRING: &str = "/usr/share/keyrings/ubuntu-archive-keyring.gpg";

struct Collector<'a> {
    offline: Option<&'a Path>,
    dir: &'a Path,
    files: BTreeMap<String, Value>,
}

impl Collector<'_> {
    fn get(&mut self, name: &str, url: &str, pin: &str, size: u64) -> Result<PathBuf> {
        ensure!(
            name.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+_-~".contains(&b))
                && !name.starts_with('.')
                && !name.is_empty()
                && !self.files.contains_key(name),
            "invalid or repeated source file {name}"
        );
        ensure!(
            pin.len() == 64
                && pin.bytes().all(|b| b.is_ascii_hexdigit())
                && (1..=300_000_000).contains(&size)
        );
        let path = self.dir.join(name);
        if let Some(source) = self.offline {
            copy_input(&source.join(name), &path, size).with_context(|| format!("stage {name}"))?;
        } else {
            println!("fetch {name}");
            ok(Command::new("curl")
                .args([
                    "-q",
                    "-fsSL",
                    "--proto",
                    "=https",
                    "--max-time",
                    "300",
                    "--retry",
                    "2",
                    "--max-filesize",
                    &size.to_string(),
                    url,
                ])
                .stdout(File::create_new(&path)?)
                .output()?)?;
        }
        ensure!(
            path.metadata()?.len() == size,
            "source length mismatch {name}"
        );
        check(&path, pin)?;
        self.files
            .insert(name.into(), json!({"url":url,"sha256":pin,"bytes":size}));
        Ok(path)
    }
}

fn checks<'a>(text: &'a str, key: &str) -> Result<Vec<(&'a str, u64, &'a str)>> {
    let (_, block) = text.split_once(key).context("missing checksum list")?;
    let mut rows = vec![];
    for row in block.lines().take_while(|l| l.starts_with(' ')) {
        let fields: Vec<_> = row.split_ascii_whitespace().collect();
        ensure!(fields.len() == 3);
        rows.push((fields[0], fields[1].parse()?, fields[2]));
    }
    ensure!(!rows.is_empty());
    Ok(rows)
}

#[path = "sources/binary.rs"]
mod binary;
#[path = "sources/gcc.rs"]
mod gcc;
#[path = "sources/grub.rs"]
mod grub;

enum Review {
    Gcc,
    Grub,
    Archives,
    Trees,
    Notices,
}

#[derive(Debug, Clone, Copy)]
enum Inputs {
    Installed(&'static str, &'static str),
    Toolchain(&'static [&'static str]),
}

fn collect(out: &Path, offline: Option<&Path>, review: Review) -> Result<()> {
    let mut packages = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    if matches!(review, Review::Gcc) {
        for (source, version, binaries) in gcc::PACKAGES {
            wanted.insert(source, (version, Inputs::Toolchain(binaries)));
        }
    } else {
        for row in TABLE.lines() {
            let f: Vec<_> = row.split('\t').collect();
            ensure!(
                f.len() == 4
                    && wanted
                        .insert(f[2], (f[3], Inputs::Installed(f[0], f[1])))
                        .is_none()
            );
        }
        ensure!(wanted.len() == 9);
        if matches!(review, Review::Grub) {
            wanted.retain(|name, _| matches!(*name, "grub2" | "grub2-unsigned"));
            ensure!(wanted.len() == 2);
        }
    }
    let expected = match review {
        Review::Grub => 14,
        Review::Gcc => 17,
        _ => 35,
    };
    let dir = out.join("archives");
    fs::create_dir(&dir)?;
    let mut c = Collector {
        offline,
        dir: &dir,
        files: BTreeMap::new(),
    };
    for (suite, stamp, hash, bytes) in INDEXES {
        if wanted.is_empty() && matches!(review, Review::Grub | Review::Gcc) {
            break;
        }
        let base = format!("https://snapshot.ubuntu.com/ubuntu/{stamp}");
        let distro = format!("{base}/dists/{suite}");
        let release = c.get(
            &format!("{suite}.release"),
            &format!("{distro}/InRelease"),
            hash,
            bytes,
        )?;
        let signature = ok(Command::new("gpgv")
            .args(["--status-fd", "1", "--keyring", KEYRING])
            .arg(&release)
            .output()?)?;
        ensure!(
            signature.lines().any(|line| line
                .starts_with("[GNUPG:] VALIDSIG F6ECB3762474EDA9D21B7022871920D1991BC93C ")),
            "wrong archive signer"
        );
        let text = fs::read_to_string(release)?;
        ensure!(text.lines().any(|l| l == format!("Suite: {suite}")));
        let (pin, len, path) = checks(&text, "\nSHA256:\n")?
            .into_iter()
            .find(|r| r.2 == "main/source/Sources.xz")
            .context("missing source index")?;
        let index = c.get(
            &format!("{suite}.xz"),
            &format!("{distro}/{path}"),
            pin,
            len,
        )?;
        let source = ok(Command::new("xz")
            .args(["-dc", "--memlimit=128MiB"])
            .arg(index)
            .output()?)?;
        for stanza in source.split("\n\n") {
            let field = |key: &str| stanza.lines().find_map(|l| l.strip_prefix(key));
            let Some(name) = field("Package: ") else {
                continue;
            };
            let Some(&(version, inputs)) = wanted.get(name) else {
                continue;
            };
            if field("Version: ") != Some(version) {
                continue;
            }
            let pool = field("Directory: ").context("missing pool directory")?;
            ensure!(pool.starts_with("pool/main/") && pool.ends_with(&format!("/{name}")));
            let mut members = Vec::new();
            for (sum, n, filename) in checks(stanza, "\nChecksums-Sha256:\n")? {
                ensure!(filename.starts_with(&format!("{name}_")));
                c.get(filename, &format!("{base}/{pool}/{filename}"), sum, n)?;
                members.push(filename);
            }
            ensure!(
                members.len() >= 2 && members.iter().filter(|s| s.ends_with(".dsc")).count() == 1
            );
            let mut row = json!({"source_version":version,"suite":suite,"members":members});
            match inputs {
                Inputs::Installed(binary, installed) => {
                    row["binary"] = binary.into();
                    row["installed"] = installed.into();
                    if matches!(review, Review::Grub) {
                        ensure!(version == installed);
                        let mut files =
                            binary::fetch(&mut c, &text, &base, suite, name, &[binary], version)?;
                        row["deb"] = files.remove(binary).context("missing GRUB package")?.into();
                    }
                }
                Inputs::Toolchain(binaries) => {
                    row["debs"] = json!(binary::fetch(
                        &mut c, &text, &base, suite, name, binaries, version
                    )?);
                }
            }
            packages.insert(name.to_owned(), row);
            wanted.remove(name);
        }
    }
    ensure!(
        wanted.is_empty() && c.files.len() == expected,
        "incomplete source selection {wanted:?}"
    );
    if let Some(src) = offline {
        ensure!(
            fs::read_dir(src)?.count() == c.files.len(),
            "unexpected source entries"
        );
        match review {
            Review::Gcc => gcc::verify_inputs(out, &dir, &packages)?,
            Review::Grub => grub::rebuild(out, &dir, &packages)?,
            Review::Archives => (),
            Review::Trees => validate_trees(out, &dir, &packages, None)?,
            Review::Notices => {
                let stage = tempfile::tempdir_in(out)?;
                validate_trees(out, &dir, &packages, Some(stage.path()))?;
                finish_notices(
                    stage.path(),
                    &packages,
                    Path::new("/usr/share/common-licenses"),
                    NoticeSet::Keyboard,
                )?;
                fs::rename(stage.path(), out.join("notices"))?;
            }
        }
        fs::remove_dir_all(&dir)?;
    }
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({"passed":true,"packages":packages,"files":c.files}))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "downloads historical Ubuntu source archives to fresh private storage"]
fn fetch() -> Result<()> {
    report("MGMT_RESULT", |out| collect(out, None, Review::Archives))
}

fn offline(review: Review) -> Result<()> {
    report("MGMT_RESULT", |out| {
        let source = PathBuf::from(env::var("INSTALLER_SOURCES")?);
        ensure!(source.symlink_metadata()?.is_dir());
        collect(out, Some(&source), review)
    })
}

#[test]
#[ignore = "requires an existing private source bundle"]
fn verify() -> Result<()> {
    offline(Review::Archives)
}

// Invoke dpkg-source only on the per-run copies after the complete
// snapshot chain and file set have passed. Retain the independent
// signature diagnostics even when dpkg merely warns.
fn validate_trees(
    out: &Path,
    dir: &Path,
    packages: &BTreeMap<String, Value>,
    notices: Option<&Path>,
) -> Result<()> {
    let scratch = tempfile::tempdir_in(out)?;
    let mut rows = BTreeMap::new();
    for (name, pkg) in packages {
        let dsc = pkg["members"]
            .as_array()
            .context("members")?
            .iter()
            .filter_map(Value::as_str)
            .find(|v| v.ends_with(".dsc"))
            .context("descriptor")?;
        let root = scratch.path().join(name);
        let log = File::create_new(out.join(format!("{name}.log")))?;
        let status = Command::new("dpkg-source")
            .arg("-x")
            .arg(dir.join(dsc))
            .arg(&root)
            .stdout(log.try_clone()?)
            .stderr(log)
            .status()?;
        ensure!(status.success(), "unpack failed for {name}");
        let read = |key: &str| -> Result<String> {
            Ok(ok(Command::new("dpkg-parsechangelog")
                .current_dir(&root)
                .args(["-S", key])
                .output()?)?
            .trim()
            .to_owned())
        };
        let version = read("Version")?;
        ensure!(
            read("Source")? == *name && version == pkg["source_version"],
            "changelog mismatch {name}"
        );
        if let Some(stage) = notices {
            let debian = root.join("debian");
            ensure!(debian.symlink_metadata()?.is_dir());
            copy_input(
                &debian.join("copyright"),
                &stage.join(format!("{name}.copyright")),
                1 << 20,
            )?;
        }
        println!("unpacked {name} {version}");
        rows.insert(name, version);
        fs::remove_dir_all(root)?;
    }
    scratch.close()?;
    fs::write(out.join("unpacked.json"), serde_json::to_vec_pretty(&rows)?)?;
    Ok(())
}

#[test]
#[ignore = "requires verified Ubuntu archives, dpkg-source and disposable scratch"]
fn unpack() -> Result<()> {
    offline(Review::Trees)
}

#[derive(Clone, Copy)]
enum NoticeSet {
    Keyboard,
    Grub,
}

// Fixed inventory per profile. Never open
// paths supplied by package prose. Preserve the original notice bytes.
fn finish_notices(
    stage: &Path,
    packages: &BTreeMap<String, Value>,
    common: &Path,
    set: NoticeSet,
) -> Result<()> {
    let pins = include_str!("../../../boards/installer/common-licenses.sha256");
    let mut files: Vec<_> = packages
        .keys()
        .map(|name| format!("{name}.copyright"))
        .collect();
    fs::create_dir(stage.join("common-licenses"))?;
    let mut common_count = 0;
    for line in pins.lines() {
        let (pin, name) = line.split_once("  ").context("license pin")?;
        if matches!(set, NoticeSet::Grub) && name != "GPL-3" {
            continue;
        }
        common_count += 1;
        let relative = format!("common-licenses/{name}");
        let dest = stage.join(&relative);
        copy_input(&common.join(name), &dest, 1 << 20)?;
        check(&dest, pin)?;
        files.push(relative);
    }
    let (count, scope) = match set {
        NoticeSet::Keyboard => (
            9,
            "Ubuntu source package notices for standard keyboard setup only",
        ),
        NoticeSet::Grub => (1, "Ubuntu GRUB source package notices for PC99 EFI only"),
    };
    ensure!(common_count == count, "incomplete common license set");
    fs::write(
        stage.join("packages.json"),
        serde_json::to_vec_pretty(&json!({
            "scope":scope,
            "distribution_review_complete":false,"packages":packages
        }))?,
    )?;
    files.push("packages.json".into());
    let sums = ok(Command::new("sha256sum")
        .current_dir(stage)
        .args(files)
        .output()?)?;
    fs::write(stage.join("SHA256SUMS"), sums)?;
    Ok(())
}

#[test]
#[ignore = "requires verified Ubuntu archives and pinned common license texts"]
fn notices() -> Result<()> {
    offline(Review::Notices)
}

#[test]
fn reject_missing_changed_or_linked_license() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("Apache-2.0");
    let reject = |expected: Option<i32>| -> Result<()> {
        let stage = tempfile::tempdir_in(tmp.path())?;
        let err = finish_notices(
            stage.path(),
            &BTreeMap::new(),
            tmp.path(),
            NoticeSet::Keyboard,
        )
        .unwrap_err();
        if let Some(code) = expected {
            ensure!(
                err.downcast_ref::<std::io::Error>()
                    .and_then(|e| e.raw_os_error())
                    == Some(code)
            );
        } else {
            ensure!(
                err.to_string().contains("hash mismatch") && err.to_string().contains("Apache-2.0")
            );
        }
        ensure!(!stage.path().join("SHA256SUMS").exists());
        Ok(())
    };
    reject(Some(libc::ENOENT))?;
    fs::write(&file, b"modified")?;
    reject(None)?;
    fs::remove_file(&file)?;
    std::os::unix::fs::symlink("/dev/null", file)?;
    reject(Some(libc::ELOOP))
}

#[test]
fn reject_bad_records_and_member_names() -> Result<()> {
    for text in [
        "",
        "key\n",
        "key\n abc xyz member",
        "key\n abc 1 member extra",
    ] {
        ensure!(checks(text, "key\n").is_err());
    }
    let tmp = tempfile::tempdir()?;
    let mut c = Collector {
        offline: Some(tmp.path()),
        dir: tmp.path(),
        files: BTreeMap::new(),
    };
    for name in ["", ".", "..", "a/b", "../escape", "a b", "a\nb"] {
        let error = c.get(name, "", &"0".repeat(64), 1).unwrap_err();
        ensure!(error.to_string().starts_with("invalid or repeated"));
    }
    Ok(())
}

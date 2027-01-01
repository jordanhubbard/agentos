// SPDX-License-Identifier: BSD-2-Clause
//! Private operator export. No local receipts or arbitrary directory copies.
use super::*;

fn embedded(initrd: &Path, member: &str) -> Result<Vec<u8>> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW)
        .open(initrd)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() <= 128 * MIB, "invalid initrd");
    let out = Command::new("cpio")
        .args(["--quiet", "-i", "--to-stdout", member])
        .stdin(file)
        .output()?;
    ensure!(
        out.status.success() && !out.stdout.is_empty(),
        "missing {member} in setup initrd"
    );
    Ok(out.stdout)
}

pub(super) fn package(
    initrd: &Path,
    run: &Run,
    stage: &Path,
    original: &Value,
    pin: &str,
) -> Result<Value> {
    let folder = run.dir.join("transfer.pending");
    fs::create_dir(&folder)?;
    let setup = "agentos-setup-x86_64.raw.zst";
    let image = folder.join(setup);
    let mut encoder = zstd::Encoder::new(File::create_new(&image)?, 3)?;
    encoder.set_pledged_src_size(Some(128 * MIB))?;
    ensure!(
        std::io::copy(&mut File::open(stage.join("installer.raw"))?, &mut encoder)? == 128 * MIB
    );
    encoder.finish()?;
    let mut records = vec![
        json!({"name":setup, "bytes":128*MIB,"sha256":pin,"packed_sha256":sha256_file(&image)?}),
    ];
    for board in ["pc99", "pi5b"] {
        let (bytes, raw) = provision_record(original, board)?;
        let name = format!("agentos-{board}.raw.zst");
        let source = &original["evidence"][board];
        let digest = source["archive_sha256"]
            .as_str()
            .context("archive digest")?;
        snapshot(
            &stage.join(&name),
            &folder.join(&name),
            source["archive_bytes"].as_u64().context("archive size")?,
            digest,
        )?;
        ensure!(
            embedded(initrd, &format!("etc/{board}.zst"))? == fs::read(folder.join(&name))?
                && embedded(initrd, &format!("etc/{board}.info"))?
                    == format!("{raw}\t{bytes}\n").as_bytes(),
            "embedded {board} transfer mismatch"
        );
        records.push(json!({"name":name,"bytes":bytes,"sha256":raw,"packed_sha256":digest}));
    }
    let manifest = folder.join("media.json");
    File::create_new(&manifest)?.write_all(&serde_json::to_vec_pretty(
        &json!({"schema":1,"diagnostic_only":true,"keyboard_qemu":true,"physical":false,"ssh_enrollment":false,"media":records})
    )?)?;
    let digest = sha256_file(&manifest)?;
    let dest = run.dir.join("transfer");
    fs::rename(folder, &dest)?;
    Ok(json!({"directory":dest,"manifest_sha256":digest}))
}

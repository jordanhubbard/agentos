// SPDX-License-Identifier: BSD-2-Clause
//! Build the Pi disk without staging the historical binary SDK or source kit.
use super::*;

const ADMISSION: &str =
    include_str!("../../../docs/qualification/jan01/usb-rebuild/sources.sha256");

fn stage(root: &Path, dir: &Path) -> Result<()> {
    stage_sdk_sources(dir)?;
    let inputs = PathBuf::from(env::var("ARM_INPUTS")?);
    ensure!(inputs.symlink_metadata()?.is_dir());
    fs::create_dir(dir.join("fw"))?;
    for (pin, name) in pins(INPUTS).filter(|(_, n)| *n != "sdk.tar.gz") {
        let dest = dir.join(name);
        copy_input(&inputs.join(name), &dest, 64 << 20)?;
        check(&dest, pin)?;
    }
    for (pin, name) in pins(ADMISSION).filter(|(_, n)| *n != "Makefile") {
        let dest = dir.join(name);
        fs::create_dir_all(dest.parent().unwrap())?;
        copy_input(&root.join(name), &dest, 1 << 20)?;
        check(&dest, pin)?;
    }
    Ok(())
}

fn build(out: &Path) -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let out = out.canonicalize()?;
    let dir = out.join("work");
    fs::create_dir(&dir)?;
    stage(root, &dir)?;
    let sdk = build_sdk(&out, &dir, "board", "rpi5b_2gb,qemu_virt_aarch64")?;
    let payload = build_payload(&out, &dir, &sdk, "rpi5b_2gb")?;
    build_payload(&out, &dir, &sdk, "qemu_virt_aarch64")?;
    let files = board_files(&serde_json::from_str(INVENTORY)?)?;
    check(
        &payload.join("agentos.img"),
        files["agentos.img"]["sha256"].as_str().context("image")?,
    )?;
    let log = File::create_new(out.join("disk.log"))?;
    let status = Command::new("make")
        .current_dir(&dir)
        .env_remove("MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove("MAKEOVERRIDES")
        .env_remove("TAR_OPTIONS")
        .env("LC_ALL", "C")
        .env("TZ", "UTC")
        .arg("-f")
        .arg(root.join("boards/rpi5/source-disk.mk"))
        .arg("source-disk")
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    ensure!(status.success(), "Pi disk failed, see disk.log");
    let mut verified = BTreeMap::new();
    for (pin, name) in pins(REBUILD) {
        check(&dir.join(name), pin)?;
        verified.insert(name, pin);
    }
    ensure!(verified.len() == 10);
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"prebuilt_sdk":false,"physical":false,"pi_boot":false,
            "cnodes_checked":2,"verified":verified
        }))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "requires upstream sources, Pi firmware and cross toolchains"]
fn source_disk() -> Result<()> {
    report("MGMT_RESULT", build)
}

// SPDX-License-Identifier: BSD-2-Clause
//! Review the pinned standard Pi kit. No build or execution of its contents.
use super::*;
use anyhow::Context;
use std::collections::BTreeMap;

const KIT: &str = include_str!("../../../docs/qualification/jan01/usb-rebuild/kit.sha256");
const SOURCES: &str =
    include_str!("../../../docs/qualification/jan01/usb-rebuild/sdk-sources.sha256");
const OBJECTS: &str = include_str!("../../../docs/qualification/jan01/usb-rebuild/pi-sdk.sha256");
const INVENTORY: &str = include_str!("../../../docs/qualification/jan01/usb-board/inventory.json");
const INPUTS: &str = include_str!("../../../boards/rpi5/inputs.sha256");
const REBUILD: &str = include_str!("../../../boards/rpi5/rebuild.sha256");
const NOTICES: &str = include_str!("../../../boards/rpi5/notices.sha256");
const BOARD: &str = "microkit-sdk-2.3.1/board/rpi5b_2gb/debug";

// Only compile-time manifests supply filenames, including tar selectors.
fn pins(text: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    text.lines()
        .map(|line| line.split_once("  ").expect("tracked checksum"))
}

fn board_files(inventory: &Value) -> Result<Value> {
    ensure!(inventory["passed"] == true && inventory["embedded_match"] == true);
    let mut board = BTreeMap::new();
    for (pin, path) in pins(REBUILD) {
        if let Some(name) = path.strip_prefix("fw/") {
            let row = &inventory["files"][format!("pi5b/{name}")];
            ensure!(row["sha256"] == pin, "wrong Pi inventory {name}");
            board.insert(name, row);
        }
    }
    ensure!(
        board.len() == 7
            && inventory["files"]
                .as_object()
                .context("inventory")?
                .keys()
                .filter(|name| name.starts_with("pi5b/"))
                .count()
                == 7
    );
    Ok(json!(board))
}

fn extract(archive: &Path, dest: &Path, names: impl IntoIterator<Item = String>) -> Result<()> {
    let members: Vec<_> = names.into_iter().collect();
    ensure!(!members.is_empty());
    ok(Command::new("tar")
        .env_remove("TAR_OPTIONS")
        .args([
            "--no-recursion",
            "--no-same-owner",
            "--no-same-permissions",
            "-xf",
        ])
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .arg("--")
        .args(members)
        .output()?)?;
    Ok(())
}

fn stage_sdk_sources(dir: &Path) -> Result<()> {
    let src = PathBuf::from(env::var("PI_SDK_SOURCES")?);
    ensure!(src.symlink_metadata()?.is_dir());
    for (pin, name) in pins(SOURCES) {
        let path = dir.join(name);
        copy_input(&src.join(name), &path, 16 << 20)?;
        check(&path, pin)?;
    }
    Ok(())
}

fn prepare(dir: &Path) -> Result<(Value, Value)> {
    let kit = dir.join("pi-sources.tar");
    copy_input(Path::new(&env::var("PI_SOURCE_KIT")?), &kit, 128 << 20)?;
    check(&kit, pins(KIT).next().context("kit")?.0)?;
    stage_sdk_sources(dir)?;
    let inventory: Value = serde_json::from_str(INVENTORY)?;
    let files = board_files(&inventory)?;
    extract(
        &kit,
        dir,
        pins(INPUTS)
            .map(|(_, n)| format!("./inputs/{n}"))
            .chain(["./LICENSE".into(), "./boards/rpi5/config.txt".into()]),
    )?;
    let inputs = dir.join("inputs");
    for (pin, name) in pins(INPUTS) {
        check(&inputs.join(name), pin)?;
        if let Some(file) = name.strip_prefix("fw/") {
            ensure!(files[file]["sha256"] == pin);
        }
    }
    check(
        &dir.join("boards/rpi5/config.txt"),
        files["config.txt"]["sha256"].as_str().context("config")?,
    )?;
    let sdk = inputs.join("sdk.tar.gz");
    extract(
        &sdk,
        dir,
        pins(OBJECTS).map(|(_, n)| format!("{BOARD}/{n}")),
    )?;
    for (pin, name) in pins(OBJECTS) {
        check(&dir.join(BOARD).join(name), pin)?;
    }
    Ok((inventory, files))
}

#[path = "pi_sdk.rs"]
mod sdk;

fn export(out: &Path) -> Result<()> {
    let scratch = tempfile::tempdir_in(out)?;
    let dir = scratch.path();
    let (inventory, files) = prepare(dir)?;
    let inputs = dir.join("inputs");
    let sdk = inputs.join("sdk.tar.gz");
    let stage = dir.join("review");
    fs::create_dir(&stage)?;
    for (archive, prefix) in [
        (sdk, "microkit-sdk-2.3.1/"),
        (inputs.join("boot.tar.gz"), "u-boot-2024.07/"),
        (dir.join("microkit.tar"), "microkit/"),
        (dir.join("sel4.tar"), "sel4/"),
    ] {
        extract(
            &archive,
            &stage,
            pins(NOTICES)
                .filter(|(_, n)| n.starts_with(prefix))
                .map(|(_, n)| n.into()),
        )?;
    }
    for name in ["LICENSE", "default.xml", "inputs/fw/LICENCE.broadcom"] {
        fs::rename(
            dir.join(name),
            stage.join(Path::new(name).file_name().unwrap()),
        )?;
    }
    for (pin, name) in pins(NOTICES) {
        check(&stage.join(name), pin)?;
    }
    fs::write(stage.join("SHA256SUMS"), NOTICES)?;
    fs::rename(stage, out.join("notices"))?;
    scratch.close()?;
    let hashes = |manifest| {
        pins(manifest)
            .map(|(pin, name)| (name, pin))
            .collect::<BTreeMap<_, _>>()
    };
    let result = json!({
        "passed": true, "physical": false, "distribution_review_complete": false,
        "sdk_source_rebuild_verified": false, "board": "rpi5b_2gb/debug", "files": files,
        "keyboard_manifest": inventory["manifest"], "notice_files": pins(NOTICES).count(),
        "sdk_inputs": hashes(OBJECTS), "kit": hashes(KIT), "source_candidates": hashes(SOURCES),
        "build_inputs": hashes(INPUTS)
    });
    fs::write(out.join("result.json"), serde_json::to_vec_pretty(&result)?)?;
    Ok(())
}

#[test]
#[ignore = "requires pinned private Pi source kit and SDK source archives"]
fn standard() -> Result<()> {
    report("MGMT_RESULT", export)
}

#[test]
fn inventory_requires_exact_pi_set() -> Result<()> {
    let mut v: Value = serde_json::from_str(INVENTORY)?;
    board_files(&v)?;
    v["files"]["pi5b/extra"] = json!({});
    ensure!(board_files(&v).is_err());
    v["files"].as_object_mut().unwrap().remove("pi5b/extra");
    v["files"]["pi5b/agentos.img"]["sha256"] = json!("wrong");
    ensure!(board_files(&v).is_err());
    Ok(())
}

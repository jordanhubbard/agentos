// SPDX-License-Identifier: BSD-2-Clause
//! Keep the historical SDK and all candidate build outputs off deployment paths.
use super::*;
use sha2::{Digest, Sha256};

fn hash(path: &Path) -> Result<String> {
    let mut h = Sha256::new();
    let size = std::io::copy(&mut File::open(path)?, &mut h)?;
    ensure!(size > 0, "empty output {path:?}");
    Ok(format!("{:x}", h.finalize()))
}

fn compare(reference: &Path, candidate: &Path, tmp: &Path) -> Result<Value> {
    let mut rows = BTreeMap::new();
    let mut exact = true;
    for (pin, name) in pins(OBJECTS) {
        let original = reference.join(name);
        let built = candidate.join(name);
        check(&original, pin)?;
        let digest = hash(&built)?;
        exact &= digest == pin;
        let mut row = json!({"reference":pin,"rebuilt":digest,"identical":digest==pin});
        if name.ends_with(".elf") {
            // A flat dump omits entry points, zero fill and permissions.
            // Only whole-file identity can satisfy the gate.
            for (key, args) in [
                ("flat", vec!["-O", "binary"]),
                ("text", vec!["-O", "binary", "-j", ".text"]),
            ] {
                let dump = |src: &Path| -> Result<String> {
                    let dest = tmp.join("section.bin");
                    ok(Command::new("llvm-objcopy")
                        .args(&args)
                        .arg(src)
                        .arg(&dest)
                        .output()?)?;
                    let sum = hash(&dest)?;
                    fs::remove_file(dest)?;
                    Ok(sum)
                };
                let a = dump(&original)?;
                let b = dump(&built)?;
                row[key] = json!({"reference":a,"rebuilt":b,"identical":a==b});
            }
        }
        rows.insert(name, row);
    }
    ensure!(rows.len() == 6);
    Ok(json!({"board":"rpi5b_2gb/debug","exact":exact,"files":rows,"physical":false}))
}

// Repack identical linked PDs with the rebuilt tool. Do not mutate the
// measured board directory, including for the no-substitution control.
fn controls(dir: &Path, sdk: &Path, payload: &Path, digest: &str) -> Result<Value> {
    let mut sums = BTreeMap::new();
    for (name, replacements) in [
        ("none", &[][..]),
        ("kernel", &["sel4.elf"][..]),
        ("initialiser", &["initialiser.elf"][..]),
        ("both", &["sel4.elf", "initialiser.elf"][..]),
    ] {
        let target = dir.join(format!("control-{name}"));
        fs::create_dir(&target)?;
        ok(Command::new("cp")
            .arg("-R")
            .arg(sdk)
            .arg(target.join("sdk"))
            .output()?)?;
        let control = target.join("sdk");
        for file in replacements {
            fs::copy(
                dir.join(BOARD).join("elf").join(file),
                control.join("board/rpi5b_2gb/debug/elf").join(file),
            )?;
        }
        let image = target.join("agentos.img");
        ok(Command::new(control.join("bin/microkit"))
            .current_dir(&target)
            .env("MICROKIT_SDK", &control)
            .arg(dir.join("boards/rpi5/admission.system"))
            .arg("--search-path")
            .arg(payload)
            .args(["--board", "rpi5b_2gb", "--config", "debug", "-o"])
            .arg(&image)
            .args(["-r", "report.txt"])
            .output()?)?;
        sums.insert(name, hash(&image)?);
    }
    ensure!(sums["none"] == digest, "unmodified repack mismatch");
    Ok(json!(sums))
}

fn mapped_build(build: &mut Command, dir: &Path, layout: &str) -> Result<()> {
    const ROOT: &str = "/Users/ertos/microkit-actions-runner/_work/microkit/microkit";
    let wrapper = dir.join("pi-rustc");
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/management/pi_rustc.rs");
    ok(Command::new("rustc")
        .arg("--edition=2021")
        .arg(source)
        .arg("-o")
        .arg(&wrapper)
        .output()?)?;
    let path = dir.to_str().context("non-UTF8 build path")?;
    ensure!(!path.contains(['=', ' ']), "unsupported compiler path");
    build.env("CFLAGS", format!(
        "-ffile-prefix-map={path}/sel4={ROOT}/seL4 -ffile-prefix-map={path}/microkit={ROOT}/microkit"
    ))
    .env("PI_REFERENCE_ROOT", ROOT)
    .env("PI_LAYOUT", layout)
    .env("RUSTC_WRAPPER", wrapper)
    .env_remove("CARGO_TARGET_AARCH64_UNKNOWN_NONE_RUSTFLAGS");
    Ok(())
}

fn build_sdk(out: &Path, dir: &Path, layout: &str, boards: &str) -> Result<PathBuf> {
    for project in ["microkit", "sel4"] {
        ok(Command::new("tar")
            .env_remove("TAR_OPTIONS")
            .current_dir(dir)
            .args(["--no-same-owner", "--no-same-permissions", "-xf"])
            .arg(format!("{project}.tar"))
            .output()?)?;
    }
    let log = File::create_new(out.join("build.log"))?;
    let mut build = Command::new("python3");
    if layout != "standard" {
        mapped_build(&mut build, dir, layout)?;
    }
    let status = build
        .current_dir(dir.join("microkit"))
        .env("CARGO_HOME", env::var("PI_CARGO_HOME")?)
        .env("RUSTUP_HOME", env::var("PI_RUSTUP_HOME")?)
        .env("RUSTUP_TOOLCHAIN", "1.94.0")
        .env("CARGO_NET_OFFLINE", "true")
        .env("CMAKE_POLICY_VERSION_MINIMUM", "3.5")
        .env("CMAKE_BUILD_PARALLEL_LEVEL", "6")
        .env("CARGO_BUILD_JOBS", "6")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env_remove("MAKEFLAGS")
        .env_remove("MFLAGS")
        .arg("build_sdk.py")
        .arg("--sel4")
        .arg(dir.join("sel4"))
        .args([
            "--boards",
            boards,
            "--configs",
            "debug",
            "--tool-target-triple",
            "x86_64-unknown-linux-gnu",
            "--skip-docs",
            "--skip-tar",
        ])
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    ensure!(status.success(), "SDK build failed, see build.log");
    let sdk = dir.join("microkit/release/microkit-sdk-2.3.1");
    Ok(sdk)
}

fn build_payload(out: &Path, dir: &Path, sdk: &Path, target: &str) -> Result<PathBuf> {
    let (folder, logfile) = match target {
        "rpi5b_2gb" => ("admission", "payload.log"),
        "qemu_virt_aarch64" => ("virt", "virt.log"),
        _ => anyhow::bail!("unsupported SDK board"),
    };
    let payload = dir.join(folder);
    let log = File::create_new(out.join(logfile))?;
    let status = Command::new("make")
        .current_dir(dir)
        .env_remove("MAKEFLAGS")
        .env_remove("MFLAGS")
        .env_remove("MAKEOVERRIDES")
        .args(["-f", "boards/rpi5/admission.mk", "all"])
        .arg(format!("TARGET={target}"))
        .arg(format!("SDK={}", sdk.display()))
        .arg(format!("OUT={}", payload.display()))
        .stdout(log.try_clone()?)
        .stderr(log)
        .status()?;
    ensure!(status.success(), "admission build failed, see payload.log");
    Ok(payload)
}

#[path = "pi_disk.rs"]
mod disk;

fn rebuild(out: &Path, layout: &str) -> Result<()> {
    let out = out.canonicalize()?;
    let dir = out.join("work");
    fs::create_dir(&dir)?;
    let (_, files) = prepare(&dir)?;
    extract(
        &dir.join("pi-sources.tar"),
        &dir,
        [
            "./boards/rpi5/admission.mk",
            "./boards/rpi5/admission.c",
            "./boards/rpi5/admission.system",
            "./kernel/agentos-root-task/include/contracts/arm_admission.h",
        ]
        .map(String::from),
    )?;
    let sdk = build_sdk(&out, &dir, layout, "rpi5b_2gb")?;
    let candidate = dir.join("microkit/release").join(BOARD);
    let mut result = compare(&dir.join(BOARD), &candidate, &dir)?;
    if layout != "standard" {
        result["layout"] = json!(layout);
    }
    let payload = build_payload(&out, &dir, &sdk, "rpi5b_2gb")?;
    let image = payload.join("agentos.img");
    let digest = hash(&image)?;
    let same = files["agentos.img"]["sha256"] == digest;
    result["payload"] = json!({"reference":files["agentos.img"]["sha256"],
        "rebuilt":digest,"bytes":image.metadata()?.len(),"identical":same});
    result["reference_substitutions"] = controls(&dir, &sdk, &payload, &digest)?;
    result["host_tool_sha256"] = json!(hash(&sdk.join("bin/microkit"))?);
    result["exact"] = json!(result["exact"] == true && same);
    fs::write(
        out.join("comparison.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec(&json!({
            "passed":result["exact"],"build_completed":true,"physical":false
        }))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "requires historical Pi sources and a prepopulated build environment"]
fn standard() -> Result<()> {
    report("MGMT_RESULT", |out| rebuild(out, "standard"))
}

#[test]
#[ignore = "requires the historical Pi SDK environment"]
fn paths() -> Result<()> {
    report("MGMT_RESULT", |out| rebuild(out, "paths"))
}

#[test]
#[ignore = "requires the historical Pi SDK environment"]
fn board_layout() -> Result<()> {
    report("MGMT_RESULT", |out| rebuild(out, "board"))
}

#[test]
#[ignore = "requires the verified Pi kit and llvm-objcopy"]
fn detect_changes() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    prepare(dir)?;
    let reference = dir.join(BOARD);
    let copy = dir.join("control");
    for (_, name) in pins(OBJECTS) {
        let dest = copy.join(name);
        fs::create_dir_all(dest.parent().unwrap())?;
        copy_input(&reference.join(name), &dest, 32 << 20)?;
    }
    ensure!(compare(&reference, &copy, dir)?["exact"] == true);
    // An appended byte leaves .text intact but must fail exact identity.
    let loader = copy.join("elf/loader.elf");
    File::options()
        .append(true)
        .open(&loader)?
        .write_all(&[1])?;
    let changed = compare(&reference, &copy, dir)?;
    ensure!(
        changed["exact"] == false
            && changed["files"]["elf/loader.elf"]["text"]["identical"] == true
    );
    fs::remove_file(loader)?;
    ensure!(compare(&reference, &copy, dir).is_err());
    Ok(())
}

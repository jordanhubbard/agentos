// SPDX-License-Identifier: BSD-2-Clause
//! Standalone Cargo wrapper compiled only for the offline Pi SDK comparison.
use std::{env, os::unix::process::CommandExt, process::Command};

// Keep the actual bundled LLD version and revision. The length of .comment
// affects e_shoff, which is carried into the image even without .comment.
fn linker_id(rustc: &Command) -> String {
    let output = Command::new(rustc.get_program())
        .args(["--print", "sysroot"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let root = String::from_utf8(output.stdout).unwrap();
    let linker =
        std::path::Path::new(root.trim()).join("lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld");
    let version = Command::new(linker)
        .env_remove("LLD_VERSION")
        .args(["-flavor", "gnu", "--version"])
        .output()
        .unwrap();
    assert!(version.status.success());
    let text = String::from_utf8(version.stdout).unwrap();
    let id = text
        .trim()
        .strip_suffix(" (compatible with GNU linkers)")
        .unwrap();
    assert!(id.starts_with("LLD 21.1.8 (/checkout/src/llvm-project/llvm "));
    format!(
        "Linker: {}",
        id.replace("/checkout/src/llvm-project/llvm", "rust-lang")
    )
}

fn main() {
    let mut args = env::args_os().skip(1);
    let mut rustc = Command::new(args.next().expect("Cargo must supply rustc"));
    rustc.args(args);
    if env::args_os().any(|arg| arg == "aarch64-unknown-none") {
        let cargo = env::var("CARGO_HOME").unwrap();
        rustc.arg(format!("--remap-path-prefix={cargo}=/Users/ertos/.cargo"));
        match env::var("CARGO_PKG_NAME").as_deref() {
            Ok("sel4-sys") => {
                // OUT_DIR includes Cargo's host-dependent build fingerprint.
                let dir = env::var("OUT_DIR").unwrap();
                let root = env::var("PI_REFERENCE_ROOT").unwrap();
                rustc.arg(format!("--remap-path-prefix={dir}={root}/microkit/build/initialiser/aarch64-unknown-none/release/build/sel4-sys-c56dba4cafcf20df/out"));
            }
            Ok("initialiser") if env::var("PI_LAYOUT").as_deref() == Ok("board") => {
                rustc.env("LLD_VERSION", linker_id(&rustc));
            }
            Ok("rkyv") if env::var("PI_LAYOUT").as_deref() == Ok("board") => {
                // Additional symbol disambiguator for the historical panic-data layout.
                rustc.arg("-Cmetadata=rpi5b_2gb");
            }
            _ => {}
        }
    }
    panic!("exec rustc failed: {}", rustc.exec());
}

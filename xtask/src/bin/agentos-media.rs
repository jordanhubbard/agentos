// SPDX-License-Identifier: BSD-2-Clause
//! Standalone operator tool. Never opens a device for writing.
use anyhow::{bail, Result};
use std::path::Path;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let [flag, n, op, source, packed, raw, output] = args.as_slice() {
        if flag == "--setup-bytes" && op == "unpack-ssh" {
            let size = n.parse()?;
            xtask::media_transfer::ssh::receive(
                Path::new(source),
                packed,
                raw,
                size,
                Path::new(output),
            )?;
            println!(
                "{}",
                serde_json::json!({"setup_bytes":size,"setup":raw,"packed":packed,"published":"ssh-setup","physical":false})
            );
            return Ok(());
        }
    }
    let (size, args) = match &args[..] {
        [flag, n, rest @ ..] if flag == "--setup-bytes" => (n.parse::<u64>()?, rest),
        rest => (128 << 20, rest),
    };
    let (root,pin,pc,pi,selected)=match args {
        [op,root,pin,pc,pi] if op=="verify" =>(root,pin,pc,pi,None),
        [op,root,pin,pc,pi,target,out] if op=="unpack" =>(root,pin,pc,pi,Some((target.as_str(), Path::new(out)))),
        _=>bail!("usage: agentos-media [--setup-bytes N] verify DIR SHA256 PC_BYTES PI_BYTES\n       agentos-media [--setup-bytes N] unpack DIR SHA256 PC_BYTES PI_BYTES setup|pc99|pi5b ABSENT_FILE\n       agentos-media --setup-bytes N unpack-ssh FILE PACKED_SHA256 RAW_SHA256 ABSENT_FILE"),
    };
    let [setup, pc99, pi5b] = xtask::media_transfer::receive_sized(
        Path::new(root),
        pin,
        (pc.parse()?, pi.parse()?),
        size,
        selected,
    )?;
    println!(
        "{}",
        serde_json::json!({"diagnostic_only":true,"setup_bytes":size,"setup":setup,"pc99":pc99,"pi5b":pi5b,"published":selected.map(|(target,_)|target)})
    );
    Ok(())
}

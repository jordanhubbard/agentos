// SPDX-License-Identifier: BSD-2-Clause
//! Standalone operator tool. Never opens a device for writing.
use anyhow::{bail, Result};
use std::path::Path;
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (root,pin,pc,pi,selected)=match &args[..] {
        [op,root,pin,pc,pi] if op=="verify" =>(root,pin,pc,pi,None),
        [op,root,pin,pc,pi,target,out] if op=="unpack" =>(root,pin,pc,pi,Some((target.as_str(), Path::new(out)))),
        _=>bail!("usage: agentos-media verify DIR SHA256 PC_BYTES PI_BYTES\n       agentos-media unpack DIR SHA256 PC_BYTES PI_BYTES setup|pc99|pi5b ABSENT_FILE"),
    };
    let [setup, pc99, pi5b] =
        xtask::media_transfer::receive(Path::new(root), pin, (pc.parse()?, pi.parse()?), selected)?;
    println!(
        "{}",
        serde_json::json!({"diagnostic_only":true,"setup":setup,"pc99":pc99,"pi5b":pi5b,"published":selected.map(|(target,_)|target)})
    );
    Ok(())
}

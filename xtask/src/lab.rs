// SPDX-License-Identifier: BSD-2-Clause
//! Distribution entry point. Never dispatch through the development CLI.
#[cfg(target_os = "linux")]
fn main() -> anyhow::Result<()> {
    xtask::cmd_test::qualification::lab::dispatch()
}

#[cfg(not(target_os = "linux"))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("the disk lab requires Linux")
}

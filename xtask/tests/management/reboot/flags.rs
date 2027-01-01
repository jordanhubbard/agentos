// SPDX-License-Identifier: BSD-2-Clause
//! Private, post-verdict samples of the pinned virt second PL011.
//! Never read its data register or record general-purpose registers.
use super::*;
use anyhow::Context;
use serde_json::Value;

fn flag_word(line: &str) -> Result<u32> {
    let (address, word) = line.trim().split_once(':').context("missing flag word")?;
    ensure!(u64::from_str_radix(address, 16)? == 0x09040018);
    let flags = u32::from_str_radix(word.trim().strip_prefix("0x").context("flag format")?, 16)?;
    ensure!(flags <= 0x1ff);
    Ok(flags)
}

pub(super) fn record(cmd: &Command, out: &Path) -> Result<()> {
    for name in [
        "control.tx",
        "late-read.json",
        "queue-after.json",
        "port-after.stats",
    ] {
        ensure!(out.join(name).is_file(), "missing {name}");
    }
    let info = monitor_state(
        cmd.get_current_dir()
            .context("no private target directory")?,
        true,
    )?;
    fs::write(out.join("flags.json"), serde_json::to_vec_pretty(&info)?)?;
    Ok(())
}

pub(crate) fn samples(
    status: &Value,
    mut info: impl FnMut(&str) -> Result<String>,
) -> Result<Value> {
    ensure!(status["status"] == "running" && status["running"] == true);
    let mut samples = Vec::new();
    let start = Instant::now();
    for i in 0..12 {
        if i > 0 {
            sleep(Duration::from_millis(23));
        }
        let before = start.elapsed().as_micros();
        let flags = flag_word(&info("xp /1wx 0x09040018")?)?;
        let regs = info("info registers")?;
        let field = |key: &str| -> Result<u64> {
            let raw = regs
                .split_whitespace()
                .find_map(|v| v.strip_prefix(key))
                .context("missing CPU field")?;
            Ok(u64::from_str_radix(raw, 16)?)
        };
        samples.push(
            json!({"start_us":before,"end_us":start.elapsed().as_micros(),
            "flags":flags,"rx_empty":flags&16!=0,"pc":format!("{:#x}",field("PC=")?),
            "pstate":format!("{:#x}",field("PSTATE=")?)}),
        );
    }
    Ok(Value::Array(samples))
}

#[cfg(test)]
pub(super) fn verify(samples: &Value, empty: bool) -> Result<usize> {
    let rows = samples.as_array().context("no observations")?;
    ensure!(rows.len() == 12);
    let mut end = 0;
    let mut idle = 0;
    for row in rows {
        let start = row["start_us"].as_u64().context("no start")?;
        ensure!(start >= end);
        end = row["end_us"].as_u64().context("no end")?;
        ensure!(end >= start);
        let flags = row["flags"].as_u64().context("no flags")?;
        ensure!(flags <= 0x1ff && (flags & 16 != 0) == empty && row["rx_empty"] == empty);
        let hex = |name: &str| -> Result<u64> {
            let value = row[name]
                .as_str()
                .and_then(|s| s.strip_prefix("0x"))
                .context("not hex")?;
            Ok(u64::from_str_radix(value, 16)?)
        };
        let pc = hex("pc")?;
        let pstate = hex("pstate")?;
        if pc == 0x8060011410 {
            ensure!(pstate & 0xf == 9);
            idle += 1;
        }
    }
    Ok(idle)
}

#[test]
fn registers() -> Result<()> {
    ensure!(flag_word("0000000009040018: 0x00000090\r\n")? == 144);
    for bad in [
        "09040000: 0x90",
        "09040018: 0x200",
        "09040018: 0x90 0x90",
        "09040018: ??",
        "",
    ] {
        ensure!(flag_word(bad).is_err());
    }
    Ok(())
}

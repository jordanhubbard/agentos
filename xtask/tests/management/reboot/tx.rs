// SPDX-License-Identifier: BSD-2-Clause
//! Compare the private target chardev log with both independent SSH readers.
use super::*;

fn append(buf: &mut Vec<u8>, r: &serde_json::Value, seq: u8) -> Result<()> {
    ensure!(r["seq"] == seq);
    let start = buf.len();
    buf.push(1);
    for key in ["seq", "result", "active", "epoch", "retired"] {
        buf.push(serde_json::from_value(r[key].clone())?);
    }
    let counts: [u64; 4] = serde_json::from_value(r["counters"].clone())?;
    for n in counts {
        buf.extend(n.to_le_bytes());
    }
    buf.push(buf[start..].iter().fold(0, |a, b| a ^ b));
    Ok(())
}

fn prefix(dir: &Path) -> Result<Vec<u8>> {
    let stale: serde_json::Value = serde_json::from_slice(&fs::read(dir.join("stale.json"))?)?;
    ensure!(
        stale
            == json!({"seq":14,"result":129,"active":0,"epoch":0,"retired":0,"counters":[0,0,0,0]})
    );
    let mut frames = Vec::new();
    append(&mut frames, &stale, 14)?;
    let mut requests = [
        "1 status",
        "2 start 1 2",
        "3 start 1 1",
        "4 status",
        "5 status",
        "6 stop 1 1",
        "6 start 2 2",
        "7 status",
        "8 start 1 2",
        "9 start 2 2",
        "10 status",
        "11 stop 2 2",
        "12 start 2 3",
        "13 status",
    ]
    .into_iter();
    for row in fs::read_to_string(dir.join("node.jsonl"))?.lines() {
        let record: serde_json::Value = serde_json::from_str(row)?;
        if record["local_refusal"] == true {
            ensure!(record.get("reply").is_none());
            continue;
        }
        let req = requests
            .next()
            .ok_or_else(|| anyhow::anyhow!("extra exchange"))?;
        ensure!(record["request"] == req);
        let seq = req.split_ascii_whitespace().next().unwrap().parse::<u8>()?;
        append(&mut frames, &record["reply"], seq)?;
    }
    ensure!(requests.next().is_none());
    Ok(frames)
}

pub(super) fn compare(dir: &Path, sent: &[u8]) -> Result<usize> {
    let prior = prefix(dir)?;
    let late = sent
        .strip_prefix(prior.as_slice())
        .ok_or_else(|| anyhow::anyhow!("chardev history differs from SSH"))?;
    let expected = expected_late(dir)?;
    ensure!(expected.starts_with(late));
    Ok(late.len())
}

#[test]
fn captures() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/late-tx");
    for name in ["tx1", "fast", "efficient"] {
        check_capture(&base.join(name))?;
    }
    Ok(())
}

fn check_capture(dir: &Path) -> Result<()> {
    let sent = fs::read(dir.join("control.tx"))?;
    ensure!(compare(dir, &sent)? == 39);
    replay_late(dir)?;
    verify_read(dir, 0, &expected_late(dir)?)?;
    for n in 0..39 {
        ensure!(compare(dir, &sent[..585 + n])? == n);
    }
    for pos in [0, 39, 584, 585, 623] {
        let mut bad = sent.clone();
        bad[pos] ^= 1;
        ensure!(compare(dir, &bad).is_err());
    }
    let mut extra = sent.clone();
    extra.extend(&sent[585..]);
    ensure!(compare(dir, &extra).is_err());
    Ok(())
}

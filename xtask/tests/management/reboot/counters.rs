// SPDX-License-Identifier: BSD-2-Clause
//! Opt-in, disposable Linux manager only. Never read or clear the guard.
use super::*;
use anyhow::Context;

const PHASES: [&str; 3] = ["before", "alarm", "after"];

pub(super) fn snapshot(client: &Client, out: &Path, phase: usize) -> Result<()> {
    if env::var_os("AOS_PORT_AUDIT").is_none() {
        return Ok(());
    }
    let result = client.noninteractive(
        &client.key,
        r#"
set -e
dev=$(readlink /dev/aos-control)
test "$(cat /sys/class/virtio-ports/${dev##*/}/name)" = control
cat /proc/sys/kernel/random/boot_id
stat -c '%i %s' /run/node.lock
mount -t debugfs -o ro,nosuid,nodev,noexec none /sys/kernel/debug
trap 'umount /sys/kernel/debug' EXIT
cat "/sys/kernel/debug/virtio-ports/${dev##*/}"
umount /sys/kernel/debug
trap - EXIT
"#,
        &[],
    )?;
    fs::write(
        out.join(format!("port-{}.stats", PHASES[phase])),
        &result.stdout,
    )?;
    ok(result)?;
    Ok(())
}

fn verify(rows: &[String; 3], boot: &str, final_replies: u32) -> Result<()> {
    let mut guard = None;
    for (index, row) in rows.iter().enumerate() {
        let mut lines = row.lines();
        ensure!(lines.next() == Some(boot), "manager changed");
        let (inode, size) = lines
            .next()
            .context("missing guard")?
            .split_once(' ')
            .context("guard size")?;
        let ino = inode.parse::<u64>()?;
        ensure!(
            ino > 0
                && *guard.get_or_insert(ino) == ino
                && size == if index == 0 { "0" } else { "1" },
            "guard changed"
        );
        // The first launch has 14 exchanges. The second adds a stale
        // probe and the same 14 before STATUS 14 is interrupted.
        let (sent, received) = [(29, 29), (30, 29), (30, final_replies)][index];
        for expected in [
            "name: control".to_owned(),
            "guest_connected: ".to_owned(),
            "host_connected: 1".to_owned(),
            "outvq_full: 0".to_owned(),
            format!("bytes_sent: {}", sent * 8),
            format!("bytes_received: {}", received * 39),
            "bytes_discarded: 0".to_owned(),
            "is_console: no".to_owned(),
            "console_vtermno: 0".to_owned(),
        ] {
            let field = lines.next().context("missing port attribute")?;
            if expected == "guest_connected: " {
                ensure!(matches!(field, "guest_connected: 0" | "guest_connected: 1"));
            } else {
                ensure!(
                    field == expected,
                    "{}: expected {expected}, got {field}",
                    PHASES[index]
                );
            }
        }
        ensure!(lines.next().is_none());
    }
    Ok(())
}

pub(super) fn verify_dir(out: &Path) -> Result<()> {
    check_dir(out, 30)
}

pub(super) fn verify_pending(out: &Path) -> Result<()> {
    check_dir(out, 29)
}

fn check_dir(out: &Path, replies: u32) -> Result<()> {
    let events = fs::read_to_string(out.join("events.jsonl"))?;
    let event: serde_json::Value =
        serde_json::from_str(events.lines().next().context("missing manager")?)?;
    let boot = event["boot_id"].as_str().context("missing boot")?;
    let read = |i| fs::read_to_string(out.join(format!("port-{}.stats", PHASES[i])));
    verify(&[read(0)?, read(1)?, read(2)?], boot, replies)
}

#[test]
fn replay() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/arm-port-counters");
    let mut boots = std::collections::BTreeSet::new();
    for name in [
        "bracket",
        "post1",
        "post2",
        "post3",
        "post4",
        "tx1",
        "tx2",
        "tx3",
        "tx4",
        "usb",
        "usb-restart",
    ] {
        let out = base.join(name);
        let rows = PHASES
            .map(|phase| fs::read_to_string(out.join(format!("port-{phase}.stats"))).unwrap());
        let boot = rows[0].lines().next().context("boot")?;
        let events = fs::read_to_string(out.join("events.jsonl"))?;
        let start: serde_json::Value =
            serde_json::from_str(events.lines().next().context("no manager")?)?;
        ensure!(start["boot_id"] == boot);
        ensure!(boots.insert(boot.to_owned()));
        if name == "post2" {
            // Never give the failed run a success verdict. Bind the exact
            // missing increment, unchanged guard and independent empty read.
            ensure!(verify_dir(&out).is_err() && rows[1] == rows[2]);
            verify(&rows, boot, 29)?;
            let event: serde_json::Value =
                serde_json::from_slice(&fs::read(out.join("control-loss.json"))?)?;
            ensure!(
                event
                    == json!({"timeout":142,"retry":1,"stdout":"","stderr":"aos-node: previous exchange uncertain, fence target before recovery\n"})
            );
            verify_read(&out, 143, &[])?;
            ensure!(!out.join("late.bin").try_exists()?);
            let result: serde_json::Value =
                serde_json::from_slice(&fs::read(out.join("result.json"))?)?;
            ensure!(
                result
                    == json!({"passed":false,"error":"late STATUS incomplete: remote exit 143, 0/39 bytes"})
            );
        } else {
            verify_dir(&out)?;
            replay_late(&out)?;
            verify_read(&out, 0, &fs::read(out.join("late.bin"))?)?;
            if name.starts_with("tx") {
                ensure!(tx::compare(&out, &fs::read(out.join("control.tx"))?)? == 39);
            }
        }
        for (i, from, to) in [
            (0, "name: control", "name: diagnostic"),
            (1, "bytes_received: 1131", "bytes_received: 1170"),
            (2, "bytes_sent: 240", "bytes_sent: 248"),
            (2, "bytes_discarded: 0", "bytes_discarded: 39"),
        ] {
            let mut bad = rows.clone();
            bad[i] = bad[i].replace(from, to);
            ensure!(
                bad != rows && verify(&bad, boot, if name == "post2" { 29 } else { 30 }).is_err()
            );
        }
    }
    Ok(())
}

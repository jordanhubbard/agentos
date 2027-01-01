// SPDX-License-Identifier: BSD-2-Clause
//! Reset only the resource management VM. Keep its QEMU process, disk
//! lock and host forwards. Never reinject staging material or keys.
use super::*;

fn boot_id(data: &[u8]) -> Result<String> {
    let s = std::str::from_utf8(data)?
        .strip_suffix('\n')
        .context("boot ID framing")?;
    ensure!(
        s.len() == 36
            && s.bytes()
                .enumerate()
                .all(|(i, b)| if matches!(i, 8 | 13 | 18 | 23) {
                    b == b'-'
                } else {
                    b.is_ascii_hexdigit() && !b.is_ascii_uppercase()
                }),
        "unexpected management boot ID"
    );
    Ok(s.to_owned())
}

pub(super) fn cycle(
    run: &Run,
    links: &Links,
    node: &mut Machine,
    label: &str,
    after_reset: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let role = node.role.as_str();
    ensure!(
        matches!(role, "storage" | "network")
            && live_mode()
            && !links.dir.join("granted").try_exists()?
    );
    let pid = node.process.0.id();
    let prior = probe(
        node.ssh()
            .arg("test -f /run/custody.identity && cat /proc/sys/kernel/random/boot_id"),
    )?;
    ensure!(prior.status.success(), "missing pre-reset identity");
    let before = boot_id(&prior.stdout)?;
    node.monitor.call("set-action", json!({"reboot":"reset"}))?;
    node.monitor.call("system_reset", json!({}))?;
    run.event(
        json!({"phase":"resource-reset","role":role,"point":label,"pid":pid,"before":before}),
    )?;
    // Retire the other grant without waiting for a new SSH session.
    after_reset()?;
    let start = Instant::now();
    let after = loop {
        ensure!(
            node.process.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(40),
            "{} did not restart",
            role
        );
        sleep(Duration::from_millis(300));
        let reply = probe(node.ssh().arg("test ! -e /run/custody.identity && test ! -e /run/custody && cat /proc/sys/kernel/random/boot_id"))?;
        if reply.status.success() {
            let current = boot_id(&reply.stdout)?;
            ensure!(before != current, "boot identity unchanged");
            break current;
        }
    };
    node.monitor
        .call("set-action", json!({"reboot":"shutdown"}))?;
    ensure!(node.process.0.id() == pid && node.process.0.try_wait()?.is_none());
    let blocks = node.monitor.call("query-block", json!({}))?;
    let disks = blocks.as_array().context("missing disks")?;
    if role == "storage" {
        ensure!(
            disks.len() == 1
                && disks[0]["device"] == "volume"
                && disks[0]["inserted"]["ro"] == false
                && disks[0]["inserted"]["file"] == links.disk.to_string_lossy().as_ref(),
            "changed volume"
        );
    } else {
        ensure!(disks.is_empty(), "unexpected disk");
    }
    let network = node.monitor.call(
        "human-monitor-command",
        json!({"command-line":"info usernet"}),
    )?;
    let public = publication_port(
        network.as_str().context("missing listeners")?,
        node.admin,
        role == "network",
    )?;
    ensure!(
        public == (role == "network").then_some(links.service),
        "publication changed"
    );
    for n in 0..2 {
        let (server, subnet) = lane(role, n)?;
        ensure!(server);
        run.step(
            &format!("{role}-{label}-lane-{n}"),
            node.ssh().arg(format!(
                "ifconfig eth{} 10.73.{subnet}.1 netmask 255.255.255.0 up",
                n + 1
            )),
            15,
        )?;
    }
    if role == "network" {
        run.step(
            &format!("{role}-{label}-public"),
            node.ssh()
                .arg("ifconfig eth3 10.0.3.15 netmask 255.255.255.0 up"),
            15,
        )?;
    }
    run.event(json!({"phase":"resource-reboot","role":role,"point":label,"pid":pid,"before":before,"after":after,"custody_empty":true,"public":public,"disks":disks.len()}))
}

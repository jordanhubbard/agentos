//! Real seL4 management-path assertions through the privileged CC transport.
use super::*;
struct Client {
    cc: CcClient,
    revision: u32,
}
impl Client {
    fn call(
        &mut self,
        op: u32,
        key: u32,
        parent: u32,
        args: [u32; 3],
        data: &[u8],
        status: u32,
    ) -> anyhow::Result<Vec<u8>> {
        let mut request = [0u8; 64];
        for (i, value) in [1, op, self.revision, key, parent, args[0], args[1], args[2]]
            .into_iter()
            .enumerate()
        {
            wr32(&mut request, i * 4, value);
        }
        request[32..32 + data.len()].copy_from_slice(data);
        let wire = self.cc.call(0x261d, 1, 64, 0, &request)?;
        anyhow::ensure!(
            wire.mr[0] == 0 && wire.mr[1] == 64,
            "VNET relay failed: {:?}",
            wire.mr
        );
        let reply = wire.shmem[..64].to_vec();
        anyhow::ensure!(
            rd32(&reply, 0) == status && rd32(&reply, 4) == 1,
            "VNET op={op} key={key}: got status {}, expected {status}",
            rd32(&reply, 0)
        );
        self.revision = rd32(&reply, 8);
        Ok(reply)
    }
}
pub(super) fn verify(
    socket: &Path,
    log: &Path,
    qemu: &mut Child,
    guest: bool,
) -> anyhow::Result<()> {
    let mut c = Client {
        cc: CcClient::connect(socket)?,
        revision: 0,
    };
    c.call(3, 0, 0, [0; 3], &[], 2)?; // Default boot policy has no domains.
    let created = c.call(1, 0, 0, [0; 3], b"control-test", 0)?;
    let domain = rd32(&created, 12);
    anyhow::ensure!(domain != 0, "zero VNET identity");
    c.call(1, 0, 0, [0; 3], b"control-test", 3)?;
    c.call(4, domain, 0, [0; 3], b"renamed", 0)?;
    let got = c.call(2, domain, 0, [0; 3], &[], 0)?;
    anyhow::ensure!(&got[32..40] == b"renamed\0", "VNET name update missing");
    let revision = c.revision;
    c.revision -= 1;
    c.call(5, domain, 0, [0; 3], &[], 5)?;
    anyhow::ensure!(c.revision == revision, "stale edit changed revision");
    let mac = [2, 0, 0, 0, 0, 1, 2, 0, 0, 255, 0, 1];
    c.call(6, 0, domain, [0x0a140002, 0x0a140001, 3], &mac, 0)?;
    c.call(6, 0, domain, [0x0a140002, 0x0a140001, 3], &mac, 4)?;
    let route = c.call(13, 0, domain, [0x0a140002, 32, 0], &[], 0)?;
    let route_key = rd32(&route, 12);
    c.call(13, 0, domain, [0x0a140002, 32, 0], &[], 3)?;
    c.call(5, domain, 0, [0; 3], &[], 4)?;
    c.call(7, 0, 0, [0; 3], &[], 4)?;
    c.call(12, 0, 0, [0; 3], &[], 0)?;
    if guest {
        wait_for_all_markers(
            log,
            &["emulated virtio-net: carrier down, config IRQ injected"],
            Duration::from_secs(30),
            qemu,
        )?;
    }
    let down = c.call(8, 0, 0, [0; 3], &[], 0)?;
    anyhow::ensure!(
        rd32(&down, 16) == domain && rd32(&down, 28) & 1 == 0,
        "NIC down lost membership"
    );
    c.call(11, 0, 0, [0; 3], &[], 0)?;
    if guest {
        wait_for_all_markers(
            log,
            &["emulated virtio-net: carrier up, config IRQ injected"],
            Duration::from_secs(30),
            qemu,
        )?;
    }
    c.call(10, 0, 0, [0; 3], &[], 0)?;
    let up = c.call(8, 0, 0, [0; 3], &[], 0)?;
    anyhow::ensure!(
        rd32(&up, 28) & 3 == 1,
        "start policy changed current connection state"
    );
    c.call(16, route_key, domain, [0x0a280000, 24, 0], &[], 0)?;
    let table = c.call(15, 0, domain, [0; 3], &[], 0)?;
    anyhow::ensure!(
        rd32(&table, 12) == route_key && rd32(&table, 20) == 0x0a280000,
        "route update/list mismatch"
    );
    c.call(17, route_key, 0, [0; 3], &[], 0)?;
    c.call(14, route_key, 0, [0; 3], &[], 2)?;
    c.call(7, 0, 0, [0; 3], &[], 0)?;
    let detached = c.call(8, 0, 0, [0; 3], &[], 0)?;
    anyhow::ensure!(
        rd32(&detached, 16) == 0 && rd32(&detached, 28) & 7 == 4,
        "detached NIC escaped management"
    );
    c.call(5, domain, 0, [0; 3], &[], 0)?;
    c.call(2, domain, 0, [0; 3], &[], 2)?;
    let next = c.call(1, 0, 0, [0; 3], b"new-identity", 0)?;
    let next_key = rd32(&next, 12);
    anyhow::ensure!(next_key != domain, "VNET identity was reused");
    c.call(4, domain, 0, [0; 3], b"stale", 2)?;
    c.call(5, next_key, 0, [0; 3], &[], 0)?;
    let cli_revision = c.revision;
    drop(c); // The CC virtconsole transport accepts one connected frontend.
             // Exercise the shipped consumer against the same real service.
    let cli = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tools/agentctl/agentctl");
    let invoke = |args: &[&str]| -> anyhow::Result<serde_json::Value> {
        let mut child = std::process::Command::new(&cli)
            .arg("--socket")
            .arg(socket)
            .arg("vnet")
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let limit = Instant::now() + Duration::from_secs(20);
        while child.try_wait()?.is_none() {
            if Instant::now() >= limit {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("agentctl timed out");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let output = child.wait_with_output()?;
        anyhow::ensure!(
            output.status.success(),
            "agentctl failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        Ok(serde_json::from_slice(&output.stdout)?)
    };
    let created = invoke(&["create", &cli_revision.to_string(), "cli-check"])?;
    let cli_key = created["key"]
        .as_u64()
        .context("CLI omitted key")?
        .to_string();
    let listed = invoke(&["list"])?;
    anyhow::ensure!(
        listed["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["name"] == "cli-check")),
        "CLI list omitted created object"
    );
    let updated = invoke(&[
        "update",
        &created["revision"].to_string(),
        &cli_key,
        "cli-renamed",
    ])?;
    anyhow::ensure!(updated["name"] == "cli-renamed", "CLI update not reflected");
    let mut state = invoke(&[
        "nic",
        "attach",
        &updated["revision"].to_string(),
        "1",
        &cli_key,
        "10.30.0.2",
        "10.30.0.1",
        "02:00:00:00:00:02",
        "02:00:00:ff:00:02",
        "1",
        "1",
    ])?;
    state = invoke(&[
        "route",
        "create",
        &state["revision"].to_string(),
        &cli_key,
        "10.30.0.0/24",
        "1",
    ])?;
    let cli_route = state["key"]
        .as_u64()
        .context("CLI omitted route key")?
        .to_string();
    let routes = invoke(&["route", "list", &cli_key])?;
    anyhow::ensure!(
        routes["items"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item["prefix"] == "10.30.0.0")),
        "CLI route list omitted route"
    );
    state = invoke(&[
        "route",
        "update",
        &state["revision"].to_string(),
        &cli_route,
        &cli_key,
        "10.40.0.0/24",
        "1",
    ])?;
    anyhow::ensure!(state["prefix"] == "10.40.0.0", "CLI route update failed");
    state = invoke(&["nic", "down", &state["revision"].to_string(), "1"])?;
    anyhow::ensure!(
        state["up"] == false
            && state["vnet"]
                .as_u64()
                .is_some_and(|key| key.to_string() == cli_key),
        "CLI NIC down lost membership"
    );
    state = invoke(&["nic", "up", &state["revision"].to_string(), "1"])?;
    anyhow::ensure!(state["up"] == true, "CLI NIC up failed");
    state = invoke(&["nic", "start", &state["revision"].to_string(), "1", "0"])?;
    anyhow::ensure!(
        state["up"] == true && state["start_connected"] == false,
        "CLI start policy changed current state"
    );
    state = invoke(&[
        "route",
        "delete",
        &state["revision"].to_string(),
        &cli_route,
    ])?;
    state = invoke(&["nic", "detach", &state["revision"].to_string(), "1"])?;
    anyhow::ensure!(
        state["vnet"] == 0 && state["managed"] == true && state["up"] == false,
        "CLI detached NIC escaped management"
    );
    invoke(&["delete", &state["revision"].to_string(), &cli_key])?;
    println!(
        "PASS: VNET seL4 control CRUD, revisions, NIC states, dependencies and stale identities"
    );
    Ok(())
}

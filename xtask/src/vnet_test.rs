//! End-to-end VNET tests through the shipped durable C controller and seL4.
use super::*;
static TRANSCRIPT: std::sync::Mutex<Option<std::fs::File>> = std::sync::Mutex::new(None);
struct Controller {
    root: PathBuf,
    socket: PathBuf,
    state: PathBuf,
}
impl Controller {
    fn probe(
        &self,
        handle: u32,
        profile: &HostProfilePlan,
        text: &str,
        label: &str,
        qemu: &mut Child,
    ) -> anyhow::Result<()> {
        // CC has one transport connection. Release it before invoking the
        // separate controller process for the next topology edit.
        let mut cc = connect_cc_client(&self.socket, Duration::from_secs(30), qemu)?;
        command(&mut cc, &self.socket, handle, profile, text, label, qemu)
    }
    fn call(&self, args: &[&str], success: bool) -> anyhow::Result<serde_json::Value> {
        let cli = self.root.join("_build/tools/agentctl/agentctl");
        let mut child = std::process::Command::new(cli)
            .arg("--socket")
            .arg(&self.socket)
            .arg("vnet")
            .arg("--state")
            .arg(&self.state)
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let deadline = Instant::now() + Duration::from_secs(120);
        while child.try_wait()?.is_none() {
            if Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                anyhow::bail!("durable VNET controller timed out: {args:?}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let output = child.wait_with_output()?;
        if let Some(file) = TRANSCRIPT.lock().unwrap().as_mut() {
            writeln!(
                file,
                "controller={args:?}\n{}\n{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            )?;
            file.flush()?;
        }
        anyhow::ensure!(
            output.status.success() == success,
            "agentctl {args:?}: {}\n{}",
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        );
        if output.stdout.is_empty() {
            return Ok(serde_json::Value::Null);
        }
        Ok(serde_json::from_slice(&output.stdout)?)
    }
    fn generation(&self) -> anyhow::Result<String> {
        Ok(self.call(&["--offline", "status"], true)?["generation"].to_string())
    }
    fn apply(&self, path: &Path) -> anyhow::Result<serde_json::Value> {
        self.call(
            &["apply", &self.generation()?, path.to_str().unwrap()],
            true,
        )
    }
    fn watch(&self, log: &Path) -> anyhow::Result<ChildGuard> {
        Ok(ChildGuard::new(
            std::process::Command::new(self.root.join("_build/tools/agentctl/agentctl"))
                .arg("--socket")
                .arg(&self.socket)
                .arg("vnet")
                .arg("--state")
                .arg(&self.state)
                .arg("watch")
                .stdout(std::fs::File::create(log)?)
                .stderr(Stdio::null())
                .spawn()?,
        ))
    }
}
pub(super) fn verify(
    socket: &Path,
    log: &Path,
    qemu: &mut Child,
    guest: bool,
) -> anyhow::Result<()> {
    let root = repo_root()?;
    std::fs::create_dir_all(root.join("_build/evidence"))?;
    let dir = tempfile::Builder::new()
        .prefix("vnet-control-")
        .tempdir_in(root.join("_build/evidence"))?
        .keep();
    let c = Controller {
        root: root.clone(),
        socket: socket.into(),
        state: dir.join("desired.state"),
    };
    c.call(&["--offline", "init"], true)?;
    let applied = c.apply(&root.join("configs/vnet/routed-pair.vnet"))?;
    anyhow::ensure!(
        applied["observed_generation"] == applied["generation"],
        "desired state not realized"
    );
    let generation = c.generation()?;
    c.call(&["rename", &generation, "1", "renamed"], true)?;
    c.call(&["rename", &generation, "1", "stale"], false)?;
    c.call(&["delete", &c.generation()?, "3"], false)?; // RIF still has dependent ports.
    c.call(&["port", "down", &c.generation()?, "4"], true)?;
    if guest {
        wait_for_all_markers(
            log,
            &["emulated virtio-net: carrier down, config IRQ injected"],
            Duration::from_secs(30),
            qemu,
        )?;
    }
    c.call(&["port", "up", &c.generation()?, "4"], true)?;
    if guest {
        wait_for_all_markers(
            log,
            &["emulated virtio-net: carrier up, config IRQ injected"],
            Duration::from_secs(30),
            qemu,
        )?;
    }
    let first = c.call(&["status"], true)?;
    let again = c.call(&["reconcile"], true)?;
    anyhow::ensure!(
        first["runtime_revision"] == again["runtime_revision"],
        "reconciliation was not idempotent"
    );
    println!("PASS: VNET v2 durable CRUD, graph dependencies and revisions");
    Ok(())
}
fn graph(isolated: bool) -> String {
    let (vrf, prefix, router, guest, extra) = if isolated {
        (14, "10.20.0.0/24", "10.20.0.1", "10.20.0.2", "10.20.0.3")
    } else {
        (1, "10.30.0.0/24", "10.30.0.1", "10.30.0.2", "10.30.0.3")
    };
    let route = if isolated {
        "route 13 1 192.168.50.0/24 0 0.0.0.0 10 blackhole".to_string()
    } else {
        format!("route 13 1 192.168.50.0/24 8 {guest} 10 forward")
    };
    format!("vrf 1 pair\nsubnet 2 1 10.20.0.0/24\nrif 3 2 10.20.0.1 1500 02:00:00:ff:00:01\nport 4 3 0 02:00:00:00:00:01 1 1\nsource 5 4 10.20.0.2/32\nneighbor 6 3 10.20.0.2 4\nsubnet 7 {vrf} {prefix}\nrif 8 7 {router} 1500 02:00:00:ff:00:02\nport 9 8 1 02:00:00:00:00:02 1 1\nsource 10 9 {guest}/32\nsource 12 9 192.168.50.0/24\n{route}\nvrf 14 separate\nsource 15 9 {extra}/32\nneighbor 16 8 {extra} 9\nreservation 17 4 10.20.0.2 3600\nreservation 18 9 {guest} 3600\ndns 19 3 node 10.20.0.21\ndns 20 8 node {answer}\n", answer=if isolated { "10.20.0.22" } else { "10.30.0.22" })
}
fn command(
    cc: &mut CcClient,
    socket: &Path,
    handle: u32,
    profile: &HostProfilePlan,
    text: &str,
    label: &str,
    qemu: &mut Child,
) -> anyhow::Result<()> {
    static SEQUENCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let label = format!(
        "{label}_{}",
        SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let marker = format!("VNET_{label}_OK");
    // Split marker construction prevents echoed command text satisfying proof.
    let cmd = format!("{text} && printf 'VNET_%s_OK\\n' '{label}'");
    let output = run_guest_console_command_capture(
        socket,
        cc,
        handle,
        &profile.id,
        Some(profile),
        &cmd,
        &marker,
        Duration::from_secs(60),
        qemu,
    )?;
    if let Some(file) = TRANSCRIPT.lock().unwrap().as_mut() {
        use std::io::Write;
        writeln!(file, "guest={handle} command={cmd}\n{output}")?;
        file.flush()?;
    }
    println!("[xtask:test] {marker}");
    Ok(())
}
fn configure(
    cc: &mut CcClient,
    socket: &Path,
    handles: &[u32; 2],
    scenario: &HostScenarioPlan,
    qemu: &mut Child,
) -> anyhow::Result<()> {
    for (i, handle) in handles.iter().enumerate() {
        let (addr, gw) = if i == 0 {
            ("10.20.0.2", "10.20.0.1")
        } else {
            ("10.30.0.2", "10.30.0.1")
        };
        let cmd=format!("mkdir -p /proc /sys /tmp; mount -t proc proc /proc 2>/dev/null; mount -t sysfs sys /sys 2>/dev/null; ip link set lo up; ip addr flush dev eth0; ip addr add {addr}/24 dev eth0; ip link set eth0 up; ip route replace default via {gw}; echo 64 >/proc/sys/net/ipv4/ip_default_ttl; command -v ip && command -v ping && test -r /sys/class/net/eth0/carrier");
        command(
            cc,
            socket,
            *handle,
            &scenario.guests[i].profile,
            &cmd,
            &format!("SETUP_{i}"),
            qemu,
        )?;
    }
    command(cc,socket,handles[1],&scenario.guests[1].profile,"ip addr del 192.168.50.9/32 dev lo 2>/dev/null; ip addr del 192.168.51.9/32 dev lo 2>/dev/null; ip addr del 10.30.0.3/32 dev lo 2>/dev/null; ip addr del 10.20.0.3/32 dev lo 2>/dev/null; ip addr add 192.168.50.9/32 dev lo; ip addr add 192.168.51.9/32 dev lo; ip addr add 10.30.0.3/32 dev lo","ALIASES",qemu)
}
fn boot(
    socket: &Path,
    scenario: &HostScenarioPlan,
    timeout: Duration,
    qemu: &mut Child,
) -> anyhow::Result<[u32; 2]> {
    let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
    let mut handles = [0; 2];
    for (i, guest) in scenario.guests.iter().enumerate() {
        handles[i] = create_guest_via_cc_wait(
            &mut cc,
            guest.profile.control_type as u8,
            VIBEOS_ARCH_AARCH64,
            guest.ram_mb,
            &guest.profile.id,
            timeout,
            qemu,
        )?;
        wait_for_guest_console_login_on_cc(
            socket,
            &mut cc,
            handles[i],
            &guest.profile.id,
            Some(&guest.profile),
            timeout,
            qemu,
            None,
        )?;
    }
    anyhow::ensure!(handles[0] != handles[1], "guest handles alias");
    configure(&mut cc, socket, &handles, scenario, qemu)?;
    Ok(handles)
}
fn services(
    c: &Controller,
    handles: &[u32; 2],
    scenario: &HostScenarioPlan,
    overlap: bool,
    qemu: &mut Child,
) -> anyhow::Result<()> {
    for (i, handle) in handles.iter().enumerate() {
        let net = if i == 0 || overlap { 20 } else { 30 };
        let guest = &scenario.guests[i].profile;
        // The stock BusyBox client handles configuration and renews on USR1.
        // Require output and actual address state after flushing the fixture.
        let obtain = format!(
            "ip addr flush dev eth0; udhcpc -i eth0 -f -n -t 3 -T 2 >/tmp/dhcp 2>&1 & client=$!; \
             sleep 4; grant='lease of 10.{net}.0.2 obtained from 10.{net}.0.1,'; \
             grants=$(grep -Fc \"$grant\" /tmp/dhcp) && test \"$grants\" -gt 0 && \
             ip -4 addr show dev eth0 | grep -F '10.{net}.0.2/24' && \
             ping -c 1 -W 2 10.{net}.0.1"
        );
        c.probe(*handle, guest, &obtain, &format!("LEASE_{i}"), qemu)?;
        let id = (17 + i).to_string();
        let hits = |id: &str| -> anyhow::Result<u64> {
            c.call(&["hits", id], true)?["hits"]
                .as_u64()
                .ok_or_else(|| anyhow::anyhow!("missing service counter"))
        };
        let initial = hits(&id)?;
        anyhow::ensure!(initial >= 2);
        // A full udhcpc transcript can crowd the final marker out of a
        // console response. Check fresh grants in the guest instead.
        // Reap the background job before printing success so its exit
        // cannot race the final console write. BusyBox ash reports 128+9.
        let renew = format!(
            "kill -USR1 $client && sleep 3 && new=$(grep -Fc \"$grant\" /tmp/dhcp) && \
             test \"$new\" -gt \"$grants\" && ip -4 addr show dev eth0 | grep -F '10.{net}.0.2/24' && \
             kill -KILL $client && {{ wait $client 2>/dev/null; test $? -eq 137; }} && \
             echo grants=$grants,$new"
        );
        c.probe(*handle, guest, &renew, &format!("RENEW_{i}"), qemu)?;
        anyhow::ensure!(hits(&id)? > initial, "renewal did not reach assigned port");
        let dns = format!("nslookup node.test 10.{net}.0.1 >/tmp/answer 2>&1; cat /tmp/answer; grep -F '10.{net}.0.{}' /tmp/answer && ! grep -F '10.{net}.0.{}' /tmp/answer",21+i,22-i);
        c.probe(*handle, guest, &dns, &format!("DNS_{i}"), qemu)?;
        anyhow::ensure!(hits(&(19 + i).to_string())? > 0);
    }
    Ok(())
}
fn traffic(
    socket: &Path,
    handles: &[u32; 2],
    scenario: &HostScenarioPlan,
    label: &str,
    qemu: &mut Child,
) -> anyhow::Result<()> {
    let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
    if let Err(error) = command(&mut cc,socket,handles[0],&scenario.guests[0].profile,"ping -c 2 -W 3 10.30.0.2 >/tmp/vnet-ping; status=$?; cat /tmp/vnet-ping; test \"$status\" -eq 0 && grep -q 'ttl=63' /tmp/vnet-ping",&format!("{label}_A_TO_B_TTL"),qemu) {
        for (i, handle) in handles.iter().enumerate() {
            let _ = command(&mut cc, socket, *handle, &scenario.guests[i].profile,
                "cat /proc/net/dev; ip -4 addr show dev eth0; ip route; ip neigh; cat /proc/net/arp; cat /tmp/vnet-ping; cat /sys/class/net/eth0/carrier; true",
                &format!("{label}_FAILURE_DIAGNOSTICS_{i}"), qemu);
        }
        return Err(error);
    }
    command(
        &mut cc,
        socket,
        handles[1],
        &scenario.guests[1].profile,
        "ping -c 2 -W 3 10.20.0.2 >/tmp/vnet-ping && grep -q 'ttl=63' /tmp/vnet-ping",
        &format!("{label}_B_TO_A"),
        qemu,
    )?;
    command(
        &mut cc,
        socket,
        handles[0],
        &scenario.guests[0].profile,
        "ping -c 2 -W 3 192.168.50.9 >/tmp/vnet-ping && grep -q 'ttl=63' /tmp/vnet-ping",
        &format!("{label}_NEXT_HOP"),
        qemu,
    )?;
    command(&mut cc,socket,handles[1],&scenario.guests[1].profile,"ping -I 192.168.50.9 -c 2 -W 3 10.20.0.2 >/tmp/vnet-ping && grep -q 'ttl=63' /tmp/vnet-ping",&format!("{label}_DOWNSTREAM_SOURCE"),qemu)?;
    command(
        &mut cc,
        socket,
        handles[1],
        &scenario.guests[1].profile,
        "if ping -I 192.168.51.9 -c 1 -W 2 10.20.0.2; then false; else true; fi",
        &format!("{label}_SPOOF_DENIED"),
        qemu,
    )?;
    Ok(())
}
fn route_crud(
    c: &Controller,
    handles: &[u32; 2],
    scenario: &HostScenarioPlan,
    qemu: &mut Child,
) -> anyhow::Result<()> {
    for (i, handle) in handles.iter().enumerate() {
        c.probe(*handle, &scenario.guests[i].profile,
            "cat /sys/class/net/eth0/ifindex /sys/class/net/eth0/address /sys/class/net/eth0/carrier >/tmp/vnet-nic-before; ip -4 addr show dev eth0 >>/tmp/vnet-nic-before",
            &format!("NIC_IDENTITY_{i}"), qemu)?;
    }
    let before = c.call(&["list"], true)?;
    let before_live = c.call(&["status"], true)?;
    anyhow::ensure!(
        before_live["bound_mask"] == 3 && before_live["link_mask"] == 3,
        "route CRUD requires two bound, connected NICs"
    );
    let id = before["next_id"].to_string();
    let created = c.call(
        &[
            "create",
            &c.generation()?,
            "route",
            "1",
            "192.168.50.9/32",
            "0",
            "0.0.0.0",
            "1",
            "blackhole",
        ],
        true,
    )?;
    anyhow::ensure!(
        created["objects"][0]["id"].to_string() == id,
        "create returned wrong route identity"
    );
    let read = c.call(&["get", &id], true)?;
    anyhow::ensure!(
        read["objects"][0]["type"] == "route",
        "GET did not return route"
    );
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        "if ping -c 1 -W 2 192.168.50.9; then false; else true; fi",
        "ROUTE_CREATE_DENIES",
        qemu,
    )?;
    c.call(
        &[
            "update",
            &c.generation()?,
            "route",
            &id,
            "1",
            "192.168.50.9/32",
            "8",
            "10.30.0.2",
            "1",
            "forward",
        ],
        true,
    )?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        "ping -c 2 -W 3 192.168.50.9 >/tmp/vnet-crud-ping && grep -q 'ttl=63' /tmp/vnet-crud-ping",
        "ROUTE_UPDATE_FORWARDS",
        qemu,
    )?;
    c.call(
        &[
            "update",
            &c.generation()?,
            "route",
            &id,
            "1",
            "192.168.50.9/32",
            "0",
            "0.0.0.0",
            "1",
            "blackhole",
        ],
        true,
    )?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        "if ping -c 1 -W 2 192.168.50.9; then false; else true; fi",
        "ROUTE_UPDATE_DENIES",
        qemu,
    )?;
    c.call(&["delete", &c.generation()?, &id], true)?;
    c.call(&["get", &id], false)?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        "ping -c 2 -W 3 192.168.50.9 >/tmp/vnet-crud-ping && grep -q 'ttl=63' /tmp/vnet-crud-ping",
        "ROUTE_DELETE_RESTORES",
        qemu,
    )?;
    let after = c.call(&["list"], true)?;
    let after_live = c.call(&["status"], true)?;
    anyhow::ensure!(
        before["objects"] == after["objects"]
            && before_live["bound_mask"] == after_live["bound_mask"]
            && before_live["link_mask"] == after_live["link_mask"],
        "route CRUD changed NIC topology or binding"
    );
    for (i, handle) in handles.iter().enumerate() {
        c.probe(*handle, &scenario.guests[i].profile,
            "cat /sys/class/net/eth0/ifindex /sys/class/net/eth0/address /sys/class/net/eth0/carrier >/tmp/vnet-nic-after; ip -4 addr show dev eth0 >>/tmp/vnet-nic-after; cmp /tmp/vnet-nic-before /tmp/vnet-nic-after",
            &format!("NIC_UNCHANGED_{i}"), qemu)?;
    }
    Ok(())
}
pub(super) fn two_guests(
    root: &Path,
    socket: &Path,
    log: &Path,
    scenario: &HostScenarioPlan,
    timeout: Duration,
    qemu: &mut Child,
) -> anyhow::Result<String> {
    let source = agentos_revision(root)?;
    std::fs::create_dir_all(root.join("_build/evidence"))?;
    let source_clean = agentos_worktree_clean(root)?;
    let image_hash = sha256_file(&root.join("_build/qemu_virt_aarch64/agentos.img"))?;
    let dir = tempfile::Builder::new()
        .prefix("vnet-two-guest-")
        .tempdir_in(root.join("_build/evidence"))?
        .keep();
    *TRANSCRIPT.lock().unwrap() = Some(std::fs::File::create(dir.join("guest-console.log"))?);
    let c = Controller {
        root: root.into(),
        socket: socket.into(),
        state: dir.join("desired.state"),
    };
    let routed = dir.join("routed.vnet");
    let isolated = dir.join("isolated.vnet");
    std::fs::write(&routed, graph(false))?;
    std::fs::write(&isolated, graph(true))?;
    c.call(&["--offline", "init"], true)?;
    c.call(
        &[
            "--offline",
            "apply",
            &c.generation()?,
            routed.to_str().unwrap(),
        ],
        true,
    )?;
    let handles = boot(socket, scenario, timeout, qemu)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,handles[0],&scenario.guests[0].profile,"test \"$(cat /sys/class/net/eth0/carrier)\" = 0 && if ping -c 1 -W 2 10.20.0.1; then false; else true; fi","BOOT_QUARANTINE",qemu)?;
    }
    c.call(&["reconcile"], true)?;
    traffic(socket, &handles, scenario, "FIRST", qemu)?;
    route_crud(&c, &handles, scenario, qemu)?;
    // Verify the actual guest kernel's view of carrier, not only a VMM IRQ.
    c.call(&["port", "down", &c.generation()?, "4"], true)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,handles[0],&scenario.guests[0].profile,"for i in 1 2 3 4 5; do test \"$(cat /sys/class/net/eth0/carrier)\" = 0 && break; sleep 1; done; test \"$(cat /sys/class/net/eth0/carrier)\" = 0","GUEST_CARRIER_DOWN",qemu)?;
    }
    c.call(&["port", "up", &c.generation()?, "4"], true)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,handles[0],&scenario.guests[0].profile,"for i in 1 2 3 4 5; do test \"$(cat /sys/class/net/eth0/carrier)\" = 1 && break; sleep 1; done; test \"$(cat /sys/class/net/eth0/carrier)\" = 1","GUEST_CARRIER_UP",qemu)?;
    }
    c.apply(&isolated)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,handles[1],&scenario.guests[1].profile,"ip addr flush dev eth0; ip addr add 10.20.0.2/24 dev eth0; ip route replace default via 10.20.0.1; ip addr add 10.20.0.3/32 dev lo; ping -c 1 -W 2 10.20.0.3","OVERLAP_PEER_ALIVE",qemu)?;
        command(
            &mut cc,
            socket,
            handles[0],
            &scenario.guests[0].profile,
            "ping -c 1 -W 2 10.20.0.1 && if ping -c 1 -W 2 10.20.0.3; then false; else true; fi",
            "OVERLAP_ISOLATED",
            qemu,
        )?;
    }
    services(&c, &handles, scenario, true, qemu)?;
    // Both guests now have the same IP and gateway in distinct VRFs.
    let stale = c.generation()?;
    let acl = c.call(&["list"], true)?["next_id"].to_string();
    c.call(&["create", &stale, "acl", "1", "in", "deny"], true)?;
    c.call(&["delete", &stale, &acl], false)?;
    let denied = "if ping -c 1 -W 2 10.20.0.1; then false; else true; fi";
    let allowed = "ping -c 1 -W 2 10.20.0.1";
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        denied,
        "ACL_DEFAULT_DENY",
        qemu,
    )?;
    c.probe(
        handles[1],
        &scenario.guests[1].profile,
        allowed,
        "ACL_OTHER_VRF",
        qemu,
    )?;
    anyhow::ensure!(c.call(&["hits", &acl], true)?["hits"].as_u64().unwrap_or(0) > 0);
    let rule = c.call(&["list"], true)?["next_id"].to_string();
    c.call(
        &[
            "create",
            &c.generation()?,
            "rule",
            &acl,
            "10.20.0.2/32",
            "10.20.0.1/32",
            "20",
            "1",
            "allow",
        ],
        true,
    )?;
    c.call(&["delete", &c.generation()?, &acl], false)?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        allowed,
        "ACL_ALLOWED",
        qemu,
    )?;
    anyhow::ensure!(
        c.call(&["hits", &rule], true)?["hits"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    let first = c.call(&["list"], true)?["next_id"].to_string();
    c.call(
        &[
            "create",
            &c.generation()?,
            "rule",
            &acl,
            "0.0.0.0/0",
            "0.0.0.0/0",
            "10",
            "0",
            "deny",
        ],
        true,
    )?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        denied,
        "ACL_FIRST_MATCH",
        qemu,
    )?;
    anyhow::ensure!(
        c.call(&["hits", &first], true)?["hits"]
            .as_u64()
            .unwrap_or(0)
            > 0
    );
    c.call(
        &[
            "update",
            &c.generation()?,
            "rule",
            &first,
            &acl,
            "0.0.0.0/0",
            "0.0.0.0/0",
            "30",
            "0",
            "deny",
        ],
        true,
    )?;
    c.probe(
        handles[0],
        &scenario.guests[0].profile,
        allowed,
        "ACL_REORDERED",
        qemu,
    )?;
    c.apply(&routed)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        configure(&mut cc, socket, &handles, scenario, qemu)?;
    }
    traffic(socket, &handles, scenario, "RESTORED", qemu)?;
    // Restart the controller process, then leave it running over a full OS reboot.
    let watch_log = dir.join("controller.log");
    let mut watcher = c.watch(&watch_log)?;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let text = std::fs::read_to_string(&watch_log).unwrap_or_default();
        if text
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .any(|v| v["phase"] == "ready")
        {
            break;
        }
        anyhow::ensure!(
            Instant::now() < deadline,
            "controller did not converge before reboot"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let offset = std::fs::metadata(&watch_log)?.len() as usize;
    qemu.kill()?;
    qemu.wait()?;
    let second_log = dir.join("second-boot.log");
    *qemu = spawn_qemu_with_guest(
        "qemu_virt_aarch64",
        root,
        &second_log,
        socket,
        None,
        Some(scenario),
        0,
        true,
        true,
        super::SerialMode::Capture,
        ArmTcg::Standard,
        None,
        false,
        None,
        false,
        false,
    )?;
    wait_for_all_markers(&second_log, &["[cc_pd] VirtIO serial ready"], timeout, qemu)?;
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        ensure_qemu_running(qemu, "waiting for durable VNET reconciliation")?;
        let text = std::fs::read_to_string(&watch_log).unwrap_or_default();
        let tail = text.get(offset..).unwrap_or("");
        if tail
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .any(|v| {
                v["runtime_revision"] == 2
                    && (v["phase"] == "ready" || v["phase"] == "waiting_ports")
            })
        {
            break;
        }
        anyhow::ensure!(
            Instant::now() < deadline,
            "controller did not replay desired graph after OS restart; {tail}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    watcher.kill()?;
    watcher.wait()?;
    let status = c.call(&["status"], true)?;
    anyhow::ensure!(
        status["generation"] == status["observed_generation"],
        "reboot lost durable generation"
    );
    let mut second_handles = boot(socket, scenario, timeout, qemu)?;
    services(&c, &second_handles, scenario, false, qemu)?;
    traffic(socket, &second_handles, scenario, "REBOOT", qemu)?;
    let rollback = std::env::var("AOS_VNET_ROLLBACK").as_deref() == Ok("1");
    if rollback {
        verify_rollback(&c, &dir, scenario, timeout, qemu, &mut second_handles)?;
    }
    // Detach the live NIC without deleting its RIF or next-hop route, then
    // reattach using fresh durable identities; retired IDs are never reused.
    let detached = dir.join("detached.vnet");
    let reattached = dir.join("reattached.vnet");
    let keep = graph(false)
        .lines()
        .filter(|l| {
            ![
                "port 9 ",
                "source 10 ",
                "source 12 ",
                "source 15 ",
                "neighbor 16 ",
                "reservation 18 ",
            ]
            .iter()
            .any(|prefix| l.starts_with(prefix))
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(&detached, &keep)?;
    c.apply(&detached)?;
    let next_id = c.call(&["--offline", "status"], true)?["next_id"]
        .as_u64()
        .context("missing durable next ID")?;
    std::fs::write(&reattached, format!("{keep}\nport {next_id} 8 1 02:00:00:00:00:02 1 1\nsource {} {next_id} 10.30.0.2/32\nsource {} {next_id} 192.168.50.0/24\nsource {} {next_id} 10.30.0.3/32\nneighbor {} 8 10.30.0.3 {next_id}\n", next_id+1, next_id+2, next_id+3, next_id+4))?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,second_handles[1],&scenario.guests[1].profile,"for i in 1 2 3 4 5; do test \"$(cat /sys/class/net/eth0/carrier)\" = 0 && break; sleep 1; done; test \"$(cat /sys/class/net/eth0/carrier)\" = 0","DETACHED_CARRIER",qemu)?;
        command(
            &mut cc,
            socket,
            second_handles[0],
            &scenario.guests[0].profile,
            "if ping -c 1 -W 2 10.30.0.2; then false; else true; fi",
            "DETACHED_TRAFFIC_DENIED",
            qemu,
        )?;
    }
    c.apply(&reattached)?;
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        command(&mut cc,socket,second_handles[1],&scenario.guests[1].profile,"for i in 1 2 3 4 5; do test \"$(cat /sys/class/net/eth0/carrier)\" = 1 && break; sleep 1; done; test \"$(cat /sys/class/net/eth0/carrier)\" = 1","REATTACHED_CARRIER",qemu)?;
    }
    traffic(socket, &second_handles, scenario, "REATTACHED", qemu)?;
    let topology = c.call(&["list"], true)?;
    let topology_live = c.call(&["status"], true)?;
    let retired = second_handles[1];
    {
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        destroy_guest_via_cc(&mut cc, retired, Some(&scenario.guests[1].profile))?;
        anyhow::ensure!(
            cc.call(MSG_CC_GUEST_STATUS, retired, 0, 0, &[])?.mr[0] == CC_ERR_BAD_HANDLE,
            "destroyed VNET guest handle remained valid"
        );
    }
    let detached = c.call(&["list"], true)?;
    let detached_live = c.call(&["status"], true)?;
    anyhow::ensure!(
        topology["objects"] == detached["objects"]
            && topology_live["runtime_revision"] == detached_live["runtime_revision"]
            && detached_live["bound_mask"] == 1,
        "guest destruction changed topology or retained the old queue"
    );
    c.probe(
        second_handles[0],
        &scenario.guests[0].profile,
        "if ping -c 1 -W 2 10.30.0.2; then false; else true; fi",
        "DESTROYED_PEER_DENIED",
        qemu,
    )?;
    {
        let profile = &scenario.guests[1].profile;
        let mut cc = connect_cc_client(socket, Duration::from_secs(30), qemu)?;
        second_handles[1] = create_guest_via_cc_wait(
            &mut cc,
            profile.control_type as u8,
            VIBEOS_ARCH_AARCH64,
            scenario.guests[1].ram_mb,
            &profile.id,
            timeout,
            qemu,
        )?;
        anyhow::ensure!(
            second_handles[1] != retired,
            "recreated VNET guest reused its handle"
        );
        wait_for_guest_console_login_on_cc(
            socket,
            &mut cc,
            second_handles[1],
            &profile.id,
            Some(profile),
            timeout,
            qemu,
            None,
        )?;
        configure(&mut cc, socket, &second_handles, scenario, qemu)?;
    }
    let rebound = c.call(&["list"], true)?;
    let rebound_live = c.call(&["status"], true)?;
    anyhow::ensure!(
        topology["objects"] == rebound["objects"]
            && topology_live["runtime_revision"] == rebound_live["runtime_revision"]
            && topology_live["bound_mask"] == rebound_live["bound_mask"]
            && topology_live["link_mask"] == rebound_live["link_mask"],
        "guest reconstruction changed routing intent or failed to bind fresh queues"
    );
    traffic(socket, &second_handles, scenario, "RECREATED", qemu)?;
    let ready = c.call(&["status"], true)?;
    anyhow::ensure!(ready["phase"] == "ready", "ports not realized after reboot");
    let unchanged = c.call(&["reconcile"], true)?;
    anyhow::ensure!(
        ready["runtime_revision"] == unchanged["runtime_revision"],
        "replay was not idempotent"
    );
    std::fs::copy(log, dir.join("first-boot.log"))?;
    std::fs::copy(
        root.join("_build/qemu_virt_aarch64/agentos.img"),
        dir.join("agentos.img"),
    )?;
    anyhow::ensure!(
        image_hash == sha256_file(&dir.join("agentos.img"))?,
        "image changed during proof"
    );
    anyhow::ensure!(
        source == agentos_revision(root)?,
        "source commit changed during proof"
    );
    std::fs::write(
        dir.join("receipt.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "schema":"agentos.vnet-two-guest.v2","status":"pass","source":source,
            "source_tree_clean":source_clean && agentos_worktree_clean(root)?,
            "image_rollback_cycles":if rollback {10} else {0},
            "image_sha256":image_hash,"desired_generation":ready["generation"],
            "first_handles":handles,"second_handles":second_handles,
            "proofs":["bidirectional guest ICMP TTL 63","next-hop destination and downstream source prefix","route CRUD changes traffic with unchanged guest NIC identities","spoof rejection","overlapping VRFs isolated","ordered ACL decisions and counters","fixed DHCP renewal and RIF DNS during overlap and after restart","guest carrier down/up","managed boot quarantine","durable controller replay across OS restart","live port detach and reattach with fresh identities","guest destroy and recreate with unchanged routing intent and fresh queues","idempotent reconciliation"]
        }))?,
    )?;
    Ok(format!(
        "two-guest VNET routing and durable reconciliation verified; evidence {}",
        dir.display()
    ))
}

// Keep the durable network controller fixed. Each replacement runs out
// of its own build directory, without changing a boot slot or host disk.
fn pair_hashes(root: &Path) -> anyhow::Result<[String; 2]> {
    let dir = root.join("_build/qemu_virt_aarch64");
    Ok([
        sha256_file(&dir.join("agentos.img"))?,
        sha256_file(&dir.join("loader.elf"))?,
    ])
}

fn verify_rollback(
    c: &Controller,
    dir: &Path,
    scenario: &HostScenarioPlan,
    timeout: Duration,
    qemu: &mut Child,
    handles: &mut [u32; 2],
) -> anyhow::Result<()> {
    let prior =
        PathBuf::from(std::env::var_os("AOS_PRIOR_ROOT").context("missing previous image root")?)
            .canonicalize()?;
    let expected = [
        std::env::var("AOS_PRIOR_IMAGE_SHA256")?,
        std::env::var("AOS_PRIOR_LOADER_SHA256")?,
    ];
    let current = pair_hashes(&c.root)?;
    anyhow::ensure!(expected[0] != current[0], "identical system images");
    let check = || -> anyhow::Result<()> {
        anyhow::ensure!(
            pair_hashes(&prior)? == expected && pair_hashes(&c.root)? == current,
            "upgrade or rollback artifact mismatch"
        );
        Ok(())
    };
    check()?;
    let topology = c.call(&["list"], true)?;
    let generation = c.generation()?;
    anyhow::ensure!(
        topology["objects"]
            .as_array()
            .is_some_and(|a| !a.is_empty())
            && topology["generation"].as_u64().is_some()
            && topology["generation"].to_string() == generation,
        "missing durable topology"
    );
    let mut receipts = std::fs::File::create(dir.join("switches.jsonl"))?;
    for i in 1..=10 {
        for (label, root, hashes) in [
            ("rollback", &prior, &expected),
            ("upgrade", &c.root, &current),
        ] {
            check()?;
            let start = Instant::now();
            ensure_qemu_running(qemu, "before image switch")?;
            qemu.kill()?;
            qemu.wait()?;
            let log = dir.join(format!("{label}-{i}.log"));
            *qemu = spawn_qemu_with_guest(
                "qemu_virt_aarch64",
                root,
                &log,
                &c.socket,
                None,
                Some(scenario),
                0,
                true,
                true,
                super::SerialMode::Capture,
                ArmTcg::Standard,
                None,
                false,
                None,
                false,
                false,
            )?;
            wait_for_all_markers(&log, &["[cc_pd] VirtIO serial ready"], timeout, qemu)?;
            let synced = c.call(&["reconcile"], true)?;
            anyhow::ensure!(
                synced["runtime_revision"] == 2 && synced["generation"].to_string() == generation,
                "replay failed at {label} {i}"
            );
            *handles = boot(&c.socket, scenario, timeout, qemu)?;
            services(c, handles, scenario, false, qemu)?;
            traffic(
                &c.socket,
                handles,
                scenario,
                &format!("SWITCH_{i}_{label}"),
                qemu,
            )?;
            let state = c.call(&["status"], true)?;
            let intent = c.call(&["list"], true)?;
            anyhow::ensure!(
                state["phase"] == "ready"
                    && state["generation"] == state["observed_generation"]
                    && state["generation"].to_string() == generation
                    && topology["objects"] == intent["objects"]
                    && topology["next_id"] == intent["next_id"],
                "durable intent changed at {label} {i}"
            );
            check()?;
            writeln!(
                receipts,
                "{}",
                serde_json::json!({"cycle":i,"switch":label,
                "elapsed_ms":start.elapsed().as_millis(),"image":hashes[0],"loader":hashes[1],
                "generation":generation,"handles":handles,"pid":qemu.id()})
            )?;
            receipts.sync_all()?;
        }
    }
    Ok(())
}

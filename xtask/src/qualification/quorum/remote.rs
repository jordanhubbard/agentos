// SPDX-License-Identifier: BSD-2-Clause
//! Single-host virtual power and storage domain. No host PID or time-based
//! lease is evidence that an old writer has lost its virtual resources.
use super::*;
use std::io::{Read, Seek};
use std::net::TcpStream;
use std::os::unix::process::ExitStatusExt;
mod resources;

const USERS: [&str; 8] = [
    "root",
    "arbiter",
    "controller",
    "successor",
    "storage",
    "network",
    "alpha",
    "beta",
];
fn permissions(store: &Cluster, split: bool) -> Result<()> {
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    for user in USERS {
        admin(&["user", "add", user, "--no-password"])?;
        if user != "root" {
            admin(&["role", "add", user])?;
            let writable = match user {
                "alpha" => "start/1",
                "beta" => "start/2",
                "storage" => "storage",
                "network" => "network",
                "controller" => "intent/1",
                "successor" => "intent/2",
                "arbiter" => "owner",
                _ => bail!("unknown fence role"),
            };
            if split && matches!(user, "storage" | "network") {
                for epoch in 1..=2 {
                    admin(&[
                        "role",
                        "grant-permission",
                        user,
                        "readwrite",
                        &format!("grant/{user}/{epoch}"),
                    ])?;
                }
            }
            for key in [
                "owner", "storage", "network", "start/1", "start/2", "intent/1", "intent/2",
            ] {
                admin(&[
                    "role",
                    "grant-permission",
                    user,
                    if key == writable { "readwrite" } else { "read" },
                    key,
                ])?;
            }
        }
        admin(&["user", "grant-role", user, user])?;
    }
    if live_mode() {
        for (role, peer) in [("storage", "network"), ("network", "storage")] {
            admin(&[
                "role",
                "grant-permission",
                role,
                "readwrite",
                &format!("settle/{role}/2"),
            ])?;
            for prefix in ["grant", "settle"] {
                admin(&[
                    "role",
                    "grant-permission",
                    role,
                    "read",
                    &format!("{prefix}/{peer}/2"),
                ])?;
            }
        }
        admin(&["user", "add", "validator", "--no-password"])?;
        admin(&["role", "add", "validator"])?;
        admin(&["user", "grant-role", "validator", "validator"])?;
        admin(&[
            "role",
            "grant-permission",
            "validator",
            "readwrite",
            "validation/2",
        ])?;
        for key in [
            "owner", "storage", "network", "intent/2", "start/1", "start/2",
        ] {
            admin(&["role", "grant-permission", "validator", "read", key])?;
        }
        for role in ["arbiter", "beta", "storage", "network"] {
            admin(&["role", "grant-permission", role, "read", "validation/2"])?;
            admin(&["role", "grant-permission", role, "read", "release/2"])?;
        }
    }
    admin(&["auth", "enable"])?;
    Ok(())
}

struct Machine {
    process: Process,
    monitor: Monitor,
    admin: u16,
    voters: [u16; 3],
    key: PathBuf,
    known: PathBuf,
    role: String,
}
fn port() -> Result<u16> {
    Ok(TcpListener::bind(("127.0.0.1", 0))?.local_addr()?.port())
}

fn probe(command: &mut Command) -> Result<std::process::Output> {
    use std::process::Stdio;
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    super::super::super::wait_ssh_probe(child, Duration::from_secs(14))
}

impl Machine {
    fn prepare(
        run: &Run,
        store: &Cluster,
        role: &str,
        resource: Option<(&Path, u16)>,
    ) -> Result<Self> {
        Self::boot(run, store, role, resource, None)
    }
    fn boot(
        run: &Run,
        store: &Cluster,
        role: &str,
        resource: Option<(&Path, u16)>,
        links: Option<&resources::Links>,
    ) -> Result<Self> {
        let creds = store.private.path();
        let home = creds.join(role);
        fs::create_dir(&home)?;
        if links.is_some() {
            resources::provision(creds, &home, role)?;
        }
        for ext in ["key", "crt"] {
            fs::copy(
                creds.join(format!("{role}.{ext}")),
                home.join(format!("client.{ext}")),
            )?;
        }
        fs::copy(creds.join("member.crt"), home.join("member.crt"))?;
        let key = home.join("admin");
        run.step(
            &format!("{role}-key"),
            Command::new("ssh-keygen")
                .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                .arg(&key),
            10,
        )?;
        let image = home.join("image");
        run.step(
            &format!("{role}-image"),
            Command::new("make")
                .arg("management-image")
                .env("MGMT_STAGE", "fence-lab")
                .env("MGMT_OUT", &image)
                .env("MGMT_CREDS", &home)
                .env("MGMT_PUB", key.with_extension("pub")),
            60,
        )?;
        let admin = port()?;
        let known = home.join("known");
        let pin = fs::read_to_string(image.join("host.pub"))?;
        ensure!(
            pin.starts_with("ssh-ed25519 ") && pin.lines().count() == 1,
            "unusable server key"
        );
        fs::write(&known, format!("[127.0.0.1]:{admin} {pin}"))?;
        let qmp = home.join("power");
        let mut cmd = Command::new("qemu-system-x86_64");
        cmd.args([
            "-S",
            "-nodefaults",
            "-accel",
            "kvm",
            "-cpu",
            "host",
            "-m",
            "1024",
            "-no-reboot",
            "-display",
            "none",
            "-monitor",
            "none",
            "-serial",
            "stdio",
            "-qmp",
            &format!("unix:{},server=on,wait=off", qmp.display()),
            "-name",
            role,
            "-kernel",
        ])
        .arg(image.join("linux"))
        .arg("-initrd")
        .arg(image.join("initrd"))
        .args([
            "-append",
            "console=ttyS0 rootfstype=ramfs quiet net.ifnames=0 panic=1",
            "-netdev",
            &format!("user,id=admin,restrict=on,hostfwd=tcp:127.0.0.1:{admin}-:22"),
            "-device",
            "virtio-net-pci,netdev=admin,id=management,mac=52:54:00:00:01:01",
            "-chardev",
            "null,id=log",
            "-device",
            "virtio-serial-pci",
            "-device",
            "virtserialport,chardev=log,name=diagnostic,nr=1",
        ]);
        if let Some((disk, service)) = resource {
            ensure!(
                !disk.to_string_lossy().contains(','),
                "invalid scratch path"
            );
            cmd.args(["-drive",&format!("if=none,id=volume,file={},format=raw,file.locking=on,cache=directsync",disk.display()),
                "-device",&format!("virtio-blk-pci,drive=volume,serial={}",store.instance),
                "-netdev",&format!("user,id=data,net=10.0.3.0/24,restrict=on,hostfwd=tcp:127.0.0.1:{service}-10.0.3.15:8181"),
                "-device","virtio-net-pci,netdev=data,id=work,mac=52:54:00:00:01:02"]);
        }
        if let Some(links) = links {
            links.attach(&mut cmd, role)?;
        }
        let mut process = service(run, &mut cmd, &format!("{role}-vm"))?;
        let mut monitor = Monitor::open(&qmp, &mut process)?;
        ensure!(
            monitor.call("query-name", json!({}))?["name"] == role
                && monitor.call("query-status", json!({}))?["status"] == "prelaunch",
            "unexpected launch"
        );
        let mut voters = [0; 3];
        ensure!(store.endpoints.len() == voters.len(), "wrong quorum size");
        for (i, (port, url)) in voters.iter_mut().zip(&store.endpoints).enumerate() {
            *port = url
                .strip_prefix(&format!("https://{}:", transport::address(i)))
                .context("unexpected API")?
                .parse()?;
        }
        run.event(json!({"phase":"paused","role":role,"pid":process.0.id(),"admin":admin,"voters":voters,"initrd":sha256_file(&image.join("initrd"))?}))?;
        Ok(Self {
            process,
            monitor,
            admin,
            voters,
            key,
            known,
            role: role.to_owned(),
        })
    }
    fn ssh(&self) -> Command {
        let mut command =
            super::super::super::seeded_ssh_command(&self.key, self.admin, &self.known, "root");
        command.env_remove("SSH_AUTH_SOCK");
        command
    }
    fn resume(&mut self, run: &Run) -> Result<()> {
        self.monitor.call("cont", json!({}))?;
        for _ in 0..20 {
            ensure!(
                self.process.0.try_wait()?.is_none(),
                "lost management guest"
            );
            let result = probe(self.ssh().arg("cat /etc/stage"))?;
            if result.status.success() && result.stdout == b"fence-lab\n" {
                return run.event(json!({"phase":"ready","role":self.role}));
            }
            sleep(Duration::from_millis(250));
        }
        bail!("{} SSH unavailable", self.role)
    }
    fn crash(&mut self, run: &Run) -> Result<()> {
        self.process.0.kill()?;
        ensure!(
            self.process.0.wait()?.signal() == Some(libc::SIGKILL),
            "wrong power loss"
        );
        run.event(json!({"phase":"power-loss","role":self.role}))
    }
    fn tunnel(&self) -> Command {
        let mut ssh = self.ssh();
        ssh.args(["-o", "ExitOnForwardFailure=yes"]);
        for (i, port) in self.voters.iter().enumerate() {
            ssh.arg("-R").arg(format!(
                "{0}:{1}:{0}:{port}",
                transport::address(i),
                2379 + i
            ));
        }
        ssh
    }
    fn txn(&self, run: &Run, name: &str, guard: &str, op: &str, expected: bool) -> Result<()> {
        let input = format!("{guard}\n\n{op}\n\nget owner\n\n");
        fs::write(run.dir.join(format!("{name}.in")), input.as_bytes())?;
        let mut file = tempfile::tempfile()?;
        file.write_all(input.as_bytes())?;
        file.rewind()?;
        let mut ssh = self.tunnel();
        ssh.arg("ETCDCTL_API=3 etcdctl --command-timeout=6s --insecure-transport=false --endpoints=https://127.0.0.1:2379,https://127.0.0.2:2380,https://127.0.0.3:2381 --cacert=/etc/member.crt --cert=/etc/client.crt --key=/etc/client.key txn");
        let mut child = run.launch_input(&mut ssh, name, file.into(), true)?;
        child.finish(15).with_context(|| format!("remote {name}"))?;
        let log = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        ensure!(
            log.lines().next() == Some(if expected { "SUCCESS" } else { "FAILURE" }),
            "bad {name} result: {log}"
        );
        run.event(json!({"transaction":name,"role":self.role,"applied":expected}))
    }
}

fn progress(run: &Run, service: u16, id: &str, epoch: u8, after: u32) -> Result<u32> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(15) {
        let mut line = String::new();
        let s =
            TcpStream::connect_timeout(&([127, 0, 0, 1], service).into(), Duration::from_secs(1))?;
        s.set_read_timeout(Some(Duration::from_secs(1)))?;
        if s.take(64).read_to_string(&mut line).is_ok() && !line.is_empty() {
            let prefix = format!("aos {id} {epoch} ");
            let n: u32 = line
                .strip_prefix(&prefix)
                .and_then(|v| v.strip_suffix('\n'))
                .context("wrong listener")?
                .parse()?;
            ensure!(n < 8192, "invalid sequence");
            if n > after {
                run.event(json!({"phase":"synced","epoch":epoch,"seq":n}))?;
                return Ok(n);
            }
        }
        sleep(Duration::from_millis(150));
    }
    bail!("service stalled")
}

fn forwarded(lines: &str, service: u16) -> bool {
    lines
        .lines()
        .filter(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            fields.len() == 8
                && fields[0] == "TCP[HOST_FORWARD]"
                && fields[2] == "127.0.0.1"
                && fields[3].parse::<u16>() == Ok(service)
                && fields[4] == "10.0.3.15"
                && fields[5] == "8181"
        })
        .count()
        == 1
}

fn held(run: &Run, disk: &Path, service: u16, phase: &str) -> Result<()> {
    let attempt = probe(
        Command::new("qemu-io")
            .env("LC_ALL", "C")
            .args(["-f", "raw", "-c", "flush"])
            .arg(disk),
    )?;
    let reason = String::from_utf8(attempt.stderr)?;
    ensure!(
        !attempt.status.success() && reason.contains("write") && reason.contains("lock"),
        "disk not fenced: {reason}"
    );
    let err = TcpListener::bind(("127.0.0.1", service))
        .err()
        .context("duplicate endpoint")?;
    ensure!(
        err.kind() == std::io::ErrorKind::AddrInUse,
        "port not reserved"
    );
    run.event(json!({"phase":phase,"disk_locked":true,"port_reserved":service}))
}

fn decide(
    run: &Run,
    arbiter: &Machine,
    name: &str,
    id: &str,
    epoch: u8,
    service: u16,
    expected: bool,
) -> Result<()> {
    let mut child = run.launch_query(
        arbiter
            .tunnel()
            .arg(format!("/bin/aos-owner {id} {epoch} {service} decide")),
        name,
    )?;
    child.finish(15)?;
    let reply = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    ensure!(
        reply
            == if expected {
                "ownership committed\n"
            } else {
                "ownership refused\n"
            },
        "unexpected {name} reply {reply}"
    );
    run.event(json!({"transaction":name,"role":"arbiter","applied":expected}))
}

fn launch(
    run: &Run,
    node: &Machine,
    id: &str,
    epoch: u8,
    service: u16,
    remote: bool,
) -> Result<()> {
    if !remote {
        run.step(
            &format!("data-link-{epoch}"),
            node.ssh()
                .arg("ifconfig eth1 10.0.3.15 netmask 255.255.255.0 up"),
            15,
        )?;
    }
    let suffix = if remote { " remote" } else { "" };
    let attempt = |label: &str, attempted_instance: &str, port: u16, allowed: bool| -> Result<()> {
        let name = format!("{label}-{epoch}");
        let mut child = run.launch_query(
            node.tunnel().arg(format!(
                "/bin/aos-owner {attempted_instance} {epoch} {port}{suffix}"
            )),
            &name,
        )?;
        child.finish(20).with_context(|| format!("start {name}"))?;
        let reply = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        ensure!(
            reply
                == if allowed {
                    "start permitted\n"
                } else {
                    "start refused\n"
                },
            "unexpected start response {reply}"
        );
        run.event(json!({"transaction":name,"role":node.role,"applied":allowed,"attempted_instance":attempted_instance,"service":port}))
    };
    attempt("stale", "0000000000000000", service, false)?;
    if epoch == 2 {
        attempt("wrong-port", id, service ^ 1, false)?;
    }
    // The remote replacement already claimed its single start during the stopped window.
    if !remote || epoch != 2 {
        attempt("permit", id, service, true)?;
    }
    attempt("duplicate", id, service, false)
}

fn history(bytes: &[u8], id: &str, first: u32, last: u32) -> Result<(usize, usize)> {
    ensure!(
        bytes.len() == 8192 * 512 && first > 0 && last > first && last < 8192,
        "invalid disk or receipts"
    );
    let mut counts = [0, 0];
    let mut end = false;
    for (i, block) in bytes.chunks_exact(512).enumerate() {
        if block.iter().all(|&x| x == 0) {
            end = true;
            continue;
        }
        let epoch = if block.starts_with(format!("aos {id} 1 ").as_bytes()) {
            1
        } else {
            2
        };
        let expected = format!("aos {id} {epoch} {i}\n");
        ensure!(
            !end && block.starts_with(expected.as_bytes())
                && block[expected.len()..].iter().all(|&x| x == 0)
                && (epoch == 2 || counts[1] == 0),
            "gap, corrupt or late writer at {i}"
        );
        counts[epoch - 1] += 1;
    }
    ensure!(
        counts[0] > first as usize
            && counts[0] <= last as usize
            && counts[0] + counts[1] > last as usize,
        "lost durable record"
    );
    Ok((counts[0], counts[1]))
}

fn exact_listeners(table: &str) -> bool {
    let mut found = Vec::new();
    for line in table.lines() {
        let mut row = line.split_whitespace();
        let Some(local) = row.nth(1) else { continue };
        if row.nth(1) != Some("0A") {
            continue;
        }
        if let Some((_, "094B" | "094C" | "094D")) = local.split_once(':') {
            found.push(local);
        }
    }
    found.sort_unstable();
    found == ["0100007F:094B", "0200007F:094C", "0300007F:094D"]
}

// A multi-endpoint request may succeed via just one working tunnel.
// Require a linearizable read through each pinned API address separately.
fn verify_voters(
    run: &Run,
    arbiter: &Machine,
    id: &str,
    epoch: u8,
    retired: Option<usize>,
) -> Result<()> {
    let label = format!("listeners-{epoch}");
    let mut inspect = run.launch_query(arbiter.tunnel().arg("cat /proc/net/tcp*"), &label)?;
    inspect.finish(15)?;
    let table = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
    ensure!(exact_listeners(&table), "unexpected tunnel listeners");
    run.event(json!({"phase":"loopback-only","epoch":epoch}))?;
    for index in 0..3 {
        if Some(index) == retired {
            continue;
        }
        let name = format!("read-{epoch}-{index}");
        let mut ssh = arbiter.tunnel();
        ssh.arg(format!("ETCDCTL_API=3 etcdctl --command-timeout=6s --insecure-transport=false --endpoints=https://{}:{} --cacert=/etc/member.crt --cert=/etc/client.crt --key=/etc/client.key get owner --consistency=l --print-value-only",
            transport::address(index), 2379+index));
        let mut query = run.launch_query(&mut ssh, &name)?;
        query
            .finish(15)
            .with_context(|| format!("read through voter {index}"))?;
        let owner = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        ensure!(
            owner == format!("{id}-{epoch}\n"),
            "unexpected voter {index} owner"
        );
        run.event(json!({"phase":"readback","voter":index,"epoch":epoch,"role":"arbiter"}))?;
    }
    Ok(())
}

fn lose_leader(run: &Run, store: &mut Cluster) -> Result<usize> {
    let before: Value = serde_json::from_str(&output(store.ctl("root").args([
        "endpoint",
        "status",
        "--cluster",
        "-w",
        "json",
    ]))?)?;
    let (index, retired, term) = leader_index(&before, &store.endpoints)?;
    let victim = &mut store.members[index].0;
    victim.kill()?;
    ensure!(
        victim.wait()?.signal() == Some(libc::SIGKILL),
        "voter termination"
    );
    store.index = (index + 1) % 3;
    let expected = format!("{}-1", store.instance);
    ensure!(
        output(
            store
                .ctl("root")
                .args(["get", "owner", "--consistency=l", "--print-value-only"])
        )? == expected,
        "owner changed before proof"
    );
    let after: Value = serde_json::from_str(&output(
        store.ctl("root").args(["endpoint", "status", "-w", "json"]),
    )?)?;
    let current = &after[0]["Status"];
    let leader = current["leader"].as_u64().context("leader")?;
    let next = current["raftTerm"].as_u64().context("term")?;
    ensure!(
        next > term
            && leader != retired
            && leader != 0
            && before
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["Status"]["header"]["member_id"] == leader),
        "unproven failover"
    );
    run.event(json!({"phase":"election","index":index,"removed":retired,"leader":leader,"before":term,"after":next,"owner":expected}))?;
    Ok(index)
}

fn live_mode() -> bool {
    std::env::var("AOS_RESOURCE_FENCE").as_deref() == Ok("live")
}
fn guest_mode() -> bool {
    std::env::var("AOS_RESOURCE_FENCE").as_deref() == Ok("guest")
}
fn inject_loss() -> bool {
    std::env::var("AOS_RESOURCE_FENCE").as_deref() == Ok("loss")
        || (guest_mode() && std::env::var("AOS_GUEST_LAUNCHER_LOSS").as_deref() == Ok("1"))
}
fn loss_child() -> bool {
    inject_loss() && std::env::var("AOS_FENCE_CHILD").as_deref() == Ok("1")
}
fn voter_service(run: &Run, cmd: &mut Command, name: &str) -> Result<Process> {
    // Loopback lab only. Preserve the same watch deadline and avoid
    // applying this timing to unrelated clusters or nested guest voters.
    if live_mode() {
        let heartbeat = match std::env::var_os("AOS_LIVE_ELECTION") {
            None => 50,
            Some(v) if v == "control" => 100,
            _ => bail!("unknown live voter timing"),
        };
        let election = 10 * heartbeat;
        cmd.arg(format!("--heartbeat-interval={heartbeat}"))
            .arg(format!("--election-timeout={election}"));
        run.event(json!({"phase":"live-voter-timing","name":name,"heartbeat_ms":heartbeat,"election_ms":election}))?;
    }
    service(run, cmd, name)
}

fn service(run: &Run, cmd: &mut Command, name: &str) -> Result<Process> {
    run.spawn_logged(cmd, name, std::process::Stdio::null(), false, !loss_child())
}

pub(in super::super) fn test(run: &Run) -> Result<Value> {
    if inject_loss() && !loss_child() {
        return resources::loss::exercise(run);
    }
    let id = format!(
        "{:016x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos() as u64
    );
    let mut users = USERS.to_vec();
    if live_mode() {
        users.push("validator");
    }
    let mut store = Cluster::bootstrap_with(run, &id, false, &users, voter_service)?;
    let split = match std::env::var_os("AOS_RESOURCE_FENCE") {
        None => false,
        Some(value) if value == "1" => true,
        Some(_) if loss_child() || live_mode() || guest_mode() => true,
        _ => bail!("unexpected resource fence mode"),
    };
    permissions(&store, split)?;
    if live_mode() {
        for role in &USERS[1..] {
            roles::deny(run, &store, role, &["put", "validation/2", "forged"])?;
            roles::deny(run, &store, role, &["put", "release/2", "forged"])?;
        }
        roles::deny(run, &store, "validator", &["put", "release/2", "forged"])?;
        roles::deny(run, &store, "validator", &["put", "owner", "forged"])?;
    }
    let first_key = std::env::var("AOS_FENCE_FIRST").unwrap_or_else(|_| "storage".to_owned());
    let order = match first_key.as_str() {
        "storage" => ["storage", "network"],
        "network" => ["network", "storage"],
        _ => bail!("invalid witness order"),
    };
    for (role, key) in [
        ("controller", "owner"),
        ("successor", "owner"),
        ("controller", "intent/2"),
        ("successor", "intent/1"),
        ("arbiter", "intent/1"),
        ("arbiter", "intent/2"),
        ("arbiter", "storage"),
        ("arbiter", "network"),
        ("successor", "storage"),
        ("successor", "network"),
        ("storage", "network"),
        ("network", "storage"),
        ("beta", "storage"),
    ] {
        roles::deny(run, &store, role, &["put", key, "forged"])?;
    }
    roles::deny(run, &store, "alpha", &["put", "owner", "forged"])?;
    let disk = store.private.path().join("disk.raw");
    File::create_new(&disk)?.set_len(
        8192 * 512
            + if guest_mode() || live_mode() {
                64 << 20
            } else {
                0
            },
    )?;
    if split {
        return resources::test(run, store, &disk, order);
    }
    let service = port()?;
    let mut arbiter = Machine::prepare(run, &store, "arbiter", None)?;
    arbiter.resume(run)?;
    decide(run, &arbiter, "absent", &id, 1, service, false)?;
    let mut controller = Machine::prepare(run, &store, "controller", None)?;
    controller.resume(run)?;
    let mut old = Machine::prepare(run, &store, "alpha", Some((&disk, service)))?;
    old.resume(run)?;
    controller.txn(
        run,
        "propose",
        "version(\"intent/1\") = \"0\"",
        &format!("put intent/1 {id}-1-{service}"),
        true,
    )?;
    decide(run, &arbiter, "wrong-port", &id, 1, service ^ 1, false)?;
    decide(run, &arbiter, "place", &id, 1, service, true)?;
    verify_voters(run, &arbiter, &id, 1, None)?;
    launch(run, &old, &id, 1, service, false)?;
    let before = progress(run, service, &id, 1, 0)?;
    old.monitor
        .call("set_link", json!({"name":"management","up":false}))?;
    let probe = probe(old.ssh().env("LC_ALL", "C").arg("true"))?;
    let reason = String::from_utf8(probe.stderr)?;
    ensure!(
        probe.status.code() == Some(255)
            && ["timed out", "Connection closed", "Connection reset"]
                .iter()
                .any(|msg| reason.contains(msg)),
        "unexpected partition probe {reason}"
    );
    fs::write(run.dir.join("partition.log"), reason)?;
    run.event(json!({"phase":"management-partition","role":"alpha"}))?;
    controller.crash(run)?;
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "controller", "controller"]),
    )?;
    roles::deny(run, &store, "controller", &["put", "intent/1", "replay"])?;
    let mut successor = Machine::prepare(run, &store, "successor", None)?;
    successor.resume(run)?;
    let guard = format!("value(\"owner\") = \"{id}-1\"\nversion(\"intent/2\") = \"0\"");
    let op = format!("put intent/2 {id}-2-{service}");
    successor.txn(run, "request", &guard, &op, true)?;
    successor.txn(run, "duplicate-request", &guard, &op, false)?;
    decide(run, &arbiter, "premature", &id, 2, service, false)?;
    held(run, &disk, service, "live-custody")?;
    let first = progress(run, service, &id, 1, before)?;
    old.crash(run)?;
    decide(run, &arbiter, "unconfirmed", &id, 2, service, false)?;
    // Transfer both real resources to a new stopped VM before publishing
    // the witness. An old PID, missing heartbeat or free port is insufficient.
    let mut new = Machine::prepare(run, &store, "beta", Some((&disk, service)))?;
    held(run, &disk, service, "new-custody")?;
    ensure!(
        new.monitor.call("query-status", json!({}))?["status"] == "prelaunch",
        "early activation"
    );
    let mut pending = None;
    for (index, key) in order.into_iter().enumerate() {
        let proof = if key == "storage" {
            let blocks = new.monitor.call("query-block", json!({}))?;
            fs::write(
                run.dir.join("beta-block.json"),
                serde_json::to_vec(&blocks)?,
            )?;
            ensure!(
                blocks.as_array().is_some_and(|list| list.len() == 1
                    && list[0]["device"] == "volume"
                    && list[0]["inserted"]["ro"] == false
                    && list[0]["inserted"]["file"] == disk.to_string_lossy().as_ref()),
                "wrong destination disk"
            );
            format!("{id}-1-beta")
        } else {
            let listeners = new.monitor.call(
                "human-monitor-command",
                json!({"command-line":"info usernet"}),
            )?;
            let lines = listeners.as_str().context("missing listener report")?;
            fs::write(run.dir.join("beta-net.txt"), lines)?;
            ensure!(forwarded(lines, service), "wrong destination listener");
            format!("{id}-1-beta-{service}")
        };
        let condition = format!("value(\"owner\") = \"{id}-1\"\nversion(\"{key}\") = \"0\"");
        let write = format!("put {key} {proof}");
        for expected in [true, false] {
            store.transition_as(
                run,
                (key, store.ctl(key)),
                None,
                Some(key),
                expected,
                (&condition, &write),
            )?;
        }
        if index == 0 {
            decide(run, &arbiter, "partial", &id, 2, service, false)?;
            successor.crash(run)?;
            output(
                store
                    .ctl("root")
                    .args(["user", "revoke-role", "successor", "successor"]),
            )?;
            roles::deny(run, &store, "successor", &["put", "intent/2", "replay"])?;
            let retired = lose_leader(run, &mut store)?;
            let mut worker = run.launch_query(
                arbiter
                    .tunnel()
                    .arg(format!("/bin/aos-owner {id} 2 {service} await")),
                "transfer",
            )?;
            let start = Instant::now();
            while fs::read_to_string(run.dir.join("transfer.log"))? != "ownership pending\n" {
                ensure!(
                    worker.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(12),
                    "arbiter failed to wait"
                );
                std::thread::sleep(Duration::from_millis(50));
            }
            run.event(json!({"phase":"pending","controllers":0,"role":"arbiter"}))?;
            pending = Some((worker, retired));
        }
    }
    ensure!(
        new.monitor.call("query-status", json!({}))?["status"] == "prelaunch",
        "activation before transfer"
    );
    let (mut worker, retired) = pending.context("no arbiter")?;
    worker.finish(30)?;
    ensure!(
        fs::read_to_string(run.dir.join("transfer.log"))?
            == "ownership pending\nownership committed\n",
        "unconfirmed arbiter decision"
    );
    run.event(json!({"transaction":"transfer","role":"arbiter","applied":true}))?;
    decide(run, &arbiter, "replay", &id, 2, service, false)?;
    verify_voters(run, &arbiter, &id, 2, Some(retired))?;
    new.resume(run)?;
    launch(run, &new, &id, 2, service, false)?;
    let last = progress(run, service, &id, 2, first + 2)?;
    new.monitor.quit(&mut new.process)?;
    arbiter.monitor.quit(&mut arbiter.process)?;
    let (one, two) = history(&fs::read(&disk)?, &id, first, last)?;
    run.event(
        json!({"phase":"verified","source":one,"destination":two,"volume":sha256_file(&disk)?}),
    )?;
    Ok(
        json!({"first_witness":first_key,"instance":id,"source":one,"destination":two,"service":service,"scope":"single Linux hypervisor, private management VMs and directsync disk"}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_forward() {
        let sockets =
            "0: 0300007F:094D unused 0A\n1: 0100007F:094B unused 0A\n2: 0200007F:094C unused 0A\n";
        assert!(exact_listeners(sockets));
        assert!(!exact_listeners(&sockets.replace("0200007F", "0100007F")));
        assert!(!exact_listeners(&format!(
            "{sockets}3: 00000000:094B unused 0A"
        )));
        assert!(!exact_listeners(&format!(
            "{sockets}3: 00000000000000000000000000000000:094B unused 0A"
        )));
        let line = " TCP[HOST_FORWARD] 14 127.0.0.1 34171 10.0.3.15 8181 0 0\r\n";
        assert!(forwarded(line, 34171));
        assert!(!forwarded(line, 4171));
        assert!(!forwarded(&line.repeat(2), 34171));
        for (from, to) in [
            ("127.0.0.1", "0.0.0.0"),
            ("10.0.3.15", "10.0.2.15"),
            ("8181", "8182"),
        ] {
            assert!(!forwarded(&line.replace(from, to), 34171));
        }
    }

    #[test]
    fn durable_prefix_and_single_transition() {
        let mut disk = vec![0; 8192 * 512];
        for (i, epoch) in [1, 1, 2, 2].iter().enumerate() {
            let record = format!("aos test {epoch} {i}\n");
            disk[i * 512..i * 512 + record.len()].copy_from_slice(record.as_bytes());
        }
        assert_eq!(history(&disk, "test", 1, 3).unwrap(), (2, 2));
        assert!(history(&disk, "test", 2, 3).is_err());
        assert!(history(&disk, "test", 1, 4).is_err());
        assert!(history(&disk, "other", 1, 3).is_err());
        disk[511] = 1;
        assert!(history(&disk, "test", 1, 3).is_err());
        disk[511] = 0;
        disk[1536 + 9] = b'1';
        assert!(history(&disk, "test", 1, 3).is_err());
        disk[1536 + 9] = b'2';
        disk[1024..1536].fill(0);
        assert!(history(&disk, "test", 1, 3).is_err());
    }
}

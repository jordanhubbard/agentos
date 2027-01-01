// SPDX-License-Identifier: BSD-2-Clause
//! Dedicated storage and publication VMs. No worker has a block device,
//! public host forward, peer key, or QMP access.
use super::*;
use std::process::Stdio;
mod admission;
mod guest;
mod live;
pub(super) mod loss;
mod settlement;

const ROLES: [&str; 4] = ["alpha", "beta", "storage", "network"];
fn promote(run: &Run, links: &Links, nodes: [&Machine; 4], frozen: u32, first: u32) -> Result<u32> {
    use std::os::{fd::OwnedFd, unix::net::UnixStream};
    let (trigger, local) = UnixStream::pair()?;
    let release = if loss_child() {
        UnixStream::connect(loss::socket())?
    } else {
        local
    };
    let owner = format!("/bin/aos-owner {} 2 {}", links.id, links.service);
    let grant = "/bin/aos-custody wait-grant";
    let commands = [
        (
            format!("{owner} armed"),
            "armed\n",
            "ownership committed\n",
            Stdio::from(OwnedFd::from(release)),
        ),
        (
            format!("{owner} wait-start"),
            "start pending\n",
            "start permitted\n",
            Stdio::null(),
        ),
        (
            grant.to_owned(),
            "grant pending\n",
            "applied\n",
            Stdio::null(),
        ),
        (
            grant.to_owned(),
            "grant pending\n",
            "applied\n",
            Stdio::null(),
        ),
    ];
    let mut jobs = Vec::new();
    for (node, (command, initial, response, input)) in nodes.into_iter().zip(commands) {
        let label = format!("barrier-{}", node.role);
        let mut job = run.spawn_logged(
            node.tunnel().arg(command),
            &label,
            input,
            true,
            !loss_child(),
        )?;
        let log = run.dir.join(format!("{label}.log"));
        let started = Instant::now();
        while fs::read_to_string(&log)? != initial {
            ensure!(
                started.elapsed() < Duration::from_secs(6) && job.0.try_wait()?.is_none(),
                "{label} unavailable"
            );
            sleep(Duration::from_millis(30));
        }
        run.event(json!({"phase":"prepared","role":node.role,"response":initial.trim()}))?;
        jobs.push((job, label, log, format!("{initial}{response}")));
    }
    if loss_child() {
        loss::cut(
            run,
            links,
            frozen,
            first,
            nodes,
            jobs.iter().map(|j| j.0 .0.id()).collect(),
        )?;
        bail!("launcher survived");
    }
    let last = observe_without_supervisor(
        run,
        links,
        frozen,
        Some(Stdio::from(OwnedFd::from(trigger))),
        false,
    )?;
    for (mut job, label, log, expected) in jobs {
        job.finish(15)?;
        ensure!(
            fs::read_to_string(log)? == expected,
            "invalid {label} result"
        );
        run.event(json!({"phase":"confirmed","action":label,"response":expected.trim()}))?;
    }
    Ok(last)
}

pub(super) fn provision(base: &Path, home: &Path, role: &str) -> Result<()> {
    ensure!(ROLES.contains(&role), "unexpected endpoint");
    for ext in ["key", "crt"] {
        fs::copy(
            base.join(format!("{role}.data.{ext}")),
            home.join(format!("data.{ext}")),
        )?;
        fs::copy(
            base.join(format!("other.data.{ext}")),
            home.join(format!("other.{ext}")),
        )?;
    }
    for peer in ROLES {
        if matches!(role, "alpha" | "beta") != matches!(peer, "alpha" | "beta") {
            let cert = format!("{peer}.data.crt");
            fs::copy(base.join(&cert), home.join(&cert))?;
        }
    }
    Ok(())
}

pub(super) struct Links {
    dir: PathBuf,
    disk: PathBuf,
    id: String,
    service: u16,
}

// Four private Ethernet pairs. No TAP, bridge, outbound path or host port.
fn lane(role: &str, i: usize) -> Result<(bool, usize)> {
    let n = ROLES
        .iter()
        .position(|&v| v == role)
        .context("unknown role")?;
    ensure!(i < 2, "invalid lane");
    Ok((n >= 2, 1 + if n >= 2 { 2 * (n - 2) + i } else { 2 * i + n }))
}

// Read only actual QEMU listeners. Established sessions can also appear
// in the table while the SSH provisioning connection is winding down.
fn publication_port(table: &str, admin: u16, publisher: bool) -> Result<Option<u16>> {
    let mut management = false;
    let mut service = None;
    for line in table.lines().filter(|line| line.contains("HOST_FORWARD")) {
        let fields: Vec<_> = line.split_whitespace().collect();
        ensure!(
            fields.len() == 8 && fields[0] == "TCP[HOST_FORWARD]" && fields[2] == "127.0.0.1",
            "unexpected host forward"
        );
        let port = fields[3].parse::<u16>()?;
        ensure!(port != 0, "unbound host forward");
        match (fields[4], fields[5]) {
            ("10.0.2.15", "22") if !management && port == admin => management = true,
            ("10.0.3.15", "8181") if publisher && service.is_none() && port != admin => {
                service = Some(port);
            }
            _ => bail!("unexpected or duplicate listener"),
        }
    }
    ensure!(
        management && service.is_some() == publisher,
        "missing listener"
    );
    Ok(service)
}

#[test]
fn publication_requires_bound_loopback_pair() -> Result<()> {
    let ssh = " TCP[HOST_FORWARD] 10 127.0.0.1 40000 10.0.2.15 22 0 0\r\n";
    let net = " TCP[HOST_FORWARD] 12 127.0.0.1 39015 10.0.3.15 8181 0 0\r\n";
    let both = format!("{ssh}{net}");
    assert_eq!(publication_port(&both, 40000, true)?, Some(39015));
    assert_eq!(publication_port(ssh, 40000, false)?, None);
    assert!(publication_port(&both, 40000, false).is_err());
    for invalid in [
        ssh.to_owned(),
        net.to_owned(),
        format!("{both}{net}"),
        format!("{ssh}{both}"),
        both.replace("39015", "0"),
        both.replace("39015", "40000"),
        both.replace("39015", "65536"),
        both.replace("127.0.0.1", "0.0.0.0"),
        both.replace("8181", "8182"),
        both.replace("10.0.3.15", "10.0.2.15"),
        both.replace("TCP[", "UDP["),
        both.replace("8181 0 0", "8181"),
    ] {
        assert!(publication_port(&invalid, 40000, true).is_err());
    }
    Ok(())
}

impl Links {
    pub(super) fn attach(&self, cmd: &mut Command, role: &str) -> Result<()> {
        ensure!(
            !self.dir.to_string_lossy().contains(','),
            "unsafe scratch path"
        );
        for i in 0..2 {
            let (server, subnet) = lane(role, i)?;
            let path = self.dir.join(format!("link-{subnet}"));
            let mode = if server { "on" } else { "off" };
            let last = if server { 1 } else { 2 };
            cmd.args([
                "-netdev",
                &format!(
                    "stream,id=lane{i},server={mode},addr.type=unix,addr.path={}",
                    path.display()
                ),
                "-device",
                &format!("virtio-net-pci,netdev=lane{i},mac=52:54:00:73:{subnet:02x}:{last:02x}"),
            ]);
        }
        if (guest_mode() || live_mode()) && matches!(role, "alpha" | "beta") {
            for (nr, label) in [(2, "guest-block"), (3, "guest-http")] {
                cmd.args([
                    "-chardev",
                    &format!(
                        "socket,id={label},path={},server=on,wait=off",
                        self.dir.join(role).join(label).display()
                    ),
                    "-device",
                    &format!("virtserialport,chardev={label},name={label},nr={nr}"),
                ]);
            }
        }
        if role == "storage" {
            cmd.args([
                "-drive",
                &format!(
                    "if=none,id=volume,file={},format=raw,file.locking=on,cache=directsync",
                    self.disk.display()
                ),
                "-device",
                &format!("virtio-blk-pci,drive=volume,serial={}", self.id),
            ]);
        } else if role == "network" {
            cmd.args([
                "-netdev",
                "user,id=data,net=10.0.3.0/24,restrict=on,hostfwd=tcp:127.0.0.1:0-10.0.3.15:8181",
                "-device",
                "virtio-net-pci,netdev=data,id=work,mac=52:54:00:00:01:02",
            ]);
        }
        Ok(())
    }
    fn boot(&mut self, run: &Run, store: &Cluster, role: &str) -> Result<Machine> {
        let mut m = Machine::boot(run, store, role, None, Some(self))?;
        m.resume(run)?;
        // The data services retain the only provisioned copies of their
        // role keys. Host root and lab SSH administrators remain trusted.
        let home = self.dir.join(role);
        fs::remove_dir_all(home.join("image"))?;
        for path in [
            home.join("data.key"),
            home.join("client.key"),
            self.dir.join(format!("{role}.key")),
            self.dir.join(format!("{role}.data.key")),
        ] {
            fs::remove_file(&path)?;
            ensure!(!path.try_exists()?, "provisioned key retained");
        }
        run.event(json!({"phase":"staging-removed","role":role}))?;
        let blocks = m.monitor.call("query-block", json!({}))?;
        let drives = blocks.as_array().context("block list")?;
        if role == "storage" {
            ensure!(
                drives.len() == 1
                    && drives[0]["device"] == "volume"
                    && drives[0]["inserted"]["file"] == self.disk.to_string_lossy().as_ref()
                    && drives[0]["inserted"]["ro"] == false,
                "wrong disk"
            );
        } else {
            ensure!(drives.is_empty(), "unexpected disk");
        }
        let net = m.monitor.call(
            "human-monitor-command",
            json!({"command-line":"info usernet"}),
        )?;
        let lines = net.as_str().context("listeners")?;
        if let Some(port) = publication_port(lines, m.admin, role == "network")? {
            ensure!(self.service == 0, "publisher already bound");
            self.service = port;
            run.event(json!({"phase":"publisher-bound","port":port,"admin":m.admin}))?;
        }
        for i in 0..2 {
            let (server, subnet) = lane(role, i)?;
            let last = if server { 1 } else { 2 };
            run.step(
                &format!("{role}-link-{i}"),
                m.ssh().arg(format!(
                    "ifconfig eth{} 10.73.{subnet}.{last} netmask 255.255.255.0 up",
                    i + 1
                )),
                15,
            )?;
        }
        if role == "network" {
            run.step(
                "public",
                m.ssh()
                    .arg("ifconfig eth3 10.0.3.15 netmask 255.255.255.0 up"),
                15,
            )?;
        }
        run.event(
            json!({"phase":"devices","role":role,"disks":drives.len(),"publisher":role=="network"}),
        )?;
        Ok(m)
    }
}

// Echo only the single outstanding challenge through the pinned SSH
// transport. The pipe carries no management commands or data requests.
fn watch_resource(run: &Run, node: &Machine) -> Result<Process> {
    let (input, output) = std::io::pipe()?;
    let mut cmd = node.ssh();
    cmd.arg("/bin/aos-custody watch")
        .process_group(0)
        .stdin(input)
        .stdout(output)
        .stderr(File::create(
            run.dir.join(format!("{}-watch.stderr", node.role)),
        )?);
    crate::cmd_test::bind_to_launcher(&mut cmd);
    let mut child = Process(cmd.spawn()?);
    drop(cmd);
    rpc_via(run, node, node.ssh(), "watch-ready", "8", "watching")?;
    ensure!(child.0.try_wait()?.is_none(), "management watch exited");
    Ok(child)
}

fn rpc(run: &Run, node: &Machine, label: &str, args: &str, expected: &str) -> Result<()> {
    rpc_via(run, node, node.tunnel(), label, args, expected)
}

fn rpc_via(
    run: &Run,
    node: &Machine,
    mut ssh: Command,
    label: &str,
    args: &str,
    expected: &str,
) -> Result<()> {
    let name = format!("{}-{label}", node.role);
    let mut process = run.launch_query(ssh.arg(format!("/bin/aos-custody {args}")), &name)?;
    process.finish(18).with_context(|| name.clone())?;
    let response = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    ensure!(
        response == format!("{expected}\n"),
        "unexpected {name} reply {response}"
    );
    run.event(json!({"role":node.role,"action":label,"response":expected}))
}

fn status(run: &Run, node: &Machine, label: &str) -> Result<[u32; 5]> {
    read_status(run, node.ssh(), &node.role, label)
}
fn read_status(run: &Run, mut ssh: Command, role: &str, label: &str) -> Result<[u32; 5]> {
    let name = format!("{role}-{label}");
    let mut process = run.launch_query(ssh.arg("/bin/aos-custody 3"), &name)?;
    process.finish(12)?;
    let response = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    let [active, next, old, new, bad]: [u32; 5] = response
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .ok()
        .context("invalid resource status")?;
    run.event(json!({"role":role,"phase":label,"active":active,"next":next,"old_refused":old,"new_refused":new,"tls_rejected":bad}))?;
    Ok([active, next, old, new, bad])
}

// The observer can release one preconfigured decision only after Linux reports the supervisor stopped.
fn observe_without_supervisor(
    run: &Run,
    links: &Links,
    after: u32,
    trigger: Option<Stdio>,
    quarantine: bool,
) -> Result<u32> {
    let mut program = Command::new(links.dir.join("observer"));
    program
        .env_clear()
        .arg(std::process::id().to_string())
        .arg(&links.id)
        .arg(links.service.to_string());
    let phase = if quarantine {
        program.arg("quarantine");
        "settlement-pause"
    } else if trigger.is_some() {
        program.arg("barrier");
        "promotion"
    } else {
        "independent-read"
    };
    let mut child = run.launch_input(
        &mut program,
        phase,
        trigger.unwrap_or_else(Stdio::null),
        true,
    )?;
    let log = run.dir.join(format!("{phase}.log"));
    let started = Instant::now();
    while fs::read_to_string(&log)? != "ready\n" {
        ensure!(
            started.elapsed() < Duration::from_secs(3) && child.0.try_wait()?.is_none(),
            "observer unavailable"
        );
        sleep(Duration::from_millis(10));
    }
    // Only the disposable worker stops itself. The helper has
    // armed a SIGCONT watchdog against the original parent pidfd.
    ensure!(unsafe { libc::raise(libc::SIGSTOP) } == 0, "worker stop");
    child.finish(15)?;
    let text = fs::read_to_string(log)?;
    if quarantine {
        ensure!(text == "ready\nstopped withheld\n");
        run.event(json!({"phase":"supervisor-stopped","window":phase,"publication":false}))?;
        return Ok(after);
    }
    let mut words = text.split_whitespace();
    ensure!(
        words.next() == Some("ready") && words.next() == Some("stopped"),
        "observer state"
    );
    let first: u32 = words.next().context("first receipt")?.parse()?;
    let last: u32 = words.next().context("last receipt")?.parse()?;
    ensure!(
        first >= after
            && first < 8192
            && last >= first + 6
            && last < 8192
            && words.next().is_none(),
        "missing independent progress"
    );
    run.event(json!({"phase":"supervisor-stopped","window":phase,"first":first,"last":last}))?;
    Ok(last)
}

pub(super) fn test(run: &Run, mut store: Cluster, disk: &Path, order: [&str; 2]) -> Result<Value> {
    let id = store.instance.clone();
    let mut links = Links {
        dir: store.private.path().to_owned(),
        disk: disk.to_owned(),
        service: 0,
        id: id.clone(),
    };
    run.step(
        "build-observer",
        Command::new("make")
            .args(["-C", "tools/management", "custody-observer"])
            .env("MGMT_OUT", &links.dir),
        30,
    )?;
    for role in ROLES.into_iter().chain(["other"]) {
        credentials(run, &links.dir, &format!("{role}.data"))?;
    }
    roles::deny(run, &store, "network", &["put", "grant/storage/1", "wrong"])?;
    roles::deny(run, &store, "storage", &["put", "grant/network/1", "wrong"])?;
    if live_mode() {
        for (user, peer) in [("network", "storage"), ("storage", "network")] {
            for prefix in ["grant", "settle"] {
                roles::deny(
                    run,
                    &store,
                    user,
                    &["put", &format!("{prefix}/{peer}/2"), "wrong"],
                )?;
            }
        }
    }
    let mut storage = links.boot(run, &store, "storage")?;
    let mut network = links.boot(run, &store, "network")?;
    let service = links.service;
    held(run, disk, service, "independent-resources")?;
    let mut watches = Vec::new();
    let mut voters = Vec::new();
    for node in [&storage, &network] {
        let mut ssh = if live_mode() {
            node.tunnel()
        } else {
            node.ssh()
        };
        run.step(
            &format!("{}-serve", node.role),
            ssh.arg(format!("/bin/aos-custody {} {id} {service}", node.role)),
            15,
        )?;
        if live_mode() {
            // Separate reverse listeners keep the linearizable read
            // independent of both SSH echo and transaction connections.
            let mut cmd = node.ssh();
            cmd.args(["-o", "ExitOnForwardFailure=yes"]);
            for (i, port) in node.voters.iter().enumerate() {
                cmd.arg("-R").arg(format!(
                    "{0}:{1}:{0}:{port}",
                    transport::address(i),
                    2479 + i
                ));
            }
            voters.push(run.launch_query(
                cmd.arg(format!("/bin/aos-custody quorum-watch {id}")),
                &format!("{}-quorum", node.role),
            )?);
            watches.push(watch_resource(run, node)?);
        }
    }
    let mut old = links.boot(run, &store, "alpha")?;
    let mut new = links.boot(run, &store, "beta")?;
    rpc(
        run,
        &new,
        "foreign",
        &format!("wrong {id} 2"),
        "wrong certificate refused",
    )?;
    rpc(
        run,
        &new,
        "early",
        &format!("denied {id} 2"),
        "inactive refused",
    )?;
    for node in [&storage, &network] {
        let [active, next, _, denied, bad] = status(run, node, "initial")?;
        ensure!(
            active == 0 && next == 0 && denied == 1 && bad >= 1,
            "inactive server accepted traffic"
        );
    }
    let mut arbiter = Machine::prepare(run, &store, "arbiter", None)?;
    arbiter.resume(run)?;
    let mut controller = Machine::prepare(run, &store, "controller", None)?;
    controller.resume(run)?;
    controller.txn(
        run,
        "propose",
        "version(\"intent/1\") = \"0\"",
        &format!("put intent/1 {id}-1-{service}"),
        true,
    )?;
    decide(run, &arbiter, "place", &id, 1, service, true)?;
    verify_voters(run, &arbiter, &id, 1, None)?;
    rpc(run, &storage, "no-start", "1", "refused")?;
    launch(run, &old, &id, 1, service, true)?;
    for node in [&network, &storage] {
        rpc(run, node, "activate", "1", "applied")?;
        rpc(run, node, "duplicate", "1", "refused")?;
    }
    let before = progress(run, service, &id, 1, 0)?;
    let mut source = if guest_mode() && loss_child() {
        loss::request_source(&links)?;
        None
    } else if guest_mode() {
        Some(guest::Board::boot(run, &links, 1)?)
    } else {
        None
    };
    old.monitor
        .call("set_link", json!({"name":"management","up":false}))?;
    let check = probe(old.ssh().env("LC_ALL", "C").arg("true"))?;
    let reason = String::from_utf8(check.stderr)?;
    ensure!(
        check.status.code() == Some(255)
            && ["timed out", "Connection closed", "Connection reset"]
                .iter()
                .any(|s| reason.contains(s)),
        "partition not confirmed"
    );
    run.event(json!({"phase":"management-partition","role":"alpha"}))?;
    controller.crash(run)?;
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "controller", "controller"]),
    )?;
    let mut successor = Machine::prepare(run, &store, "successor", None)?;
    successor.resume(run)?;
    successor.txn(
        run,
        "request",
        &format!("value(\"owner\") = \"{id}-1\"\nversion(\"intent/2\") = \"0\""),
        &format!("put intent/2 {id}-2-{service}"),
        true,
    )?;
    decide(run, &arbiter, "premature", &id, 2, service, false)?;
    let first = progress(run, service, &id, 1, before)?;
    let (mut transfer, frozen, promoted, retired) = if live_mode() {
        rpc(
            run,
            &new,
            "before-decision",
            &format!("denied {id} 2"),
            "inactive refused",
        )?;
        successor.crash(run)?;
        output(
            store
                .ctl("root")
                .args(["user", "revoke-role", "successor", "successor"]),
        )?;
        let election = Instant::now();
        let retired = lose_leader(run, &mut store)?;
        run.event(json!({"phase":"leader-replaced","elapsed_us":election.elapsed().as_micros()}))?;
        if let Some(report) = admission::check(run, [&storage, &network], &mut voters, order[0])? {
            return Ok(report);
        }
        match live::transfer(
            run,
            &links,
            &store,
            [&storage, &network, &new],
            &mut arbiter,
            order[0],
        )? {
            live::Transfer::Granted(child, frozen, promoted) => {
                (Some(child), frozen, promoted, Some(retired))
            }
            live::Transfer::Interrupted(child, fault, delayed) => {
                if fault == "volume" {
                    decide(run, &arbiter, "quarantine-replay", &id, 2, service, false)?;
                }
                if !matches!(fault.as_str(), "observed" | "uncertain" | "unretired") {
                    arbiter.crash(run)?;
                }
                if fault == "unretired" {
                    live::check_sealed(run, &links, [&storage, &network], &new)?;
                } else if fault == "volume" {
                    live::check_quarantine(run, &links, &store, [&storage, &network], &new)?;
                } else if let Some(role) = fault.strip_prefix("voter-") {
                    let i = ROLES[2..]
                        .iter()
                        .position(|r| *r == role)
                        .context("unknown voter route")?;
                    live::voter_loss(
                        run,
                        &links,
                        &store,
                        [&storage, &network],
                        &new,
                        i,
                        &mut voters[i],
                    )?;
                } else if let Some(role) = live::replacement_role(&fault) {
                    live::replace(
                        run,
                        &links,
                        &store,
                        [&mut storage, &mut network],
                        &mut old,
                        &new,
                        role,
                        fault.starts_with("reboot-"),
                    )?;
                } else if matches!(fault.as_str(), "retire" | "observed" | "uncertain")
                    || fault.starts_with("missing-")
                    || fault.starts_with("partition-")
                    || fault.starts_with("isolate-")
                    || delayed.is_some()
                {
                    live::retire(
                        run,
                        &links,
                        &store,
                        [&mut storage, &mut network],
                        &new,
                        delayed,
                        &fault,
                    )?;
                }
                let report =
                    live::interrupted(run, &links, &store, [&storage, &network], child, &fault)?;
                for node in [&mut old, &mut new, &mut network, &mut storage] {
                    node.monitor.quit(&mut node.process)?;
                }
                use sha2::{Digest, Sha256};
                let hash = format!("{:x}", Sha256::digest(&fs::read(disk)?[8192 * 512..]));
                ensure!(
                    report["source_sha256"] == hash,
                    "guest volume changed after interruption"
                );
                run.event(json!({"phase":"interrupted-volume","sha256":hash}))?;
                ensure!(
                    fault != "uncertain",
                    "unconfirmed grants, guest release withheld and both services closed"
                );
                if fault == "observed" {
                    ensure!(
                        std::env::var("AOS_RESOURCE_INTERRUPT").as_deref() == Ok("observe"),
                        "unexpected arbiter exit before release, grants retired"
                    );
                    ensure!(
                        arbiter.process.0.try_wait()?.and_then(|s| s.signal())
                            == Some(libc::SIGKILL),
                        "wrong injected arbiter exit"
                    );
                }
                return Ok(report);
            }
        }
    } else {
        let mut retired = None;
        for (i, key) in order.iter().enumerate() {
            let node = if *key == "storage" {
                &storage
            } else {
                &network
            };
            rpc(run, node, "withdraw", "0", "applied")?;
            rpc(run, node, "repeat-withdraw", "0", "refused")?;
            rpc(run, node, "rollback", "1", "refused")?;
            if i == 0 {
                decide(run, &arbiter, "partial", &id, 2, service, false)?;
                successor.crash(run)?;
                output(
                    store
                        .ctl("root")
                        .args(["user", "revoke-role", "successor", "successor"]),
                )?;
                retired = Some(lose_leader(run, &mut store)?);
            }
        }
        // Neither server may accept the old epoch even while the owner key
        // still points to it. The source receives no shutdown or pause command.
        let mut frozen = 0;
        for node in [&storage, &network] {
            rpc(run, node, "no-grant", "2", "refused")?;
            let [active, next, ..] = status(run, node, "sealed")?;
            ensure!(active == 0 && next > first, "resource not sealed");
            if node.role == "storage" {
                frozen = next;
            }
        }
        rpc(
            run,
            &new,
            "before-decision",
            &format!("denied {id} 2"),
            "inactive refused",
        )?;
        let promoted = promote(
            run,
            &links,
            [&arbiter, &new, &storage, &network],
            frozen,
            first,
        )?;
        (None, frozen, promoted, retired)
    };
    decide(run, &arbiter, "replay", &id, 2, service, false)?;
    verify_voters(run, &arbiter, &id, 2, retired)?;
    launch(run, &new, &id, 2, service, true)?;
    for node in [&network, &storage] {
        rpc(run, node, "duplicate-next", "2", "refused")?;
    }
    let mut migration = Value::Null;
    let fault = if live_mode() {
        std::env::var("AOS_RESOURCE_INTERRUPT").unwrap_or_default()
    } else {
        String::new()
    };
    let partial = matches!(fault.as_str(), "settle" | "confirm");
    let mut peers = Vec::new();
    if let Some(child) = transfer.as_mut() {
        child
            .finish(300)
            .context("guest transfer failed, see transfer.log")?;
        for node in [&storage, &network] {
            let counts = guest::sample(run, &links, &node.role, node.admin, "live")?;
            ensure!(
                counts[0] > 0
                    && counts[1] > 0
                    && counts[2] > 0
                    && counts[3] == 0
                    && counts[5] == 0
                    && (node.role != "storage" || counts[4] > 0 && counts[4] < counts[2]),
                "missing guest progress or stale refusal on {}",
                node.role
            );
        }
        migration = live::replay(run)?;
        peers = settlement::prepare(run, [&storage, &network], order[0], &fault)?;
    }
    let last = progress(run, service, &id, 2, promoted)?;
    arbiter.crash(run)?;
    if partial || fault == "peer" {
        settlement::snapshot(run, &links, &store, order[0], fault != "settle")?;
    }
    for (index, voter) in store.members.iter_mut().enumerate() {
        if Some(index) != retired {
            voter.0.kill()?;
            ensure!(
                voter.0.wait()?.signal() == Some(libc::SIGKILL),
                "voter survived"
            );
            run.event(json!({"phase":"voter-reaped","index":index}))?;
        }
    }
    if let Some(alpha) = source.as_mut() {
        guest::exercise(run, &links, alpha, [storage.admin, network.admin])?;
    }
    if live_mode() && !partial {
        sleep(Duration::from_millis(2500));
        for node in [&storage, &network] {
            rpc_via(
                run,
                node,
                node.ssh(),
                "paired-offline",
                "wait-pair",
                "paired",
            )?;
        }
    }
    let a = status(run, &storage, "overlap")?;
    let b = status(run, &network, "overlap")?;
    let later = observe_without_supervisor(run, &links, last, None, partial)?;
    if partial {
        settlement::quarantine(run, &links, [&storage, &network], &new)?;
    } else {
        for (node, prior) in [(&storage, a), (&network, b)] {
            let [epoch, next, denied, early, ..] = status(run, node, "continued")?;
            ensure!(
                epoch == 2 && next > prior[1] && denied > prior[2] && early == 2,
                "missing accepted or refused traffic"
            );
        }
    }
    if fault == "peer" {
        let i = usize::from(order[0] == "network");
        let client = &mut peers[i].0;
        client.kill()?;
        ensure!(client.wait()?.signal() == Some(libc::SIGKILL));
        run.event(json!({"phase":"peer-disconnected","role":order[0]}))?;
        observe_without_supervisor(run, &links, later, None, true)?;
        settlement::quarantine(run, &links, [&storage, &network], &new)?;
    }
    ensure!(
        old.monitor.call("query-status", json!({}))?["running"] == true,
        "source stopped"
    );
    held(run, disk, service, "both-running")?;
    for node in [&mut old, &mut new, &mut network, &mut storage] {
        node.monitor.quit(&mut node.process)?;
    }
    let data = fs::read(disk)?;
    let journal = if live_mode() {
        use sha2::{Digest, Sha256};
        let hash = format!("{:x}", Sha256::digest(&data[8192 * 512..]));
        ensure!(
            hash == fs::read_to_string(links.dir.join("final-volume"))?,
            "remote volume mismatch"
        );
        run.event(json!({"phase":"remote-volume","sha256":hash}))?;
        &data[..8192 * 512]
    } else if guest_mode() {
        guest::verify(run, &data, &id)?;
        &data[..8192 * 512]
    } else {
        &data
    };
    let (one, two) = history(journal, &id, first, later)?;
    ensure!(one == frozen as usize, "write after seal");
    if partial || fault == "peer" {
        let report = json!({"phase":"settlement-quarantine","fault":format!("{fault}-{}",order[0]),"owner":2,"active":0,"unresolved":["storage","network"],"instance":id,"source":one,"destination":two,"volume":sha256_file(disk)?});
        run.event(report.clone())?;
        return Ok(report);
    }
    if live_mode() {
        ensure!(
            migration["under_limit"] == true && migration["live"]["under_limit"] == true,
            "remote migration deadline missed, see transfer.json"
        );
    }
    run.event(
        json!({"phase":"verified","source":one,"destination":two,"volume":sha256_file(disk)?}),
    )?;
    Ok(
        json!({"first_witness":order[0],"instance":id,"source":one,"destination":two,"sealed":frozen,"guest_io":guest_mode(),"live_io":live_mode(),"scope":"single host, live source, separate storage and publication VMs"}),
    )
}

#[test]
fn isolated_links() {
    let mut used = std::collections::BTreeSet::new();
    for (n, node) in ["alpha", "beta"].iter().enumerate() {
        for (i, service) in ["storage", "network"].iter().enumerate() {
            let (false, id) = lane(node, i).unwrap() else {
                panic!()
            };
            assert_eq!(lane(service, n).unwrap(), (true, id));
            assert!(used.insert(id));
        }
    }
    assert!(lane("controller", 0).is_err());
}

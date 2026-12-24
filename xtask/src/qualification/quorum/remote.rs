// SPDX-License-Identifier: BSD-2-Clause
//! Single-host virtual power and storage domain. No host PID or time-based
//! lease is evidence that an old writer has lost its virtual resources.
use super::*;
use std::io::{Read, Seek};
use std::net::TcpStream;
use std::os::unix::process::ExitStatusExt;

const USERS: [&str; 7] = [
    "root",
    "controller",
    "successor",
    "storage",
    "network",
    "alpha",
    "beta",
];
fn permissions(store: &Cluster) -> Result<()> {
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
                _ => "owner",
            };
            for key in ["owner", "storage", "network", "start/1", "start/2"] {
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
    admin(&["auth", "enable"])?;
    Ok(())
}

struct Machine {
    process: Process,
    monitor: Monitor,
    admin: u16,
    voter: u16,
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
        let creds = store.private.path();
        let home = creds.join(role);
        fs::create_dir(&home)?;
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
        let mut process = run.launch(&mut cmd, &format!("{role}-vm"))?;
        let mut monitor = Monitor::open(&qmp, &mut process)?;
        ensure!(
            monitor.call("query-name", json!({}))?["name"] == role
                && monitor.call("query-status", json!({}))?["status"] == "prelaunch",
            "unexpected launch"
        );
        let voter = store.endpoints[0]
            .strip_prefix("https://127.0.0.1:")
            .context("unexpected API")?
            .parse()?;
        run.event(json!({"phase":"paused","role":role,"pid":process.0.id(),"admin":admin,"voter":voter,"initrd":sha256_file(&image.join("initrd"))?}))?;
        Ok(Self {
            process,
            monitor,
            admin,
            voter,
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
        ssh.args([
            "-o",
            "ExitOnForwardFailure=yes",
            "-R",
            &format!("127.0.0.1:2379:127.0.0.1:{}", self.voter),
        ]);
        ssh
    }
    fn txn(&self, run: &Run, name: &str, guard: &str, op: &str, expected: bool) -> Result<()> {
        let input = format!("{guard}\n\n{op}\n\nget owner\n\n");
        fs::write(run.dir.join(format!("{name}.in")), input.as_bytes())?;
        let mut file = tempfile::tempfile()?;
        file.write_all(input.as_bytes())?;
        file.rewind()?;
        let mut ssh = self.tunnel();
        ssh.arg("ETCDCTL_API=3 etcdctl --command-timeout=6s --insecure-transport=false --endpoints=https://127.0.0.1:2379 --cacert=/etc/member.crt --cert=/etc/client.crt --key=/etc/client.key txn");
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

fn fence_guard(id: &str, service: u16) -> String {
    format!("value(\"storage\") = \"{id}-1-beta\"\nvalue(\"network\") = \"{id}-1-beta-{service}\"")
}

fn launch(run: &Run, node: &Machine, id: &str, epoch: u8, service: u16) -> Result<()> {
    run.step(
        &format!("data-link-{epoch}"),
        node.ssh()
            .arg("ifconfig eth1 10.0.3.15 netmask 255.255.255.0 up"),
        15,
    )?;
    let attempt = |label: &str, token: &str, port: u16, allowed: bool| -> Result<()> {
        let name = format!("{label}-{epoch}");
        let mut child = run.launch_query(
            node.tunnel()
                .arg(format!("/bin/aos-owner {token} {epoch} {port}")),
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
        run.event(json!({"transaction":name,"role":node.role,"applied":allowed,"token":token,"service":port}))
    };
    attempt("stale", "0000000000000000", service, false)?;
    if epoch == 2 {
        attempt("wrong-port", id, service ^ 1, false)?;
    }
    attempt("permit", id, service, true)?;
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

pub(in super::super) fn test(run: &Run) -> Result<Value> {
    let id = format!(
        "{:016x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos() as u64
    );
    let mut store = Cluster::bootstrap(run, &id, false, &USERS)?;
    permissions(&store)?;
    let first_key = std::env::var("AOS_FENCE_FIRST").unwrap_or_else(|_| "storage".to_owned());
    let order = match first_key.as_str() {
        "storage" => ["storage", "network"],
        "network" => ["network", "storage"],
        _ => bail!("invalid witness order"),
    };
    for (role, key) in [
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
    File::create_new(&disk)?.set_len(8192 * 512)?;
    let service = port()?;
    let mut controller = Machine::prepare(run, &store, "controller", None)?;
    controller.resume(run)?;
    let mut old = Machine::prepare(run, &store, "alpha", Some((&disk, service)))?;
    old.resume(run)?;
    controller.txn(
        run,
        "place",
        "version(\"owner\") = \"0\"",
        &format!("put owner {id}-1"),
        true,
    )?;
    launch(run, &old, &id, 1, service)?;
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
    roles::deny(run, &store, "controller", &["put", "owner", "replay"])?;
    let mut successor = Machine::prepare(run, &store, "successor", None)?;
    successor.resume(run)?;
    let guard = format!(
        "value(\"owner\") = \"{id}-1\"\nvalue(\"start/1\") = \"{id}-1\"\n{}",
        fence_guard(&id, service)
    );
    let op = format!("put owner {id}-2");
    successor.txn(run, "premature", &guard, &op, false)?;
    held(run, &disk, service, "live-custody")?;
    let first = progress(run, service, &id, 1, before)?;
    old.crash(run)?;
    successor.txn(run, "unconfirmed", &guard, &op, false)?;
    // Transfer both real resources to a new stopped VM before publishing
    // the witness. An old PID, missing heartbeat or free port is insufficient.
    let mut new = Machine::prepare(run, &store, "beta", Some((&disk, service)))?;
    held(run, &disk, service, "new-custody")?;
    ensure!(
        new.monitor.call("query-status", json!({}))?["status"] == "prelaunch",
        "early activation"
    );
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
            successor.txn(run, "partial", &guard, &op, false)?;
        }
    }
    ensure!(
        new.monitor.call("query-status", json!({}))?["status"] == "prelaunch",
        "activation before transfer"
    );
    successor.txn(run, "transfer", &guard, &op, true)?;
    successor.txn(run, "replay", &guard, &op, false)?;
    new.resume(run)?;
    launch(run, &new, &id, 2, service)?;
    let last = progress(run, service, &id, 2, first + 2)?;
    new.monitor.quit(&mut new.process)?;
    successor.monitor.quit(&mut successor.process)?;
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

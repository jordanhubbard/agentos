//! Linux gateways receive no monitor. Only the supervisor controls QEMU.
use super::*;
pub(in super::super::super) mod guest;
mod network;
pub(in super::super::super) mod recovery;
use crate::cmd_test::{CcClient, MSG_CC_LIST_GUESTS};
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::ExitStatusExt;

const CLIENTS: [&str; 4] = ["pc-1", "arm-1", "pc-2", "arm-2"];

#[derive(serde::Serialize, serde::Deserialize)]
struct Init {
    node: String,
    token: String,
    endpoint: String,
    other_endpoint: String,
    secret: PathBuf,
    keys: PathBuf,
    managed: bool,
    io: bool,
    parent: Option<String>,
}

fn byte(link: &mut UnixStream) -> Result<u8> {
    let mut buf = [0];
    link.read_exact(&mut buf)?;
    Ok(buf[0])
}

fn running(q: &mut Monitor) -> Result<()> {
    ensure!(
        q.call("query-status", json!({}))?["running"] == true,
        "QEMU stopped"
    );
    Ok(())
}

fn progress(cc: &mut Option<CcClient>) -> Result<()> {
    if let Some(cc) = cc {
        let reply = cc.call(MSG_CC_LIST_GUESTS, 64, 0, 0, &[])?;
        ensure!(reply.mr[0] == 0, "expected empty ARM guest registry");
    }
    Ok(())
}

pub fn serve() -> Result<()> {
    // SAFETY: dup returns a new descriptor, owned only by this stream.
    let fd = unsafe { libc::fcntl(0, libc::F_DUPFD_CLOEXEC, 3) };
    ensure!(fd >= 3, "missing guardian link");
    let mut link = unsafe { UnixStream::from_raw_fd(fd) };
    link.set_read_timeout(Some(Duration::from_secs(300)))?;
    link.set_write_timeout(Some(Duration::from_secs(10)))?;
    let mut size = [0; 2];
    link.read_exact(&mut size)?;
    let mut buf = vec![0; u16::from_be_bytes(size) as usize];
    link.read_exact(&mut buf)?;
    let init: Init = serde_json::from_slice(&buf)?;
    let addr: std::net::SocketAddr = init
        .endpoint
        .strip_prefix("https://")
        .context("bad API")?
        .parse()?;
    ensure!(
        addr.ip().is_loopback()
            && matches!(init.node.as_str(), PC | ARM)
            && (!init.managed || init.node == ARM),
        "wrong gateway"
    );
    let mut sockets = Vec::new();
    for file in fs::read_dir("/proc/self/fd")? {
        let file = file?;
        if let Ok(path) = fs::read_link(file.path()) {
            if path.to_string_lossy().starts_with("socket:") {
                sockets.push(file.file_name().to_string_lossy().parse::<i32>()?);
            }
            ensure!(!path.starts_with(&init.secret), "inherited secret");
        }
    }
    sockets.sort_unstable();
    ensure!(sockets == [0, fd], "foreign inherited socket");
    supervisor::gateway_jail(&init.secret, &init.keys, addr.port())?;
    network::install()?;
    let other_addr: std::net::SocketAddr = init
        .other_endpoint
        .strip_prefix("https://")
        .context("bad second API")?
        .parse()?;
    ensure!(
        other_addr.ip().is_loopback()
            && other_addr.port() != addr.port()
            && std::net::TcpStream::connect_timeout(&other_addr, Duration::from_secs(2))
                .is_err_and(|e| e.raw_os_error() == Some(libc::EACCES)),
        "other voter reachable"
    );
    let base = format!("nodes/{}/gateway", init.node);
    let other = if init.node == ARM { PC } else { ARM };
    let ctl = || client(&init.endpoint, &init.keys, "controller");
    for key in [
        format!("nodes/{other}/gateway/request"),
        format!("{base}/permit"),
    ] {
        let res = ctl()
            .args(["put", &key, "escape"])
            .output()
            .context("launch confined etcdctl")?;
        ensure!(
            !res.status.success()
                && res.stdout.is_empty()
                && String::from_utf8(res.stderr)?.lines().last()
                    == Some("Error: etcdserver: permission denied"),
            "gateway ACL probe failed"
        );
    }
    let permit = || -> Result<String> {
        let result = ctl()
            .args(["get", &format!("{base}/permit"), "--print-value-only"])
            .output()?;
        ensure!(result.status.success(), "permit read failed");
        let mut value = String::from_utf8(result.stdout)?;
        // Remove only the separator added by etcdctl. Whitespace in a value is significant.
        ensure!(
            value.is_empty() || value.pop() == Some('\n'),
            "bad permit framing"
        );
        Ok(value)
    };
    let mut used = false;
    link.write_all(b"R")?;
    loop {
        let response = match byte(&mut link)? {
            op @ (b'B' | b'F') if !used && init.managed => {
                let permit = permit()?;
                if guest::authorized(
                    &permit,
                    &guest::scope(&init.token, init.parent.as_deref()),
                    init.io,
                )
                .is_some()
                {
                    used = true;
                    link.write_all(b"A")?;
                    ensure!(byte(&mut link)? == b'H', "missing supervisor witness");
                    if op == b'F' {
                        // SAFETY: terminate only this gateway before acknowledging creation.
                        unsafe {
                            libc::raise(libc::SIGKILL);
                        }
                        bail!("gateway survived injected crash")
                    }
                    link.write_all(b"H")?;
                    ensure!(byte(&mut link)? == b'C', "missing completion");
                    b'D'
                } else {
                    b'N'
                }
            }
            b'?' => b'R',
            b'P' if !used => {
                ensure!(
                    output(ctl().args(["put", &format!("{base}/request"), &init.token]))? == "OK",
                    "proposal failed"
                );
                b'P'
            }
            op @ (b'S' | b'X') if !used => {
                let permit = permit()?;
                if permit != init.token {
                    b'N'
                } else {
                    used = true;
                    link.write_all(b"A")?;
                    ensure!(byte(&mut link)? == b'T', "missing supervisor stop");
                    if op == b'X' {
                        // Evidence goes to the local log only. The controller
                        // must receive EOF, never a successful pause reply.
                        writeln!(std::io::stdout().lock(), "paused {}", init.token)?;
                        std::io::stdout().flush()?;
                        // SAFETY: fault injection targets only this process.
                        unsafe {
                            libc::raise(libc::SIGKILL);
                        }
                        bail!("gateway survived fault injection")
                    }
                    link.write_all(b"S")?;
                    ensure!(byte(&mut link)? == b'C', "resume confirmation absent");
                    b'R'
                }
            }
            b'Q' => return Ok(()),
            _ => b'N',
        };
        link.write_all(&[response])?;
    }
}

struct Recovery {
    id: String,
    token: String,
    digest: String,
    path: PathBuf,
}
#[derive(Clone, Copy)]
struct Predecessor<'a> {
    node: &'static str,
    user: &'static str,
    token: &'a str,
}

struct Managed {
    images: Option<[String; 2]>,
    recovery: Option<Recovery>,
    qemu: Process,
    monitor: Monitor,
    cc: Option<CcClient>,
    gateway: Process,
    link: UnixStream,
    node: &'static str,
    user: &'static str,
    token: String,
    _keys: tempfile::TempDir,
    _sockets: tempfile::TempDir,
    io: bool,
}

enum GatewayBoot<'a> {
    InstalledGuest(&'a [String; 2], Option<Recovery>),
    Pair,
    Installed,
    Guest(&'a [String; 2], bool, Option<Recovery>),
}

impl Managed {
    fn predecessor(&self) -> Predecessor<'_> {
        Predecessor {
            node: self.node,
            user: self.user,
            token: &self.token,
        }
    }
    fn start(
        run: &Run,
        store: &mut Cluster,
        input: &Path,
        node: &'static str,
        user: &'static str,
        old: Option<Predecessor<'_>>,
        boot: GatewayBoot<'_>,
    ) -> Result<Self> {
        let label = format!("gw-{user}");
        let installed = matches!(
            boot,
            GatewayBoot::Installed | GatewayBoot::InstalledGuest(..)
        );
        let pins = match boot {
            GatewayBoot::InstalledGuest(p, seed) => Some((p, true, seed)),
            GatewayBoot::Guest(p, io, seed) => Some((p, io, seed)),
            GatewayBoot::Pair | GatewayBoot::Installed => None,
        };
        let board = Board::start(
            run,
            store,
            input,
            node,
            &label,
            if old.is_some() { 2 } else { 1 },
            pins.as_ref().map_or(
                if installed {
                    ArmBoot::Installed(true)
                } else {
                    ArmBoot::Pinned(true)
                },
                |(p, io, seed)| {
                    let disk = seed.as_ref().map(|s| (s.path.clone(), s.digest.clone()));
                    if installed {
                        ArmBoot::InstalledGuest(disk)
                    } else {
                        ArmBoot::Managed((*p).clone(), *io, disk)
                    }
                },
            ),
        )?;
        let state = board.state();
        let base = format!("nodes/{node}/gateway");
        let admin = |args: &[&str]| output(store.ctl("root").args(args));
        admin(&["user", "add", user, "--no-password"])?;
        admin(&["role", "add", user])?;
        for (access, key) in [("write", "request"), ("read", "permit")] {
            admin(&[
                "role",
                "grant-permission",
                user,
                access,
                &format!("{base}/{key}"),
            ])?;
        }
        admin(&["user", "grant-role", user, user])?;
        let keys = roles::client_files(store, user)?;
        if let Some(previous) = old {
            ensure!(
                previous.node == node && previous.user != user,
                "wrong predecessor"
            );
            roles::deny(
                run,
                store,
                previous.user,
                &["put", &format!("{base}/request"), &board.incarnation],
            )?;
            roles::deny(
                run,
                store,
                previous.user,
                &["get", &format!("{base}/permit")],
            )?;
        }
        board.propose(run, store, old.map(|p| p.token), true)?;
        let (qemu, mut q, sockets) = board.live;
        let cc = if node == ARM {
            let path = sockets.path().join("cc");
            let stream = CcClient::connect_stream(&path, Instant::now() + Duration::from_secs(15))?;
            fs::remove_file(path)?;
            Some(stream)
        } else {
            None
        };
        fs::remove_file(sockets.path().join("qmp"))?;
        let init = Init {
            node: node.to_owned(),
            token: board.incarnation.clone(),
            endpoint: store.endpoints[store.index].clone(),
            other_endpoint: store.endpoints[(store.index + 1) % 3].clone(),
            secret: store.private.path().to_owned(),
            keys: keys.path().to_owned(),
            managed: pins.is_some(),
            io: pins.as_ref().is_some_and(|(_, io, _)| *io),
            parent: pins
                .as_ref()
                .and_then(|(_, _, s)| s.as_ref().map(|v| v.id.clone())),
        };
        let (mut link, rx) = UnixStream::pair()?;
        link.set_read_timeout(Some(Duration::from_secs(210)))?;
        link.set_write_timeout(Some(Duration::from_secs(10)))?;
        let mut cmd = command(std::env::current_exe()?.to_str().context("xtask path")?);
        cmd.arg("qualification-gateway");
        let mut private = Vec::new();
        for fd in
            std::iter::once(q.0.get_ref().as_raw_fd()).chain(cc.as_ref().map(AsRawFd::as_raw_fd))
        {
            // SAFETY: read flags on a live supervisor descriptor.
            let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
            ensure!(
                flags >= 0 && flags & libc::FD_CLOEXEC != 0,
                "control socket can survive exec"
            );
            let socket = fs::read_link(format!("/proc/self/fd/{fd}"))?;
            ensure!(
                socket.to_string_lossy().starts_with("socket:"),
                "invalid control socket"
            );
            private.push(socket);
        }
        let gateway = run.launch_input(&mut cmd, &label, Stdio::from(OwnedFd::from(rx)), true)?;
        drop(cmd);
        let mut cc = cc.map(|s| CcClient { stream: Some(s) });
        let data = serde_json::to_vec(&init)?;
        link.write_all(&u16::try_from(data.len())?.to_be_bytes())?;
        link.write_all(&data)?;
        ensure!(byte(&mut link)? == b'R', "gateway not ready");
        for entry in fs::read_dir(format!("/proc/{}/fd", gateway.0.id()))? {
            ensure!(
                !private.contains(&fs::read_link(entry?.path())?),
                "gateway retained supervisor socket"
            );
        }
        running(&mut q)?;
        progress(&mut cc)?;
        run.event(json!({"phase":"monitor-retained","user":user,"gateway_pid":gateway.0.id(),"gateway_qmp":false,"gateway_cc":false,"private_sockets":private.len()}))?;
        let token = board.incarnation;
        run.event(json!({"gateway":user,"pid":gateway.0.id(),"qemu":qemu.0.id(),"state":state,"token":token,"key_denials":6,"new_unix_udp_and_other_voter_denied":true,"store_denials":2,"arm_list":node==ARM}))?;
        Ok(Self {
            qemu,
            monitor: q,
            cc,
            gateway,
            link,
            node,
            user,
            token,
            _keys: keys,
            _sockets: sockets,
            io: init.io,
            images: pins.as_ref().map(|(p, _, _)| (*p).clone()),
            recovery: pins.and_then(|(_, _, s)| s),
        })
    }

    fn check(&mut self, op: u8, expected: u8) -> Result<()> {
        self.link.write_all(&[op])?;
        ensure!(byte(&mut self.link)? == expected, "wrong gateway response");
        if op == b'?' || (op == b'C' && expected == b'R') {
            progress(&mut self.cc)?;
            running(&mut self.monitor)?;
        }
        Ok(())
    }

    fn pause(&mut self, run: &Run, store: &mut Cluster, crash: bool) -> Result<()> {
        self.check(b'!', b'N')?;
        self.check(b'T', b'N')?;
        self.check(b'C', b'N')?;
        self.check(b'S', b'N')?;
        self.check(b'P', b'P')?;
        let state = format!("nodes/{}/state", self.node);
        let base = format!("nodes/{}/gateway", self.node);
        let token = &self.token;
        let consume = format!(
            r#"value("{state}") = "{token}"
value("{base}/permit") = "{token}"
value("nodes/issued/{token}") = "pause"
version("nodes/consumed/{token}") = "0""#
        );
        let claim = format!("put nodes/consumed/{token} pause");
        store.transition(run, Some(token), Some("consume"), false, &consume, &claim)?;
        let guard=format!("value(\"{state}\") = \"{token}\"\nvalue(\"{base}/request\") = \"{token}\"\nversion(\"nodes/issued/{token}\") = \"0\"");
        let op = format!(
            "put {base}/permit {token}\nput nodes/issued/{token} pause\ndel {base}/request"
        );
        for permitted in [true, false] {
            store.transition(run, Some(token), Some("pause"), permitted, &guard, &op)?;
        }
        // No worker response can select an operation or a target. Only
        // this supervisor path, after a fresh store decision, can stop it.
        self.link.write_all(if crash { b"X" } else { b"S" })?;
        ensure!(
            byte(&mut self.link)? == b'A',
            "gateway did not acknowledge permit"
        );
        for permitted in [true, false] {
            store.transition(
                run,
                Some(token),
                Some("consume"),
                permitted,
                &consume,
                &claim,
            )?;
        }
        running(&mut self.monitor)?;
        self.monitor.call("stop", json!({}))?;
        let paused = self.monitor.call("query-status", json!({}))?;
        ensure!(
            paused["status"] == "paused" && paused["running"] == false,
            "supervisor failed to stop board"
        );
        run.event(json!({"phase":"supervised-pause","user":self.user,"token":token,"status":paused,"replay_denied":true}))?;
        self.link.write_all(b"T")?;
        if crash {
            ensure!(self.link.read(&mut [0])? == 0, "unexpected pause receipt");
            ensure!(
                self.gateway.0.wait()?.signal() == Some(libc::SIGKILL)
                    && self.qemu.0.try_wait()?.is_none()
                    && self.monitor.call("query-status", json!({}))?["status"] == "paused"
                    && fs::read_to_string(run.dir.join(format!("gw-{}.log", self.user)))?
                        == format!("paused {}\n", self.token),
                "gateway loss not isolated"
            );
            run.event(
                json!({"lost_gateway":self.user,"board_still_live":true,"pause_receipt":false}),
            )?;
        } else {
            ensure!(byte(&mut self.link)? == b'S', "pause confirmation absent");
            self.monitor.call("cont", json!({}))?;
            running(&mut self.monitor)?;
            self.check(b'C', b'R')?;
            self.check(b'S', b'N')?;
            run.event(json!({"resumed":self.user,"replay_denied":true,"arm_list":self.node==ARM}))?;
        }
        run.event(json!({"pause_trial":self.user,"before_grant_denied":true,"invalid_denied":true,"interrupt":crash}))
    }

    fn retire(&mut self, run: &Run, store: &mut Cluster) -> Result<()> {
        self.fence(run, store, None)
    }
    fn fence(&mut self, run: &Run, store: &mut Cluster, job: Option<&str>) -> Result<()> {
        if self.gateway.0.try_wait()?.is_none() {
            self.link.write_all(b"Q")?;
            self.gateway.finish(10)?;
            self.monitor.quit(&mut self.qemu)?;
        } else {
            self.qemu.0.kill()?;
            ensure!(
                self.qemu.0.wait()?.signal() == Some(libc::SIGKILL),
                "failed emulator fence"
            );
        }
        output(
            store
                .ctl("root")
                .args(["user", "revoke-role", self.user, self.user]),
        )?;
        let token = &self.token;
        let state = format!("nodes/{}/state", self.node);
        let decision = job.unwrap_or(token);
        let permit = format!("nodes/{}/gateway/permit", self.node);
        store.transition(
            run,
            Some(token),
            Some("retired"),
            true,
            &format!("value(\"{state}\") = \"{token}\"\nvalue(\"{permit}\") = \"{decision}\""),
            &format!("put {state} retired-{token}\ndel {permit}"),
        )?;
        run.event(json!({"reaped_and_revoked":self.user}))
    }
}

pub(in super::super::super) fn test(run: &Run) -> Result<Value> {
    let (input, disks) = inputs(run, None)?;
    let boot = || {
        if disks.is_some() {
            GatewayBoot::Installed
        } else {
            GatewayBoot::Pair
        }
    };
    let mut store = bootstrap(run, &CLIENTS)?;
    if disks.is_some() {
        enrollment::provision(run, &store, &input)?;
    }
    let mut pc = Managed::start(run, &mut store, &input, PC, "pc-1", None, boot())?;
    let mut arm = Managed::start(run, &mut store, &input, ARM, "arm-1", None, boot())?;
    pc.pause(run, &mut store, true)?;
    arm.check(b'?', b'R')?;
    run.event(json!({"survivor":arm.user,"arm_list":true}))?;
    pc.retire(run, &mut store)?;
    let mut pc = Managed::start(
        run,
        &mut store,
        &input,
        PC,
        "pc-2",
        Some(pc.predecessor()),
        boot(),
    )?;
    arm.pause(run, &mut store, true)?;
    pc.check(b'?', b'R')?;
    run.event(json!({"survivor":pc.user,"qmp_running":true}))?;
    arm.retire(run, &mut store)?;
    let mut arm = Managed::start(
        run,
        &mut store,
        &input,
        ARM,
        "arm-2",
        Some(arm.predecessor()),
        boot(),
    )?;
    for board in [&mut pc, &mut arm] {
        board.pause(run, &mut store, false)?;
    }
    for board in [&mut pc, &mut arm] {
        board.retire(run, &mut store)?;
    }
    if let Some(d) = disks.as_ref() {
        d.check(run)?;
    }
    Ok(
        json!({"installed_disks":disks.is_some(),"gateways":4,"killed":2,"rotations":2,"lost_commands_retried":false,"physical":false}),
    )
}

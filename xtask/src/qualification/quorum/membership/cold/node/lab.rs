use super::*;
use crate::cmd_test::qualification::cleanup::{children, pin, subreaper};
use std::os::fd::AsRawFd;
use std::os::unix::process::ExitStatusExt;
mod rotation;

impl Init {
    fn principal(&self) -> String {
        if self.rotated {
            format!("{}-next", self.node)
        } else {
            self.node.clone()
        }
    }
}

struct Agent {
    child: Process,
    _scratch: tempfile::TempDir,
    token: String,
    seq: u32,
    init: Init,
}

fn start(run: &Run, init: &Init, label: &str) -> Result<Agent> {
    let scratch = private_dir().tempdir()?;
    let mut init = init.clone();
    init.evidence = run.dir.join(label);
    fs::create_dir(&init.evidence)?;
    fs::copy(
        init.secret.join("member.crt"),
        scratch.path().join("member.crt"),
    )?;
    for ext in ["key", "crt"] {
        fs::copy(
            init.secret.join(format!("{}.{ext}", init.principal())),
            scratch.path().join(format!("{}.{ext}", init.node)),
        )?;
    }
    let mut f = tempfile::tempfile()?;
    serde_json::to_writer(&mut f, &init)?;
    f.rewind()?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.env_clear()
        .env("PATH", std::env::var_os("PATH").context("PATH")?)
        .env("TMPDIR", scratch.path())
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .arg("qualification-installed-node");
    let child = run.launch_input(&mut cmd, label, f.into(), true)?;
    Ok(Agent {
        child,
        _scratch: scratch,
        token: String::new(),
        seq: 0,
        init,
    })
}

fn reject(run: &Run, init: &Init, label: &str) -> Result<()> {
    let mut agent = start(run, init, label)?;
    agent.child.finish(90)?;
    let log = fs::read_to_string(agent.init.evidence.join("events.jsonl"))?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        rows.iter().any(|r| r["event"]["admission"] == "refused")
            && rows.iter().all(|r| r["event"]["boot"].is_null())
            && !agent.init.evidence.join(&init.node).try_exists()?,
        "unexpected duplicate boot"
    );
    run.event(json!({"refused":label,"node":init.node,"nonce":init.nonce}))
}

fn admit(
    run: &Run,
    store: &mut Cluster,
    init: &mut Init,
    predecessor: Option<&str>,
    label: &str,
) -> Result<Agent> {
    let name = &init.node;
    let state = state(name);
    let proposal = reply(name);
    init.nonce = output(command("openssl").args(["rand", "-hex", "16"]))?;
    ensure!(valid_nonce(&init.nonce), "bad admission id");
    let claim = format!("starting-{}", init.nonce);
    let prior = match predecessor {
        Some(token) => equal(&state, &format!("retired-{token}")),
        None => format!("version(\"{state}\") = \"0\""),
    };
    let once = format!("nodes/used/{}", init.nonce);
    store.transition(
        run,
        predecessor,
        Some(&claim),
        true,
        &format!("{prior}\nversion(\"{once}\") = \"0\"\nversion(\"{proposal}\") = \"0\""),
        &format!("put {state} {claim}\nput {once} {name}"),
    )?;
    let mut agent = start(run, init, label)?;
    let deadline = Instant::now() + Duration::from_secs(150);
    let token = loop {
        let value = get(store, &proposal)?;
        if !value.is_empty() && value != claim {
            break value;
        }
        ensure!(
            agent.child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "admission failed for {label}"
        );
        sleep(Duration::from_millis(150));
    };
    let identity = certificate(&init.secret, &init.principal())?;
    ensure!(
        token
            .strip_prefix(&format!("{identity}-1-"))
            .is_some_and(valid_nonce),
        "invalid incarnation"
    );
    let enrolled = format!("enrollment/{name}");
    let expected = format!(
        "v1-{name}-{identity}-{}",
        enrollment::media(&init.media, name)?
    );
    let checks = [
        equal(&state, &claim),
        equal(&proposal, &token),
        equal(&enrolled, &expected),
        format!("mod(\"{enrolled}\") = \"{}\"", init.revision),
        format!("version(\"nodes/seen/{token}\") = \"0\""),
    ];
    store.transition(
        run,
        Some(&claim),
        Some(&token),
        true,
        &checks.join("\n"),
        &format!("put {state} {token}\nput nodes/seen/{token} {name}"),
    )?;
    agent.token = token;
    agent.action(run, store, false)?;
    Ok(agent)
}

impl Agent {
    fn action(&mut self, run: &Run, store: &mut Cluster, stop: bool) -> Result<()> {
        let name = &self.init.node;
        self.seq += 1;
        let value = request(&self.token, self.seq, stop);
        let key = control(name);
        store.transition(
            run,
            Some(&self.token),
            Some(&value),
            true,
            &equal(&state(name), &self.token),
            &format!("put {key} {value}"),
        )?;
        let deadline = Instant::now() + Duration::from_secs(25);
        let receipt = format!("done-{value}");
        while get(store, &reply(name))? != receipt {
            ensure!(Instant::now() < deadline, "missing response for {name}");
            sleep(Duration::from_millis(100));
        }
        run.event(json!({"ack":value,"node":name,"worker":self.child.0.id()}))?;
        if stop {
            self.child.finish(20)?;
            self.retire(run, store, "drain")
        } else {
            ensure!(self.child.0.try_wait()?.is_none(), "lost worker");
            Ok(())
        }
    }

    fn retire(&self, run: &Run, store: &mut Cluster, reason: &str) -> Result<()> {
        let name = &self.init.node;
        let state = state(name);
        let token = &self.token;
        let mark = format!("nodes/fenced/{token}");
        let receipt = format!("done-{}", request(token, self.seq, reason == "drain"));
        let guards = [
            equal(&state, token),
            equal(&reply(name), &receipt),
            format!("version(\"{mark}\") = \"0\""),
        ];
        store.transition(
            run,
            Some(token),
            Some("retired"),
            true,
            &guards.join("\n"),
            &format!(
                "put {state} retired-{token}\nput {mark} {reason}\ndel {}\ndel {}",
                control(name),
                reply(name)
            ),
        )?;
        ensure!(
            get(store, &mark)? == reason
                && prior(store, "controller", name)?.as_ref() == Some(token),
            "retirement lost"
        );
        Ok(())
    }
}

// Pin the sole emulator before killing our worker. Only an adopted,
// signalled child with the same kernel handle can authorize retirement.
fn lose_worker(run: &Run, agent: &mut Agent) -> Result<()> {
    let worker = agent.child.0.id();
    let deadline = Instant::now() + Duration::from_secs(10);
    let (pid, handle) = loop {
        ensure!(
            agent.child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "missing emulator process"
        );
        let ids = children(worker.try_into()?)?;
        if let [pid] = ids[..] {
            let handle = pin(pid)?;
            if fs::read_link(format!("/proc/{pid}/exe"))?.ends_with(if agent.init.node == ARM {
                "qemu-system-aarch64"
            } else {
                "qemu-system-x86_64"
            }) && children(worker.try_into()?)? == ids
            {
                break (pid, handle);
            }
        }
        sleep(Duration::from_millis(10));
    };
    agent.child.0.kill()?;
    ensure!(
        agent.child.0.wait()?.signal() == Some(libc::SIGKILL),
        "missed worker loss"
    );
    let mut poll = libc::pollfd {
        fd: handle.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: the process descriptor remains owned through this wait.
    ensure!(
        unsafe { libc::poll(&mut poll, 1, 10000) } == 1 && poll.revents == libc::POLLIN,
        "missing emulator exit"
    );
    let mut status = 0;
    // SAFETY: wait for this one child with writable status storage.
    ensure!(
        unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } == pid
            && libc::WIFSIGNALED(status)
            && libc::WTERMSIG(status) == libc::SIGKILL,
        "missing emulator child status"
    );
    run.event(json!({"killed":worker,"reaped":pid,"node":agent.init.node,"signal":"SIGKILL","instance":agent.token}))
}

fn configure(
    run: &Run,
    store: &Cluster,
    input: &Path,
    name: &str,
    other: &str,
    revision: u64,
) -> Result<Init> {
    for (key, rights) in [
        (control(name), "read"),
        (reply(name), "readwrite"),
        (format!("enrollment/{name}"), "read"),
    ] {
        output(
            store
                .ctl("root")
                .args(["role", "grant-permission", name, rights, &key]),
        )?;
    }
    roles::deny(run, store, name, &["put", &control(name), "forced"])?;
    roles::deny(run, store, name, &["get", &control(other)])?;
    roles::deny(run, store, name, &["get", &reply(other)])?;
    roles::deny(run, store, name, &["put", &reply(other), "forced"])?;
    roles::deny(run, store, name, &["put", &state(name), "forced"])?;
    let media = input.join(name);
    fs::create_dir(&media)?;
    for file in if name == PC {
        &["pc99.raw"][..]
    } else {
        &["armvirt.raw", "armvirt.bin"][..]
    } {
        fs::hard_link(input.join(file), media.join(file))?;
    }
    let peer_disk = input.join(format!("{other}.raw"));
    ensure!(peer_disk.is_file(), "peer media absent");
    Ok(Init {
        node: name.into(),
        rotated: false,
        endpoint: store.endpoints[0].clone(),
        nonce: String::new(),
        revision,
        secret: store.private.path().to_owned(),
        media,
        peer_disk,
        evidence: PathBuf::new(),
    })
}

pub(in super::super::super::super::super) fn test(run: &Run) -> Result<Value> {
    subreaper()?;
    let (input, disks) = inputs(run, None)?;
    let disks = disks.context("installed disks required")?;
    let mut store = bootstrap(run, &["pc99-next", "armvirt-next"])?;
    enrollment::provision(run, &store, &input)?;
    let rev = revisions(&store)?;
    let mut pc_init = configure(run, &store, &input, PC, ARM, rev[0])?;
    let mut arm_init = configure(run, &store, &input, ARM, PC, rev[1])?;
    let mut pc = admit(run, &mut store, &mut pc_init, None, "desktop")?;
    let mut arm = admit(run, &mut store, &mut arm_init, None, "arm-first")?;
    reject(run, &arm_init, "duplicate")?;
    lose_worker(run, &mut arm)?;
    ensure!(get(&store, &state(ARM))? == arm.token, "premature release");
    pc.action(run, &mut store, false)?;
    let mut old = arm_init.clone();
    rotation::replace(run, &mut store, &arm, &mut arm_init)?;
    // A fresh credential must still fail the old launch request.
    old.rotated = true;
    let mut next = admit(run, &mut store, &mut arm_init, Some(&arm.token), "arm-next")?;
    ensure!(arm.token != next.token, "ARM identity reused");
    reject(run, &old, "stale")?;
    pc.action(run, &mut store, false)?;
    next.action(run, &mut store, false)?;
    lose_worker(run, &mut pc)?;
    ensure!(get(&store, &state(PC))? == pc.token, "premature PC release");
    next.action(run, &mut store, false)?;
    rotation::replace(run, &mut store, &pc, &mut pc_init)?;
    let mut desktop = admit(
        run,
        &mut store,
        &mut pc_init,
        Some(&pc.token),
        "desktop-next",
    )?;
    ensure!(desktop.token != pc.token, "PC identity reused");
    rotation::check(run, &store, &desktop, &next)?;
    enrollment::restart_as(run, &mut store, "rotated", "controller")?;
    rotation::check(run, &store, &desktop, &next)?;
    desktop.action(run, &mut store, false)?;
    next.action(run, &mut store, false)?;
    next.action(run, &mut store, true)?;
    desktop.action(run, &mut store, true)?;
    disks.check(run)?;
    Ok(
        json!({"physical":false,"installed":true,"pc_worker":pc.child.0.id(),"pc_instance":pc.token,
        "pc_after":desktop.token,"arm_before":arm.token,"arm_after":next.token,
        "pc_probes":pc.seq,"arm_after_probes":next.seq-1,"drained":true,
        "credentials_rotated":2,"voters_restarted":3}),
    )
}

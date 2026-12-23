//! Host-managed membership. Only the supervisor holds QMP and may certify
//! local process exit. A client certificate can propose, never evict.
use super::*;
#[cfg(target_os = "linux")]
pub(in super::super) mod cold;
mod enrollment;
#[cfg(target_os = "linux")]
pub(in super::super) mod gateway;
const PC: &str = "pc99";
const ARM: &str = "armvirt";

fn decision_timeout(stderr: &str) -> bool {
    matches!(
        stderr.lines().last(),
        Some("Error: etcdserver: request timed out" | "Error: context deadline exceeded")
    )
}

#[test]
fn require_terminal_timeout_not_retry_warning() {
    assert!(decision_timeout("Error: etcdserver: request timed out\n"));
    assert!(decision_timeout(
        "warning\nError: context deadline exceeded\n"
    ));
    assert!(!decision_timeout(
        "deadline exceeded\nError: etcdserver: permission denied"
    ));
    assert!(!decision_timeout(""));
}

fn authority(run: &Run) -> Result<Cluster> {
    bootstrap(run, &[])
}
fn bootstrap(run: &Run, extra: &[&str]) -> Result<Cluster> {
    let mut principals = vec!["root", "controller", PC, ARM];
    principals.extend_from_slice(extra);
    let store = Cluster::bootstrap(run, "node-test", false, &principals)?;
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    for user in ["root", "controller", PC, ARM] {
        admin(&["user", "add", user, "--no-password"])?;
        if user != "root" {
            admin(&["role", "add", user])?;
            if user == "controller" {
                admin(&[
                    "role",
                    "grant-permission",
                    user,
                    "--prefix",
                    "read",
                    "enrollment/",
                ])?;
                admin(&[
                    "role",
                    "grant-permission",
                    user,
                    "--prefix",
                    "readwrite",
                    "nodes/",
                ])?;
                // Cluster::transition reads owner on a failed compare.
                admin(&["role", "grant-permission", user, "read", "owner"])?;
            } else {
                admin(&[
                    "role",
                    "grant-permission",
                    user,
                    "write",
                    &format!("nodes/{user}/proposal"),
                ])?;
                admin(&[
                    "role",
                    "grant-permission",
                    user,
                    "read",
                    &format!("nodes/{user}/state"),
                ])?;
            }
        }
        admin(&["user", "grant-role", user, user])?;
    }
    admin(&["auth", "enable"])?;
    for (user, other) in [(PC, ARM), (ARM, PC)] {
        roles::deny(
            run,
            &store,
            user,
            &["put", &format!("nodes/{user}/state"), "forced"],
        )?;
        roles::deny(
            run,
            &store,
            user,
            &["put", &format!("nodes/{other}/proposal"), "clone"],
        )?;
        roles::deny(run, &store, user, &["get", &format!("nodes/{other}/state")])?;
    }
    Ok(store)
}

enum ArmBoot {
    Installed(bool),
    #[cfg(target_os = "linux")]
    InstalledGuest(Option<(PathBuf, String)>),
    Pinned(bool),
    #[cfg(target_os = "linux")]
    Managed([String; 2], bool, Option<(PathBuf, String)>),
}
struct Board {
    installed: bool,
    media: Option<String>,
    live: RunningBoard,
    name: &'static str,
    credentials: tempfile::TempDir,
    identity: String,
    incarnation: String,
}

impl Board {
    fn start(
        run: &Run,
        store: &Cluster,
        input: &Path,
        name: &'static str,
        label: &str,
        epoch: u64,
        boot: ArmBoot,
    ) -> Result<Self> {
        let dir = run.dir.join(label);
        fs::create_dir(&dir)?;
        let child = Run {
            root: run.root.clone(),
            dir,
            start: run.start,
        };
        let installed = match boot {
            ArmBoot::Installed(_) => true,
            #[cfg(target_os = "linux")]
            ArmBoot::InstalledGuest(_) => true,
            _ => false,
        };
        let media = installed
            .then(|| enrollment::media(input, name))
            .transpose()?;
        let live = match name {
            PC if installed => {
                media::launch(&child, &input.join("pc99.raw"), "desktop-port", None)?
            }
            PC => {
                let disk = child.dir.join("boot.raw");
                let mode =
                    provision::cluster_pc(&input.join("diagnostics/agentos-pc99.raw"), &disk)?;
                child.event(json!({"pc99_profile":mode,"disk_sha256":sha256_file(&disk)?}))?;
                let board = media::launch(&child, &disk, mode, None)?;
                fs::remove_file(disk)?;
                board
            }
            ARM => {
                let (control, io, seed) = match boot {
                    ArmBoot::Installed(control) => (control, false, None),
                    #[cfg(target_os = "linux")]
                    ArmBoot::InstalledGuest(seed) => (true, true, seed),
                    #[cfg(target_os = "linux")]
                    ArmBoot::Managed(pins, io, seed) => {
                        for (file, pin) in ["loader.elf", "agentos.img"].into_iter().zip(pins) {
                            let src = input.join(file);
                            provision::snapshot(
                                &src,
                                &child.dir.join(file),
                                fs::metadata(&src)?.len(),
                                &pin,
                            )?;
                        }
                        (true, io, seed)
                    }
                    ArmBoot::Pinned(control) => {
                        provision::snapshot(
                            &input.join("arm/loader.elf"),
                            &child.dir.join("loader.elf"),
                            88960,
                            "31c2f873a748ef6cc2937867191c9afc8ecc832fbe0c59c1d2aa5b30d3afde09",
                        )?;
                        let digest = provision::cluster_arm(
                            &input.join("arm/agentos.img"),
                            &child.dir.join("agentos.img"),
                        )?;
                        child.event(json!({"arm_virt_sha256":digest}))?;
                        (control, false, None)
                    }
                };
                let board = arm::launch(
                    &child,
                    "native",
                    None,
                    control,
                    io,
                    seed,
                    installed.then_some((input, None)),
                )?;
                if !installed {
                    for file in ["loader.elf", "agentos.img"] {
                        fs::remove_file(child.dir.join(file))?;
                    }
                }
                board
            }
            _ => bail!("unknown board"),
        };
        let credentials = roles::client_files(store, name)?;
        let identity = sha256_file(&credentials.path().join("controller.crt"))?;
        let nonce = output(command("openssl").args(["rand", "-hex", "16"]))?;
        ensure!(
            nonce.len() == 32 && nonce.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid boot nonce"
        );
        let incarnation = format!("{identity}-{epoch}-{nonce}");
        run.event(json!({"boot":label,"node":name,"identity":identity,"instance":incarnation,"pid":live.0.0.id()}))?;
        Ok(Self {
            installed,
            media,
            live,
            name,
            credentials,
            identity,
            incarnation,
        })
    }
    fn ctl(&self, store: &Cluster) -> Command {
        client(
            &store.endpoints[store.index],
            self.credentials.path(),
            "controller",
        )
    }
    fn state(&self) -> String {
        format!("nodes/{}/state", self.name)
    }
    fn probe(&mut self, run: &Run, store: &Cluster) -> Result<()> {
        let (child, monitor, _) = &mut self.live;
        ensure!(
            child.0.try_wait()?.is_none()
                && monitor.call("query-status", json!({}))?["running"] == true,
            "board stopped"
        );
        let value = output(
            self.ctl(store)
                .args(["get", &self.state(), "--print-value-only"]),
        )?;
        ensure!(value == self.incarnation, "wrong active incarnation");
        run.event(json!({"running":self.name,"member":value}))
    }

    fn propose(
        &self,
        run: &Run,
        store: &mut Cluster,
        prior: Option<&str>,
        expected: bool,
    ) -> Result<()> {
        let state = self.state();
        let key = format!("nodes/{}/proposal", self.name);
        let token = &self.incarnation;
        ensure!(
            output(self.ctl(store).args(["put", &key, token]))? == "OK",
            "proposal failed"
        );
        let precondition = match prior {
            None => format!(r#"version("{state}") = "0""#),
            Some(old) => format!(r#"value("{state}") = "retired-{old}""#),
        };
        let precondition = precondition + &enrollment::compare(self);
        store.transition(run,prior,Some(token),expected,
            &format!("{precondition}\nvalue(\"{key}\") = \"{token}\"\nversion(\"nodes/seen/{token}\") = \"0\""),
            &format!("put {state} {token}\nput nodes/seen/{token} {}\ndel {key}",self.name))
    }

    fn retire(&mut self, run: &Run, store: &mut Cluster, expected: bool) -> Result<()> {
        ensure!(
            (self.live.0).0.try_wait()?.is_some(),
            "cannot retire a live board"
        );
        let key = self.state();
        let token = &self.incarnation;
        store.transition(
            run,
            Some(token),
            Some("retired"),
            expected,
            &format!(r#"value("{key}") = "{token}""#),
            &format!("put {key} retired-{token}"),
        )
    }

    // The supervisor selects the caller's registered incarnation and
    // destination monitor. No caller-supplied QMP verbs or socket paths.
    fn pause_once(
        &mut self,
        run: &Run,
        store: &Cluster,
        caller: Option<&Board>,
        label: &str,
    ) -> Result<bool> {
        self.decide_pause(run, store, caller, label, None)
    }
    fn decide_pause(
        &mut self,
        run: &Run,
        store: &Cluster,
        caller: Option<&Board>,
        label: &str,
        stop_voter: Option<i32>,
    ) -> Result<bool> {
        let sender = caller.unwrap_or(self);
        ensure!(sender.name == self.name, "foreign board");
        let token = &sender.incarnation;
        let proposal = format!("nodes/{}/proposal", sender.name);
        let request = format!("pause-{token}");
        ensure!(
            output(sender.ctl(store).args(["put", &proposal, &request]))? == "OK",
            "pause proposal failed"
        );
        let state = self.state();
        let audit = format!("nodes/paused/{token}");
        let input = run.dir.join(format!("{label}.in"));
        fs::write(
            &input,
            format!(
                r#"value("{state}") = "{token}"
value("{proposal}") = "{request}"
version("{audit}") = "0"

put {audit} issued
del {proposal}

get {state}

"#
            ),
        )?;
        let request_file = File::open(input)?;
        if let Some(pid) = stop_voter {
            ensure!(
                pid > 1 && unsafe { libc::kill(pid, libc::SIGSTOP) } == 0,
                "stop voter"
            );
        }
        let attempt = run
            .launch_input(
                store.ctl("controller").arg("txn"),
                label,
                request_file.into(),
                true,
            )
            .and_then(|mut txn| txn.finish(9));
        if let Some(pid) = stop_voter {
            ensure!(
                unsafe { libc::kill(pid, libc::SIGCONT) } == 0,
                "resume voter"
            );
            ensure!(
                attempt.is_err()
                    && fs::read(run.dir.join(format!("{label}.log")))?.is_empty()
                    && decision_timeout(&fs::read_to_string(
                        run.dir.join(format!("{label}.stderr"))
                    )?),
                "expected minority decision timeout"
            );
            // Fence a delayed CAS by changing its proposal before reading
            // the audit key. Never apply or resubmit an uncertain command.
            ensure!(
                output(
                    store
                        .ctl("controller")
                        .args(["put", &proposal, "withdrawn"])
                )? == "OK",
                "failed withdrawal"
            );
            let observed =
                output(
                    store
                        .ctl("controller")
                        .args(["get", &audit, "--print-value-only"]),
                )?;
            ensure!(
                matches!(observed.as_str(), "" | "issued"),
                "unknown pause disposition"
            );
            run.event(
                json!({"minority":label,"audit_committed":observed=="issued","dispatched":false}),
            )?;
            self.probe(run, store)?;
            return Ok(false);
        }
        attempt?;
        let reply = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
        let granted = match reply.lines().next() {
            Some("SUCCESS") => true,
            Some("FAILURE") => false,
            _ => bail!("unknown command disposition"),
        };
        run.event(
            json!({"pause":label,"granted":granted,"caller":token,"target":self.incarnation}),
        )?;
        if granted {
            ensure!(token == &self.incarnation, "monitor incarnation mismatch");
            let q = &mut self.live.1;
            q.call("stop", json!({}))?;
            let status = q.call("query-status", json!({}))?;
            ensure!(
                status["status"] == "paused" && status["running"] == false,
                "pause not observed"
            );
            run.event(json!({"paused":self.incarnation,"status":status}))?;
            q.call("cont", json!({}))?;
        }
        self.probe(run, store)?;
        Ok(granted)
    }

    fn replace(
        mut self,
        run: &Run,
        store: &mut Cluster,
        input: &Path,
        peer: &mut Board,
        label: &str,
    ) -> Result<Self> {
        ensure!(
            self.retire(run, store, true)
                .is_err_and(|e| e.to_string() == "cannot retire a live board"),
            "live retirement allowed"
        );
        let child = &mut (self.live.0).0;
        child.kill()?;
        use std::os::unix::process::ExitStatusExt;
        ensure!(
            child.wait()?.signal() == Some(libc::SIGKILL),
            "missing kill"
        );
        run.event(json!({"reaped":self.incarnation,"live_retirement_denied":true}))?;
        peer.probe(run, store)?;
        self.retire(run, store, true)?;
        // Even with the right predecessor, a consumed token cannot rejoin.
        self.propose(run, store, Some(&self.incarnation), false)?;
        let mut next = Self::start(
            run,
            store,
            input,
            self.name,
            label,
            2,
            if self.installed {
                ArmBoot::Installed(false)
            } else {
                ArmBoot::Pinned(false)
            },
        )?;
        ensure!(
            self.identity == next.identity && self.incarnation != next.incarnation,
            "wrong node restart"
        );
        next.propose(run, store, Some(&self.incarnation), true)?;
        ensure!(
            !next.pause_once(run, store, Some(&self), &format!("{label}-stale"))?,
            "stale pause accepted"
        );
        ensure!(
            next.pause_once(run, store, None, &format!("{label}-current"))?,
            "current pause refused"
        );
        ensure!(
            !next.pause_once(run, store, None, &format!("{label}-replay"))?,
            "replayed pause"
        );
        self.retire(run, store, false)?;
        self.propose(run, store, None, false)?;
        next.probe(run, store)?;
        peer.probe(run, store)?;
        Ok(next)
    }
    fn quit(&mut self) -> Result<()> {
        let (child, monitor, _) = &mut self.live;
        monitor.quit(child)
    }
}

fn lose_majority(run: &Run, store: &mut Cluster, pc: &mut Board, arm: &mut Board) -> Result<()> {
    let status: Value = serde_json::from_str(&output(store.ctl("root").args([
        "endpoint",
        "status",
        "--cluster",
        "-w",
        "json",
    ]))?)?;
    let (leader, id, term) = leader_index(&status, &store.endpoints)?;
    store.members[leader].0.kill()?;
    store.members[leader].0.wait()?;
    store.index = (leader + 1) % 3;
    pc.probe(run, store)?;
    let after: Value = serde_json::from_str(&output(
        store.ctl("root").args(["endpoint", "status", "-w", "json"]),
    )?)?;
    let elected = after[0]["Status"]["leader"]
        .as_u64()
        .context("missing leader")?;
    let new_term = after[0]["Status"]["raftTerm"]
        .as_u64()
        .context("missing term")?;
    ensure!(
        new_term > term
            && elected != id
            && status
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["Status"]["header"]["member_id"] == elected),
        "wrong replacement leader"
    );
    run.event(json!({"lost_leader":id,"term":term,"replacement":elected,"new_term":new_term}))?;
    let other = &mut store.members[(leader + 2) % 3];
    ensure!(other.0.try_wait()?.is_none(), "missing voter");
    let pid = other.0.id() as i32;
    ensure!(
        !pc.decide_pause(run, store, None, "pc-minority", Some(pid))?,
        "minority pause"
    );
    arm.probe(run, store)
}

fn inputs(
    run: &Run,
    managed: Option<&[String; 2]>,
) -> Result<(PathBuf, Option<provision::installed::Disks>)> {
    let input = std::env::var_os("PAIR_INPUT").map(PathBuf::from);
    ensure!(
        std::env::var_os("PC99_INSTALLED_SHA256").is_none()
            || std::env::var_os("PC99_INSTALLED").is_some(),
        "desktop pin without disk"
    );
    if let Some(pc) = std::env::var_os("PC99_INSTALLED") {
        let disks = provision::installed::prepare(run, input.as_deref(), Path::new(&pc), managed)?;
        Ok((disks.stage.path().to_owned(), Some(disks)))
    } else {
        ensure!(
            std::env::var_os("ARMVIRT_BOOT_DIR").is_none(),
            "ARM archive requires installed PC disk"
        );
        Ok((input.context("set PAIR_INPUT")?, None))
    }
}

pub(in super::super) fn test(run: &Run) -> Result<Value> {
    let (input, disks) = inputs(run, None)?;
    let boot = || {
        if disks.is_some() {
            ArmBoot::Installed(false)
        } else {
            ArmBoot::Pinned(false)
        }
    };
    let mut store = authority(run)?;
    if disks.is_some() {
        enrollment::provision(run, &store, &input)?;
    }
    let mut pc = Board::start(run, &store, &input, PC, "pc-first", 1, boot())?;
    if disks.is_some() {
        enrollment::refusals(run, &mut store, &pc)?;
    }
    pc.propose(run, &mut store, None, true)?;
    let mut arm = Board::start(run, &store, &input, ARM, "arm-first", 1, boot())?;
    ensure!(arm.identity != pc.identity, "shared principal");
    arm.propose(run, &mut store, None, true)?;
    let mut clone = Board::start(run, &store, &input, PC, "pc-clone", 1, boot())?;
    ensure!(
        clone.identity == pc.identity && clone.incarnation != pc.incarnation,
        "wrong clone"
    );
    clone.propose(run, &mut store, None, false)?;
    ensure!(
        !pc.pause_once(run, &store, Some(&clone), "pc-cloned-command")?,
        "clone paused original"
    );
    pc.probe(run, &store)?;
    arm.probe(run, &store)?;
    clone.quit()?;
    if disks.is_some() {
        enrollment::restart(run, &mut store)?;
        pc.probe(run, &store)?;
        arm.probe(run, &store)?;
    }
    lose_majority(run, &mut store, &mut pc, &mut arm)?;
    let mut pc = pc.replace(run, &mut store, &input, &mut arm, "pc-second")?;
    let mut arm = arm.replace(run, &mut store, &input, &mut pc, "arm-second")?;
    for board in [&mut pc, &mut arm] {
        board.quit()?;
        board.retire(run, &mut store, true)?;
    }
    if let Some(d) = disks.as_ref() {
        d.check(run)?;
    }
    Ok(
        json!({"installed_disks":disks.is_some(),"boots":5,"restarts":2,"clone_denied":true,"nodes":[pc.identity,arm.identity],
      "scope":"host-supervised PC99 IPC and ARM virt, local mTLS quorum","physical":false,"onboard_credentials":false}),
    )
}

pub(in super::super) mod worker;

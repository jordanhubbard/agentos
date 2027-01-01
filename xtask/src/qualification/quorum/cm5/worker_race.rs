// SPDX-License-Identifier: BSD-2-Clause
//! Independent Linux kernels with disposable one-use worker credentials.
use super::*;
use sha2::{Digest, Sha256};
use std::net::{Shutdown, TcpStream};
use std::os::unix::fs::PermissionsExt;

#[path = "atomic.rs"]
mod atomic;
#[path = "fleet_restart.rs"]
mod fleet_restart;

#[derive(Clone, Copy, PartialEq)]
enum Scenario {
    Race,
    Fleet,
    Vulkan,
    Resume,
    Lists {
        epoch: &'static str,
        local: &'static str,
        received: &'static str,
        bind: bool,
        confirm: bool,
    },
    Confirm,
    ConfirmLists,
    ConfirmCut,
    MissingIcd,
    DeviceLoss,
    InvalidReply,
    CheckpointLimit,
    RestoreAbort,
    JobBusy,
    RosterCollision,
    PolicyPending,
    PolicyRename,
    PublishRevoke,
    PublishRefresh,
    DistributeRevoke,
    AcceptCpu,
    AcceptVulkan,
    Stale,
    CpuLimits,
    VulkanLimits,
    Cut,
    CpuCut,
    Binding,
    Scope,
    Shader,
}

impl Scenario {
    fn confirm(self) -> bool {
        matches!(
            self,
            Self::Confirm
                | Self::ConfirmLists
                | Self::ConfirmCut
                | Self::Lists { confirm: true, .. }
        )
    }

    fn scope(self, slot: usize) -> (&'static str, &'static str) {
        match (self, slot) {
            (Self::Resume, _) => (JOB, NEXT),
            (Self::Lists { epoch, .. }, _) => (JOB, epoch),
            (Self::Scope, 2 | 3) => (JOB, NEXT),
            (Self::Scope, 4 | 5) => (
                "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                FIRST,
            ),
            _ => (JOB, FIRST),
        }
    }

    fn arm(self, slot: usize) -> bool {
        // The last partial tile belongs to slot 2. With all other
        // workers idle, slot 0 takes the retry across the ISA boundary.
        match self {
            Self::Race => false,
            Self::Cut | Self::ConfirmCut | Self::CpuCut => matches!(slot, 0 | 3 | 4),
            _ => slot % 2 == 0,
        }
    }

    fn vulkan(self) -> bool {
        matches!(
            self,
            Self::Vulkan
                | Self::Resume
                | Self::Lists { .. }
                | Self::Confirm
                | Self::ConfirmLists
                | Self::ConfirmCut
                | Self::VulkanLimits
                | Self::MissingIcd
                | Self::DeviceLoss
                | Self::InvalidReply
                | Self::CheckpointLimit
                | Self::RestoreAbort
                | Self::JobBusy
                | Self::RosterCollision
                | Self::PolicyPending
                | Self::PolicyRename
                | Self::PublishRevoke
                | Self::PublishRefresh
                | Self::DistributeRevoke
                | Self::AcceptCpu
                | Self::AcceptVulkan
                | Self::Stale
                | Self::Cut
                | Self::Shader
        )
    }
}

fn image(
    run: &Run,
    keys: &Path,
    permit: &Path,
    id: &str,
    coordinator: Option<&str>,
    root: &Path,
    slot: usize,
    scenario: Scenario,
) -> Result<()> {
    let arm = scenario.arm(slot);
    let tree = root.join("tree");
    let mut files = Vec::new();
    for dir in [
        "dev",
        "sys",
        "proc",
        "keys",
        "state",
        "permit",
        "lib",
        "lib64",
        "lib/aarch64-linux-gnu",
        "lib/x86_64-linux-gnu",
    ] {
        fs::create_dir_all(tree.join(dir))?;
        fs::set_permissions(tree.join(dir), fs::Permissions::from_mode(0o700))?;
        files.push(dir.to_string());
    }
    let mut add = |src: &Path, dst: &str| -> Result<()> {
        fs::copy(src, tree.join(dst))?;
        files.push(dst.into());
        Ok(())
    };
    add(
        &run.root
            .join(if arm { "race-init-arm" } else { "race-init" }),
        "init",
    )?;
    add(
        &run.root
            .join(if arm { "race-pool-arm" } else { "race-pool" }),
        "pool",
    )?;
    for file in ["cert.pem", "key.pem", "ca.pem"] {
        add(
            &keys.join(format!("worker-{slot}")).join(file),
            &format!("keys/{file}"),
        )?;
    }
    for file in ["member.crt", "client.crt", "client.key"] {
        add(&permit.join(file), &format!("permit/{file}"))?;
    }
    for file in ["current.der", "state/local.der", "state/received.der"] {
        let list = match scenario {
            Scenario::Lists { received, .. } if file == "state/received.der" => received,
            Scenario::Lists { local, .. } => local,
            Scenario::Stale if slot == 2 && file == "state/received.der" => "fresh.der",
            _ => "current.der",
        };
        add(&keys.join(list), file)?;
        fs::set_permissions(tree.join(file), fs::Permissions::from_mode(0o600))?;
    }
    if scenario.vulkan() {
        let shader = if scenario == Scenario::Shader && slot >= 2 {
            "alternate.spv"
        } else {
            "field.spv"
        };
        add(&run.root.join(shader), "mandelbrot.spv")?;
        let icd = std::env::var(if arm {
            "CM5_FLEET_ARM_ICD"
        } else {
            "CM5_FLEET_X86_ICD"
        })?;
        if scenario != Scenario::MissingIcd || slot != 2 {
            add(Path::new(&icd), "lvp_icd.json")?;
        }
    }
    if arm {
        add(Path::new(&std::env::var("CM5_ARM_CTL")?), "permit/etcdctl")?;
        let libs = PathBuf::from(std::env::var("CM5_FLEET_LIBS")?);
        add(
            &libs.join("ld-linux-aarch64.so.1"),
            "lib/ld-linux-aarch64.so.1",
        )?;
        for name in std::env::var("CM5_FLEET_DEPS")?.split_whitespace() {
            add(&libs.join(name), &format!("lib/aarch64-linux-gnu/{name}"))?;
        }
    } else {
        add(&permit.join("etcdctl"), "permit/etcdctl")?;
        let mut libs = std::collections::BTreeSet::new();
        if scenario.vulkan() {
            let dir = PathBuf::from(std::env::var("CM5_FLEET_X86_LIBS")?);
            for name in std::env::var("CM5_FLEET_X86_DEPS")?.split_whitespace() {
                let dst = format!("lib/x86_64-linux-gnu/{name}");
                if libs.insert(dst.clone()) {
                    add(&dir.join(name), &dst)?;
                }
            }
        }
        for bin in ["pool", "permit/etcdctl"] {
            let list = output(command("ldd").arg(tree.join(bin)))?;
            for lib in list.split_whitespace().filter(|s| s.starts_with('/')) {
                let name = Path::new(lib)
                    .file_name()
                    .context("library")?
                    .to_str()
                    .context("UTF-8")?;
                let dst = if name == "ld-linux-x86-64.so.2" {
                    format!("lib64/{name}")
                } else {
                    format!("lib/x86_64-linux-gnu/{name}")
                };
                if libs.insert(dst.clone()) {
                    add(Path::new(lib), &dst)?;
                }
            }
        }
    }
    let (job, epoch) = scenario.scope(slot);
    let selector = if matches!(
        scenario,
        Scenario::Lists { bind: true, .. } | Scenario::ConfirmLists
    ) {
        " lists"
    } else {
        ""
    };
    for (file, value) in [
        ("slot", slot.to_string()),
        (
            "epoch",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs()
                .to_string(),
        ),
        match coordinator {
            Some(pin) if scenario.confirm() => {
                ("state/worker.quorum.v4", format!("{id}\n{pin}\n{job}\n"))
            }
            Some(pin) => ("state/worker.quorum.v3", format!("{id}\n{pin}\n{job}\n")),
            None => ("state/worker.quorum.v1", format!("{id}\n")),
        },
        (
            "permit/grant",
            format!("{id} {epoch} 127.0.0.1:2379{selector}\n"),
        ),
    ] {
        fs::write(tree.join(file), value)?;
        fs::set_permissions(tree.join(file), fs::Permissions::from_mode(0o600))?;
        files.push(file.into());
    }
    let mut child = command("cpio")
        .current_dir(&tree)
        .args(["-o", "-H", "newc", "--owner=0:0", "--quiet"])
        .stdin(Stdio::piped())
        .stdout(File::create_new(root.join("initrd"))?)
        .spawn()?;
    writeln!(
        child.stdin.take().context("cpio input")?,
        "{}",
        files.join("\n")
    )?;
    ensure!(child.wait()?.success());
    Ok(())
}

fn relay(a: TcpStream, b: TcpStream) -> Result<()> {
    for (mut from, mut to) in [(a.try_clone()?, b.try_clone()?), (b, a)] {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut from, &mut to);
            let _ = to.shutdown(Shutdown::Write);
        });
    }
    Ok(())
}

// QEMU opens guestfwd before the worker boots. Do not start the
// coordinator handshake deadline until the guest sends a TLS record.
fn worker_relay(s: TcpStream, addr: u16) -> Result<std::thread::JoinHandle<Result<bool>>> {
    s.set_read_timeout(Some(Duration::from_secs(15)))?;
    Ok(std::thread::spawn(move || {
        let mut hello = [0; 1];
        if s.peek(&mut hello)? == 0 {
            return Ok(false);
        }
        ensure!(hello[0] == 22);
        s.set_read_timeout(None)?;
        relay(s, TcpStream::connect(("127.0.0.1", addr))?)?;
        Ok(true)
    }))
}

fn port(run: &Run) -> Result<u16> {
    for _ in 0..500 {
        if let Some(p) = log(run, "coordinator")?
            .lines()
            .find_map(|l| serde_json::from_str::<Value>(l).ok()?.get("port")?.as_u64())
        {
            return Ok(p.try_into()?);
        }
        sleep(Duration::from_millis(10));
    }
    bail!("no coordinator port")
}

fn participant(keys: &Path, slot: Option<usize>, port: u16, shader: &str, binary: &str) -> Command {
    let mut cmd = command(binary);
    let role = slot.map_or("coordinator".into(), |i| format!("worker-{i}"));
    cmd.env("CM5_CRL_SYNC", "1")
        .env("CM5_CRL", keys.join("current.der"))
        .args([
            if slot.is_some() {
                "worker"
            } else {
                "coordinator"
            },
            "127.0.0.1",
            &port.to_string(),
        ])
        .arg(keys.join(role))
        .args(["software", shader]);
    if let Some(i) = slot {
        cmd.arg(i.to_string());
    }
    cmd
}

#[test]
#[ignore = "requires make qualification-cm5-worker-race"]
fn two_kernels() -> Result<()> {
    exercise(Scenario::Race)
}

#[test]
#[ignore = "requires make qualification-cm5-worker-fleet"]
fn mixed_fleet() -> Result<()> {
    exercise(Scenario::Fleet)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-binding"]
fn coordinator_binding() -> Result<()> {
    exercise(Scenario::Binding)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-scope"]
fn launch_binding() -> Result<()> {
    exercise(Scenario::Scope)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-shader"]
fn shader_binding() -> Result<()> {
    let lab = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    ensure!(fs::read(lab.join("field.spv"))? != fs::read(lab.join("alternate.spv"))?);
    exercise(Scenario::Shader)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-vulkan"]
fn mixed_vulkan() -> Result<()> {
    exercise(Scenario::Vulkan)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-confirm"]
fn confirmed_vulkan() -> Result<()> {
    exercise(Scenario::Confirm)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-confirm-lists"]
fn confirmed_lists() -> Result<()> {
    exercise(Scenario::ConfirmLists)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-confirm-cut"]
fn confirmed_cut() -> Result<()> {
    exercise(Scenario::ConfirmCut)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-no-icd"]
fn missing_icd() -> Result<()> {
    exercise(Scenario::MissingIcd)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-stale"]
fn stale_policy() -> Result<()> {
    exercise(Scenario::Stale)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-cpu-limits"]
fn cpu_limits() -> Result<()> {
    exercise(Scenario::CpuLimits)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-vulkan-limits"]
fn vulkan_limits() -> Result<()> {
    exercise(Scenario::VulkanLimits)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-cut"]
fn cut_and_replay() -> Result<()> {
    exercise(Scenario::Cut)
}

#[test]
#[ignore = "requires make qualification-cm5-fleet-cpu-cut"]
fn cpu_cut_and_replay() -> Result<()> {
    exercise(Scenario::CpuCut)
}

fn launch_vm(
    run: &Run,
    kernel: &Path,
    private: &Path,
    scenario: Scenario,
    slot: usize,
    label: &str,
) -> Result<(Process, TcpListener, TcpListener)> {
    let arm = scenario.arm(slot);
    let boot = if arm {
        PathBuf::from(std::env::var("CM5_FLEET_KERNEL")?)
    } else {
        kernel.to_owned()
    };
    let voter = TcpListener::bind("127.0.0.1:0")?;
    let job = TcpListener::bind("127.0.0.1:0")?;
    let net = format!(
        "user,id=net,restrict=on,guestfwd=tcp:10.0.2.100:2379-tcp:{},\
             guestfwd=tcp:10.0.2.100:5306-tcp:{}",
        voter.local_addr()?,
        job.local_addr()?
    );
    let guest = run.launch(
        command(if arm {
            "qemu-system-aarch64"
        } else {
            "qemu-system-x86_64"
        })
        .args([
            "-nodefaults",
            "-no-reboot",
            "-display",
            "none",
            "-serial",
            "stdio",
            "-machine",
            if arm {
                "virt,accel=tcg"
            } else {
                "q35,accel=kvm"
            },
            "-cpu",
            if arm { "cortex-a57" } else { "host" },
            "-smp",
            "4",
            "-m",
            "1024M",
            "-kernel",
        ])
        .arg(boot)
        .arg("-initrd")
        .arg(private.join(slot.to_string()).join("initrd"))
        .args([
            "-append",
            if arm {
                "console=ttyAMA0 quiet panic=1 net.ifnames=0"
            } else {
                "console=ttyS0 quiet panic=1 net.ifnames=0"
            },
            "-netdev",
            &net,
            "-device",
            if arm {
                "virtio-net-device,netdev=net"
            } else {
                "virtio-net-pci,netdev=net"
            },
        ]),
        label,
    )?;
    Ok((guest, voter, job))
}

fn accept(listener: &TcpListener, guest: &mut Process) -> Result<TcpStream> {
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    let s = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(e.into()),
        }
        ensure!(
            guest.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(10),
            "guest forward missing"
        );
        sleep(Duration::from_millis(5));
    };

    Ok(s)
}

pub(super) fn start_records(store: &Cluster, ids: &[String]) -> Result<Vec<Value>> {
    epoch_records(store, ids, FIRST)
}

pub(super) fn epoch_records(store: &Cluster, ids: &[String], epoch: &str) -> Result<Vec<Value>> {
    ids.iter()
        .map(|id| {
            let record: Value = serde_json::from_str(&output(store.ctl("root").args([
                "get",
                &format!("cm5/worker/{id}/start/{epoch}"),
                "-w",
                "json",
            ]))?)?;
            let kv = &record["kvs"][0];
            ensure!(
                kv["version"] == 1
                    && kv["create_revision"].as_u64().is_some_and(|n| n > 0)
                    && kv["create_revision"] == kv["mod_revision"]
            );
            Ok(kv.clone())
        })
        .collect()
}

fn cut_vm(run: &Run, victim: &mut Process, owner: &mut Process, cpu: bool) -> Result<Instant> {
    use std::os::unix::process::ExitStatusExt;
    let (map, offset, bytes) = if cpu {
        (5, 2732, 2752)
    } else {
        (2, 16384, 16404)
    };
    let pending = format!("CM5_PENDING 2 {map} {offset} {bytes} 23");
    let start = Instant::now();
    loop {
        ensure!(
            victim.0.try_wait()?.is_none()
                && owner.0.try_wait()?.is_none()
                && start.elapsed() < Duration::from_secs(40),
            "missing partial tile before cut"
        );
        if log(run, "coordinator")?.lines().any(|l| l == pending)
            && log(run, "x86-2")?
                .lines()
                .any(|l| l == "CM5_WAIT_BOARD_LOSS")
        {
            break;
        }
        sleep(Duration::from_millis(5));
    }
    // Kill just the direct QEMU child, never a name or an external PID.
    let sent = Instant::now();
    victim.0.kill()?;
    ensure!(victim.finish_status(5)?.signal() == Some(libc::SIGKILL));
    println!(
        "{}",
        json!({"killed_slot":2,"completed_before_cut":23,"pending_bytes":bytes,"map":map})
    );
    Ok(sent)
}

fn voter_status(store: &Cluster) -> Result<Value> {
    let mut rows = Vec::new();
    for endpoint in &store.endpoints {
        let response: Value = serde_json::from_str(&output(
            client(endpoint, store.private.path(), "root")
                .args(["endpoint", "status", "-w", "json"]),
        )?)?;
        ensure!(response[0]["Endpoint"] == *endpoint);
        rows.push(response[0].clone());
    }
    Ok(Value::Array(rows))
}

fn crash_member(store: &mut Cluster, index: usize) -> Result<()> {
    use std::os::unix::process::ExitStatusExt;
    let member = &mut store.members[index];
    ensure!(member.0.try_wait()?.is_none());
    member.0.kill()?;
    ensure!(member.finish_status(5)?.signal() == Some(libc::SIGKILL));
    Ok(())
}

fn recover_members(run: &Run, store: &mut Cluster, before: &Value) -> Result<()> {
    let (_, _, old_term) = leader_index(before, &store.endpoints)?;
    for (i, cmd) in store.commands.iter_mut().enumerate() {
        store.members[i] = run.launch(cmd, &format!("restored-{i}"))?;
    }
    let start = Instant::now();
    loop {
        if let Ok(status) = voter_status(store) {
            if let Ok((leader, _, term)) = leader_index(&status, &store.endpoints) {
                ensure!(term > old_term);
                for i in 0..3 {
                    for key in ["member_id", "cluster_id"] {
                        let id = &status[i]["Status"]["header"][key];
                        ensure!(
                            id.as_u64().is_some_and(|n| n > 0)
                                && id == &before[i]["Status"]["header"][key]
                        );
                    }
                }
                println!(
                    "{}",
                    json!({"restored_members":3,"leader":leader,"term":term,"previous_term":old_term})
                );
                return Ok(());
            }
        }
        ensure!(
            start.elapsed() < Duration::from_secs(20),
            "no restored election"
        );
        sleep(Duration::from_millis(200));
    }
}

fn minority_timeout(log: &str) -> bool {
    // The parent can reach its independent deadline while etcdctl is
    // still blocked. Require its post-waitpid marker in that case.
    log.lines().any(|line| {
        matches!(
            line,
            "Error: etcdserver: request timed out"
                | "Error: context deadline exceeded"
                | "quorum client timed out and reaped"
        )
    })
}

#[test]
fn minority_timeout_evidence() {
    for line in [
        "Error: etcdserver: request timed out",
        "Error: context deadline exceeded",
        "quorum client timed out and reaped",
    ] {
        assert!(minority_timeout(&format!(
            "boot\r\n{line}\r\nCM5_EXIT 2\r\n"
        )));
        assert!(!minority_timeout(&format!("unexpected {line}")));
    }
    assert!(!minority_timeout(
        "worker rejected unconfirmed quorum start\nCM5_EXIT 2"
    ));
    assert!(!minority_timeout("quorum client timed out"));
}

#[test]
#[ignore = "requires the mixed guest lab with post-admission device loss"]
fn device_loss() -> Result<()> {
    exercise(Scenario::DeviceLoss)
}

#[test]
#[ignore = "requires the mixed guest lab with a corrupted Vulkan result"]
fn invalid_reply() -> Result<()> {
    exercise(Scenario::InvalidReply)
}

#[test]
#[ignore = "requires the mixed guest lab with a coordinator file size limit"]
fn checkpoint_limit() -> Result<()> {
    exercise(Scenario::CheckpointLimit)
}

#[test]
#[ignore = "requires the mixed guest lab with a damaged compute checkpoint"]
fn restore_abort() -> Result<()> {
    exercise(Scenario::RestoreAbort)
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires the mixed guest lab and Linux abstract sockets"]
fn job_busy() -> Result<()> {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::{SocketAddr, UnixListener};
    let mut name = b"agentos.cm5.job.".to_vec();
    for i in (0..JOB.len()).step_by(2) {
        name.push(u8::from_str_radix(&JOB[i..i + 2], 16)?);
    }
    let addr = SocketAddr::from_abstract_name(name)?;
    let holder = UnixListener::bind_addr(&addr)?;
    exercise(Scenario::JobBusy)?;
    ensure!(UnixListener::bind_addr(&addr).unwrap_err().kind() == std::io::ErrorKind::AddrInUse);
    drop(holder);
    Ok(())
}

#[test]
#[ignore = "requires the mixed guest lab with a colliding roster name"]
fn roster_collision() -> Result<()> {
    exercise(Scenario::RosterCollision)
}

#[test]
#[ignore = "requires the mixed guest lab and a conflicting pending policy"]
fn policy_pending() -> Result<()> {
    exercise(Scenario::PolicyPending)
}

#[test]
#[ignore = "requires the mixed guest lab and an obstructed policy rename"]
fn policy_rename() -> Result<()> {
    exercise(Scenario::PolicyRename)
}

// Verify the complete on-disk record, including the NUL in the C file name.
fn check_revision(record: &[u8], list: &[u8], number: u64) -> Result<()> {
    let mut revision = number.to_le_bytes().to_vec();
    revision.extend(Sha256::digest(list));
    let mut digest = Sha256::new();
    digest.update(b"crl.v2\0");
    for i in (0..JOB.len()).step_by(2) {
        digest.update([u8::from_str_radix(&JOB[i..i + 2], 16)?]);
    }
    digest.update(&revision);
    let mut expected = digest.finalize().to_vec();
    expected.extend(revision);
    ensure!(
        record == expected,
        "policy did not match enrolled job and revision"
    );
    Ok(())
}

#[test]
#[ignore = "requires the mixed guest lab and a signed withdrawal"]
fn publish_revoke() -> Result<()> {
    exercise(Scenario::PublishRevoke)
}

#[test]
#[ignore = "requires the mixed guest lab and a signed refresh"]
fn publish_refresh() -> Result<()> {
    exercise(Scenario::PublishRefresh)
}

#[test]
#[ignore = "requires the mixed guest lab and a signed withdrawal"]
fn distribute_revoke() -> Result<()> {
    exercise(Scenario::DistributeRevoke)
}

#[test]
#[ignore = "requires the mixed guest lab and a signed withdrawal"]
fn accept_cpu() -> Result<()> {
    exercise(Scenario::AcceptCpu)
}

#[test]
#[ignore = "requires the mixed guest lab and a signed withdrawal"]
fn accept_vulkan() -> Result<()> {
    exercise(Scenario::AcceptVulkan)
}

fn acceptance_map(scenario: Scenario) -> Option<u32> {
    match scenario {
        Scenario::AcceptCpu => Some(1),
        Scenario::AcceptVulkan => Some(2),
        _ => None,
    }
}

// Before acceptance the other workers may have saved a variable subset.
// Bind every digest to its map and offset and reject unexpected entries.
fn checkpoint_snapshot(checkpoint: &Path, active: Option<u32>) -> Result<[u8; 32]> {
    let mut digest = Sha256::new();
    digest.update(fs::read(checkpoint.join("members.quorum.v3"))?);
    let mut count = 1;
    for map in 1..=active.unwrap_or(1) {
        for index in 0u32..24 {
            let path = checkpoint.join(format!("map-{map}-offset-{}.tile", index * 8192));
            if Some(map) == active {
                if !path.try_exists()? {
                    continue;
                }
                ensure!(index != 0, "slot zero tile saved before acceptance");
            }
            let tile = fs::read(path)?;
            ensure!(tile.len() == 32768 + 32);
            digest.update(map.to_le_bytes());
            digest.update(index.to_le_bytes());
            digest.update(tile);
            count += 1;
        }
    }
    if active.is_some() {
        ensure!(fs::read_dir(checkpoint)?.count() == count);
    }
    Ok(digest.finalize().into())
}

fn wait_stopped(owner: &mut Process) -> Result<i32> {
    let start = Instant::now();
    let pid = owner.0.id() as i32;
    loop {
        let mut status = 0;
        // SAFETY: our direct child is still owned by the harness.
        let result = unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED | libc::WNOHANG) };
        if result == pid {
            ensure!(
                libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGSTOP,
                "unexpected coordinator status {status}"
            );
            break;
        }
        ensure!(
            result == 0 && start.elapsed() < Duration::from_secs(45),
            "missing coordinator pause"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(pid)
}

fn rotate_policy(
    run: &Run,
    owner: &mut Process,
    keys: &Path,
    live: &Path,
    scenario: Scenario,
) -> Result<[u8; 32]> {
    let revoke = scenario != Scenario::PublishRefresh;
    let pid = wait_stopped(owner)?;
    let text = log(run, "coordinator")?;
    let active = acceptance_map(scenario);
    if let Some(map) = active {
        ensure!(
            text.lines().last()
                == Some(format!("verified slot 0 map {map} offset 0 before acceptance").as_str()),
            "{text}"
        );
    } else if scenario == Scenario::DistributeRevoke {
        ensure!(
            text.lines().last() == Some("paused before policy distribution 2")
                && text.contains("\"map\":1,")
                && text.contains("\"stage\":\"cpu\"")
        );
    } else {
        ensure!(
            text.lines().last() == Some("paused before map publication 1 tiles 24")
                && !text.contains("\"map\":")
        );
    }
    let checkpoint = run.dir.join("checkpoint");
    ensure!(active.is_some() || fs::read_dir(&checkpoint)?.count() == 25);
    let before = checkpoint_snapshot(&checkpoint, active)?;
    check_revision(
        &fs::read(run.dir.join("policy/crl.v2"))?,
        &fs::read(keys.join("current.der"))?,
        17,
    )?;
    let staged = live.with_extension("next");
    fs::copy(
        keys.join(if revoke { "revoked.der" } else { "fresh.der" }),
        &staged,
    )?;
    fs::rename(staged, live)?;
    // SAFETY: only resume the stopped coordinator child above.
    ensure!(unsafe { libc::kill(pid, libc::SIGCONT) } == 0);
    Ok(before)
}

fn exercise(scenario: Scenario) -> Result<()> {
    let active = acceptance_map(scenario);
    let distributed_cpu = scenario == Scenario::DistributeRevoke;
    let revoke = active.is_some() || distributed_cpu || scenario == Scenario::PublishRevoke;
    let rotate = revoke || scenario == Scenario::PublishRefresh;
    let policy_failure = matches!(scenario, Scenario::PolicyPending | Scenario::PolicyRename);
    let enrollment_failure =
        policy_failure || matches!(scenario, Scenario::JobBusy | Scenario::RosterCollision);
    let corrupt = scenario == Scenario::RestoreAbort;
    let limited = scenario == Scenario::CheckpointLimit;
    let loss = scenario == Scenario::DeviceLoss;
    let damage = scenario == Scenario::InvalidReply;
    let fleet = scenario != Scenario::Race;
    let vulkan = scenario.vulkan();
    let cpu_cut = scenario == Scenario::CpuCut;
    let cut = matches!(scenario, Scenario::Cut | Scenario::ConfirmCut) || cpu_cut;
    let confirm = scenario.confirm();
    let binding = scenario == Scenario::Binding;
    let scoped_denial = matches!(scenario, Scenario::Scope | Scenario::Shader);
    let stale = scenario == Scenario::Stale;
    let limits = matches!(scenario, Scenario::CpuLimits | Scenario::VulkanLimits);
    let denied = stale || scenario == Scenario::MissingIcd || binding || scoped_denial;
    let maps: usize = if vulkan {
        2
    } else if cpu_cut {
        5
    } else {
        6
    };
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let kernel = fs::canonicalize(std::env::var("CM5_RACE_KERNEL")?)?;
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let dir = root.join("race");
    fs::create_dir(&dir)?;
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    let roles: Vec<_> = (0..if fleet { 6 } else { 1 })
        .map(|i| format!("worker-{i}"))
        .collect();
    let mut principals = vec!["root", "controller", "alpha", "beta", "observer"];
    let mut ids = Vec::new();
    for role in &roles {
        principals.push(role);
        ids.push(leaf_id(&keys, role)?);
    }
    if scenario == Scenario::ConfirmLists {
        principals.extend(["issuer", "fencer"]);
    }
    let mut store = Cluster::bootstrap(&run, "cm5-race", false, &principals)?;
    setup_workers(&store, &ids)?;
    let mut grants = if fleet {
        vec![leaf_id(&keys, "coordinator")?; 6]
    } else {
        vec![]
    };
    let mut markers = grants.clone();
    if binding {
        // One ARM and one x86 per case. The second leaf has the same
        // role and CA, but only slots 2 and 3 are authorized for it.
        let other = leaf_id(&keys, "new-server")?;
        ensure!(other != grants[0]);
        grants[2..4].fill(other.clone());
        markers[2..].fill(other);
    }
    let digest = if scenario == Scenario::ConfirmLists {
        Some(format!(
            "{:x}",
            Sha256::digest(fs::read(keys.join("current.der"))?)
        ))
    } else {
        None
    };
    let reservation = digest
        .as_ref()
        .map(|crl| atomic::issue(&run, &store, &ids, &grants[0], crl))
        .transpose()?;
    let permits = if fleet {
        ids.iter()
            .enumerate()
            .map(|(i, id)| {
                let (job, epoch) = scenario.scope(i);
                if confirm {
                    if reservation.is_some() {
                        return scoped_profile(&store, &format!("worker-{i}"), epoch, 0, id);
                    }
                    let value = format!("worker-v4-{epoch}-{}-{job}", grants[i]);
                    return put_worker_grant(&store, i, id, epoch, &value);
                }
                issue_worker(&store, i, id, epoch, Some(&grants[i]), Some(job))
            })
            .collect::<Result<Vec<_>>>()?
    } else {
        issue_workers(&store, &ids, FIRST, &grants)?
    };
    // Let the Make credential trap also cover a killed test process.
    let private = private_dir().tempdir_in(&keys)?;
    let mut cmd = participant(
        &keys,
        None,
        0,
        if vulkan { "field.spv" } else { "-" },
        if limits {
            "./limit-coordinator"
        } else if rotate {
            "./publish-coordinator"
        } else {
            "./race-pool"
        },
    );
    let live = private.path().join("live.der");
    if rotate {
        fs::copy(keys.join("current.der"), &live)?;
        cmd.env(
            if active.is_some() {
                "CM5_PAUSE_ACCEPTANCE"
            } else if distributed_cpu {
                "CM5_STOP_DISTRIBUTION"
            } else {
                "CM5_STOP_MAP"
            },
            if active == Some(2) { "2" } else { "1" },
        )
        .env("CM5_CRL", &live);
    }
    let mut pins = String::new();
    for (i, id) in ids.iter().enumerate() {
        let arm = scenario.arm(i);
        image(
            &run,
            &keys,
            permits[i].path(),
            id,
            markers.get(i).map(String::as_str),
            &private.path().join(i.to_string()),
            i,
            scenario,
        )?;
        let bin = run
            .root
            .join(if arm { "race-pool-arm" } else { "race-pool" });
        pins.push_str(&format!("{:x}\n", Sha256::digest(fs::read(bin)?)));
    }
    let coordinator;
    if fleet {
        coordinator = profile(&store, "alpha", FIRST, 0)?;
        let mode = if confirm {
            cmd.env("CM5_FINISH_ACK", "1");
            "new-v4"
        } else {
            "new"
        };
        let mut value = format!("{mode}-{FIRST}");
        if let Some(hash) = &digest {
            let file = coordinator.path().join("grant");
            let line = fs::read_to_string(&file)?;
            fs::write(
                file,
                format!("{} crl\n", line.strip_suffix('\n').context("grant")?),
            )?;
            value.push_str(&format!("-crl-{hash}"));
        }
        if reservation.is_some() {
            ensure!(
                output(
                    store
                        .ctl("root")
                        .args(["get", &grant(), "--print-value-only"])
                )? == value
            );
        } else {
            ensure!(output(store.ctl("root").args(["put", &grant(), &value]))? == "OK");
        }
        let job = run.dir.join("checkpoint");
        let policy = run.dir.join("policy");
        for path in [&job, &policy] {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(path)?;
        }
        cmd.env("CM5_PERMIT_DIR", coordinator.path())
            .env("CM5_CRL_STATE", policy)
            .env("CM5_CHECKPOINT", job)
            .env("CM5_CHECKPOINT_JOB", "new");
        let file = private.path().join("pins");
        fs::write(&file, pins)?;
        cmd.env("CM5_WORKER_DIGESTS", file);
    }
    if limited {
        use std::os::unix::process::CommandExt;
        // Only the coordinator inherits this limit. A tile with its digest
        // needs 32 more bytes. Leave signal handling to the actual binary.
        let limit = libc::rlimit {
            rlim_cur: 32768,
            rlim_max: 32768,
        };
        // SAFETY: the child only changes its own limit before exec.
        unsafe {
            cmd.pre_exec(move || {
                if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    let mut owner = run.launch(&mut cmd, "coordinator")?;
    let addr = port(&run)?;
    let damaged = run.dir.join("checkpoint/map-2-offset-0.tile");
    let roster = run.dir.join("checkpoint/members.quorum.v3");
    let policy = run.dir.join("policy");
    let pending = policy.join("crl.pending");
    let revision = policy.join("crl.v2");
    if scenario == Scenario::PolicyRename {
        fs::create_dir(&revision)?;
    }
    if matches!(
        scenario,
        Scenario::RosterCollision | Scenario::PolicyPending
    ) {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(if policy_failure { &pending } else { &roster })?;
        file.write_all(b"reserved")?;
        file.sync_all()?;
    }
    if corrupt {
        use std::os::unix::fs::OpenOptionsExt;
        // Simulate storage damage after the empty-directory check, before
        // starting any guests. Correct permissions and length, bad digest.
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&damaged)?;
        file.set_len(32 + 8192 * 4)?;
        file.sync_all()?;
    }
    if fleet {
        let nonce = output(
            store
                .ctl("root")
                .args(["get", &started(FIRST), "--print-value-only"]),
        )?;
        ensure!(
            nonce.len() == 32
                && nonce.bytes().all(|b| b.is_ascii_hexdigit())
                && log(&run, "coordinator")?
                    .starts_with(&format!("{{\"started_epoch\":\"{FIRST}\"}}\n"))
        );
        println!(
            "{}",
            json!({"coordinator_grant":true,"job":JOB,"epoch":FIRST})
        );
    }
    let mut guests = Vec::new();
    let mut voters = Vec::new();
    let mut jobs = Vec::new();
    let labels: &[&str] = if cut {
        &["arm0", "x86-1", "x86-2", "arm3", "arm4", "x86-5"]
    } else if fleet {
        &["arm0", "x86-1", "arm2", "x86-3", "arm4", "x86-5"]
    } else {
        &["a", "b"]
    };
    for (i, &label) in labels.iter().enumerate() {
        let slot = if fleet { i } else { 0 };
        let (guest, voter, job) = launch_vm(&run, &kernel, private.path(), scenario, slot, label)?;
        guests.push(guest);
        voters.push(voter);
        jobs.push(job);
    }
    let mut streams = Vec::new();
    for (i, voter) in voters.iter().enumerate() {
        let s = accept(voter, &mut guests[i])?;
        if !fleet {
            s.set_read_timeout(Some(Duration::from_secs(8)))?;
            let mut hello = [0; 1];
            ensure!(
                s.peek(&mut hello)? == 1 && hello[0] == 22,
                "missing TLS handshake"
            );
            s.set_read_timeout(None)?;
        }
        streams.push(s);
    }
    if !fleet {
        ensure!(worker_starts(&store, &ids, FIRST)?[0].is_empty());
        println!("two guest TLS handshakes pending before grant");
    }
    for s in streams {
        relay(
            s,
            TcpStream::connect(
                store.endpoints[0]
                    .strip_prefix("https://")
                    .context("voter")?,
            )?,
        )?;
    }
    // guestfwd opens its backing connection on QEMU startup. Count
    // actual bytes from the VM rather than that connection.
    let mut contacts = Vec::new();
    for job in jobs {
        let s = accept(&job, &mut guests[contacts.len()])?;
        contacts.push(worker_relay(s, addr)?);
    }
    let mut peers = Vec::new();
    for i in ids.len()..6 {
        peers.push(run.launch(
            &mut participant(&keys, Some(i), addr, "-", "./race-pool"),
            &format!("worker-{i}"),
        )?);
    }
    let saved = rotate
        .then(|| rotate_policy(&run, &mut owner, &keys, &live, scenario))
        .transpose()?;
    let cut_at = if cut {
        Some(cut_vm(&run, &mut guests[2], &mut owner, cpu_cut)?)
    } else {
        None
    };
    for (slot, guest) in guests.iter_mut().enumerate() {
        if !cut || slot != 2 {
            guest.finish(45)?;
        }
    }
    for peer in &mut peers {
        peer.finish(10)?;
    }
    if denied
        || cpu_cut
        || limits
        || loss
        || damage
        || limited
        || corrupt
        || enrollment_failure
        || revoke
    {
        ensure!(owner.finish_status(10)?.code() == Some(2));
    } else if confirm && cut {
        ensure!(owner.finish_status(10)?.code() == Some(3));
    } else {
        owner.finish(10)?;
    }
    if confirm {
        ensure!(run.dir.join("checkpoint/members.quorum.v4").is_file());
        let transcript = log(&run, "coordinator")?;
        let report: Value =
            serde_json::from_str(transcript.lines().last().context("missing finish report")?)?;
        let missing = if cut { 1u32 << 2 } else { 0 };
        ensure!(
            report["status"] == 0
                && report["finish_unconfirmed"] == missing
                && report["finish_confirmed"] == (63 ^ missing),
            "{report}"
        );
        println!("{report}");
    }
    if let Some(sent) = cut_at {
        println!(
            "{}",
            json!({"kill_to_observed_shutdown_ms":sent.elapsed().as_millis()})
        );
    }
    let mut wins = 0;
    let mut boots = std::collections::BTreeSet::new();
    for (i, (label, contact)) in labels.iter().copied().zip(contacts).enumerate() {
        let slot = if fleet { i } else { 0 };
        let contacted = contact
            .join()
            .map_err(|_| anyhow::anyhow!("relay panic"))??;
        let text = log(&run, label)?;
        let id = text
            .lines()
            .find_map(|s| s.strip_prefix("CM5_BOOT "))
            .context("boot")?;
        ensure!(id.len() == 36 && boots.insert(id.to_owned()));
        let arch = if scenario.arm(slot) {
            "aarch64"
        } else {
            "x86_64"
        };
        ensure!(text
            .lines()
            .filter(|l| l.starts_with("CM5_ARCH"))
            .eq([format!("CM5_ARCH {arch}")]));
        let rollback = stale && slot == 2;
        let received = if rollback { 18 } else { 17 };
        ensure!(text.contains(&format!("CM5_STATE restored local 17 received {received}")));
        if fleet {
            let probe = format!("CM5_PROBE begin 1 17 {slot}");
            let admitted =
                !enrollment_failure && !binding && !scoped_denial && !rollback && contacted;
            ensure!(
                text.lines()
                    .filter(|l| l.starts_with("CM5_PROBE "))
                    .eq(admitted.then_some(probe.as_str())),
                "{label}: {text}"
            );
            if !admitted {
                ensure!(
                    !text.contains("CM5_PROBE")
                        && !text.contains("CM5_SHADER_READY")
                        && !text.contains("compute rejected")
                );
            } else {
                let (before, after) = text.split_once(&probe).context("probe")?;
                ensure!(
                    before.contains(&format!("\"started_epoch\":\"{FIRST}\""))
                        && !before.contains("CM5_POLICY applied")
                        && !before.contains("CM5_SHADER_READY")
                        && !before.contains("CM5_DISPATCH")
                );
                if vulkan && (!denied || slot != 2) {
                    let (ready, _) = after
                        .split_once("CM5_SHADER_READY 65535")
                        .context("shader readiness")?;
                    ensure!(
                        !ready.contains("CM5_POLICY applied") && !ready.contains("CM5_DISPATCH")
                    );
                }
            }
        }
        if enrollment_failure {
            ensure!(
                contacted
                    && !text.contains("CM5_DISPATCH")
                    && !text.contains("CM5_POLICY")
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq(["CM5_EXIT 2"])
                    && text.contains(&format!("worker {slot} lost request stream after map 0")),
                "{label}: {text}"
            );
            wins += 1;
        } else if let Some(map) = active {
            ensure!(
                contacted
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq((1..=map).map(|m| format!("CM5_POLICY applied {m} 17 {slot}")))
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq(["CM5_EXIT 2"])
                    && (map == 2 || !text.contains("CM5_DISPATCH")),
                "{label}: {text}"
            );
            if slot == 0 {
                ensure!(text.contains(&format!("worker 0 lost request stream after map {map}")));
                if map == 2 {
                    ensure!(text
                        .lines()
                        .filter(|l| l.starts_with("CM5_DISPATCH"))
                        .eq(["CM5_DISPATCH 2 0 8192 0"]));
                }
            }
            wins += 1;
        } else if limited || revoke {
            ensure!(
                contacted
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq([format!("CM5_POLICY applied 1 17 {slot}")])
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq(["CM5_EXIT 2"])
                    && !text.contains("CM5_DISPATCH")
                    && text.contains(&format!("worker {slot} lost request stream after map 1")),
                "{label}: {text}"
            );
            wins += 1;
        } else if loss || damage || corrupt {
            ensure!(
                contacted
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_EXIT"))
                        .eq(["CM5_EXIT 2"])
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq((1..=2).map(|m| format!("CM5_POLICY applied {m} 17 {slot}"))),
                "{label}: {text}"
            );
            if corrupt {
                // The second policy is applied before restore. The worker's
                // generation advances only on a work request.
                ensure!(
                    !text.contains("CM5_DISPATCH")
                        && text.contains(&format!("worker {slot} lost request stream after map 1")),
                    "{label}: {text}"
                );
            } else if damage && slot == 2 {
                ensure!(
                    text.lines()
                        .filter(|l| l.starts_with("CM5_DAMAGE")
                            || l.starts_with("CM5_DISPATCH")
                            || l.starts_with("worker 2 "))
                        .eq([
                            "CM5_DISPATCH 2 16384 8192 0",
                            "CM5_DAMAGE 2 2 16384 8192 0",
                            "worker 2 lost request stream after map 2"
                        ]),
                    "{text}"
                );
            } else if slot == 2 {
                ensure!(
                    text.lines()
                        .filter(|l| l.starts_with("slot 2 ")
                            || l.starts_with("compute rejected")
                            || l.starts_with("worker 2 ")
                            || l.starts_with("CM5_DISPATCH"))
                        .map(
                            |l| if l.starts_with("compute rejected (vkCreateInstance(") {
                                "instance failed"
                            } else {
                                l
                            }
                        )
                        .eq([
                            "slot 2 disabled ICD for offset 16384",
                            "instance failed",
                            "slot 2 restored ICD before refusal",
                            "worker 2 retired after rejection map 2 offset 16384"
                        ]),
                    "worker still active after rejection: {text}"
                );
            } else {
                ensure!(
                    text.contains(&format!("worker {slot} lost request stream after map 2")),
                    "{label}: {text}"
                );
            }
            wins += 1;
        } else if limits {
            let reason = match slot {
                0 if vulkan => "rejected policy outside workload map 3",
                0 => "rejected policy outside workload map 7",
                1 | 2 => "rejected request workload range",
                3 | 4 => "rejected request workload profile",
                5 => "rejected request workload input",
                _ => unreachable!(),
            };
            ensure!(
                contacted
                    && text.lines().any(|l| l == "CM5_EXIT 2")
                    && text.lines().any(|l| l == reason)
                    && !text.contains("CM5_DISPATCH")
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq((1..=if vulkan { 2 } else { 1 })
                            .map(|m| format!("CM5_POLICY applied {m} 17 {slot}"))),
                "{label}: {text}"
            );
            wins += 1;
        } else if scoped_denial {
            let (_, epoch) = scenario.scope(slot);
            ensure!(
                contacted
                    && text.lines().any(|l| l == "CM5_EXIT 2")
                    && text.contains(&format!("\"started_epoch\":\"{epoch}\""))
                    && !text.contains("CM5_POLICY")
                    && !text.contains("CM5_DISPATCH")
                    && if slot < 2 {
                        text.contains(&format!("worker {slot} lost request stream after map 0"))
                    } else {
                        text.contains("pool stopped at transfer(s, &welcome")
                    },
                "{label}: {text}"
            );
        } else if binding {
            ensure!(
                text.lines().any(|l| l == "CM5_EXIT 2")
                    && !text.contains("CM5_POLICY")
                    && !text.contains("CM5_DISPATCH")
                    && contacted == (slot < 4)
                    && text.contains(&format!("\"started_epoch\":\"{FIRST}\"")) == (slot < 4)
                    && text.contains("worker rejected coordinator grant mismatch")
                        == matches!(slot, 2 | 3)
                    && text.contains("worker rejected unconfirmed quorum start") == (slot >= 4)
                    && !text.contains("worker start already consumed")
                    && !minority_timeout(&text),
                "{label}: {text}"
            );
            if slot < 2 {
                ensure!(text.contains(&format!("worker {slot} lost request stream after map 0")));
                wins += 1;
            }
        } else if denied {
            ensure!(
                contacted
                    && text.lines().any(|l| l == "CM5_EXIT 2")
                    && text.contains(&format!("\"started_epoch\":\"{FIRST}\""))
                    && !text.contains("CM5_DISPATCH")
            );
            if rollback {
                ensure!(
                    !text.contains("CM5_POLICY")
                        && text.contains("policy rejected slot 2 map 1 local 17 received 18"),
                    "{text}"
                );
            } else if slot == 2 {
                ensure!(
                    !text.contains("CM5_POLICY")
                        && text.contains("compute rejected (vkCreateInstance")
                        && text.contains("pool stopped at worker_ready")
                        && !text.contains("CM5_SHADER_READY")
                );
            } else {
                ensure!(
                    text.lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq([format!("CM5_POLICY applied 1 17 {slot}")])
                        && text.contains(&format!("worker {slot} lost request stream after map 0")),
                    "{label}: {text}"
                );
            }
            wins += 1;
        } else if contacted {
            if cpu_cut {
                ensure!(text
                    .lines()
                    .filter(|l| l.starts_with("CM5_RETRY"))
                    .eq((slot == 0).then_some("CM5_RETRY 0 5 2732 1366")));
                if slot == 2 {
                    ensure!(text.contains("cut slot 2 map 5 offset 2732 after 2732 of 5464 bytes"));
                }
            }
            ensure!(
                (if cut && slot == 2 {
                    !text.contains("CM5_EXIT")
                } else if cpu_cut {
                    text.lines().any(|l| l == "CM5_EXIT 2")
                        && text.contains(&format!("worker {slot} lost request stream after map 5"))
                } else {
                    text.lines().any(|l| l == "CM5_EXIT 0")
                }) && text.contains(&format!("\"started_epoch\":\"{FIRST}\""))
                    && text.matches("CM5_POLICY applied ").count() == maps
                    && (1..=maps).all(|m| text.lines().any(|l| l
                        == format!(
                            "CM5_POLICY applied {m} {} {slot}",
                            if rotate && m == 2 { 18 } else { 17 }
                        )))
            );
            wins += 1;
        } else {
            ensure!(
                text.lines().any(|l| l == "CM5_EXIT 2")
                    && text.contains("worker start already consumed")
                    && !text.contains("unconfirmed quorum start")
                    && !text.contains("started_epoch")
                    && !text.contains("CM5_POLICY"),
                "{label}: {text}"
            );
        }
        println!(
            "{}",
            json!({"guest":label,"boot":id,"coordinator_contact":contacted})
        );
    }
    let fleet_boots = boots.len();
    if cut {
        // The same private initramfs has the credential and the old
        // local policy state. Only the external start record survives.
        let prior = start_records(&store, &ids)?;
        let mut replay = |endpoint: &str, label: &str, minority: bool| -> Result<String> {
            let (mut guest, voter, job) =
                launch_vm(&run, &kernel, private.path(), scenario, 2, label)?;
            let request = accept(&voter, &mut guest)?;
            request.set_read_timeout(Some(Duration::from_secs(10)))?;
            let mut byte = [0];
            ensure!(request.peek(&mut byte)? == 1 && byte[0] == 22);
            request.set_read_timeout(None)?;
            relay(
                request,
                TcpStream::connect(endpoint.strip_prefix("https://").context("voter")?)?,
            )?;
            let socket = accept(&job, &mut guest)?;
            socket.set_read_timeout(Some(Duration::from_secs(15)))?;
            ensure!(
                socket.peek(&mut byte)? == 0,
                "replayed guest attempted coordinator connection"
            );
            guest.finish(15)?;
            let denial = log(&run, label)?;
            if minority {
                ensure!(
                    minority_timeout(&denial),
                    "missing transaction timeout on isolated voter"
                );
            }
            let id = denial
                .lines()
                .find_map(|l| l.strip_prefix("CM5_BOOT "))
                .context("replay boot")?;
            ensure!(
                id.len() == 36
                    && boots.insert(id.to_owned())
                    && denial
                        .lines()
                        .filter(|l| l.starts_with("CM5_ARCH"))
                        .eq(["CM5_ARCH x86_64"])
                    && denial.contains("CM5_STATE restored local 17 received 17")
                    && denial.contains("worker rejected unconfirmed quorum start") == minority
                    && denial.contains("worker start already consumed") != minority
                    && denial.lines().any(|l| l == "CM5_EXIT 2")
                    && !denial.contains("started_epoch")
                    && !denial.contains("CM5_PROBE")
                    && !denial.contains("CM5_POLICY")
            );
            Ok(id.to_owned())
        };
        if cpu_cut {
            let before = voter_status(&store)?;
            let (leader, _, _) = leader_index(&before, &store.endpoints)?;
            let survivor = (leader + 2) % 3;
            crash_member(&mut store, leader)?;
            crash_member(&mut store, (leader + 1) % 3)?;
            let endpoint = &store.endpoints[survivor];
            // Require the old start on the isolated follower. Local reads
            // cannot authorize a start or settle a compare transaction.
            let local: Value = serde_json::from_str(&output(
                client(endpoint, store.private.path(), "root").args([
                    "get",
                    &format!("cm5/worker/{}/start/{FIRST}", ids[2]),
                    "--consistency=s",
                    "-w",
                    "json",
                ]),
            )?)?;
            ensure!(local["kvs"][0] == prior[2]);
            let id = replay(endpoint, "minority", true)?;
            println!(
                "{}",
                json!({"minority_boot":id,"survivor":survivor,"removed_leader":leader,"coordinator_contact":false,"local_record":true})
            );
            crash_member(&mut store, survivor)?;
            recover_members(&run, &mut store, &before)?;
            ensure!(start_records(&store, &ids)? == prior);
        }
        let id = replay(&store.endpoints[0], "reboot", false)?;
        ensure!(start_records(&store, &ids)? == prior);
        println!(
            "{}",
            json!({"reboot":id,"coordinator_contact":false,"records_unchanged":true})
        );
    }
    if scoped_denial {
        let text = log(&run, "coordinator")?;
        ensure!(
            text.contains("initial admission denied live=2 rejected=4 map=0")
                && text.matches("reject profile").count() == 4
                && (0..6)
                    .all(|slot| text.contains(&format!("joined {slot} after map 0")) == (slot < 2))
                && !text.contains("CM5_POLICY")
                && !text.contains("\"map\"")
                && fs::read_dir(run.dir.join("checkpoint"))?.next().is_none(),
            "{text}"
        );
        if vulkan {
            start_records(&store, &ids)?;
            println!(
                "{}",
                json!({"starts":6,"wrong_shader":4,"joined":2,"maps":0})
            );
            return Ok(());
        }
        epoch_records(&store, &ids[..2], FIRST)?;
        epoch_records(&store, &ids[2..4], NEXT)?;
        epoch_records(&store, &ids[4..], FIRST)?;
        ensure!(worker_starts(&store, &ids[2..4], FIRST)?
            .iter()
            .all(String::is_empty));
        println!(
            "{}",
            json!({"starts":6,"wrong_epoch":2,"foreign_job":2,"joined":2,"maps":0})
        );
        return Ok(());
    }
    if binding {
        let text = log(&run, "coordinator")?;
        let starts = worker_starts(&store, &ids, FIRST)?;
        ensure!(
            wins == 2
                && starts[..4].iter().all(|s| s.len() == 32)
                && starts[4..].iter().all(String::is_empty)
                && text.contains("initial admission denied live=2 rejected=2 map=0")
                && (0..6)
                    .all(|slot| text.contains(&format!("joined {slot} after map 0")) == (slot < 2))
                && !text.contains("CM5_POLICY")
                && !text.contains("\"map\"")
        );
        start_records(&store, &ids[..4])?;
        println!(
            "{}",
            json!({"starts":4,"tls_denials":2,"grant_denials":2,"joined":wins,"maps":0})
        );
        return Ok(());
    }
    ensure!(
        wins == ids.len()
            && worker_starts(&store, &ids, FIRST)?
                .iter()
                .all(|s| s.len() == 32)
    );
    if !cut {
        start_records(&store, &ids)?;
    }
    let text = log(&run, "coordinator")?;
    if enrollment_failure {
        let entries = fs::read_dir(run.dir.join("checkpoint"))?.count();
        let reason = if policy_failure {
            ensure!(entries == 0);
            let error = if scenario == Scenario::PolicyPending {
                ensure!(fs::read(&pending)? == b"reserved" && fs::read_dir(&policy)?.count() == 1);
                libc::EEXIST
            } else {
                ensure!(
                    revision.symlink_metadata()?.is_dir()
                        && fs::read_dir(&revision)?.next().is_none()
                        && fs::read_dir(&policy)?.count() == 2
                );
                check_revision(
                    &fs::read(&pending)?,
                    &fs::read(keys.join("current.der"))?,
                    17,
                )?;
                libc::EISDIR
            };
            format!("checkpoint rejected policy write errno {error}")
        } else if scenario == Scenario::RosterCollision {
            ensure!(entries == 1 && fs::read(roster)? == b"reserved");
            format!("checkpoint rejected roster write errno {}", libc::EEXIST)
        } else {
            ensure!(entries == 0);
            "checkpoint rejected job already active".to_owned()
        };
        ensure!(
            (0..6).all(|i| text.contains(&format!("joined {i} after map 0")))
                && text.lines().last() == Some(reason.as_str())
                && !text.contains("CM5_POLICY")
                && !text.contains("checkpoint_job")
                && !text.contains("\"map\""),
            "{text}"
        );
        println!("{}", json!({"starts":6,"denial":reason,"maps":0}));
        return Ok(());
    }
    if let Some(before) = saved {
        ensure!(checkpoint_snapshot(&run.dir.join("checkpoint"), active)? == before);
        let number = if revoke { 21 } else { 18 };
        check_revision(&fs::read(&revision)?, &fs::read(&live)?, number)?;
        ensure!(!pending.try_exists()?);
        if revoke {
            let published = usize::from(distributed_cpu || active == Some(2));
            let reason = if active.is_some() {
                "revocation policy denied before acceptance"
            } else if distributed_cpu {
                "revocation policy denied before distribution map 2"
            } else {
                "revocation policy denied before publication"
            };
            ensure!(
                text.lines().last() == Some(reason)
                    && text.matches("\"map\":").count() == published
                    && text.matches("\"field\":").count() == published
                    && text.matches("\"verified\":true").count() == published
                    && !text.contains("\"stage\":\"compute\"")
                    && text
                        .lines()
                        .filter(|l| l.starts_with("CM5_POLICY"))
                        .eq((1..=active.unwrap_or(1)).map(|m| format!("CM5_POLICY ready {m} 17 6")))
                    && (active.is_some()
                        || fs::read_dir(run.dir.join("checkpoint"))?.count() == 25),
                "{text}"
            );
            println!(
                "{}",
                json!({"starts":6,"saved":fs::read_dir(run.dir.join("checkpoint"))?.count()-1,"withdrawal":number,"maps":published})
            );
            return Ok(());
        }
        ensure!(text.contains("CM5_POLICY ready 2 18 6"));
    }
    if limited {
        let checkpoint = run.dir.join("checkpoint");
        ensure!(
            checkpoint
                .join("members.quorum.v3")
                .symlink_metadata()?
                .is_file()
                && fs::read_dir(&checkpoint)?.count() == 1
        );
        let rejected = text
            .lines()
            .filter(|l| l.starts_with("checkpoint rejected"))
            .collect::<Vec<_>>();
        // The first complete reply may come from any of the six slots.
        let failed = (0..6)
            .find(|slot| {
                rejected
                    == [format!(
                        "checkpoint rejected slot {slot} map 1 offset {} attempt 0",
                        slot * 8192
                    )]
            })
            .context("expected one initial tile rejection")?;
        let records = text
            .lines()
            .filter(|line| line.starts_with('{'))
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        ensure!(
            records.len() == 4
                && records[0] == json!({"started_epoch":FIRST})
                && records[1] == json!({"port":addr})
                && records[2]["checkpoint_job"] == JOB
                && records[3] == json!({"resume":1,"restored":0,"pending":24})
                && text
                    .lines()
                    .filter(|l| l.starts_with("CM5_POLICY"))
                    .eq(["CM5_POLICY ready 1 17 6"])
                && text
                    .lines()
                    .filter(|l| l.starts_with("checkpoint write failed"))
                    .eq([format!("checkpoint write failed errno {}", libc::EFBIG)]),
            "{text}"
        );
        println!(
            "{}",
            json!({"starts":6,"limit":32768,"failed_slot":failed,"visible_tiles":0,"maps":0})
        );
        return Ok(());
    }
    if loss || damage || corrupt {
        let checkpoint = run.dir.join("checkpoint");
        ensure!(checkpoint.join("map-1-offset-16384.tile").is_file());
        ensure!(!checkpoint.join("map-2-offset-16384.tile").try_exists()?);
        let mut expected = vec!["CM5_POLICY ready 1 17 6", "CM5_POLICY ready 2 17 6"];
        if corrupt {
            ensure!(
                fs::read(&damaged)? == vec![0; 32800]
                    && fs::read_dir(&checkpoint)?.count() == 26
                    && checkpoint.join("members.quorum.v3").is_file()
                    && (0..24).all(|i| checkpoint
                        .join(format!("map-1-offset-{}.tile", i * 8192))
                        .is_file())
                    && text
                        .lines()
                        .filter(|l| l.starts_with("checkpoint rejected"))
                        .eq(["checkpoint rejected digest map-2-offset-0.tile"])
                    && !text.contains("\"resume\":2"),
                "{text}"
            );
        } else if damage {
            expected.push("invalid result slot 2 map 2 offset 16384 attempt 0");
        } else {
            expected.extend([
                "slot 2 closed after refusal map 2 offset 16384",
                "terminal rejection slot 2 map 2 offset 16384 attempt 0",
            ]);
        }
        let records: Vec<Value> = text
            .lines()
            .filter(|l| l.starts_with('{'))
            .map(serde_json::from_str)
            .collect::<Result<_, _>>()?;
        let maps: Vec<_> = records.iter().filter(|v| v.get("map").is_some()).collect();
        let fields: Vec<_> = records
            .iter()
            .filter(|v| v.get("field").is_some())
            .collect();
        ensure!(
            maps.len() == 1
                && maps[0]["map"] == 1
                && maps[0]["tiles"] == 24
                && fields.len() == 1
                && fields[0]["stage"] == "cpu"
                && fields[0]["verified"] == true
                && fields[0]["pixels"] == 196608
                && fields[0]["errors"] == 0
                && !text.contains("second receipt")
                && !text.contains("\"backend\"")
                && text
                    .lines()
                    .filter(|l| l.starts_with("CM5_POLICY ready")
                        || l.contains("refusal")
                        || l.contains("invalid result")
                        || l.contains("rejection"))
                    .eq(expected),
            "{text}"
        );
        println!(
            "{}",
            json!({"starts":6,(if corrupt {"restore_abort"} else if damage {"invalid_reply"} else {"device_loss"}):2,"verified":1,"compute_published":false})
        );
        return Ok(());
    }
    if limits {
        let mutation = if vulkan {
            "CM5_LIMIT mutated word 8191 value 0"
        } else {
            "CM5_LIMIT mutated word 1365 value 12745265"
        };
        ensure!(
            text.lines()
                .filter(|l| l.starts_with("CM5_LIMIT"))
                .eq(std::iter::once(mutation.to_owned())
                    .chain((0..6).map(|i| format!("CM5_LIMIT denied {i}"))))
                && !text.contains("\"map\"")
                && !text.contains("\"field\""),
            "{text}"
        );
        println!(
            "{}",
            json!({"starts":6,"contacts":wins,"rejections":6,"maps":0,"vulkan":vulkan})
        );
        return Ok(());
    }
    if denied {
        ensure!(
            text.lines()
                .any(|line| line == "policy acknowledgement failed slot 2 map 1")
                && (0..6).all(|i| text.contains(&format!("joined {i} after map 0")))
                && !text.contains("CM5_POLICY")
                && !text.contains("\"map\"")
                && !text.contains("\"field\"")
        );
        let reason = if stale { "stale_policy" } else { "missing_icd" };
        let mut report = json!({"starts":6,"key_version":1,"contacts":wins,"maps":0,"denied":true});
        report[reason] = json!(2);
        println!("{report}");
        return Ok(());
    }
    let results: Vec<Value> = text
        .lines()
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .collect();

    ensure!((0..6).all(|slot| text
        .lines()
        .filter(|l| *l == format!("joined {slot} after map 0"))
        .count()
        == 1));
    if vulkan {
        let fields: Vec<_> = results
            .iter()
            .filter(|v| v.get("field").is_some())
            .collect();
        ensure!(
            fields.len() == 2
                && fields[0]["stage"] == "cpu"
                && fields[1]["stage"] == "compute"
                && fields.iter().all(|v| v["field"] == "mandelbrot"
                    && v["pixels"] == 196608
                    && v["capped"] == 44979
                    && v["errors"] == 0
                    && v["verified"] == true)
        );
        let receipt = output(
            Command::new(run.root.join("check-dispatch"))
                .current_dir(&run.dir)
                .args([
                    "fleet",
                    if cut { "2" } else { "0" },
                    if confirm { "confirmed" } else { "timed" },
                ]),
        )?;
        ensure!(
            serde_json::from_str::<Value>(&receipt)?
                == json!({"dispatches":24+usize::from(cut),"credited":24,"matched":true})
        );
        println!("{receipt}");
    } else {
        let steps: Vec<_> = results.iter().filter(|v| v.get("step").is_some()).collect();
        ensure!(
            steps.len() == maps
                && steps.iter().enumerate().all(|(i, v)| v["step"] == i + 1
                    && v["points"] == 32771
                    && v["verified"] == true)
                && steps[maps - 1]["sum"] == if cpu_cut { 4045088 } else { 4031247 }
        );
        if cpu_cut {
            ensure!(
                text.contains("discarded 2752 partial bytes at 23 completed tiles")
                    && text.contains("lost 2 map 5 offset 2732")
                    && text.contains("policy distribution denied map 6 missing slot 2")
                    && !text.contains("CM5_POLICY ready 6")
                    && !text.contains("\"status\":0")
            );
        }
    }
    let rows: Vec<_> = results.iter().filter(|v| v.get("map").is_some()).collect();
    ensure!(
        rows.len() == maps
            && rows.iter().enumerate().all(|(i, v)| v["map"] == i + 1
                && v["tiles"] == 24
                && v["retries"] == usize::from(cut && i + 1 == maps)
                && (0..ids.len()).all(|slot| v["completed"][slot]
                    .as_u64()
                    .is_some_and(|n| (n == 0) == (cut && i + 1 == maps && slot == 2)))
                && v["completed"].as_array().is_some_and(
                    |a| a.len() == 6 && a.iter().filter_map(Value::as_u64).sum::<u64>() == 24
                ))
    );
    println!(
        "{}",
        json!({"boots":fleet_boots,"distinct_boots":boots.len(),"admitted":wins,"verified":maps,"retries":usize::from(cut),"key_version":1,"guest_tiles":rows.iter().map(|v|&v["completed"]).collect::<Vec<_>>()})
    );
    if let Some(reservation) = reservation {
        atomic::retire(&run, &mut store, &reservation, &ids)?;
    }
    Ok(())
}

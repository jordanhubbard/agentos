// SPDX-License-Identifier: BSD-2-Clause
//! Independent Linux kernels with disposable one-use worker credentials.
use super::*;
use sha2::{Digest, Sha256};
use std::net::{Shutdown, TcpStream};
use std::os::unix::fs::PermissionsExt;

fn image(
    run: &Run,
    keys: &Path,
    permit: &Path,
    id: &str,
    root: &Path,
    slot: usize,
    arm: bool,
) -> Result<()> {
    let tree = root.join("tree");
    let mut files = Vec::new();
    for dir in [
        "dev",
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
        add(&keys.join("current.der"), file)?;
        fs::set_permissions(tree.join(file), fs::Permissions::from_mode(0o600))?;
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
    for (file, value) in [
        ("slot", slot.to_string()),
        (
            "epoch",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs()
                .to_string(),
        ),
        ("state/worker.quorum.v1", format!("{id}\n")),
        ("permit/grant", format!("{id} {FIRST} 127.0.0.1:2379\n")),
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

fn cpu(keys: &Path, slot: Option<usize>, port: u16) -> Command {
    let mut cmd = command("./race-pool");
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
        .args(["software", "-"]);
    if let Some(i) = slot {
        cmd.arg(i.to_string());
    }
    cmd
}

#[test]
#[ignore = "requires make qualification-cm5-worker-race"]
fn two_kernels() -> Result<()> {
    exercise(false)
}

#[test]
#[ignore = "requires make qualification-cm5-worker-fleet"]
fn mixed_fleet() -> Result<()> {
    exercise(true)
}

fn exercise(fleet: bool) -> Result<()> {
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
        let der = command("openssl")
            .args(["x509", "-outform", "DER", "-in"])
            .arg(keys.join(role).join("cert.pem"))
            .output()?;
        ensure!(der.status.success() && !der.stdout.is_empty());
        ids.push(format!("{:x}", Sha256::digest(der.stdout)));
    }
    let store = Cluster::bootstrap(&run, "cm5-race", false, &principals)?;
    setup_workers(&store, &ids)?;
    let permits = worker_grants(&store, &ids, FIRST)?;
    // Let the Make credential trap also cover a killed test process.
    let private = private_dir().tempdir_in(&keys)?;
    let mut cmd = cpu(&keys, None, 0);
    let mut pins = String::new();
    for (i, id) in ids.iter().enumerate() {
        let arm = fleet && i % 2 == 0;
        image(
            &run,
            &keys,
            permits[i].path(),
            id,
            &private.path().join(i.to_string()),
            i,
            arm,
        )?;
        let bin = run
            .root
            .join(if arm { "race-pool-arm" } else { "race-pool" });
        pins.push_str(&format!("{:x}\n", Sha256::digest(fs::read(bin)?)));
    }
    if fleet {
        let file = private.path().join("pins");
        fs::write(&file, pins)?;
        cmd.env("CM5_WORKER_DIGESTS", file);
    }
    let mut owner = run.launch(&mut cmd, "coordinator")?;
    let addr = port(&run)?;
    let mut guests = Vec::new();
    let mut voters = Vec::new();
    let mut jobs = Vec::new();
    let labels: &[&str] = if fleet {
        &["arm0", "x86-1", "arm2", "x86-3", "arm4", "x86-5"]
    } else {
        &["a", "b"]
    };
    for (i, &label) in labels.iter().enumerate() {
        let slot = if fleet { i } else { 0 };
        let arm = fleet && slot % 2 == 0;
        let boot = if arm {
            PathBuf::from(std::env::var("CM5_FLEET_KERNEL")?)
        } else {
            kernel.clone()
        };
        let voter = TcpListener::bind("127.0.0.1:0")?;
        let job = TcpListener::bind("127.0.0.1:0")?;
        let net = format!(
            "user,id=net,restrict=on,guestfwd=tcp:10.0.2.100:2379-tcp:{},\
             guestfwd=tcp:10.0.2.100:5306-tcp:{}",
            voter.local_addr()?,
            job.local_addr()?
        );
        voters.push(voter);
        jobs.push(job);
        guests.push(
            run.launch(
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
                    if arm { "1024M" } else { "512M" },
                    "-kernel",
                ])
                .arg(boot)
                .arg("-initrd")
                .arg(private.path().join(slot.to_string()).join("initrd"))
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
            )?,
        );
    }
    let mut streams = Vec::new();
    for (i, voter) in voters.iter().enumerate() {
        voter.set_nonblocking(true)?;
        let start = Instant::now();
        let s = loop {
            match voter.accept() {
                Ok((s, _)) => break s,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
            ensure!(
                guests[i].0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(10),
                "guest {i} missing"
            );
            sleep(Duration::from_millis(5));
        };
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
        job.set_nonblocking(true)?;
        let (s, _) = job.accept()?;
        s.set_read_timeout(Some(Duration::from_secs(15)))?;
        contacts.push(std::thread::spawn(move || -> Result<bool> {
            let mut hello = [0; 1];
            if s.peek(&mut hello)? == 0 {
                return Ok(false);
            }
            ensure!(hello[0] == 22);
            s.set_read_timeout(None)?;
            relay(s, TcpStream::connect(("127.0.0.1", addr))?)?;
            Ok(true)
        }));
    }
    let mut peers = Vec::new();
    for i in ids.len()..6 {
        peers.push(run.launch(&mut cpu(&keys, Some(i), addr), &format!("worker-{i}"))?);
    }
    for guest in &mut guests {
        guest.finish(45)?;
    }
    for peer in &mut peers {
        peer.finish(10)?;
    }
    owner.finish(10)?;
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
        ensure!(text.contains("CM5_STATE restored local 17 received 17"));
        if contacted {
            ensure!(
                text.lines().any(|l| l == "CM5_EXIT 0")
                    && text.contains(&format!("\"started_epoch\":\"{FIRST}\""))
                    && text.matches("CM5_POLICY applied ").count() == 6
                    && (1..=6).all(|m| text
                        .lines()
                        .any(|l| l == format!("CM5_POLICY applied {m} 17 {slot}")))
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
    ensure!(
        wins == ids.len()
            && worker_starts(&store, &ids, FIRST)?
                .iter()
                .all(|s| s.len() == 32)
    );
    for id in &ids {
        let record: Value = serde_json::from_str(&output(store.ctl("root").args([
            "get",
            &format!("cm5/worker/{id}/start/{FIRST}"),
            "-w",
            "json",
        ]))?)?;
        ensure!(record["kvs"][0]["version"] == 1);
    }
    let text = log(&run, "coordinator")?;
    let results: Vec<Value> = text
        .lines()
        .filter_map(|s| serde_json::from_str::<Value>(s).ok())
        .collect();
    let steps: Vec<_> = results.iter().filter(|v| v.get("step").is_some()).collect();
    ensure!(
        (0..6).all(|slot| text
            .lines()
            .filter(|l| *l == format!("joined {slot} after map 0"))
            .count()
            == 1)
            && steps.len() == 6
            && steps
                .iter()
                .enumerate()
                .all(|(i, v)| v["step"] == i + 1 && v["points"] == 32771 && v["verified"] == true)
            && steps[5]["sum"] == 4031247
    );
    let rows: Vec<_> = results.iter().filter(|v| v.get("map").is_some()).collect();
    ensure!(
        rows.len() == 6
            && rows.iter().enumerate().all(|(i, v)| v["map"] == i + 1
                && v["tiles"] == 24
                && v["retries"] == 0
                && (0..ids.len()).all(|slot| v["completed"][slot].as_u64().is_some_and(|n| n > 0))
                && v["completed"].as_array().is_some_and(
                    |a| a.len() == 6 && a.iter().filter_map(Value::as_u64).sum::<u64>() == 24
                ))
    );
    println!(
        "{}",
        json!({"boots":boots.len(),"admitted":wins,"verified":6,"retries":0,"key_version":1,"guest_tiles":rows.iter().map(|v|&v["completed"]).collect::<Vec<_>>()})
    );
    Ok(())
}

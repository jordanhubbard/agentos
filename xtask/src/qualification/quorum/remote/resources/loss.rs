// SPDX-License-Identifier: BSD-2-Clause
//! The outer test process releases only a preconfigured SSH command.
//! It never receives a quorum role or takes over as the decision maker.
use super::*;
use crate::cmd_test::qualification::{cleanup, Suite};
use std::os::unix::net::UnixListener;

// The test operator owns both board consoles. Neither worker receives
// the other board's monitor, console or storage credential.
fn ready_path() -> PathBuf {
    std::env::temp_dir().join("source-ready.sock")
}

pub(super) fn request_source(links: &Links) -> Result<()> {
    let mut sock = std::os::unix::net::UnixStream::connect(ready_path())?;
    sock.set_read_timeout(Some(Duration::from_secs(230)))?;
    serde_json::to_writer(&mut sock, &(&links.dir, &links.id, links.service))?;
    sock.shutdown(std::net::Shutdown::Write)?;
    let mut reply = [0];
    sock.read_exact(&mut reply)?;
    ensure!(reply == [1], "source not ready");
    Ok(())
}

fn source(run: &Run, listener: &UnixListener) -> Result<Option<(Links, guest::Board)>> {
    let (mut sock, _) = match listener.accept() {
        Ok(pair) => pair,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    sock.set_read_timeout(Some(Duration::from_secs(3)))?;
    let (dir, id, service): (PathBuf, String, u16) = serde_json::from_reader((&sock).take(1024))?;
    ensure!(
        dir.canonicalize()?.parent() == Some(std::env::temp_dir().canonicalize()?.as_path())
            && id.len() == 16
            && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid guest source"
    );
    let links = Links {
        disk: dir.join("disk.raw"),
        dir,
        id,
        service,
    };
    let board = guest::Board::boot(run, &links, 1)?;
    run.event(json!({"phase":"source-ready","pid":board.pid()}))?;
    sock.write_all(&[1])?;
    Ok(Some((links, board)))
}

pub(super) fn socket() -> PathBuf {
    std::env::temp_dir().join("release.sock")
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Cut {
    launcher: u32,
    children: Vec<i32>,
    clients: Vec<u32>,
    home: PathBuf,
    instance: String,
    service: u16,
    admin: [u16; 2],
    frozen: u32,
    first: u32,
}

pub(super) fn cut(
    run: &Run,
    links: &Links,
    frozen: u32,
    first: u32,
    nodes: [&Machine; 4],
    clients: Vec<u32>,
) -> Result<()> {
    let launcher = std::process::id();
    let cut = Cut {
        launcher,
        children: cleanup::children(launcher as i32)?,
        clients,
        home: links.dir.clone(),
        instance: links.id.clone(),
        service: links.service,
        admin: [nodes[2].admin, nodes[3].admin],
        frozen,
        first,
    };
    let mut file = File::create_new(run.dir.join("cut.json"))?;
    serde_json::to_writer(&mut file, &cut)?;
    file.sync_all()?;
    run.event(json!({"phase":"armed-loss","launcher":launcher,"frozen":frozen,"first":first}))?;
    unsafe {
        libc::raise(libc::SIGKILL);
    }
    bail!("failed to inject launcher death")
}

fn same(mut a: Vec<i32>, mut b: Vec<i32>) -> bool {
    a.sort_unstable();
    b.sort_unstable();
    a == b && a.iter().all(|p| *p > 1) && a.windows(2).all(|p| p[0] != p[1])
}

fn adopted() -> Result<Vec<i32>> {
    cleanup::children(std::process::id() as i32)
}

fn verify_children(cut: &Cut, board: Option<i32>) -> Result<Vec<i32>> {
    let mut expected = cut.children.clone();
    expected.extend(board);
    ensure!(
        cut.children.len() == 11 && cut.clients.len() == 4 && same(adopted()?, expected),
        "unexpected descendants"
    );
    let mut services = Vec::new();
    let mut voters = 0;
    for &pid in &cut.children {
        let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
        let name = exe
            .file_name()
            .and_then(|s| s.to_str())
            .context("child executable")?;
        if cut.clients.contains(&(pid as u32)) {
            ensure!(name == "ssh", "wrong client");
        } else {
            match name {
                "etcd" => voters += 1,
                "qemu-system-x86_64" => (),
                _ => bail!("unexpected adopted service {name}"),
            }
            services.push(pid);
        }
    }
    ensure!(services.len() == 7 && voters == 2, "missing voter or VM");
    Ok(services)
}

fn replies(run: &Run, cut: &Cut) -> Result<()> {
    let start = Instant::now();
    for (&pid, (role, expected)) in cut.clients.iter().zip([
        ("arbiter", "armed\nownership committed\n"),
        ("beta", "start pending\nstart permitted\n"),
        ("storage", "grant pending\napplied\n"),
        ("network", "grant pending\napplied\n"),
    ]) {
        let mut status = 0;
        loop {
            let rc = unsafe { libc::waitpid(pid as i32, &mut status, libc::WNOHANG) };
            if rc == pid as i32 {
                break;
            }
            ensure!(
                rc == 0 && start.elapsed() < Duration::from_secs(20),
                "lost {role} command"
            );
            sleep(Duration::from_millis(25));
        }
        let text = fs::read_to_string(run.dir.join(format!("barrier-{role}.log")))?;
        ensure!(status == 0 && text == expected, "invalid {role} response");
        run.event(json!({"phase":"adopted-reply","role":role,"pid":pid,"response":text.trim()}))?;
    }
    Ok(())
}

fn sample(run: &Run, cut: &Cut, label: &str) -> Result<[[u32; 5]; 2]> {
    let mut out = [[0; 5]; 2];
    for (i, role) in ["storage", "network"].into_iter().enumerate() {
        let home = cut.home.join(role);
        let mut ssh = crate::cmd_test::seeded_ssh_command(
            &home.join("admin"),
            cut.admin[i],
            &home.join("known"),
            "root",
        );
        ssh.env_remove("SSH_AUTH_SOCK");
        out[i] = read_status(run, ssh, role, label)?;
    }
    Ok(out)
}

pub(in super::super) fn exercise(run: &Run) -> Result<Value> {
    cleanup::subreaper()?;
    let listener = UnixListener::bind(socket())?;
    listener.set_nonblocking(true)?;
    let ready = if guest_mode() {
        let s = UnixListener::bind(ready_path())?;
        s.set_nonblocking(true)?;
        Some(s)
    } else {
        None
    };
    let mut source_board = None;
    let mut cmd = cleanup::child(run, Suite::ClusterRemoteFence, "qualification-inner")?;
    cmd.env("AOS_FENCE_CHILD", "1");
    crate::cmd_test::bind_to_launcher(&mut cmd);
    let mut worker = Process(cmd.spawn()?);
    let start = Instant::now();
    let status = loop {
        if let Some(s) = &ready {
            if source_board.is_none() {
                source_board = source(run, s)?;
            }
        }
        if let Some(s) = worker.0.try_wait()? {
            break s;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(350),
            "launcher deadline"
        );
        sleep(Duration::from_millis(30));
    };
    ensure!(
        status.signal() == Some(libc::SIGKILL) && !run.dir.join("scenario.json").try_exists()?,
        "unexpected launcher outcome {status}"
    );
    let cut: Cut = serde_json::from_slice(&fs::read(run.dir.join("cut.json"))?)?;
    ensure!(
        cut.launcher == worker.0.id()
            && cut.home.canonicalize()?.parent()
                == Some(std::env::temp_dir().canonicalize()?.as_path()),
        "foreign cut"
    );
    ensure!(
        source_board.is_some() == guest_mode(),
        "missing source board"
    );
    let services = verify_children(&cut, source_board.as_ref().map(|(_, b)| b.pid()))?;
    let disk = cut.home.join("disk.raw");
    held(run, &disk, cut.service, "after-death")?;
    run.event(json!({"phase":"launcher-reaped","launcher":cut.launcher,"signal":status.signal(),"services":services,"clients":cut.clients}))?;
    let (mut trigger, _) = listener.accept()?;
    trigger.write_all(b"!")?;
    drop(trigger);
    replies(run, &cut)?;
    let a = sample(run, &cut, "after-transfer")?;
    if let Some((links, mut board)) = source_board {
        ensure!(
            links.id == cut.instance && links.dir == cut.home && links.service == cut.service,
            "source mismatch"
        );
        run.event(json!({"phase":"source-after-loss","pid":board.pid()}))?;
        guest::exercise(run, &links, &mut board, cut.admin)?;
    }
    let first = progress(run, cut.service, &cut.instance, 2, cut.frozen)?;
    let last = progress(run, cut.service, &cut.instance, 2, first + 5)?;
    let b = sample(run, &cut, "continued")?;
    for (x, y) in a.iter().zip(b) {
        ensure!(
            x[0] == 2 && y[0] == 2 && y[1] > x[1] && y[2] > x[2],
            "missing progress or stale denial"
        );
    }
    held(run, &disk, cut.service, "post-transfer")?;
    ensure!(same(services.clone(), adopted()?), "unexpected survivors");
    for &pid in &services {
        let mut status = 0;
        ensure!(
            unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) } == 0,
            "service exited"
        );
    }
    let reaped = cleanup::drain()?;
    ensure!(
        same(services, reaped.clone()) && adopted()?.is_empty(),
        "cleanup mismatch"
    );
    let data = fs::read(&disk)?;
    let journal = if guest_mode() {
        guest::verify(run, &data, &cut.instance)?;
        &data[..8192 * 512]
    } else {
        &data
    };
    let (one, two) = history(journal, &cut.instance, cut.first, last)?;
    ensure!(one == cut.frozen as usize, "write after seal");
    run.event(json!({"phase":"verified","source":one,"destination":two,"volume":sha256_file(&disk)?,"reaped":reaped}))?;
    Ok(
        json!({"instance":cut.instance,"first_witness":std::env::var("AOS_FENCE_FIRST").unwrap_or_else(|_|"storage".into()),"sealed":cut.frozen,"source":one,"destination":two,"first":first,"last":last,"guest_io":guest_mode(),"scope":"launcher SIGKILL before takeover on one Linux host"}),
    )
}

#[test]
fn exact_descendants() {
    assert!(same(vec![3, 2], vec![2, 3]));
    assert!(!same(vec![3, 2], vec![3, 4]));
    assert!(!same(vec![3, 3], vec![3, 3]));
    assert!(!same(vec![3], vec![3, 4]));
    assert!(!same(vec![1], vec![1]));
}

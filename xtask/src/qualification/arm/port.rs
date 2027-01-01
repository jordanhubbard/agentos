// Local host operator -> private Unix socket -> PL011 -> sDDF -> manager PPC.
use super::*;
use std::io::Read;

const START: u8 = 1;
const STOP: u8 = 2;
const STATUS: u8 = 3;
const OK: u8 = 4;
const DENIED: u8 = 5;
const INVALID: u8 = 128;
const ORDER: u8 = 129;

fn xor(data: &[u8]) -> u8 {
    data.iter().fold(0, |a, b| a ^ b)
}
fn request(seq: u8, op: u8, id: u8, epoch: u8) -> [u8; 8] {
    let mut data = [1, seq, op, id, epoch, 0, 0, 0];
    data[7] = xor(&data);
    data
}

struct Operator<'a> {
    socket: UnixStream,
    run: &'a Run,
    name: &'a str,
    serial: PathBuf,
    start: Instant,
}
impl Operator<'_> {
    fn exchange(&mut self, data: [u8; 8], expected: u8, state: [u8; 3]) -> Result<[u64; 4]> {
        let (observed, counters) = self.frame(data, expected)?;
        ensure!(
            observed == state,
            "unexpected state {observed:?} for {data:?}"
        );
        Ok(counters)
    }

    fn frame(&mut self, data: [u8; 8], expected: u8) -> Result<([u8; 3], [u64; 4])> {
        ensure!(
            self.start.elapsed() < Duration::from_secs(60),
            "operator deadline"
        );
        let sent = Instant::now();
        if data == request(4, START, 1, 1) && expected == OK {
            self.socket.write_all(&data[..7])?;
            sleep(Duration::from_millis(100));
            if cfg!(test) && self.name == "primary" {
                // Release has no diagnostic stream. Check only that no reply escaped.
                self.socket.set_nonblocking(true)?;
                let result = self.socket.read(&mut [0]);
                self.socket.set_nonblocking(false)?;
                ensure!(
                    matches!(result, Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock),
                    "early primary reply"
                );
            } else {
                ensure!(
                    !fs::read_to_string(&self.serial)?.contains("resumed="),
                    "partial frame admitted"
                );
            }
            self.socket.write_all(&data[7..])?;
        } else {
            self.socket.write_all(&data)?;
        }
        let mut reply = [0; 39];
        self.socket
            .read_exact(&mut reply)
            .with_context(|| format!("{} missing reply to {data:?}", self.name))?;
        let mut counters = [0; 4];
        for (slot, chunk) in counters.iter_mut().zip(reply[6..38].chunks_exact(8)) {
            *slot = u64::from_le_bytes(chunk.try_into()?);
        }
        self.run.event(json!({"operator":self.name,"request":data,"header":&reply[..6],"counters":counters,"elapsed_us":sent.elapsed().as_micros()}))?;
        ensure!(
            xor(&reply) == 0 && reply[..3] == [1, data[1], expected],
            "invalid reply to {data:?}: {reply:?}"
        );
        if expected >= INVALID {
            ensure!(counters == [0; 4], "disclosed status");
        }
        Ok((reply[3..6].try_into()?, counters))
    }

    // START resumes a TCB. Its fault may arrive after the first snapshot.
    // Poll status only. Never repeat START to resolve that race.
    fn successor(&mut self, seq: u8, id: u8, frozen: [u64; 4]) -> Result<u8> {
        ensure!(id == 2 && seq <= 247, "invalid successor");
        let mut previous = frozen;
        for n in seq..=seq + 8 {
            let data = if n == seq {
                request(n, START, id, id)
            } else {
                request(n, STATUS, 0, 0)
            };
            let (state, c) = self.frame(data, OK)?;
            if successor_done(previous, state, c)? {
                return Ok(n);
            }
            previous = c;
        }
        bail!("successor never retired")
    }

    fn exercise(&mut self) -> Result<()> {
        let idle = [0, 1, 0];
        let running = [1, 1, 0];
        let stopped = [0, 2, 1];
        let done = [0, 3, 3];
        let mut damaged = request(1, START, 1, 1);
        damaged[7] ^= 1;
        self.exchange(damaged, INVALID, [0; 3])?;
        self.exchange(request(2, START, 1, 1), ORDER, [0; 3])?;
        ensure!(
            self.exchange(request(1, STATUS, 0, 0), OK, idle)? == [0; 4],
            "premature work"
        );
        self.exchange(request(2, START, 3, 1), DENIED, idle)?;
        self.exchange(request(3, START, 1, 2), DENIED, idle)?;
        self.exchange(request(4, START, 1, 1), OK, running)?;
        self.exchange(request(4, START, 1, 1), ORDER, [0; 3])?;
        self.exchange(request(5, START, 2, 1), DENIED, running)?;
        let before = self.exchange(request(6, STOP, 1, 2), DENIED, running)?;
        let mut seq = 7;
        loop {
            let after = self.exchange(request(seq, STATUS, 0, 0), OK, running)?;
            seq += 1;
            ensure!(
                after[1] == 0 && after[3] == 0 && seq < 80,
                "missing exclusive progress"
            );
            if after[0] > before[0] && after[0] >= 4096 {
                break;
            }
        }
        if self.name == "port-close" {
            for n in seq..=255 {
                self.exchange(request(n, STATUS, 0, 0), OK, running)?;
            }
            self.exchange(request(255, START, 2, 1), DENIED, [0; 3])?;
            self.exchange(request(255, STOP, 1, 2), DENIED, running)?;
            self.exchange(request(255, STOP, 1, 1), OK, stopped)?;
            self.exchange(request(255, STOP, 1, 1), ORDER, [0; 3])?;
            self.exchange(request(1, START, 2, 2), ORDER, [0; 3])?;
            return Ok(());
        }
        let frozen = self.exchange(request(seq, STOP, 1, 1), OK, stopped)?;
        ensure!(
            frozen[0] >= 4096 && (frozen[0] + 3..=frozen[0] + 4).contains(&frozen[2]),
            "wrong denial count"
        );
        seq += 1;
        ensure!(
            self.exchange(request(seq, START, 1, 2), DENIED, stopped)? == frozen,
            "retired state changed"
        );
        seq += 1;
        ensure!(
            self.exchange(request(seq, START, 2, 1), DENIED, stopped)? == frozen,
            "epoch accepted"
        );
        seq += 1;
        let mut retired = frozen;
        retired[1] = 1;
        retired[3] = 3;
        seq = self.successor(seq, 2, frozen)?;
        // Cross both queue boundaries and exhaust this boot's sequence space.
        for n in seq + 1..=255 {
            ensure!(
                self.exchange(request(n, STATUS, 0, 0), OK, done)? == retired,
                "post-fault drift"
            );
        }
        self.exchange(request(0, START, 1, 3), ORDER, [0; 3])?;
        self.exchange(request(1, START, 1, 3), ORDER, [0; 3])?;
        Ok(())
    }
}

fn boot_port(run: &Run, name: &str) -> Result<()> {
    launch(run, name, |operator| operator.exercise())
}

struct Board<'a> {
    operator: Operator<'a>,
    child: Process,
    monitor: Monitor,
    _sockets: tempfile::TempDir,
}

fn boot<'a>(run: &'a Run, name: &'a str) -> Result<Board<'a>> {
    let fat = name == "port-fat" || portable_disk();
    let sockets = private_dir().tempdir()?;
    let qmp = sockets.path().join("qmp");
    let uart = sockets.path().join("uart");
    let serial = run.dir.join(format!("{name}.serial"));
    let mut q = Command::new("qemu-system-aarch64");
    q.args([
        "-machine",
        "virt,virtualization=on,secure=off,highmem=off",
        "-cpu",
        "cortex-a57",
        "-accel",
        "tcg",
        "-m",
        "2G",
        "-smp",
        "1",
        "-nodefaults",
        "-display",
        "none",
        "-monitor",
        "none",
        "-serial",
    ])
    .arg(format!("file:{}", serial.display()))
    .arg("-serial")
    .arg(format!("unix:{},server=on,wait=off", uart.display()))
    .arg("-qmp")
    .arg(format!("unix:{},server=on,wait=off", qmp.display()));
    if fat {
        q.arg("-bios")
            .arg(run.dir.join("port-boot.bin"))
            .arg("-drive")
            .arg(format!(
                "if=none,id=media,format=raw,readonly=on,file={}/port.raw",
                run.dir.display()
            ))
            .args(["-device", "virtio-blk-pci,drive=media"]);
    } else {
        q.arg("-device").arg(format!(
            "loader,file={}/port.img,addr=0x70000000,cpu-num=0,force-raw=on",
            run.dir.display()
        ));
    }
    let start = Instant::now();
    let mut child = run.launch(&mut q, name)?;
    let monitor = Monitor::open(&qmp, &mut child)?;
    let socket = UnixStream::connect(&uart)?;
    socket.set_read_timeout(Some(Duration::from_secs(3)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    loop {
        let log = fs::read_to_string(&serial)?;
        if let Some((before, _)) = log.split_once("AOS node management UART ready") {
            if fat {
                ensure!(
                    before.matches("AOS payload matched").count() == 1,
                    "missing FAT verification"
                );
                run.event(json!({"verified_boot":name,"medium":"virtio-blk-pci","readonly":true}))?;
            }
            break;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(10) && child.0.try_wait()?.is_none(),
            "no UART"
        );
        sleep(Duration::from_millis(20));
    }
    Ok(Board {
        operator: Operator {
            socket,
            run,
            name,
            serial,
            start,
        },
        child,
        monitor,
        _sockets: sockets,
    })
}

fn launch(
    run: &Run,
    name: &str,
    exercise: impl FnOnce(&mut Operator<'_>) -> Result<()>,
) -> Result<()> {
    let fat = name == "port-fat" || portable_disk();
    let mut board = boot(run, name)?;
    exercise(&mut board.operator)?;
    board.monitor.quit(&mut board.child)?;
    let start = board.operator.start;
    let log = fs::read_to_string(&board.operator.serial)?;
    ensure!(
        !log.contains("FAILED") && !log.contains("MON|ERROR") && !log.contains("unexecuted reply"),
        "board failure"
    );
    let mut rest = log.as_str();
    for marker in [
        "AOS payload matched",
        "AOS node admission ready",
        "AOS node management UART ready",
        "AOS node resumed=1",
        "AOS node eviction complete",
        "AOS node resumed=2",
        "AOS node cross-write fault retired=2",
    ]
    .iter()
    .skip(usize::from(!fat))
    {
        if matches!(name, "port-close" | "port-quorum" | "port-quorum-claimed")
            && marker.ends_with("=2")
        {
            ensure!(!log.contains(marker), "unexpected second worker");
            continue;
        }
        ensure!(log.matches(marker).count() == 1, "wrong count for {marker}");
        rest = rest.split_once(marker).context("unexpected UART order")?.1;
    }
    if name.starts_with("port-quorum") {
        return run.event(
            json!({"boot":name,"shutdown":"QMP quit","elapsed_ms":start.elapsed().as_millis()}),
        );
    }
    run.event(json!({"boot":name,"shutdown":"QMP quit","elapsed_ms":start.elapsed().as_millis(),"exhausted":255}))
}

pub(super) fn test(run: &Run, dir: &Path) -> Result<()> {
    let out = dir.join("port");
    fs::create_dir(&out)?;
    for elf in ["manager.elf", "first.elf", "second.elf", "service.elf"] {
        fs::copy(dir.join("qemu_virt_aarch64").join(elf), out.join(elf))?;
    }
    let system = fs::read_to_string(run.root.join("boards/rpi5/admission.system"))?;
    let controller = r#"<protection_domain name="controller" priority="100">"#;
    ensure!(
        system.matches(controller).count() == 1,
        "missing controller"
    );
    let config = system
        .replace(
            "<system>",
            &format!(
                "<system>\n{}",
                include_str!("../../../../boards/rpi5/port.xml")
            ),
        )
        .replace(
            controller,
            r#"<protection_domain name="controller" priority="97" budget="1000" period="10000">
        <map mr="front" vaddr="0x5002000" perms="rw"/>"#,
        );
    fs::write(out.join("port.system"), config)?;
    run.step(
        "build-port",
        Command::new("make")
            .arg("-f")
            .arg(run.root.join("boards/rpi5/admission.mk"))
            .args(["port", "TARGET=qemu_virt_aarch64"])
            .arg(format!("SDK={}/microkit-sdk-2.3.1", dir.display()))
            .arg(format!("OUT={}", out.display())),
        60,
    )?;
    for name in ["port.img", "port-report.txt", "port.system"] {
        fs::copy(out.join(name), run.dir.join(name))?;
    }
    let report = fs::read_to_string(out.join("port-report.txt"))?;
    ensure!(
        reviewed_cnodes(&report, include_str!("../../../../boards/rpi5/port.caps"))?
            && report.contains("'frame_mr_uart_000000000' @ 0x000009040000"),
        "unexpected port authority"
    );
    boot_port(run, "port")?;
    boot_port(run, "port-close")?;
    fs::copy(out.join("port.img"), out.join("agentos.img"))?;
    run.step(
        "port-loader",
        Command::new("make")
            .arg("-C")
            .arg(dir)
            .arg("-f")
            .arg(run.root.join("boards/rpi5/media.mk"))
            .arg("port-boot"),
        240,
    )?;
    fs::copy(
        dir.join("virtboot/u-boot.bin"),
        run.dir.join("port-boot.bin"),
    )?;
    let disk = run.dir.join("port.raw");
    fs::copy(run.dir.join("missing.raw"), &disk)?;
    run.step(
        "port-copy",
        Command::new("mcopy")
            .env("SOURCE_DATE_EPOCH", "1720396800")
            .env("TZ", "UTC")
            .args(["-i", &format!("{}@@1048576", disk.display())])
            .arg(out.join("port.img"))
            .arg("::agentos.img"),
        30,
    )?;
    boot_port(run, "port-fat")
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Healthy,
    Minority,
    Discard,
    Timeout,
    Pending,
    Claimed,
}

fn portable_disk() -> bool {
    std::env::var_os("AOS_PORTABLE_LAB").is_some()
}

const DISK: &str = "port.raw";
const LOADER: &str = "port-boot.bin";

fn stage_fat(run: &Run) -> Result<String> {
    use std::os::unix::fs::OpenOptionsExt;
    const MANIFEST: &str = include_str!("../../../../boards/qemu-aarch64/admission.sha256");
    let source = run.root.join("admission");
    ensure!(
        source.symlink_metadata()?.is_dir(),
        "expected admission directory"
    );
    for (name, size) in [(DISK, 100663296u64), (LOADER, 1058456u64)] {
        let from = source.join(name);
        let target = run.dir.join(name);
        let meta = from.symlink_metadata()?;
        ensure!(
            meta.is_file() && meta.len() == size,
            "invalid admission file {name}"
        );
        let input = File::options()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(&from)?;
        ensure!(input.metadata()?.is_file(), "regular file required");
        let mut copy = File::create_new(&target)?;
        ensure!(
            std::io::copy(&mut input.take(size + 1), &mut copy)? == size,
            "changed size {name}"
        );
        drop(copy);
        let digest = sha256_file(&target)?;
        ensure!(
            MANIFEST
                .lines()
                .any(|line| line == format!("{digest}  admission/{name}")),
            "unapproved admission file {name}"
        );
        run.event(json!({"admission_file":name,"sha256":digest}))?;
    }
    sha256_file(&run.dir.join(DISK))
}

fn link_media(parent: &Run, trial: &Run) -> Result<()> {
    let names: &[&str] = if portable_disk() {
        &[DISK, LOADER]
    } else {
        &["port.img"]
    };
    for name in names {
        fs::hard_link(parent.dir.join(name), trial.dir.join(name))?;
    }
    Ok(())
}

fn pinned(run: &Run) -> Result<String> {
    if portable_disk() {
        return stage_fat(run);
    }
    let source = std::env::var_os("ARM_PORT_IMAGE")
        .context("set ARM_PORT_IMAGE to the qualified port.img")?;
    let target = run.dir.join("port.img");
    let input = File::open(source)?;
    ensure!(input.metadata()?.is_file(), "regular file required");
    let mut copy = File::create_new(&target)?;
    std::io::copy(&mut input.take(2831077), &mut copy)?;
    drop(copy);
    let digest = sha256_file(&target)?;
    ensure!(
        digest == "981323a19b10e8f4d637299729651d3fcf945cfb6711970c2212b44705122436",
        "unqualified UART payload"
    );
    Ok(digest)
}

pub(in super::super) fn authority(run: &Run, recover: bool) -> Result<Value> {
    let digest = pinned(run)?;
    use Case::*;
    let cases: &[(&str, Case)] = if recover {
        &[
            ("discard", Discard),
            ("timeout", Timeout),
            ("pending", Pending),
            ("claimed", Claimed),
        ]
    } else {
        &[("healthy", Healthy), ("minority", Minority)]
    };
    for &(dir, case) in cases {
        let child = run.child(dir)?;
        link_media(run, &child)?;
        scenario(&child, digest.clone(), case)?;
    }
    if recover {
        return Ok(
            json!({"digest":digest,"restored_stores":4,"withheld_after_claim":1,"successors":3,"physical_hosts":0}),
        );
    }
    Ok(
        json!({"digest":digest,"healthy_starts":2,"minority_case_starts_before_loss":1,"starts_after_loss":0,"physical_hosts":0}),
    )
}

fn scenario(run: &Run, digest: String, case: Case) -> Result<()> {
    use super::super::quorum::membership::worker::{Decision, Slot};
    let mut slot = Slot::new(run, digest)?;
    let recover = matches!(
        case,
        Case::Discard | Case::Timeout | Case::Pending | Case::Claimed
    );
    let name = if case == Case::Claimed {
        "port-quorum-claimed"
    } else if recover {
        "port-quorum-restart"
    } else if case == Case::Minority {
        "port-quorum"
    } else {
        "port-quorum-control"
    };
    launch(run, name, |op| {
        slot.propose(2)?;
        ensure!(
            matches!(slot.decide(run, 1)?, Decision::Rejected),
            "stale decision"
        );
        slot.propose(1)?;
        let Decision::Granted(permit) = slot.decide(run, 1)? else {
            bail!("no grant")
        };
        slot.propose(1)?;
        ensure!(
            matches!(slot.decide(run, 1)?, Decision::Rejected),
            "duplicate grant"
        );
        slot.propose(2)?;
        ensure!(
            matches!(slot.decide(run, 2)?, Decision::Rejected),
            "overlap"
        );
        ensure!(
            op.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
            "early start"
        );
        let id = permit.consume();
        let before = op.exchange(request(2, START, id, id), OK, [1, 1, 0])?;
        let mut n = 3;
        loop {
            let counters = op.exchange(request(n, STATUS, 0, 0), OK, [1, 1, 0])?;
            n += 1;
            ensure!(
                n < 80 && counters[1] == 0 && counters[3] == 0,
                "no exclusive progress"
            );
            if counters[0] >= 4096 && counters[0] > before[0] {
                break;
            }
        }
        let frozen = op.exchange(request(n, STOP, id, id), OK, [0, 2, 1])?;
        ensure!(
            frozen[0] >= 4096 && frozen[1] == 0 && frozen[3] == 0,
            "bad retirement"
        );
        slot.retire(run, id)?;
        ensure!(
            matches!(slot.decide(run, 2)?, Decision::Rejected),
            "old proposal survived retirement"
        );
        slot.propose(2)?;
        if case != Case::Minority {
            let next = if recover {
                if case == Case::Claimed {
                    slot.discard_claim(run)?;
                } else if case == Case::Pending {
                    slot.restart_pending(run)?;
                } else {
                    slot.interrupt(run, case == Case::Discard)?;
                }
                ensure!(
                    op.exchange(request(n + 1, STATUS, 0, 0), OK, [0, 2, 1])? == frozen,
                    "unexpected work during restart"
                );
                let (permit, canceled) = slot.reconcile(run)?;
                ensure!(
                    case == Case::Timeout || (case == Case::Pending) == canceled,
                    "unexpected durable outcome"
                );
                n += 2;
                ensure!(
                    op.exchange(request(n, STATUS, 0, 0), OK, [0, 2, 1])? == frozen,
                    "work before dispatch"
                );
                if case == Case::Claimed {
                    ensure!(permit.is_none(), "replayed dispatch");
                    return Ok(());
                }
                permit.context("missing dispatch permission")?
            } else {
                let Decision::Granted(next) = slot.decide(run, 2)? else {
                    bail!("no successor grant")
                };
                next
            };
            let second = next.consume();
            op.successor(n + 1, second, frozen)?;
            return slot.retire(run, second);
        }
        slot.lose_majority(run)?;
        ensure!(
            matches!(slot.decide(run, 2)?, Decision::Unknown),
            "expected minority timeout"
        );
        ensure!(
            op.exchange(request(n + 1, STATUS, 0, 0), OK, [0, 2, 1])? == frozen,
            "work after loss"
        );
        Ok(())
    })
}

fn successor_done(previous: [u64; 4], state: [u8; 3], c: [u64; 4]) -> Result<bool> {
    ensure!(
        previous[0] == c[0]
            && previous[2] == c[2]
            && (previous[1]..=1).contains(&c[1])
            && (previous[3]..=3).contains(&c[3]),
        "invalid successor counters"
    );
    match state {
        [2, 2, 1] => Ok(false),
        [0, 3, 3] if c[1] == 1 && c[3] == 3 => Ok(true),
        _ => bail!("unexpected successor state {state:?}"),
    }
}

#[test]
fn successor_requires_fault_after_resume() {
    let frozen = [4494, 0, 4498, 0];
    let published = [4494, 1, 4498, 3];
    assert!(!successor_done(frozen, [2, 2, 1], published).unwrap());
    assert!(successor_done(published, [0, 3, 3], published).unwrap());
    assert!(successor_done(frozen, [0, 3, 3], frozen).is_err());
    assert!(successor_done(published, [2, 2, 1], frozen).is_err());
    assert!(successor_done(frozen, [2, 2, 1], [4495, 1, 4498, 3]).is_err());
    assert!(successor_done(frozen, [1, 2, 1], published).is_err());
}

#[derive(Clone, Copy, PartialEq)]
enum Cut {
    PartialStart,
    StartReply,
    StopReply,
    Claimed,
    Active,
    Crash,
}

fn loaded(op: &mut Operator<'_>, id: u8) -> Result<(u8, [u64; 4])> {
    let first = op.exchange(request(2, START, id, 1), OK, [1, 1, 0])?;
    for n in 3..80 {
        let c = op.exchange(request(n, STATUS, 0, 0), OK, [1, 1, 0])?;
        ensure!(c[1] == 0 && c[3] == 0, "inactive worker ran");
        if c[0] > first[0] && c[0] >= 4096 {
            return Ok((n + 1, c));
        }
    }
    bail!("worker stalled")
}

// This role inherits a private control socket on stdin and the only
// connected UART on stdout. It never receives a QMP handle or store keys.
pub fn arm_operator() -> Result<()> {
    use std::os::fd::AsFd;
    let mut control = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned()?);
    let uart = UnixStream::from(std::io::stdout().as_fd().try_clone_to_owned()?);
    ensure!(
        control.peer_addr()?.is_unnamed()
            && uart
                .peer_addr()?
                .as_pathname()
                .is_some_and(|path| path.ends_with("uart")),
        "expected inherited control and UART sockets"
    );
    control.set_read_timeout(Some(Duration::from_secs(15)))?;
    control.set_write_timeout(Some(Duration::from_secs(3)))?;
    uart.set_read_timeout(Some(Duration::from_secs(3)))?;
    uart.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut grant = [0; 2];
    control.read_exact(&mut grant)?;
    ensure!(matches!(grant, [1, 0 | 1]), "unexpected operator grant");
    let dir = std::env::current_dir()?;
    let run = Run {
        root: dir.clone(),
        dir,
        start: Instant::now(),
    };
    let mut op = Operator {
        socket: uart,
        run: &run,
        name: "delegated",
        serial: run.dir.join("../original.serial"),
        start: run.start,
    };
    ensure!(
        op.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
        "dirty delegated board"
    );
    let replies = if grant[1] == 1 {
        loaded(&mut op, grant[0])?.1[0]
    } else {
        0
    };
    control.write_all(&replies.to_le_bytes())?;
    // No retry or self-authorized START if custody is lost.
    let mut byte = [0];
    control.read_exact(&mut byte)?;
    bail!("unexpected operator continuation")
}

fn lose_operator(op: Operator<'_>, id: u8, active: bool) -> Result<()> {
    use std::os::{fd::OwnedFd, unix::process::ExitStatusExt};
    let run = op.run;
    let dir = run.child("operator")?;
    let (mut control, peer) = UnixStream::pair()?;
    control.set_read_timeout(Some(Duration::from_secs(15)))?;
    control.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("qualification-arm-operator")
        .current_dir(&dir.dir)
        .env_clear()
        .process_group(0)
        .stdin(OwnedFd::from(peer))
        .stdout(OwnedFd::from(op.socket))
        .stderr(File::create_new(dir.dir.join("operator.stderr"))?);
    #[cfg(target_os = "linux")]
    super::super::super::bind_to_launcher(&mut cmd);
    let mut worker = Process(cmd.spawn()?);
    drop(cmd);
    control.write_all(&[id, u8::from(active)])?;
    let mut ack = [0; 8];
    control.read_exact(&mut ack)?;
    let replies = u64::from_le_bytes(ack);
    ensure!(
        if active {
            replies >= 4096
        } else {
            replies == 0
        },
        "wrong cut"
    );
    worker.0.kill()?;
    let status = worker.0.wait()?;
    ensure!(
        status.signal() == Some(libc::SIGKILL),
        "unexpected operator exit"
    );
    ensure!(control.read(&mut [0])? == 0, "operator channel still open");
    run.event(json!({"operator_pid":worker.0.id(),"exit":status.to_string(),"replies":replies,"active":active}))
}

fn disconnect(op: &mut Operator<'_>, id: u8, cut: Cut) -> Result<()> {
    ensure!(
        op.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
        "dirty source"
    );
    let data = if cut == Cut::StopReply {
        let (seq, _) = loaded(op, id)?;
        request(seq, STOP, id, 1)
    } else {
        request(2, START, id, 1)
    };
    let sent = if cut == Cut::PartialStart { 7 } else { 8 };
    op.socket.write_all(&data[..sent])?;
    let mut prefix = [0];
    if sent == 8 {
        op.socket.read_exact(&mut prefix)?;
        ensure!(prefix == [1], "unexpected version");
    }
    op.socket.shutdown(std::net::Shutdown::Both)?;
    op.run.event(json!({"transport_lost":op.name,"request":&data[..sent],"reply_bytes":usize::from(sent==8)}))
}

fn check_cut(path: &Path, started: bool, stopped: bool) -> Result<()> {
    let log = fs::read_to_string(path)?;
    ensure!(
        log.matches("AOS node resumed=1").count() == usize::from(started)
            && log.matches("AOS node eviction complete").count() == usize::from(stopped)
            && !log.contains("resumed=2")
            && !log.contains("FAILED")
            && !log.contains("MON|ERROR")
            && !log.contains("unexecuted reply"),
        "unexpected cut trace {}",
        path.display()
    );
    Ok(())
}

pub(in super::super) fn fence(run: &Run) -> Result<Value> {
    use super::super::quorum::membership::worker::{Slot, Source};
    let digest = pinned(run)?;
    for (name, cut) in [
        ("partial", Cut::PartialStart),
        ("start", Cut::StartReply),
        ("stop", Cut::StopReply),
        ("claimed", Cut::Claimed),
        ("active", Cut::Active),
        ("crash", Cut::Crash),
    ] {
        let trial = run.child(name)?;
        link_media(run, &trial)?;
        let slot = Slot::new(&trial, digest.clone())?;
        let Board {
            mut operator,
            child,
            mut monitor,
            _sockets,
        } = boot(&trial, "original")?;
        let (source, permit) = Source::admit(&trial, slot, child)?;
        let serial = operator.serial.clone();
        let control = if matches!(cut, Cut::Claimed | Cut::Active) {
            lose_operator(operator, permit.consume(), cut == Cut::Active)?;
            ensure!(
                monitor.call("query-status", json!({}))?["running"] == true,
                "board exited with operator"
            );
            trial.event(json!({"running_after_operator_loss":true}))?;
            Some(&mut monitor)
        } else if cut == Cut::Crash {
            ensure!(
                operator.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
                "dirty source"
            );
            loaded(&mut operator, permit.consume())?;
            None
        } else {
            disconnect(&mut operator, permit.consume(), cut)?;
            Some(&mut monitor)
        };
        let start = Instant::now();
        let replacement = source.recover(&trial, control)?;
        check_cut(
            &serial,
            !matches!(cut, Cut::PartialStart | Cut::Claimed),
            cut == Cut::StopReply,
        )?;
        let mut board = boot(&trial, "replacement")?;
        let op = &mut board.operator;
        ensure!(
            op.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
            "dirty replacement"
        );
        let pid = board.child.0.id();
        let (replacement, permit) = replacement.admit(&trial, board.child)?;
        let (seq, c) = loaded(op, permit.consume())?;
        trial.event(json!({"replacement_pid":pid,"progress":c[0],"loss_to_progress_us":start.elapsed().as_micros()}))?;
        if cut == Cut::Crash {
            // Retain the same authority store. Isolate the second set of
            // restart logs so the first election can still be audited.
            let again = trial.child("repeat")?;
            link_media(&trial, &again)?;
            let start = Instant::now();
            let third = replacement.recover(&again, None)?;
            check_cut(&op.serial, true, false)?;
            let mut last = boot(&again, "replacement")?;
            let op = &mut last.operator;
            ensure!(
                op.exchange(request(1, STATUS, 0, 0), OK, [0, 1, 0])? == [0; 4],
                "dirty third boot"
            );
            let pid = last.child.0.id();
            let (source, permit) = third.admit(&again, last.child)?;
            let (seq, c) = loaded(op, permit.consume())?;
            again.event(json!({"replacement_pid":pid,"progress":c[0],"loss_to_progress_us":start.elapsed().as_micros()}))?;
            finish_board(op, seq, c, source, &mut last.monitor)?;
            again.event(json!({"case":"repeat","replacement_exit":"QMP quit"}))?;
            continue;
        }
        finish_board(op, seq, c, replacement, &mut board.monitor)?;
        trial.event(json!({"case":name,"replacement_exit":"QMP quit"}))?;
    }
    Ok(json!({"image":digest,"cold_replacements":7,"operator_deaths":2,"physical_hosts":0}))
}

fn finish_board(
    op: &mut Operator<'_>,
    seq: u8,
    c: [u64; 4],
    source: super::super::quorum::membership::worker::Source,
    monitor: &mut Monitor,
) -> Result<()> {
    let frozen = op.exchange(request(seq, STOP, 1, 1), OK, [0, 2, 1])?;
    ensure!(
        frozen[0] >= c[0]
            && frozen[1] == 0
            && frozen[3] == 0
            && op.exchange(request(seq + 1, STATUS, 0, 0), OK, [0, 2, 1])? == frozen,
        "replacement drift"
    );
    source.finish(op.run, monitor)?;
    check_cut(&op.serial, true, true)
}

#[cfg(test)]
#[path = "primary.rs"]
mod primary;

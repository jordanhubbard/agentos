// SPDX-License-Identifier: BSD-2-Clause
//! Only newly created regular files are eligible as target drives.
#![cfg(target_os = "linux")]
#[path = "management/addressed.rs"]
mod addressed;
#[path = "management/arm_frames.rs"]
mod arm_frames;
#[path = "management/display.rs"]
mod display;
#[path = "management/history.rs"]
mod history;
#[path = "management/inputs.rs"]
mod inputs;
#[path = "management/installed_arm.rs"]
mod installed_arm;
#[path = "management/installed_pair.rs"]
mod installed_pair;
#[path = "management/installed_pc.rs"]
mod installed_pc;
#[path = "management/local.rs"]
mod local;
#[path = "management/period.rs"]
mod period;
#[path = "management/primary.rs"]
mod primary;
#[path = "management/reboot.rs"]
mod reboot;
#[path = "management/restart.rs"]
mod restart;
#[path = "management/saved.rs"]
mod saved;
#[path = "management/short.rs"]
mod short;
#[path = "management/tcg.rs"]
mod tcg;
#[path = "management/uart.rs"]
mod uart;
#[path = "management/usb.rs"]
mod usb;
#[path = "management/usb_boot.rs"]
mod usb_boot;
use anyhow::{ensure, Result};
use inputs::*;
use serde_json::json;
use std::{
    env,
    fs::{self, File},
    io::Write,
    net::TcpListener,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

struct Vm(Child);
impl Drop for Vm {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn vm(cmd: &mut Command, log: &Path) -> Result<Vm> {
    vm_input(cmd, log, Stdio::null())
}
fn vm_input(cmd: &mut Command, log: &Path, input: Stdio) -> Result<Vm> {
    let out = File::create_new(log)?;
    // Keep both QEMUs bound to the test even if the harness times out.
    use std::os::unix::process::CommandExt;
    let parent = std::process::id();
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0
                || libc::getppid() as u32 != parent
            {
                return Err(std::io::Error::other("guardian lost"));
            }
            Ok(())
        });
    }
    Ok(Vm(cmd
        .stdin(input)
        .stdout(out.try_clone()?)
        .stderr(out)
        .spawn()?))
}
struct Client {
    address: &'static str,
    key: PathBuf,
    pin: PathBuf,
    port: u16,
}
impl Client {
    fn ssh(&self, key: &Path, script: &str) -> Result<Output> {
        if script.starts_with("test -t") {
            // util-linux gives the OpenSSH client a controlling terminal.
            let mut child=Command::new("timeout").args(["8","script","-qefc",
                r#"exec ssh -tt -F /dev/null -o BatchMode=yes -o ConnectTimeout=3 -o IdentitiesOnly=yes -o IdentityAgent=none -o GlobalKnownHostsFile=/dev/null -o StrictHostKeyChecking=yes -o "UserKnownHostsFile=$PIN" -i "$KEY" -p "$PORT" "root@$ADDRESS" "$PROBE""#,"/dev/null"])
                .env("SHELL","/bin/sh").env("PIN",&self.pin).env("KEY",key).env("PORT",self.port.to_string()).env("ADDRESS",self.address).env("PROBE",script)
                .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
            let _input = child.stdin.take();
            return Ok(child.wait_with_output()?);
        }
        self.noninteractive(key, script, &[])
    }
    fn pinned(&self, command: &mut Command, key: &Path, options: &[&str]) {
        command
            .args([
                "-T",
                "-F",
                "/dev/null",
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=3",
                "-o",
                "IdentitiesOnly=yes",
                "-o",
                "IdentityAgent=none",
                "-o",
                "GlobalKnownHostsFile=/dev/null",
                "-o",
                "StrictHostKeyChecking=yes",
                "-o",
                &format!("UserKnownHostsFile={}", self.pin.display()),
                "-i",
            ])
            .arg(key)
            .env("LC_ALL", "C")
            .args(options)
            .arg("-p")
            .arg(self.port.to_string())
            .arg(format!("root@{}", self.address));
    }
    fn noninteractive(&self, key: &Path, script: &str, options: &[&str]) -> Result<Output> {
        let mut command = Command::new("timeout");
        command.args(["8", "ssh"]);
        self.pinned(&mut command, key, options);
        let child = command
            .arg(script)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

        Ok(child.wait_with_output()?)
    }
    fn deny(&self, key: &Path, expected: &str) -> Result<()> {
        let o = self.ssh(key, "id")?;
        ensure!(
            o.status.code() == Some(255) && String::from_utf8_lossy(&o.stderr).contains(expected),
            "missing {expected}: {:?}",
            o
        );
        Ok(())
    }
    fn command(&self, cmd: &str) -> Result<String> {
        ok(self.ssh(&self.key, cmd)?)
    }
}
fn exercise_arm(client: &Client, out: &Path) -> Result<()> {
    arm_lifecycle(client, out, None)
}

fn arm_lifecycle(client: &Client, out: &Path, placed: Option<[u64; 4]>) -> Result<()> {
    lifecycle(client, out, placed, true)
}
fn lifecycle(client: &Client, out: &Path, placed: Option<[u64; 4]>, debug: bool) -> Result<()> {
    let mut log = File::create_new(out.join("node.jsonl"))?;
    // Invalid spellings must fail locally without consuming the first sequence.
    for request in ["+1 status", "01 status", "1 start +1 1", "1 start 1 01"] {
        let output = client.noninteractive(&client.key, &format!("aos-node {request}"), &[])?;
        ensure!(
            output.status.code() == Some(2)
                && output.stdout.is_empty()
                && String::from_utf8_lossy(&output.stderr).contains("expected 1..255"),
            "invalid command reached control port: {request} {output:?}"
        );
        writeln!(log, "{}", json!({"request":request,"local_refusal":true}))?;
    }
    let mut previous = 0;
    let mut stopped = json!(placed);
    for (request, result, active, epoch, retired) in [
        ("1 status", 4, 0, 1, 0),
        ("2 start 1 2", 5, 0, 1, 0),
        ("3 start 1 1", 4, 1, 1, 0),
        ("4 status", 4, 1, 1, 0),
        ("5 status", 4, 1, 1, 0),
        ("6 stop 1 1", 4, 0, 2, 1),
        ("6 start 2 2", 129, 0, 0, 0),
        ("7 status", 4, 0, 2, 1),
        ("8 start 1 2", 5, 0, 2, 1),
        ("9 start 2 2", 4, 2, 2, 1),
        ("10 status", 4, 0, 3, 3),
        ("11 stop 2 2", 5, 0, 3, 3),
        ("12 start 2 3", 5, 0, 3, 3),
        ("13 status", 4, 0, 3, 3),
    ] {
        if placed.is_some()
            && matches!(
                request,
                "1 status" | "2 start 1 2" | "3 start 1 1" | "4 status" | "5 status" | "6 stop 1 1"
            )
        {
            continue;
        }
        let output = client.ssh(&client.key, &format!("aos-node {request}"))?;
        let v: serde_json::Value = serde_json::from_slice(&output.stdout)
            .map_err(|e| anyhow::anyhow!("{request}: {e} {output:?}"))?;
        writeln!(log, "{}", json!({"request":request,"reply":v}))?;
        let immediate = request == "9 start 2 2" && v["active"] == 0;
        let (active, epoch, retired) = if immediate {
            (0, 3, 3)
        } else {
            (active, epoch, retired)
        };
        ensure!(
            output.status.code()
                == Some(if immediate {
                    4
                } else if result == 4 {
                    0
                } else {
                    3
                })
                && (v["retired_on_start"] == true) == immediate
                && v["seq"] == request.split_whitespace().next().unwrap().parse::<u64>()?
                && v["result"] == result
                && v["active"] == active
                && v["epoch"] == epoch
                && v["retired"] == retired,
            "unexpected response {v}"
        );
        if debug && request == "9 start 2 2" {
            let deadline = Instant::now() + Duration::from_secs(5);
            while !client
                .command("cat /run/target")?
                .contains("AOS node cross-write fault retired=2")
            {
                ensure!(Instant::now() < deadline, "missing second worker fault");
                sleep(Duration::from_millis(100));
            }
        }
        if retired == 3 {
            ensure!(
                v["counters"] == json!([stopped[0], 1, stopped[2], 3]),
                "invalid counters after fault {v}"
            );
        }
        let progress = v["counters"][0].as_u64().unwrap();
        if request == "1 status" {
            ensure!(
                v["counters"] == json!([0, 0, 0, 0]),
                "nonzero initial counters"
            );
        }
        if request == "4 status" {
            previous = progress;
            // Observe a fixed amount of work time independent of SSH handshake latency.
            sleep(Duration::from_millis(500));
        }
        if request == "5 status" {
            ensure!(
                progress > previous && progress >= 4096,
                "worker progress {previous} to {progress}, required increase and at least 4096"
            );
        }
        if request == "6 stop 1 1" {
            stopped = v["counters"].clone();
        }
        if request == "7 status" {
            ensure!(
                v["counters"] == stopped,
                "worker still advancing after stop"
            );
        }
        if result == 129 {
            ensure!(
                v["counters"] == json!([0, 0, 0, 0]),
                "replay disclosed counters"
            );
        }
    }
    Ok(())
}
// The socket stays inside the private target directory. Never expose QMP
// to the SSH guest or copy general-purpose registers into test evidence.
fn installer_state(dir: &Path) -> Result<serde_json::Value> {
    monitor_state(dir, false)
}

fn monitor_state(dir: &Path, port: bool) -> Result<serde_json::Value> {
    let mut read = qmp_reader(dir, port)?;
    let status = read(Some(json!({"execute":"query-status"})))?;
    monitor_report(port, status, read)
}

fn qmp_reader(
    dir: &Path,
    port: bool,
) -> Result<impl FnMut(Option<serde_json::Value>) -> Result<serde_json::Value>> {
    qmp_session(dir, port, Duration::from_secs(2))
}

// QEMU binds a relative name in its private working directory. The absolute
// path of that directory can exceed sockaddr_un.sun_path on the build host.
fn qmp_socket(dir: &Path, port: bool) -> std::io::Result<std::os::unix::net::UnixStream> {
    use std::os::{fd::AsRawFd, unix::net::UnixStream};
    let name = if port { "late.qmp" } else { "installer.qmp" };
    let directory = File::open(dir)?;
    UnixStream::connect(format!("/proc/self/fd/{}/{name}", directory.as_raw_fd()))
}

#[test]
fn long_qmp_directory() -> Result<()> {
    use std::os::unix::net::UnixListener;
    let outer = tempfile::tempdir_in("/tmp")?;
    let dir = outer.path().join("deep".repeat(32));
    fs::create_dir(&dir)?;
    for (port, name) in [(false, "installer.qmp"), (true, "late.qmp")] {
        let short = outer.path().join(name);
        let listener = UnixListener::bind(&short)?;
        listener.set_nonblocking(true)?;
        fs::rename(short, dir.join(name))?;
        ensure!(qmp_socket(&dir, !port).is_err());
        let _client = qmp_socket(&dir, port)?;
        let _peer = listener.accept()?;
        fs::remove_file(dir.join(name))?;
    }
    Ok(())
}

fn qmp_session(
    dir: &Path,
    port: bool,
    timeout: Duration,
) -> Result<impl FnMut(Option<serde_json::Value>) -> Result<serde_json::Value>> {
    use std::io::{BufRead, BufReader, Read};
    let socket = qmp_socket(dir, port)?;
    socket.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(socket);
    let deadline = Instant::now() + timeout;
    let mut read = move |request: Option<serde_json::Value>| -> Result<serde_json::Value> {
        if let Some(cmd) = &request {
            writeln!(reader.get_mut(), "{cmd}")?;
        }
        for _ in 0..16 {
            let mut line = String::new();
            reader
                .get_ref()
                .set_read_timeout(Some(deadline.saturating_duration_since(Instant::now())))?;
            (&mut reader).take(16384).read_line(&mut line)?;
            ensure!(line.ends_with('\n'), "truncated QMP response");
            let mut reply: serde_json::Value = serde_json::from_str(&line)?;
            if reply.get("event").is_some() {
                continue;
            }
            if request.is_none() {
                ensure!(reply.get("QMP").is_some(), "missing QMP greeting");
                return Ok(reply);
            }
            ensure!(reply.get("return").is_some(), "QMP observation failed");
            return Ok(reply["return"].take());
        }
        anyhow::bail!("too many QMP events")
    };
    read(None)?;
    read(Some(json!({"execute":"qmp_capabilities"})))?;
    Ok(read)
}
fn monitor_report(
    port: bool,
    status: serde_json::Value,
    mut read: impl FnMut(Option<serde_json::Value>) -> Result<serde_json::Value>,
) -> Result<serde_json::Value> {
    let mut info = |what: &str| -> Result<String> {
        let value = read(Some(
            json!({"execute":"human-monitor-command","arguments":{"command-line":what}}),
        ))?;
        Ok(value
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("missing monitor text"))?
            .to_owned())
    };
    if port {
        return reboot::flags::samples(&status, info);
    }
    let registers = info("info registers")?;
    let field = |name: &str| -> Result<u64> {
        let hex = registers
            .split_whitespace()
            .find_map(|s| s.strip_prefix(name))
            .ok_or_else(|| anyhow::anyhow!("missing {name}"))?;
        Ok(u64::from_str_radix(hex, 16)?)
    };
    let usb = info("info usb")?;
    Ok(
        json!({"status":status["status"],"pc":format!("{:#x}",field("PC=")?),
        "pstate":format!("{:#x}",field("PSTATE=")?),
        "usb_disks":usb.lines().filter(|l|l.contains("Product QEMU USB MSD")).count()}),
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Media {
    Standard,
    VirtInstall,
    ForeignTag,
}

fn run_stage(
    repo: &Path,
    out: &Path,
    dir: &Path,
    stage: &str,
    other: &str,
    media: Media,
) -> Result<()> {
    run_with_ready(repo, out, dir, stage, other, media, |_, _| Ok(None))
}

fn start_manager(
    repo: &Path,
    out: &Path,
    dir: &Path,
    stage: &str,
    other: &str,
) -> Result<(Vm, Client, Instant, String)> {
    let image = dir.join(stage);
    let key = dir.join(format!("{stage}.key"));
    let wrong = dir.join(format!("{other}.key"));
    ok(Command::new("make")
        .current_dir(repo)
        .arg("management-image")
        .env("MGMT_STAGE", stage)
        .env("MGMT_OUT", &image)
        .env("MGMT_PUB", dir.join(format!("{stage}.key.pub")))
        .output()?)?;
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let client = Client {
        address: "127.0.0.1",
        key,
        port,
        pin: image.join("pin"),
    };
    let pin = |key: &Path| -> Result<()> {
        fs::write(
            &client.pin,
            format!("[127.0.0.1]:{port} {}", fs::read_to_string(key)?),
        )?;
        Ok(())
    };
    pin(&image.join("host.pub"))?;
    let mut admin = vm(
        Command::new(env!("CARGO_BIN_EXE_agentos-management"))
            .env("MGMT_OUT", &image)
            .env("MGMT_PORT", port.to_string()),
        &out.join(format!("{stage}.admin")),
    )?;
    let start = Instant::now();
    let probe = concat!(
        "test -t 0 && test -w /root && echo ok >/root/check && ",
        "cat /root/check /etc/stage && id && cat /proc/sys/kernel/random/boot_id"
    );
    let identity = loop {
        if let Ok(s) = client.command(probe) {
            break s;
        }
        ensure!(
            start.elapsed().as_secs() < 30 && admin.0.try_wait()?.is_none(),
            "no admin shell"
        );
        sleep(Duration::from_millis(250));
    };
    ensure!(
        identity.contains("uid=0(root)")
            && identity.lines().any(|s| s.trim() == stage)
            && identity.contains("ok"),
        "wrong management role {identity}"
    );
    let reverse = client.noninteractive(
        &client.key,
        "true",
        &[
            "-o",
            "ExitOnForwardFailure=yes",
            "-R",
            "127.0.0.1:0:127.0.0.1:1",
        ],
    )?;
    ensure!(
        reverse.status.code() == Some(255)
            && String::from_utf8_lossy(&reverse.stderr)
                .contains("remote port forwarding failed for listen port 0"),
        "unexpected reverse forward result: {reverse:?}"
    );
    let devices = client.command("cat /proc/partitions /proc/net/route; ls /dev/vport*")?;
    ensure!(
        !devices.contains(" vda")
            && !devices.contains(" sda")
            && !devices.contains("eth0\t00000000"),
        "unexpected disk or default route"
    );
    fs::write(out.join(format!("{stage}.devices")), devices)?;
    client.deny(&wrong, "Permission denied")?;
    pin(&dir.join(format!("{other}.key.pub")))?;
    client.deny(&client.key, "HOST IDENTIFICATION HAS CHANGED")?;
    pin(&image.join("host.pub"))?;
    Ok((admin, client, start, identity))
}
fn run_with_ready(
    repo: &Path,
    out: &Path,
    dir: &Path,
    stage: &str,
    other: &str,
    media: Media,
    ready: impl FnOnce(&Client, &mut Vm) -> Result<Option<[u64; 4]>>,
) -> Result<()> {
    run_with_tcg(
        repo,
        out,
        dir,
        stage,
        other,
        media,
        Tcg::Default,
        reboot::LateStatus::Resume,
        ready,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Tcg {
    Default,
    Single,
}

impl Tcg {
    fn accel(self) -> &'static str {
        match self {
            Self::Default => "tcg",
            Self::Single => "tcg,thread=single",
        }
    }
}

fn run_with_tcg(
    repo: &Path,
    out: &Path,
    dir: &Path,
    stage: &str,
    other: &str,
    media: Media,
    tcg: Tcg,
    late: reboot::LateStatus,
    ready: impl FnOnce(&Client, &mut Vm) -> Result<Option<[u64; 4]>>,
) -> Result<()> {
    ensure!(tcg == Tcg::Default || stage == "arm-runtime");
    ensure!(late == reboot::LateStatus::Resume || stage == "arm-runtime");
    let arm_installer = stage == "arm-installer";
    let virt_install = media != Media::Standard;
    ensure!(!virt_install || arm_installer);
    let installer = stage == "installer" || arm_installer;
    let (mut admin, client, start, identity) = start_manager(repo, out, dir, stage, other)?;
    let image = dir.join(stage);
    let port = client.port;
    let arm = stage == "arm-runtime";
    let mut cmd = Command::new(if arm || arm_installer {
        "qemu-system-aarch64"
    } else {
        "qemu-system-x86_64"
    });
    if arm {
        cmd.current_dir(dir).args([
            "-machine",
            "virt,virtualization=on,secure=off,highmem=off",
            "-name",
            "debug-threads=on",
            "-cpu",
            "cortex-a57",
            "-accel",
            tcg.accel(),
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
            "unix:arm-runtime/channel",
        ]);
        if late == reboot::LateStatus::Short {
            cmd.args(["-qmp", "unix:late.qmp,server=on,wait=off"]);
        }
        if env::var_os("AOS_LATE_TX").is_some() {
            ensure!(env::var_os("AOS_LATE_UART").is_none() && tcg == Tcg::Default);
            cmd.args([
                "-chardev",
                "socket,id=ctrl,path=arm-runtime/control,logfile=control.tx",
                "-serial",
                "chardev:ctrl",
            ]);
        } else {
            cmd.args(["-serial", "unix:arm-runtime/control"]);
        }
        cmd.args([
            "-bios",
            "port-boot.bin",
            "-drive",
            "if=none,id=media,format=raw,readonly=on,file=port.raw",
            "-device",
            "virtio-blk-pci,drive=media",
        ]);
    } else {
        cmd.current_dir(dir).args([
            "-machine",
            if arm_installer {
                "virt,accel=tcg"
            } else {
                "q35,accel=tcg"
            },
            "-cpu",
            if arm_installer {
                "cortex-a57"
            } else {
                "EPYC-Milan-v2"
            },
            "-m",
            "1024",
            "-display",
            "none",
            "-nic",
            "none",
            "-monitor",
            "none",
            "-no-reboot",
            "-drive",
            if arm_installer {
                "if=pflash,format=raw,readonly=on,file=AAVMF_CODE.fd"
            } else {
                "if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd"
            },
            "-drive",
            if arm_installer {
                "if=pflash,format=raw,snapshot=on,file=AAVMF_VARS.fd"
            } else {
                "if=pflash,format=raw,snapshot=on,file=OVMF_VARS_4M.fd"
            },
            "-chardev",
            &format!("socket,id=tap,path={stage}/channel"),
        ]);
        if installer {
            cmd.args([
                "-serial",
                "chardev:tap",
                "-device",
                "qemu-xhci,id=xhci",
                "-drive",
                "if=none,id=boot,format=raw,readonly=on,file=writer.img",
                "-device",
                "usb-storage,bus=xhci.0,drive=boot,bootindex=1",
                "-drive",
                if virt_install {
                    "if=none,id=disk,format=raw,file=port.raw"
                } else if arm_installer {
                    "if=none,id=disk,format=raw,file=pi.raw"
                } else {
                    "if=none,id=disk,format=raw,file=installed.raw"
                },
                "-device",
                "usb-storage,bus=xhci.0,drive=disk,bootindex=2",
            ]);
        } else {
            cmd.args([
                "-serial",
                "none",
                "-device",
                "isa-debugcon,iobase=0x3f8,chardev=tap",
                "-drive",
                "if=ide,format=raw,snapshot=on,file=installed.raw",
                "-vga",
                "none",
                "-device",
                "VGA,xres=1920,yres=1080",
            ]);
        }
    }
    let paused = arm_installer && env::var_os("AOS_TEST_MGMT_PAUSE").is_some();
    if arm_installer {
        xtask::arm_efi::select_poll_backend(&mut cmd);
        cmd.args([
            "-qmp",
            "unix:installer.qmp,server=on,wait=off",
            "-trace",
            "enable=arm_gt_cval_write,file=timer.trace",
        ]);
        if paused {
            cmd.arg("-S");
        }
    }
    let mut target = vm(&mut cmd, &out.join(format!("{stage}.qemu")))?;
    let boot = Instant::now();
    let mut next_sample = Duration::from_secs(2);
    let marker = if arm {
        "AOS node management UART ready"
    } else if media == Media::ForeignTag {
        "AOS no enrollment"
    } else if virt_install {
        "AOS arm-virt readback passed - persistence unverified"
    } else if arm_installer {
        "AOS pi5b readback passed - persistence unverified"
    } else if installer {
        "AOS pc99 readback passed - persistence unverified"
    } else {
        "[rt] parking on fault_ep"
    };
    let capture = out.join(format!("{stage}.console"));
    loop {
        ensure!(
            target.0.try_wait()?.is_none(),
            "target ended before live {marker}"
        );
        sleep(Duration::from_secs(1));
        let serial = client.command("if test -f /run/target; then cat /run/target; fi")?;
        fs::write(&capture, &serial)?;
        let expired = start.elapsed() >= Duration::from_secs(430);
        if arm_installer && (expired || boot.elapsed() >= next_sample) {
            // A monitor request can wake QEMU's event loop. Successful
            // runs must reach readback without any such intervention.
            let timer_bytes = fs::metadata(dir.join("timer.trace")).ok().map(|m| m.len());
            let diagnostic = paused || expired;
            let state = if diagnostic {
                installer_state(dir).unwrap_or_else(|e| json!({"error":e.to_string()}))
            } else {
                serde_json::Value::Null
            };
            let writer = serial.contains("AOS scanning");
            next_sample = boot.elapsed() + Duration::from_secs(if writer { 30 } else { 4 });
            let mut file = fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(out.join("startup.jsonl"))?;
            writeln!(
                file,
                "{}",
                json!({"elapsed_ms":boot.elapsed().as_millis(),"state":state,"qmp":diagnostic,
                "serial_bytes":serial.len(),"firmware":serial.contains("UEFI firmware"),
                "loading":serial.contains("BdsDxe: loading"),"writer":writer,"timer_trace_bytes":timer_bytes })
            )?;
            if paused {
                ensure!(
                    state["status"] == "prelaunch"
                        && state["pc"] == "0x0"
                        && state["usb_disks"] == 2
                        && serial.is_empty(),
                    "invalid pause observation"
                );
                anyhow::bail!("injected ARM prelaunch pause");
            }
        }
        ensure!(
            start.elapsed().as_secs() < 430,
            "deadline expired waiting for {marker}"
        );
        if serial.contains(marker) {
            ensure!(target.0.try_wait()?.is_none(), "offline observation");
            if arm {
                ensure!(serial.contains("AOS payload matched"), "wrong ARM boot");
            }
            let result = ready(&client, &mut target);
            if result
                .as_ref()
                .is_err_and(|e| e.is::<saved::progress::Short>())
            {
                ensure!(arm && stage == "arm-runtime");
                history::kill_manager(&mut target, out, "arm-target")?;
                history::kill_manager(&mut admin, out, "arm-runtime")?;
                saved::progress::stopped(dir, out)?;
            }
            let placed = result?;
            ensure!(arm || placed.is_none());
            if arm {
                arm_lifecycle(&client, out, placed)?;
                let after = client.command("cat /run/target")?;
                fs::write(&capture, &after)?;
                ensure!(
                    after.contains("AOS node resumed=1")
                        && after.contains("AOS node eviction complete")
                        && !after.contains("FAILED"),
                    "control did not reach node"
                );
            } else if media == Media::ForeignTag {
                ensure!(
                    !serial.contains("AOS scanning")
                        && !serial.contains("AOS writing")
                        && !serial.contains("readback passed"),
                    "foreign tag selected"
                );
            } else if installer {
                ensure!(
                    serial.contains("AOS writing body")
                        && serial.contains("AOS flushed body verified"),
                    "no progress"
                );
            } else {
                ensure!(
                    serial.contains("[rt] root_task_main:")
                        && serial.contains("[rt] display marker written")
                        && serial.contains("PC99 survivor calls=32 page intact"),
                    "no root"
                );
            }
            break;
        }
    }
    let capture = capture_status(&client)?;
    let snapshot = console_snapshot(&client, &capture)?;
    ensure!(!snapshot.is_empty());
    let boot = management_boot(&client)?;
    let from = snapshot.len() / 2;
    let suffix = resume_console(&client, &boot, from, &capture)?;
    ensure!(
        suffix.starts_with(&snapshot[from..]),
        "missing {stage} suffix"
    );
    let archive = tempfile::tempdir()?;
    let first = archive.path().join("first");
    let initial = archive_read(&client, None, &first)?;
    ensure!(initial.starts_with(&snapshot));
    let next = archive_read(&client, Some(&first), &archive.path().join("second"))?;
    ensure!(next.is_empty(), "console changed after {stage} completion");
    let watch = archive.path().join("watch");
    let child = watch_start(&client, None, &watch, &client.pin)?;
    let rows = watch_finish(child, &watch, &[&initial, &[]])?;
    let report = audit_watch(
        &watch,
        None,
        2,
        rows[1]["archive_sha256"].as_str().unwrap(),
        true,
    )?;
    ensure!(
        report["boot_id"] == boot
            && report["captured"] == initial.len()
            && report["next"] == initial.len()
            && report["skipped"] == 0
            && report["start"] == 0
    );
    println!(
        "offline audit {stage} verified two frames and {} bytes",
        initial.len()
    );
    ensure!(
        rows[0]["boot_id"] == boot
            && rows[1]["boot_id"] == boot
            && rows[0]["next"] == initial.len()
            && rows[1]["next"] == initial.len()
    );
    println!("watch {stage} initial {} subsequent 0", initial.len());
    println!(
        "resume {stage} offset {from} returned {} subsequent {}",
        suffix.len(),
        next.len()
    );
    ensure!(
        snapshot.starts_with(&fs::read(out.join(format!("{stage}.console")))?),
        "snapshot lost verified {stage} console prefix"
    );
    ensure!(
        capture == json!({"rotations":0,"target_start":0,"discarded_bytes":0}),
        "unexpected rotation in short {stage} session"
    );
    if !installer {
        let outcome = reboot::exercise(
            &client,
            &mut cmd,
            &mut target,
            &out.join(format!("{stage}-restart")),
            arm,
            archive.path(),
            &initial,
            late,
        );
        if outcome
            .as_ref()
            .is_err_and(|err| err.is::<saved::NoReply>())
        {
            history::kill_manager(&mut target, &out.join(format!("{stage}-restart")), "target")?;
            history::kill_manager(&mut admin, out, stage)?;
        }
        outcome?;
    }
    client.command("rm /root/.ssh/authorized_keys")?;
    client.deny(&client.key, "Permission denied")?;
    if installer {
        while target.0.try_wait()?.is_none() {
            ensure!(start.elapsed().as_secs() < 465, "no shutdown");
            sleep(Duration::from_millis(250));
        }
        ensure!(target.0.wait()?.success(), "writer failed");
    }
    drop(target);
    if arm {
        history::kill_manager(&mut admin, out, stage)?;
    }
    drop(admin);
    // Do not let a stale socket supply an unrelated denial.
    for socket in ["channel", "control"] {
        let path = image.join(socket);
        if path.try_exists()? {
            fs::remove_file(path)?;
        }
    }
    let retry = Command::new("timeout")
        .args(["-k", "2", "8", env!("CARGO_BIN_EXE_agentos-management")])
        .env("MGMT_OUT", &image)
        .env("MGMT_PORT", port.to_string())
        .output()?;
    ensure!(
        retry.status.code() == Some(1)
            && String::from_utf8_lossy(&retry.stderr).contains("enrollment unavailable"),
        "unexpected {stage} replay result"
    );
    fs::write(
        out.join(format!("{stage}.json")),
        serde_json::to_vec_pretty(
            &json!({"role":stage,"identity":identity,"port":port,"marker":marker,"capture":capture,"snapshot_bytes":snapshot.len(),"wrong_key_denied":true,"reverse_forward_denied":true,"wrong_host_denied":true,"revoked":true,"replay_denied":true,"elapsed_ms":start.elapsed().as_millis()}),
        )?,
    )?;
    Ok(())
}
#[test]
#[ignore = "boots isolated Linux management and PC99 VMs"]
fn management() -> Result<()> {
    report("MGMT_RESULT", qualify)
}
#[test]
#[ignore = "cold boot the installed Arm virt disk"]
fn arm_same_disk() -> Result<()> {
    report("ARM_INSTALLED_RESULT", installed_arm::qualify)
}
fn report(variable: &str, qualify: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let out = PathBuf::from(env::var(variable)?);
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().mode(0o700).create(&out)?;
    let result = out.join("result.json");
    fs::write(&result, br#"{"passed":false,"error":"incomplete"}"#)?;
    if let Err(err) = qualify(&out) {
        fs::write(
            result,
            serde_json::to_vec(&json!({"passed":false,"error":err.to_string()}))?,
        )?;
        return Err(err);
    }
    Ok(())
}

#[test]
fn management_inputs() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let source = tmp.path().join("source");
    let staged = tmp.path().join("snapshot");
    let fifo = tmp.path().join("fifo");
    ensure!(Command::new("mkfifo").arg(&fifo).status()?.success());
    fs::write(&source, b"firmware")?;
    assert!(copy_input(&fifo, &staged, 8).is_err());
    assert!(copy_input(&source, &staged, 7).is_err());
    assert!(!staged.exists());
    copy_input(&source, &staged, 8)?;
    fs::write(&source, b"replaced")?;
    assert!(copy_input(&source, &staged, 8).is_err());
    assert_eq!(fs::read(staged)?, b"firmware");
    Ok(())
}

#[test]
fn writer_admission() -> Result<()> {
    let legacy = profile(None)?;
    let release = profile(Some("release09".as_ref()))?;
    let compact = profile(Some("compact".as_ref()))?;
    assert!(compact.compressed.is_none());
    for prior in [&legacy, &release] {
        assert_ne!(compact.writer, prior.writer);
        assert_ne!(compact.pc99, prior.pc99);
    }
    assert!(legacy.compressed.is_some() && release.compressed.is_none());
    assert_ne!(legacy.pc99, release.pc99);
    for name in ["", "release", "admission"] {
        assert!(profile(Some(name.as_ref())).is_err());
    }
    let source = tempfile::tempdir()?;
    let input = source.path().join("untrusted");
    fs::write(&input, b"corrupt writer")?;
    let link = source.path().join("symlink");
    std::os::unix::fs::symlink(&input, &link)?;
    for p in [&legacy, &release, &compact] {
        let scratch = tempfile::tempdir()?;
        let dir = scratch.path();
        assert!(stage_writer(dir, &link, p).is_err());
        assert!(stage_writer(dir, source.path(), p).is_err());
        assert!(stage_writer(dir, &input, p)
            .unwrap_err()
            .to_string()
            .contains("hash mismatch"));
        assert!(!dir.join("writer.img").exists());
    }
    Ok(())
}

fn prepare_firmware(dir: &Path) -> Result<()> {
    let deps = PathBuf::from(env::var("MGMT_DEPS")?);
    for line in include_str!("../../docs/qualification/dec21/installer/firmware.sha256").lines() {
        let (hash, name) = line.split_once("  ").unwrap();
        // Distribution firmware can be a symlink. QEMU uses only the pinned copy.
        let source = name
            .strip_prefix("dep/")
            .map_or_else(|| PathBuf::from(name), |rel| deps.join(rel));
        let file = dir.join(Path::new(name).file_name().unwrap());
        copy_input(&source.canonicalize()?, &file, 64 * 1024 * 1024)?;
        check(&file, hash)?;
    }
    Ok(())
}

fn prepare_manager_inputs(dir: &Path) -> Result<()> {
    prepare_firmware(dir)?;
    for stage in ["installer", "runtime", "arm-installer", "arm-runtime"] {
        ok(Command::new("ssh-keygen")
            .current_dir(dir)
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-f",
                &format!("{stage}.key"),
            ])
            .output()?)?;
    }
    Ok(())
}
fn prepare_inputs(dir: &Path) -> Result<()> {
    prepare_manager_inputs(dir)?;
    let arm = PathBuf::from(env::var("MGMT_ARM")?);
    for line in include_str!("../../boards/qemu-aarch64/admission.sha256").lines() {
        let (hash, name) = line.split_once("  admission/").unwrap();
        copy_input(&arm.join(name), &dir.join(name), 96 * 1024 * 1024)?;
        check(&dir.join(name), hash)?;
    }
    Ok(())
}
fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("aos-ssh-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let writer = PathBuf::from(env::var("MGMT_WRITER")?);
    let selected = profile(env::var_os("MGMT_PROFILE").as_deref())?;
    stage_writer(dir, &writer, &selected)?;
    let pin = selected.pc99;
    let disk = dir.join("installed.raw");
    {
        let mut file = File::create_new(&disk)?;
        file.set_len(8_000_000_000)?;
        write!(file, "agentOS blank v1 pc99 {pin}")?;
        file.sync_all()?;
    }
    let pi_pin = PI_PIN;
    let pi = dir.join("pi.raw");
    {
        let mut file = File::create_new(&pi)?;
        file.set_len(16_000_000_000)?;
        write!(file, "agentOS blank v1 pi5b {pi_pin}")?;
        file.sync_all()?;
    }
    prepare_inputs(dir)?;
    run_stage(
        repo,
        out,
        dir,
        "arm-installer",
        "arm-runtime",
        Media::Standard,
    )?;
    check(&pi, pi_pin)?;
    run_stage(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
    )?;
    run_stage(repo, out, dir, "installer", "runtime", Media::Standard)?;
    check(&disk, pin)?;
    run_stage(repo, out, dir, "runtime", "installer", Media::Standard)?;
    check(&disk, pin)?;
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec(
            &json!({"passed":true,"profile":selected.name,"writer_sha256":selected.writer,"pc99_sha256":pin,"pi5b_sha256":pi_pin,"scratch_removed":true}),
        )?,
    )?;
    Ok(())
}

// Stop our own disposable launcher at each exec. At the second trap
// QEMU has replaced the launcher but has not opened any boot files.
fn substitute_at_exec(admin: &Vm, image: &Path, old: &Path) -> Result<()> {
    let pid = admin.0.id() as libc::pid_t;
    for action in [libc::PTRACE_CONT, libc::PTRACE_DETACH] {
        let mut status = 0;
        // SAFETY: wait on our own child, writing one status integer.
        ensure!(unsafe { libc::waitpid(pid, &mut status, 0) } == pid);
        ensure!(libc::WIFSTOPPED(status) && libc::WSTOPSIG(status) == libc::SIGTRAP);
        if action == libc::PTRACE_DETACH {
            ensure!(!image.join("enrollment").try_exists()?);
            let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
            ensure!(exe.ends_with("qemu-system-x86_64"));
            // Rewrite the inode, so retaining just an open FD is insufficient.
            fs::copy(old.join("initrd"), image.join("initrd"))?;
            println!("substituted revoked initrd after enrollment consumption");
        }
        // SAFETY: resume the stopped test child without delivering a signal.
        if unsafe { libc::ptrace(action, pid, 0usize, 0usize) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    Ok(())
}

fn capture_status(client: &Client) -> Result<serde_json::Value> {
    // During a rotation there is deliberately no valid offset file.
    let text = client
        .command("for i in 1 2 3; do cat /run/capture.json && exit 0; sleep 1; done; exit 1")?;
    Ok(serde_json::from_str(&text)?)
}

fn console_snapshot(client: &Client, expected: &serde_json::Value) -> Result<Vec<u8>> {
    let reply = client.noninteractive(&client.key, "aos-capture", &[])?;
    ensure!(
        reply.status.success(),
        "snapshot failed: {}",
        String::from_utf8_lossy(&reply.stderr)
    );
    let mut parts = reply.stdout.splitn(2, |b| *b == b'\n');
    let header: serde_json::Value = serde_json::from_slice(parts.next().unwrap())?;
    let body = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing payload"))?;
    let id = client.command("cat /proc/sys/kernel/random/boot_id")?;
    ensure!(
        body.len() <= 2 << 20
            && header
                == json!({"schema":1,"boot_id":id.trim(),"length":body.len(),"capture":expected}),
        "wrong snapshot metadata"
    );
    Ok(body.to_vec())
}

fn reader(client: &Client, previous: Option<&Path>, path: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentos-console"));
    cmd.env("MGMT_IDENTITY", &client.key)
        .env("MGMT_ADDRESS", client.address)
        .env("MGMT_KNOWN_HOSTS", &client.pin)
        .env("MGMT_PORT", client.port.to_string())
        .env("MGMT_ARCHIVE", path)
        .env_remove("MGMT_PREVIOUS_SHA256")
        .env_remove("MGMT_PREVIOUS");
    if let Some(p) = previous {
        cmd.env("MGMT_PREVIOUS", p);
    }
    cmd
}

fn archive_read(client: &Client, previous: Option<&Path>, path: &Path) -> Result<Vec<u8>> {
    use std::os::unix::fs::PermissionsExt;
    let output = ok(reader(client, previous, path).output()?)?;
    let info: serde_json::Value = serde_json::from_str(&output)?;
    ensure!(fs::metadata(path)?.permissions().mode() & 0o777 == 0o600);
    let data = fs::read(path)?;
    let mut parts = data.splitn(2, |b| *b == b'\n');
    let header: serde_json::Value = serde_json::from_slice(parts.next().unwrap())?;
    let body = parts.next().unwrap();
    ensure!(info["length"] == body.len() && info["boot_id"] == header["boot_id"]);
    ensure!(info["next"] == info["offset"].as_u64().unwrap() + body.len() as u64);
    println!(
        "reader offset {} length {} skipped {}",
        info["offset"],
        body.len(),
        info["skipped"]
    );
    Ok(body.to_vec())
}

fn management_boot(client: &Client) -> Result<String> {
    let id = client.command("cat /proc/sys/kernel/random/boot_id")?;
    let id = id.trim();
    ensure!(id.len() == 36 && id.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-'));
    Ok(id.to_owned())
}

fn resume_console(
    client: &Client,
    boot: &str,
    from: usize,
    expected: &serde_json::Value,
) -> Result<Vec<u8>> {
    let reply = client.noninteractive(&client.key, &format!("aos-capture {boot} {from}"), &[])?;
    ensure!(
        reply.status.success(),
        "resume failed: {}",
        String::from_utf8_lossy(&reply.stderr)
    );
    let mut parts = reply.stdout.splitn(2, |b| *b == b'\n');
    let header: serde_json::Value = serde_json::from_slice(parts.next().unwrap())?;
    let body = parts
        .next()
        .ok_or_else(|| anyhow::anyhow!("missing resume payload"))?;
    let offset = (expected["discarded_bytes"].as_u64().unwrap() as usize).max(from);
    ensure!(
        body.len() <= 2 << 20
            && header
                == json!({
                    "schema":2,"boot_id":boot,"length":body.len(),"capture":expected,
                    "offset":offset,"skipped":offset-from
                }),
        "incorrect resume frame {header}"
    );
    Ok(body.to_vec())
}

// Wait for atomic publication before changing the console or the pin.
fn watch_start(client: &Client, previous: Option<&Path>, dir: &Path, pin: &Path) -> Result<Vm> {
    let mut child = Vm(reader(client, previous, dir)
        .arg("--watch")
        .env("MGMT_SAMPLES", "2")
        .env("MGMT_INTERVAL_SECONDS", "2")
        .env("MGMT_KNOWN_HOSTS", pin)
        .stdout(Stdio::piped())
        .spawn()?);
    let deadline = Instant::now() + Duration::from_secs(20);
    while !dir.join("000").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "watch did not publish"
        );
        sleep(Duration::from_millis(10));
    }
    Ok(child)
}

// Audit offline with no SSH environment. A failed audit must not emit
// a usable resume cursor, even after earlier frames passed.
fn audit_watch(
    dir: &Path,
    prior: Option<&Path>,
    count: usize,
    pin: &str,
    success: bool,
) -> Result<serde_json::Value> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_agentos-console"));
    command.env_clear();
    if let Some(path) = prior {
        command.env("MGMT_PREVIOUS", path);
    }
    let result = command
        .arg("--audit")
        .env("MGMT_ARCHIVE", dir)
        .env("MGMT_SAMPLES", count.to_string())
        .env("MGMT_ARCHIVE_SHA256", pin)
        .output()?;
    ensure!(
        result.status.success() == success,
        "unexpected archive audit status"
    );
    if !success {
        ensure!(result.stdout.is_empty());
        return Ok(serde_json::Value::Null);
    }
    let report: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    ensure!(
        report["pin_verified"] == true
            && report["archive_sha256"] == pin
            && report["samples"] == count
    );
    Ok(report)
}

fn watch_finish(mut child: Vm, dir: &Path, expected: &[&[u8]]) -> Result<Vec<serde_json::Value>> {
    use std::os::unix::fs::PermissionsExt;
    ensure!(child.0.wait()?.success() == (expected.len() == 2));
    let rows = std::io::read_to_string(child.0.stdout.take().unwrap())?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<serde_json::Value>>>()?;
    ensure!(rows.len() == expected.len() && fs::read_dir(dir)?.count() == expected.len());
    ensure!(dir.metadata()?.permissions().mode() & 0o777 == 0o700);
    for (i, bytes) in expected.iter().enumerate() {
        let file = dir.join(format!("{i:03}"));
        ensure!(file.metadata()?.permissions().mode() & 0o777 == 0o600);
        let frame = fs::read(file)?;
        let mut parts = frame.splitn(2, |b| *b == b'\n');
        let header: serde_json::Value = serde_json::from_slice(parts.next().unwrap())?;
        ensure!(parts.next() == Some(*bytes) && rows[i]["length"] == bytes.len());
        if header["schema"] == 1 {
            ensure!(i == 0);
            ensure!(
                rows[i]["offset"] == header["capture"]["discarded_bytes"]
                    && rows[i]["skipped"] == rows[i]["offset"]
            );
        } else {
            ensure!(
                header["schema"] == 2
                    && rows[i]["offset"] == header["offset"]
                    && rows[i]["skipped"] == header["skipped"]
            );
        }
        for field in ["boot_id", "length"] {
            ensure!(rows[i][field] == header[field]);
        }
    }
    Ok(rows)
}

// Send opaque diagnostic bytes to the same virtio port used by the
// installer. Read back without a PTY so CR, NUL and escapes survive.
fn stopped_collector(client: &Client, image: &Path) -> Result<()> {
    let boot = management_boot(client)?;
    let status = capture_status(client)?;
    ensure!(console_snapshot(client, &status)?.is_empty());
    // Identify the writer by its open segment inside this private VM.
    let pid = client
        .command(
            r#"
        for p in $(cat /proc/1/task/1/children); do
            for f in /proc/$p/fd/*; do
                if [ "$(readlink "$f")" = /run/target ]; then
                    kill -STOP "$p" || exit 1
                    for i in 1 2 3; do
                        grep -q '^State:.*T (stopped)' /proc/$p/status && echo "$p" && exit 0
                        sleep 1
                    done
                fi
            done
        done
        exit 1
    "#,
        )?
        .trim()
        .parse::<u32>()?;
    ensure!(pid > 1);
    let mut channel = std::os::unix::net::UnixStream::connect(image.join("channel"))?;
    channel.set_write_timeout(Some(Duration::from_secs(5)))?;
    let payload = b"collector pause\0\xff\n";
    channel.write_all(payload)?;
    let mut rejected = 0;
    for command in ["aos-capture".to_string(), format!("aos-capture {boot} 0")] {
        let start = Instant::now();
        let result = client.noninteractive(&client.key, &command, &[])?;
        println!(
            "paused collector exit={:?} stdout={} elapsed_ms={}",
            result.status.code(),
            result.stdout.len(),
            start.elapsed().as_millis()
        );
        if result.status.code() == Some(1)
            && result.stdout.is_empty()
            && String::from_utf8_lossy(&result.stderr).contains("collector unavailable")
        {
            rejected += 1;
        }
    }
    client.command(&format!(
        "grep -q '^State:.*T (stopped)' /proc/{pid}/status && kill -CONT {pid}"
    ))?;
    let until = Instant::now() + Duration::from_secs(6);
    while console_snapshot(client, &status)? != payload {
        ensure!(Instant::now() < until, "queued bytes missing");
        sleep(Duration::from_millis(100));
    }
    ensure!(management_boot(client)? == boot);
    println!(
        "recovered {} queued bytes on same management boot",
        payload.len()
    );
    drop(channel);
    ensure!(rejected == 2, "paused collector refusals {rejected}/2");
    Ok(())
}

fn exercise_capture(client: &Client, image: &Path, pid: u32) -> Result<()> {
    use std::os::unix::net::UnixStream;
    const SEGMENT: usize = 1 << 20;
    let data: Vec<_> = (0..3 * SEGMENT + 173)
        .map(|n| ((n * 37) ^ (n >> 13) ^ (n >> 20)) as u8)
        .collect();
    let connect = || -> Result<UnixStream> {
        let socket = UnixStream::connect(image.join("channel"))?;
        socket.set_write_timeout(Some(Duration::from_secs(10)))?;
        Ok(socket)
    };
    let boot = management_boot(client)?;
    let mut cursor = 0;
    let archive = tempfile::tempdir()?;
    let first = archive.path().join("initial");
    ensure!(archive_read(client, None, &first)?.is_empty());
    let mut prior = first.clone();
    let mut verify = |end: usize| -> Result<()> {
        let rotations = (end - 1) / SEGMENT;
        let start = rotations * SEGMENT;
        let lost = start.saturating_sub(SEGMENT);
        let expected = json!({"rotations":rotations,"target_start":start,"discarded_bytes":lost});
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let status = capture_status(client)?;
            let bytes: usize = client.command("wc -c </run/target")?.trim().parse()?;
            ensure!(bytes <= SEGMENT);
            if status == expected && bytes == end - start {
                break;
            }
            ensure!(
                Instant::now() < deadline,
                "capture stalled at {status}, {bytes} bytes"
            );
            sleep(Duration::from_millis(100));
        }
        let files = if rotations == 0 {
            "test ! -e /run/previous && cat /run/target"
        } else {
            "cat /run/previous /run/target"
        };
        let raw = client.noninteractive(&client.key, files, &[])?;
        ensure!(
            raw.status.success() && raw.stdout == data[lost..end],
            "incorrect retained console at byte {end}, received {}",
            raw.stdout.len()
        );
        ensure!(console_snapshot(client, &expected)? == data[lost..end]);
        ensure!(resume_console(client, &boot, cursor, &expected)? == data[cursor..end]);
        ensure!(resume_console(client, &boot, end, &expected)?.is_empty());
        let next = archive.path().join(format!("frame-{cursor}-{end}"));
        ensure!(archive_read(client, Some(&prior), &next)? == data[cursor..end]);
        prior = next;
        if lost > 0 {
            ensure!(resume_console(client, &boot, 17, &expected)? == data[lost..end]);
            println!("late reader skipped {} bytes", lost - 17);
        }
        println!("cursor {cursor} resumed through byte {end}");
        cursor = end;
        println!("snapshot verified through byte {end} {expected}");
        Ok(())
    };
    ensure!(console_snapshot(client, &capture_status(client)?)?.is_empty());
    let mut socket = connect()?;
    for (i, kind) in ["symlink", "directory"].iter().enumerate() {
        let dest = archive.path().join(kind);
        let saved = archive.path().join(format!("{kind}-saved"));
        let replacement = archive.path().join(format!("{kind}-replacement"));
        let mut child = watch_start(client, Some(&first), &dest, &client.pin)?;
        fs::rename(&dest, &saved)?;
        fs::create_dir(&replacement)?;
        if i == 0 {
            std::os::unix::fs::symlink(&replacement, &dest)?;
        } else {
            fs::rename(&replacement, &dest)?;
        }
        socket.write_all(&data[i..i + 1])?;
        let status = child.0.wait()?;
        ensure!(
            fs::read_dir(&dest)?.next().is_none(),
            "{kind} replacement received a private console frame, watcher status {status}"
        );
        let rows = watch_finish(child, &saved, &[&data[..i]])?;
        ensure!(rows[0]["next"] == i);
        let resumed = archive.path().join(format!("{kind}-resumed"));
        ensure!(archive_read(client, Some(&saved.join("000")), &resumed)? == data[i..i + 1]);
        println!("watch refused {kind} replacement and resumed the pending byte");
    }
    socket.write_all(&data[2..SEGMENT])?;
    verify(SEGMENT)?;
    let watch = archive.path().join("watch");
    let child = watch_start(client, Some(&first), &watch, &client.pin)?;
    socket.write_all(&data[SEGMENT..SEGMENT + 1])?;
    let rows = watch_finish(
        child,
        &watch,
        &[&data[..SEGMENT], &data[SEGMENT..SEGMENT + 1]],
    )?;
    ensure!(
        rows[0]["next"] == SEGMENT && rows[1]["next"] == SEGMENT + 1 && rows[1]["skipped"] == 0
    );
    println!("watch followed rotation with a one-byte increment");
    let digest = rows[1]["archive_sha256"].as_str().unwrap();
    let audit = audit_watch(&watch, Some(&first), 2, digest, true)?;
    ensure!(
        audit["captured"] == SEGMENT + 1
            && audit["skipped"] == 0
            && audit["next"] == SEGMENT + 1
            && audit["last"] == "001"
    );
    let path = watch.join("001");
    let mut content = fs::read(&path)?;
    *content.last_mut().unwrap() ^= 1;
    fs::write(&path, &content)?;
    audit_watch(&watch, Some(&first), 2, digest, false)?;
    *content.last_mut().unwrap() ^= 1;
    fs::write(&path, &content)?;
    audit_watch(&watch, Some(&first), 2, digest, true)?;
    println!("offline audit verified two SSH samples across rotation and rejected a one-bit substitution");
    verify(SEGMENT + 1)?;
    drop(socket);
    let mut socket = connect()?;
    // Keep the original immediate reconnect and force four more host
    // closes while the same guest port remains present. Confirm delivery
    // before each close so a partial page cannot hide behind a retry.
    let mut pos = SEGMENT + 1;
    for round in 1..=4 {
        socket.write_all(&data[pos..pos + 4096])?;
        pos += 4096;
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            let bytes: usize = client.command("wc -c </run/target")?.trim().parse()?;
            if bytes == pos - SEGMENT {
                break;
            }
            ensure!(
                bytes < pos - SEGMENT && Instant::now() < deadline,
                "reconnect {round} expected {} bytes, got {bytes}",
                pos - SEGMENT
            );
            sleep(Duration::from_millis(100));
        }
        println!("reconnect {round} reached byte {pos}");
        drop(socket);
        socket = connect()?;
    }
    socket.write_all(&data[pos..2 * SEGMENT])?;
    verify(2 * SEGMENT)?;
    socket.write_all(&data[2 * SEGMENT..])?;
    verify(data.len())?;
    drop(socket);
    let gap = archive.path().join("gap");
    let interrupted = archive.path().join("interrupted");
    let pin = archive.path().join("pin");
    fs::copy(&client.pin, &pin)?;
    let child = watch_start(client, Some(&first), &interrupted, &pin)?;
    fs::write(&pin, b"")?;
    let rows = watch_finish(child, &interrupted, &[&data[2 * SEGMENT..]])?;
    ensure!(rows[0]["skipped"] == 2 * SEGMENT);
    let digest = rows[0]["archive_sha256"].as_str().unwrap();
    audit_watch(&interrupted, Some(&first), 2, digest, false)?;
    let audit = audit_watch(&interrupted, Some(&first), 1, digest, true)?;
    ensure!(
        audit["skipped"] == 2 * SEGMENT
            && audit["next"] == data.len()
            && audit["captured"] == data.len() - 2 * SEGMENT
            && audit["last"] == "000"
    );
    println!("offline audit rejected incomplete watch and verified the interrupted prefix with 2097152 skipped bytes");
    let pinned = interrupted.join("000");
    let recovered = archive.path().join("pinned-resume");
    let denied = reader(client, Some(&pinned), &recovered)
        .env("MGMT_PREVIOUS_SHA256", "0".repeat(64))
        .output()?;
    ensure!(
        !denied.status.success()
            && denied.stdout.is_empty()
            && !recovered.try_exists()?
            && String::from_utf8_lossy(&denied.stderr).contains("prior frame digest mismatch")
    );
    let resumed = ok(reader(client, Some(&pinned), &recovered)
        .env(
            "MGMT_PREVIOUS_SHA256",
            audit["last_sha256"].as_str().unwrap(),
        )
        .output()?)?;
    let row: serde_json::Value = serde_json::from_str(&resumed)?;
    ensure!(row["next"] == data.len() && row["length"] == 0 && row["skipped"] == 0);
    println!("resume rejected wrong frame pin and accepted the audited final frame");
    ensure!(archive_read(
        client,
        Some(&interrupted.join("000")),
        &archive.path().join("recovered")
    )?
    .is_empty());
    println!(
        "watch reported 2097152 lost bytes, stopped on missing pin and resumed from last frame"
    );
    ensure!(archive_read(client, Some(&first), &gap)? == data[2 * SEGMENT..]);
    let original = fs::read(&gap)?;
    ensure!(!reader(client, None, &gap).status()?.success() && fs::read(&gap)? == original);
    let denied = archive.path().join("denied");
    let bad = reader(client, None, &denied)
        .env("MGMT_KNOWN_HOSTS", "/dev/null")
        .output()?;
    ensure!(!bad.status.success() && bad.stdout.is_empty() && !denied.exists());
    for args in [
        format!("{boot}"),
        format!("{boot} +1"),
        format!("{boot} 01"),
        format!("{boot} 1x"),
        format!("{boot} -1"),
        format!("{boot} 18446744073709551616"),
        format!("{boot} {}", data.len() + 1),
        "00000000-0000-0000-0000-000000000000 0".to_owned(),
    ] {
        let denied = client.noninteractive(&client.key, &format!("aos-capture {args}"), &[])?;
        ensure!(
            denied.status.code() == Some(1) && denied.stdout.is_empty(),
            "unexpected cursor acceptance"
        );
    }
    println!("rejected eight invalid cursor requests without payload");
    for (modify, restore) in [
        ("mv /run/previous /run/saved", "mv /run/saved /run/previous"),
        (
            "mv /run/capture.json /run/saved",
            "mv /run/saved /run/capture.json",
        ),
        (
            "mv /run/target /run/saved && dd if=/dev/zero of=/run/target bs=4096 count=257",
            "mv -f /run/saved /run/target",
        ),
        (
            "mv /run/previous /run/saved && echo x >/run/previous",
            "mv -f /run/saved /run/previous",
        ),
        (
            "mv /run/capture.json /run/saved && echo '{}' >/run/capture.json",
            "mv -f /run/saved /run/capture.json",
        ),
        (
            "mv /run/target /run/saved && ln -s /run/previous /run/target",
            "rm /run/target && mv /run/saved /run/target",
        ),
    ] {
        client.command(modify)?;
        let denied = client.noninteractive(&client.key, "aos-capture", &[])?;
        ensure!(
            denied.status.code() == Some(1)
                && denied.stdout.is_empty()
                && String::from_utf8_lossy(&denied.stderr)
                    .contains("no consistent console snapshot"),
            "invalid snapshot was not refused"
        );
        client.command(restore)?;
    }
    println!("six invalid snapshots refused without output");
    verify(data.len())?;
    uart::exercise(client, image, pid, &gap, data.len())
}

#[test]
#[ignore = "requires pinned management dependencies, KVM and isolated loopback"]
fn management_reenrollment() -> Result<()> {
    let scratch = tempfile::Builder::new()
        .prefix("aos-reenroll-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    for instance in ["old", "new"] {
        let image = dir.join(instance);
        let key = dir.join(format!("{instance}.key"));
        ok(Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "", "-f"])
            .arg(&key)
            .output()?)?;
        ok(Command::new("make")
            .current_dir(repo)
            .arg("management-image")
            .env("MGMT_STAGE", "runtime")
            .env("MGMT_OUT", &image)
            .env("MGMT_PUB", key.with_extension("key.pub"))
            .output()?)?;
        let client = Client {
            address: "127.0.0.1",
            key,
            port,
            pin: image.join("pin"),
        };
        fs::write(
            &client.pin,
            format!(
                "[127.0.0.1]:{port} {}",
                fs::read_to_string(image.join("host.pub"))?
            ),
        )?;
        let boot = |name: &str| {
            use std::os::unix::process::CommandExt;
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentos-management"));
            cmd.env("MGMT_OUT", &image)
                .env("MGMT_PORT", port.to_string());
            let inject = instance == "new" && name == "admin";
            if inject {
                // SAFETY: only a syscall and errno retrieval between fork and exec.
                unsafe {
                    cmd.pre_exec(|| {
                        if libc::ptrace(libc::PTRACE_TRACEME, 0, 0usize, 0usize) < 0 {
                            return Err(std::io::Error::last_os_error());
                        }
                        Ok(())
                    });
                }
            }
            let admin = vm(&mut cmd, &image.join(name))?;
            if inject {
                substitute_at_exec(&admin, &image, &dir.join("old"))?;
            }
            Ok::<_, anyhow::Error>(admin)
        };
        let login = |mut admin: Vm| -> Result<Vm> {
            let start = Instant::now();
            loop {
                if let Ok(text) = client.command("id -u") {
                    ensure!(text.trim() == "0");
                    return Ok(admin);
                }
                if instance == "new" {
                    let revoked = Client {
                        address: "127.0.0.1",
                        port,
                        key: dir.join("old.key"),
                        pin: dir.join("old/pin"),
                    };
                    if let Ok(text) = revoked.command("id -u") {
                        ensure!(
                            text.trim() != "0",
                            "revoked key regained UID 0 via initrd substitution"
                        );
                    }
                }
                ensure!(
                    start.elapsed().as_secs() < 30 && admin.0.try_wait()?.is_none(),
                    "no shell"
                );
                sleep(Duration::from_millis(150));
            }
        };
        let mut admin = login(boot("admin")?)?;
        if instance == "new" {
            client.deny(&dir.join("old.key"), "Permission denied")?;
            stopped_collector(&client, &image)?;
            // Stop the next offsets publication in this disposable VM.
            capture_status(&client)?;
            client.command("mkdir /run/capture.next")?;
        } else {
            exercise_capture(&client, &image, admin.0.id())?;
        }
        client.command("rm /root/.ssh/authorized_keys")?;
        client.deny(&client.key, "Permission denied")?;
        if instance == "new" {
            let mut stream = std::os::unix::net::UnixStream::connect(image.join("channel"))?;
            stream.set_write_timeout(Some(Duration::from_secs(10)))?;
            stream.write_all(&vec![0x55; (1 << 20) + 1])?;
            let deadline = Instant::now() + Duration::from_secs(15);
            while admin.0.try_wait()?.is_none() {
                ensure!(
                    Instant::now() < deadline,
                    "capture failure left management running"
                );
                sleep(Duration::from_millis(100));
            }
            ensure!(admin.0.wait()?.success());
            let log = fs::read_to_string(image.join("admin"))?;
            ensure!(
                log.contains("capture report: File exists"),
                "missing capture failure"
            );
            println!("capture publication failure powered down management");
        }
        drop(admin);
        println!("{instance} privileged shell verified, revoked key denied");
        if image.join("channel").exists() {
            fs::remove_file(image.join("channel"))?;
        }
        let mut retry = boot("retry")?;
        for _ in 0..20 {
            if retry.0.try_wait()?.is_some() {
                break;
            }
            sleep(Duration::from_millis(50));
        }
        if retry.0.try_wait()?.is_none() {
            let _unexpected = login(retry)?;
            anyhow::bail!("revoked key regained UID 0 after relaunch");
        }
        ensure!(
            !retry.0.wait()?.success()
                && fs::read_to_string(image.join("retry"))?.contains("enrollment unavailable")
        );
        println!("{instance} replay refused before QEMU");
    }
    Ok(())
}

#[test]
fn enrollment_validation_and_failed_exec_race() -> Result<()> {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    let inputs = [
        "linux",
        "initrd",
        "host.pub",
        "rootfs/etc/stage",
        "rootfs/root/.ssh/authorized_keys",
    ];
    let write = |name: &str, bytes: &[u8]| -> Result<()> {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&path, bytes)?;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        Ok(())
    };
    for name in inputs {
        write(
            name,
            if name.ends_with("stage") {
                b"installer\n"
            } else {
                name.as_bytes()
            },
        )?;
    }
    let launch = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentos-management"));
        // The directory has no executables. A winner must consume its
        // authorization even when launching QEMU fails.
        cmd.env("PATH", root)
            .env("MGMT_OUT", root)
            .env("MGMT_PORT", "22272")
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd
    };
    let refusal = |out: Output| -> Result<String> {
        ensure!(!out.status.success());
        Ok(String::from_utf8(out.stderr)?)
    };
    let manifest = || -> Result<()> {
        let text = ok(Command::new("sha256sum")
            .current_dir(root)
            .args(inputs)
            .output()?)?;
        write("enrollment", text.as_bytes())
    };
    ensure!(refusal(launch().output()?)?.contains("enrollment unavailable"));
    manifest()?;
    for name in ["linux", "initrd"] {
        let path = root.join(name);
        let bytes = fs::read(&path)?;
        File::options()
            .write(true)
            .open(path)?
            .set_len((128 << 20) + 1)?;
        ensure!(refusal(launch().output()?)?.contains("oversized management boot input"));
        ensure!(root.join("enrollment").exists());
        write(name, &bytes)?;
    }
    for name in inputs {
        let original = fs::read(root.join(name))?;
        write(name, b"arm-runtime\n")?;
        ensure!(
            refusal(launch().output()?)?.contains("enrollment mismatch"),
            "accepted changed {name}"
        );
        write(name, &original)?;
    }
    write("rootfs/etc/stage", b"unknown\n")?;
    manifest()?;
    ensure!(refusal(launch().output()?)?.contains("invalid management stage"));
    write("rootfs/etc/stage", b"installer\n")?;
    manifest()?;
    fs::rename(root.join("initrd"), root.join("other"))?;
    symlink("other", root.join("initrd"))?;
    ensure!(refusal(launch().output()?)?.contains("cannot open management input initrd"));
    fs::remove_file(root.join("initrd"))?;
    fs::rename(root.join("other"), root.join("initrd"))?;
    let children = (0..8)
        .map(|_| launch().spawn())
        .collect::<std::io::Result<Vec<_>>>()?;
    let mut winners = 0;
    for child in children {
        let error = refusal(child.wait_with_output()?)?;
        if error.contains("cannot execute management QEMU") {
            winners += 1;
        } else {
            ensure!(error.contains("enrollment unavailable"), "{error}");
        }
    }
    ensure!(winners == 1 && !root.join("enrollment").exists());
    // No inherited scratch authority in an ordinary management launch.
    let disk = root.join("scratch.raw");
    ensure!(!disk.exists());
    for (stage, size) in [
        ("pc-usb-lab\n", 66u64 << 20),
        ("pi-usb-lab\n", 96u64 << 20),
        ("pc-usb-full\n", 8_000_000_000),
        ("pi-usb-full\n", 16_000_000_000),
    ] {
        write("rootfs/etc/stage", stage.as_bytes())?;
        for alias in [false, true] {
            if alias {
                symlink("linux", &disk)?;
            } else {
                write("scratch.raw", b"keep")?;
            }
            manifest()?;
            let err = refusal(launch().output()?)?;
            ensure!(
                err.contains("cannot create fresh USB scratch disk")
                    && !root.join("enrollment").exists(),
                "{err}"
            );
            ensure!(
                fs::read(&disk)?
                    == if alias {
                        b"linux".as_slice()
                    } else {
                        b"keep".as_slice()
                    }
            );
            fs::remove_file(&disk)?;
        }
        manifest()?;
        ensure!(refusal(launch().output()?)?.contains("cannot execute management QEMU"));
        ensure!(
            disk.metadata()?.len() == size && disk.metadata()?.permissions().mode() & 0o077 == 0
        );
        fs::remove_file(&disk)?;
    }
    ensure!(refusal(launch().output()?)?.contains("enrollment unavailable"));
    Ok(())
}

// Require exactly one gzip member and at most 64 KiB of decoded evidence.
fn read_gzip_64k(dir: &Path, name: &str) -> Result<Vec<u8>> {
    use std::io::Read;
    let raw = fs::read(dir.join(name))?;
    let mut reader = flate2::bufread::GzDecoder::new(raw.as_slice());
    let mut data = Vec::new();
    (&mut reader).take(65537).read_to_end(&mut data)?;
    ensure!(reader.get_ref().is_empty() && data.len() <= 65536);
    Ok(data)
}

#[test]
fn archive_member_bounds() -> Result<()> {
    use flate2::{write::GzEncoder, Compression};
    use std::io::Write;
    let tmp = tempfile::tempdir()?;
    let decode = |bytes: &[u8]| {
        fs::write(tmp.path().join("record.gz"), bytes)?;
        read_gzip_64k(tmp.path(), "record.gz")
    };
    let member = |size| -> Result<Vec<u8>> {
        let mut stream = GzEncoder::new(Vec::new(), Compression::fast());
        stream.write_all(&vec![42; size])?;
        Ok(stream.finish()?)
    };
    let valid = member(65536)?;
    ensure!(decode(&valid)? == vec![42; 65536]);
    ensure!(decode(&member(65537)?).is_err());
    ensure!(decode(&valid[..valid.len() - 1]).is_err());
    ensure!(decode(&[valid.clone(), member(0)?].concat()).is_err());
    ensure!(decode(&[valid, vec![0]].concat()).is_err());
    Ok(())
}

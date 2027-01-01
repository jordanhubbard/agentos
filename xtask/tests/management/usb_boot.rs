// SPDX-License-Identifier: BSD-2-Clause
use super::*;
use std::os::unix::net::UnixStream;

fn install(c: &Client, board: &str, target: &str, confirm: &str) -> Result<Output> {
    use std::io::{BufRead, BufReader, Read};
    let mut ssh = Command::new("/usr/bin/timeout");
    ssh.args(["-k", "2", "900", "ssh"]);
    c.pinned(&mut ssh, &c.key, &["-tt"]);
    let mut p = Vm(ssh
        .arg("/bin/agentos-install")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?);
    let mut input = p.0.stdin.take().unwrap();
    let mut log = Vec::new();
    let mut stream = BufReader::new(p.0.stdout.take().unwrap().take(16384));
    for (prompt, reply) in [
        ("Select a board", board),
        ("path or press Enter to cancel", target),
        (
            (if board == "1" {
                "Type WRITE AOS-pc99"
            } else {
                "Type WRITE AOS-pi5b"
            }),
            confirm,
        ),
    ] {
        loop {
            let start = log.len();
            ensure!(
                stream.read_until(b'\n', &mut log)? != 0,
                "prompt {prompt}: {}",
                String::from_utf8_lossy(&log)
            );
            if String::from_utf8_lossy(&log[start..])
                .trim_end()
                .ends_with(prompt)
            {
                break;
            }
        }
        writeln!(input, "{reply}")?;
    }
    stream.read_to_end(&mut log)?;
    let mut stderr = Vec::new();
    p.0.stderr.take().unwrap().read_to_end(&mut stderr)?;
    Ok(Output {
        status: p.0.wait()?,
        stdout: log,
        stderr,
    })
}

fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    for name in ["operator", "wrong"] {
        ok(Command::new("ssh-keygen")
            .current_dir(root)
            .args(["-q", "-t", "ed25519", "-N", "", "-f", name])
            .output()?)?;
    }
    let image = root.join("image");
    let build = Command::new("make")
        .current_dir(repo)
        .args(["GUEST_OS=none", "installer-usb"])
        .env("MGMT_PUB", root.join("operator.pub"))
        .env("INSTALLER_OUT", &image)
        .output()?;
    fs::write(out.join("build.stdout"), &build.stdout)?;
    fs::write(out.join("build.stderr"), &build.stderr)?;
    ok(build)?;
    let receipt: serde_json::Value =
        serde_json::from_slice(&fs::read(image.join("provision.json"))?)?;
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let c = Client {
        port,
        key: root.join("operator"),
        pin: root.join("pin"),
    };
    fs::write(
        &c.pin,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(image.join("host.pub"))?
        ),
    )?;
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(&image).args("-machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on".split_whitespace())
        .args(["-serial","file:serial","-monitor","unix:monitor,server=on,wait=off","-nic",&format!("user,restrict=on,hostfwd=tcp:127.0.0.1:{port}-:22,model=e1000")]);
    let boards = [
        ("pc99", 8_000_000_000u64, "1", "/dev/sdb"),
        ("pi5b", 16_000_000_000, "2", "/dev/sdc"),
    ];
    for (b, size, _, _) in boards {
        ensure!(receipt["evidence"][b]["bytes"] == size);
        File::create_new(image.join(b))?.set_len(size)?;
        q.args([
            "-drive",
            &format!("if=none,id={b},file={b},format=raw"),
            "-device",
            &format!("usb-storage,drive={b},serial=AOS-{b},removable=on"),
        ]);
    }
    let mut machine = vm(&mut q, &out.join("qemu.log"))?;
    let start = Instant::now();
    let screen = |marker: &str| -> Result<String> {
        let start = Instant::now();
        loop {
            let s = c.command("cat /dev/vcs1 | tr -s ' '").unwrap_or_default();
            if s.contains(marker) {
                return Ok(s);
            }
            ensure!(start.elapsed().as_secs() < 60, "missing {marker}: {s}");
            sleep(Duration::from_millis(400));
        }
    };
    let menu = screen("Select a board")?;
    fs::write(out.join("menu"), &menu)?;
    let ready = start.elapsed().as_millis();
    let serial = fs::read_to_string(image.join("serial"))?;
    fs::write(out.join("serial"), &serial)?;
    ensure!(serial.contains("AOS-SETUP") && menu.contains("Raspberry Pi 5B"));
    let mut monitor = UnixStream::connect(image.join("monitor"))?;
    monitor.write_all(b"sendkey 1\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let selection = screen("Enter whole target path")?;
    fs::write(out.join("selection"), &selection)?;
    ensure!(selection.contains("/dev/sdb") && selection.contains("8000000000"));
    monitor.write_all(b"sendkey ret\n")?;
    screen("Session ended")?;
    c.deny(&root.join("wrong"), "Permission denied")?;
    ensure!(c.command("id")?.contains("uid=0(root)"));
    let cancel = install(&c, "1", "/dev/sdb", "")?;
    fs::write(out.join("cancel"), &cancel.stdout)?;
    ensure!(
        cancel.status.code() == Some(1)
            && String::from_utf8_lossy(&cancel.stdout).contains("Stopped: cancelled")
    );
    ok(Command::new("cmp")
        .args(["-n", "8000000000", "/dev/zero"])
        .arg(image.join("pc99"))
        .output()?)?;
    for (b, _, choice, path) in boards {
        let result = install(&c, choice, path, &format!("WRITE AOS-{b}"))?;
        fs::write(out.join(b), &result.stdout)?;
        ensure!(ok(result)?.contains("Verified full disk SHA-256"));
    }
    fs::write(out.join("audit"), c.command("logread")?)?;
    monitor.write_all(b"sendkey p\n")?;
    sleep(Duration::from_millis(300));
    monitor.write_all(b"sendkey ret\n")?;
    let stop = Instant::now();
    while machine.0.try_wait()?.is_none() {
        ensure!(stop.elapsed().as_secs() < 15);
        sleep(Duration::from_millis(200));
    }
    ensure!(machine.0.wait()?.success());
    for (b, _, _, _) in boards {
        check(
            &image.join(b),
            receipt["evidence"][b]["sha256"].as_str().unwrap(),
        )?;
    }
    ok(Command::new("sha256sum")
        .current_dir(&image)
        .args(["-c", "SHA256SUMS"])
        .output()?)?;
    fs::copy(image.join("SHA256SUMS"), out.join("SHA256SUMS"))?;
    // Explicit private export only after the firmware boot, disk checks
    // and shutdown. Never include either secret in qualification receipts.
    if let Some(export) = env::var_os("INSTALLER_PRIVATE_EXPORT") {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        let dest = PathBuf::from(export);
        ensure!(dest.is_absolute());
        fs::DirBuilder::new().mode(0o700).create(&dest)?;
        for (src, name) in [
            (root, "operator"),
            (root, "operator.pub"),
            (&image, "host.pub"),
            (&image, "installer.raw"),
            (&image, "provision.json"),
            (&image, "SHA256SUMS"),
        ] {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(dest.join(name))?;
            std::io::copy(&mut File::open(src.join(name))?, &mut file)?;
            file.sync_all()?;
        }
        ok(Command::new("sha256sum")
            .current_dir(&dest)
            .args(["-c", "SHA256SUMS"])
            .output()?)?;
    }
    dir.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"ready_ms":ready,"elapsed_ms":start.elapsed().as_millis(),"disks":receipt["evidence"],"physical":false,"pi_executed":false}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "private UEFI USB installer with two disposable USB disks"]
fn boot() -> Result<()> {
    report("MGMT_RESULT", qualify)
}

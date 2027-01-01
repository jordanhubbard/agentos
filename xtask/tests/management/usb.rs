// SPDX-License-Identifier: BSD-2-Clause
use super::*;

fn request(client: &Client, cmd: &str, reply: Option<&str>) -> Result<Output> {
    let mut ssh = Command::new("/usr/bin/timeout");
    ssh.args(["-k", "2", "45", "ssh"]);
    client.pinned(
        &mut ssh,
        &client.key,
        if reply.is_some() { &["-tt"] } else { &[] },
    );
    let mut child = ssh
        .arg(cmd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // EOF on a PTY can hang up the remote shell before the writer reads
    // its answer. Hold the pipe until exit and wait for the actual prompt.
    let mut input = child.stdin.take().unwrap();
    let mut prefix = Vec::new();
    if let Some(answer) = reply {
        use std::io::{BufRead, BufReader, Read};
        let mut terminal = BufReader::new(child.stdout.as_mut().unwrap().take(4096));
        while terminal.read_until(b'\n', &mut prefix)? != 0 {
            if prefix.ends_with(b"Type WRITE AOS-MANAGED\r\n")
                || prefix.ends_with(b"Type WRITE AOS-MANAGED\n")
            {
                writeln!(input, "{answer}")?;
                break;
            }
        }
        prefix.extend_from_slice(terminal.buffer());
    }
    let mut result = child.wait_with_output()?;
    prefix.append(&mut result.stdout);
    result.stdout = prefix;
    Ok(result)
}

fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let dir = tempfile::Builder::new()
        .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
        .tempdir_in("/var/tmp")?;
    let root = dir.path();
    prepare_manager_inputs(root)?;
    let bundle = PathBuf::from(env::var("BOOT_DISKS")?);
    let receipt = root.join("receipt.json");
    copy_input(Path::new(&env::var("BOOT_RECEIPT")?), &receipt, 1 << 20)?;
    let record: serde_json::Value = serde_json::from_slice(&fs::read(&receipt)?)?;
    ensure!(record["passed"] == true && record["suite"] == "provision");
    let mut rows = Vec::new();
    for (board, role, size) in [
        ("pc99", "pc-usb-lab", 66u64 << 20),
        ("pi5b", "pi-usb-lab", 96u64 << 20),
    ] {
        let disk = &record["evidence"][board];
        let digest = disk["sha256"].as_str().unwrap_or("");
        ensure!(
            disk["bytes"] == size
                && digest.len() == 64
                && digest.bytes().all(|b| b.is_ascii_hexdigit())
        );
        let source = root.join(format!("{board}.raw"));
        copy_input(&bundle.join(format!("agentos-{board}.raw")), &source, size)?;
        ensure!(source.metadata()?.len() == size);
        check(&source, digest)?;
        ok(Command::new("ssh-keygen")
            .current_dir(root)
            .args([
                "-q",
                "-t",
                "ed25519",
                "-N",
                "",
                "-f",
                &format!("{role}.key"),
            ])
            .output()?)?;
        let (mut admin, client, _, identity) = start_manager(repo, out, root, role, "runtime")?;
        let image = root.join(role);
        let scratch = image.join("scratch.raw");
        ensure!(scratch.metadata()?.len() == size);
        let boot = management_boot(&client)?;
        ensure!(identity.contains(&boot));
        let mut send = Command::new("/usr/bin/timeout");
        send.args(["-k", "2", "90", "ssh"]);
        client.pinned(&mut send, &client.key, &[]);
        ok(send
            .arg("cat >/run/boot.raw && insmod /etc/usb.ko")
            .stdin(File::open(&source)?)
            .output()?)?;
        let start = Instant::now();
        while client.command("test -b /dev/sda").is_err() {
            ensure!(start.elapsed().as_secs() < 15, "no USB device");
            sleep(Duration::from_millis(250));
        }
        // A partial upload must not advance to the destructive prompt.
        ok(client.ssh(&client.key, "head -c 1024 /run/boot.raw >/run/partial.raw")?)?;
        let bad = request(
            &client,
            &format!("/bin/agentos-write /run/partial.raw {digest} /dev/sda"),
            None,
        )?;
        ensure!(
            bad.status.code() == Some(1)
                && bad.stdout.is_empty()
                && String::from_utf8_lossy(&bad.stderr).contains("Stopped: invalid raw image"),
            "{bad:?}"
        );
        fs::write(out.join(format!("{board}.partial")), bad.stderr)?;
        let cmd = format!("/bin/agentos-write /run/boot.raw {digest} /dev/sda");
        for (label, answer) in [
            ("no-pty", None),
            ("wrong", Some("WRITE OTHER")),
            ("write", Some("WRITE AOS-MANAGED")),
            ("repeat", Some("WRITE AOS-MANAGED")),
        ] {
            let o = request(&client, &cmd, answer)?;
            let mut text = o.stdout.clone();
            text.extend(&o.stderr);
            fs::write(out.join(format!("{board}.{label}")), &text)?;
            let log = String::from_utf8(text)?;
            ensure!(log.contains("USB serial  AOS-MANAGED"), "{log}");
            if let Some(answer) = answer {
                ensure!(
                    log.lines().any(|line| line == answer),
                    "missing PTY echo: {log}"
                );
            }
            if label == "repeat" {
                ensure!(
                    o.status.code() == Some(1)
                        && log.contains("Stopped: nonblank disk")
                        && !log.contains("Writing body"),
                    "{log}"
                );
                continue;
            }
            if label == "write" {
                ensure!(
                    o.status.success() && log.contains("Verified full disk SHA-256"),
                    "{log}"
                );
            } else {
                ensure!(
                    o.status.code() == Some(1) && log.contains("Stopped: cancelled"),
                    "{log}"
                );
                ensure!(ok(Command::new("cmp")
                    .args(["-n", &size.to_string(), "/dev/zero"])
                    .arg(&scratch)
                    .output()?)?
                .is_empty());
            }
        }
        ensure!(management_boot(&client)? == boot);
        admin.0.kill()?;
        admin.0.wait()?;
        check(&scratch, digest)?;
        ok(Command::new("cmp").arg(&source).arg(&scratch).output()?)?;
        let target = out.join(format!("agentos-{board}.raw.zst"));
        ok(Command::new("zstd")
            .args(["-q", "-3", "--single-thread", "--check", "-o"])
            .arg(&target)
            .arg(&scratch)
            .output()?)?;
        rows.push(json!({"role":role,"boot_id":boot,"board":board,"bytes":size,"sha256":digest,"cancel_unchanged":true,"partial_refused":true,"repeat_refused":true,"pty_required":true,"returned_match":true}));
    }
    // Rehearse the returned bytes against the same private receipt. The
    // generic command also accepts kit/inventory selectors, which must not
    // redirect this test to another artifact.
    let cold = Command::new(env!("CARGO_BIN_EXE_xtask"))
        .current_dir(repo)
        .args(["qualify", "rehearse"])
        .env_remove("BOOT_KIT")
        .env_remove("BOOT_KIT_SHA256")
        .env_remove("BOOT_KIT_EXPORT")
        .env("BOOT_DISKS", out)
        .env("BOOT_RECEIPT", &receipt)
        .env("AOS_PC99_IPC", "survive")
        .env("AOS_PC99_DISPLAY", "1080p")
        .output()?;
    fs::write(out.join("cold.stdout"), &cold.stdout)?;
    fs::write(out.join("cold.stderr"), &cold.stderr)?;
    let text = ok(cold)?;
    let proof: serde_json::Value = serde_json::from_str(text.lines().last().unwrap_or(""))?;
    ensure!(proof["suite"] == "rehearse" && proof["passed"] == true);
    let evidence = &proof["evidence"];
    ensure!(
        evidence["amd_usb_marker"] == true
            && evidence["survivor"] == true
            && evidence["pi_payload_executed"] == false
            && evidence["physical_boot_tested"] == false
    );
    for row in &rows {
        let board = row["board"].as_str().unwrap();
        ensure!(
            evidence[board]["verified_disk"] == board && evidence[board]["sha256"] == row["sha256"]
        );
    }
    // Reuse the exact returned PC disk in the established runtime scenario.
    // This boots under an overlay. Use a separate operator key and require
    // the installer credential to fail against the runtime SSH service.
    let installed = root.join("installed.raw");
    fs::rename(root.join("pc-usb-lab/scratch.raw"), &installed)?;
    run_stage(repo, out, root, "runtime", "pc-usb-lab", Media::Standard)?;
    check(
        &installed,
        record["evidence"]["pc99"]["sha256"].as_str().unwrap(),
    )?;
    let runtime: serde_json::Value = serde_json::from_slice(&fs::read(out.join("runtime.json"))?)?;
    dir.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"physical":false,"pc_runtime":runtime,"cold":proof,"runs":rows}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "installer and runtime management VMs with synthetic USB targets"]
fn usb_install() -> Result<()> {
    report("MGMT_RESULT", qualify)
}

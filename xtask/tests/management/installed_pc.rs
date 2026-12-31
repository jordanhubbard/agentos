// SPDX-License-Identifier: BSD-2-Clause
//! EFI-installed PC99 and Arm virt with bidirectional management.
use super::*;
use anyhow::Context;

const DISK: &str = "37d7313c184fbb7ac673c4223cc3b1c00ab8ac74bf63f19f3e854b1144ba0a27";

#[test]
#[ignore = "needs pinned PC admission disk, Arm installation tools and KVM"]
fn both() -> Result<()> {
    report("PC_PAIR_RESULT", qualify)
}

fn qualify(out: &Path) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let scratch = tempfile::Builder::new()
        .prefix("aos-pc-")
        .tempdir_in("/var/tmp")?;
    let dir = scratch.path();
    let disk = dir.join("pc.raw");
    copy_input(
        Path::new(&env::var("PC99_ADMIT_DISK")?),
        &disk,
        installed_arm::PC_BYTES,
    )?;
    check(&disk, DISK)?;
    let (arm, pin, writer) = installed_arm::install(repo, out, dir)?;
    let pc_writer = installed_arm::writer(repo, dir, &disk, DISK, true)?;
    let disk = dir.join("installed.raw");
    let mut held = File::create_new(&disk)?;
    held.set_len(installed_arm::PC_BYTES)?;
    write!(held, "agentOS blank v1 pc99 {DISK}")?;
    held.sync_all()?;
    run_stage(repo, out, dir, "installer", "runtime", Media::Standard)?;
    installed_arm::verify(&held, &disk, DISK)?;
    check(&dir.join("writer.img"), &pc_writer)?;
    fs::remove_file(dir.join("writer.img"))?;
    run_with_ready(
        repo,
        out,
        dir,
        "arm-runtime",
        "arm-installer",
        Media::Standard,
        |client, target| Ok(Some(run_pc(repo, out, dir, client, target)?)),
    )?;
    installed_arm::verify(&held, &disk, DISK)?;
    installed_arm::verify(&arm, &dir.join("port.raw"), pin)?;
    drop((held, arm));
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"pc99_sha256":DISK,"arm_virt_sha256":pin,
            "arm_writer_sha256":writer,"pc_efi_installed":true,"pc_writer_sha256":pc_writer,
            "same_inodes":true,"scratch_removed":true,"physical_boot_tested":false
        }))?,
    )?;
    Ok(())
}

fn run_pc(
    repo: &Path,
    out: &Path,
    dir: &Path,
    arm: &Client,
    arm_target: &mut Vm,
) -> Result<[u64; 4]> {
    let image = dir.join("pc-runtime");
    ok(Command::new("make")
        .current_dir(repo)
        .arg("management-image")
        .env("MGMT_STAGE", "pc-runtime")
        .env("MGMT_OUT", &image)
        .env("MGMT_PUB", dir.join("runtime.key.pub"))
        .output()?)?;
    let port = TcpListener::bind("127.0.0.1:0")?.local_addr()?.port();
    let pc = Client {
        key: dir.join("runtime.key"),
        pin: image.join("pin"),
        port,
    };
    fs::write(
        &pc.pin,
        format!(
            "[127.0.0.1]:{port} {}",
            fs::read_to_string(image.join("host.pub"))?
        ),
    )?;
    let mut manager = vm(
        Command::new(env!("CARGO_BIN_EXE_agentos-management"))
            .env("MGMT_OUT", &image)
            .env("MGMT_PORT", port.to_string()),
        &out.join("pc.admin"),
    )?;
    let until = Instant::now() + Duration::from_secs(30);
    let boot = loop {
        if let Ok(b) = management_boot(&pc) {
            break b;
        }
        ensure!(
            Instant::now() < until && manager.0.try_wait()?.is_none(),
            "lost manager"
        );
        sleep(Duration::from_millis(150));
    };
    let other = management_boot(arm)?;
    ensure!(other != boot);
    installed_pair::reject_peer(&pc, arm)?;
    installed_pair::reject_peer(arm, &pc)?;
    let status = capture_status(&pc)?;
    ensure!(console_snapshot(&pc, &status)?.is_empty());
    let member = |c: &Client, id: &str| json!({"boot":id,"port":c.port,"identity":c.key,"known_hosts":c.pin});
    let ar = member(arm, &other);
    let pool = json!([ar, member(&pc, &boot)]);
    let launch = |members: &serde_json::Value| -> Result<Output> {
        Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
            .arg("pc99-survivor")
            .env("MGMT_POOL", members.to_string())
            .output()?)
    };
    let deny = |members: &serde_json::Value, reason: &str| -> Result<()> {
        let r = launch(members)?;
        ensure!(
            r.status.code() == Some(1)
                && r.stdout.is_empty()
                && String::from_utf8_lossy(&r.stderr).contains(reason),
            "expected {reason} {r:?}"
        );
        println!("PC placement refused: {reason}");
        Ok(())
    };
    deny(&json!([ar]), "no eligible PC runtime")?;
    let mut target = vm(
        Command::new("qemu-system-x86_64").current_dir(dir).args([
            "-machine",
            "q35,accel=tcg",
            "-cpu",
            "EPYC-Milan-v2",
            "-m",
            "1024",
            "-display",
            "none",
            "-nic",
            "none",
            "-monitor",
            "none",
            "-no-reboot",
            "-serial",
            "unix:pc-runtime/channel",
            "-drive",
            "if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd",
            "-drive",
            "if=pflash,format=raw,snapshot=on,file=OVMF_VARS_4M.fd",
            "-drive",
            "if=ide,format=raw,snapshot=on,file=installed.raw",
        ]),
        &out.join("pc.qemu"),
    )?;
    let start = Instant::now();
    let reply = launch(&pool)?;
    let elapsed = start.elapsed().as_micros();
    let snapshot = console_snapshot(&pc, &status)?;
    fs::write(out.join("pc.serial"), &snapshot)?;
    let result: serde_json::Value = serde_json::from_str(&ok(reply)?)?;
    ensure!(
        result["job"] == "pc99-survivor" && result["manager"] == boot && result["members"] == 2
    );
    let tick = result["receipt"]["challenge"]
        .as_u64()
        .context("missing PC challenge")?;
    let text = String::from_utf8_lossy(&snapshot).replace('\r', "");
    let prompt = format!("[rt] PC99 admission challenge=0x{tick:016x}\n");
    let (prefix, tail) = text.split_once(&prompt).context("PC challenge mismatch")?;
    ensure!(
        prefix.matches("[rt] pd started ok").count() == 5
            && tail.matches("[rt] pd started ok").count() == 2
            && tail.starts_with("[rt] PC99 admission granted\n")
            && tail.contains("PC99 survivor calls=32 page intact suspended slots removed unmapped")
            && tail.contains("[rt] parking on fault_ep")
            && !text.contains("admission refused")
    );
    deny(&pool, "PC admission unavailable")?;
    ensure!(arm_target.0.try_wait()?.is_none() && target.0.try_wait()?.is_none());
    let counters = installed_pair::placement(out, &pc, arm, &boot, &other)?;
    ensure!(target.0.try_wait()?.is_none() && arm_target.0.try_wait()?.is_none());
    ensure!(management_boot(&pc)? == boot && management_boot(arm)? == other);
    pc.command("rm /root/.ssh/authorized_keys")?;
    pc.deny(&pc.key, "Permission denied")?;
    fs::write(
        out.join("pc.json"),
        serde_json::to_vec_pretty(&json!({"placement":result,
        "arm_manager":other,"pc_pid":target.0.id(),"arm_pid":arm_target.0.id(),
        "launch_to_reply_us":elapsed,"revoked":true,"duplicate_refused":true}))?,
    )?;
    Ok(counters)
}

#[test]
fn replacement_is_not_an_install() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let disk = dir.path().join("installed.raw");
    let held = File::create_new(&disk)?;
    let empty = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    installed_arm::verify(&held, &disk, empty)?;
    assert!(installed_arm::verify(&held, &disk, DISK).is_err());
    fs::rename(&disk, dir.path().join("original"))?;
    File::create_new(&disk)?;
    assert!(installed_arm::verify(&held, &disk, empty).is_err());
    Ok(())
}

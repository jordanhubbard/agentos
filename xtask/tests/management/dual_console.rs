// SPDX-License-Identifier: BSD-2-Clause
//! Two independent read-only target consoles on one isolated USB manager.
use super::*;
use serde_json::Value;

pub(super) fn deny(c: &Client, cmd: &str, reason: &str) -> Result<()> {
    let o = c.noninteractive(&c.key, cmd, &[])?;
    ensure!(
        o.status.code() == Some(1)
            && o.stdout.is_empty()
            && String::from_utf8_lossy(&o.stderr).contains(reason),
        "{cmd}: {o:?}"
    );
    Ok(())
}

pub(super) fn frame(
    c: &Client,
    out: &Path,
    selector: &str,
    label: &str,
    previous: Option<&Path>,
) -> Result<(String, Vec<u8>)> {
    let dest = out.join(label);
    let response = ok(reader(c, previous, &dest)
        .env("MGMT_USB", selector)
        .output()?)?;
    let info: Value = serde_json::from_str(&response)?;
    let data = fs::read(&dest)?;
    let mut parts = data.splitn(2, |b| *b == b'\n');
    let header: Value = serde_json::from_slice(parts.next().unwrap())?;
    let body = parts.next().unwrap();
    ensure!(
        info["boot_id"] == header["boot_id"]
            && info["length"] == body.len()
            && info["skipped"] == 0
    );
    Ok((info["boot_id"].as_str().unwrap().to_owned(), body.to_vec()))
}

pub(super) fn wait_uart(uart: &Path, marker: &str, vm: &mut Vm) -> Result<Vec<u8>> {
    let start = Instant::now();
    loop {
        ensure!(vm.0.try_wait()?.is_none(), "target exited");
        if let Ok(bytes) = fs::read(uart) {
            if String::from_utf8_lossy(&bytes).contains(marker) {
                return Ok(bytes);
            }
        }
        ensure!(start.elapsed().as_secs() < 45, "missing {marker}");
        sleep(Duration::from_millis(100));
    }
}

fn exercise(out: &Path) -> Result<()> {
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let image = root.join("image");
    let (pin, host) = stage_enrolled(root, &image)?;
    let (c, mut q) = manager_vm(root, &image, false, false)?;
    q.args([
        "-chardev",
        "socket,id=probe,path=probe,server=on,wait=off",
        "-chardev",
        "socket,id=pcprobe,path=pcprobe,server=on,wait=off",
    ]);
    let mut devices = [
        "usb-serial,id=adapter,always-plugged=on,chardev=probe,serial=AOS-LAB",
        "usb-serial,id=pcadapter,always-plugged=on,chardev=pcprobe,serial=PC-LAB",
    ];
    if env::var_os("AOS_REVERSE_USB").is_some() {
        devices.reverse();
    }
    for device in devices {
        q.args(["-device", device]);
    }
    let mut manager = vm(&mut q, &out.join("qemu.log"))?;
    ensure!(wait_screen(&c, "Select a board")?.contains("Raspberry Pi 5B"));
    let mut monitor = UnixStream::connect(image.join("monitor"))?;
    let boot = management_boot(&c)?;
    c.command("insmod /etc/usbserial.ko && insmod /etc/ftdi_sio.ko")?;
    sleep(Duration::from_secs(1));
    let ids = c.command(
        "for n in 0 1; do cat /sys/class/tty/ttyUSB$n/device/../../serial || exit 1; done",
    )?;
    let (a, p) = match ids.as_str() {
        "AOS-LAB\nPC-LAB\n" => (0, 1),
        "PC-LAB\nAOS-LAB\n" => (1, 0),
        _ => anyhow::bail!("unexpected serials {ids:?}"),
    };
    let arm = format!("{a}:AOS-LAB");
    let pc = format!("{p}:PC-LAB");
    deny(
        &c,
        &format!("agentos-debug PC-LAB --collect {a}"),
        "unexpected USB identity",
    )?;
    deny(&c, "agentos-debug PC-LAB --collect 2", "usage")?;
    c.command(&format!("agentos-debug PC-LAB --collect {p}"))?;
    c.command(&format!("agentos-debug AOS-LAB --collect {a}"))?;
    deny(&c, "agentos-debug AOS-LAB", "console busy")?;
    deny(
        &c,
        &format!("agentos-debug PC-LAB --collect {p}"),
        "console busy",
    )?;
    deny(
        &c,
        &format!("aos-capture --usb {p} AOS-LAB"),
        "different USB adapter",
    )?;
    let (ai, empty) = frame(&c, out, &arm, "a0", None)?;
    ensure!(empty.is_empty());
    let (pi, empty) = frame(&c, out, &pc, "p0", None)?;
    ensure!(empty.is_empty() && pi != ai);
    let arm_dir = image.join("arm");
    fs::create_dir(&arm_dir)?;
    prepare_inputs(&arm_dir)?;
    copy_input(
        Path::new(&env::var("PC99_ADMIT_DISK")?),
        &arm_dir.join("pc.raw"),
        installed_arm::PC_BYTES,
    )?;
    check(&arm_dir.join("pc.raw"), installed_pc::DISK)?;
    let mut x86=vm(Command::new("qemu-system-x86_64").current_dir(&arm_dir).args("-machine q35 -accel tcg -cpu EPYC-Milan-v2 -m 1024 -display none -nic none -monitor none -no-reboot -chardev socket,id=uart,path=../pcprobe,logfile=pc.uart -serial chardev:uart -drive if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd -drive if=pflash,format=raw,snapshot=on,file=OVMF_VARS_4M.fd -drive if=ide,format=raw,snapshot=on,file=pc.raw".split_whitespace()),&out.join("pc.log"))?;
    let mut first = console_arm(&arm_dir, &out.join("arm.log"))?;
    let au = wait_uart(
        &arm_dir.join("uart"),
        "AOS node management UART ready",
        &mut first,
    )?;
    let pu = wait_uart(&arm_dir.join("pc.uart"), "PC99 admission refused", &mut x86)?;
    // Receive-only management must never answer the admission challenge.
    let pc_text = String::from_utf8_lossy(&pu);
    ensure!(
        pc_text
            .split_once("PC99 admission challenge=")
            .and_then(|(_, s)| s.split_once("PC99 admission expired"))
            .is_some_and(|(_, s)| s.contains("PC99 admission refused"))
            && !pc_text.contains("PC99 admission granted")
            && !pc_text.contains("PC99 survivor calls=")
    );
    sleep(Duration::from_secs(2));
    ensure!(first.0.try_wait()?.is_none() && x86.0.try_wait()?.is_none());
    fs::write(out.join("arm.uart"), &au)?;
    fs::write(out.join("pc.uart"), &pu)?;
    let (aid, ab) = frame(&c, out, &arm, "a1", Some(&out.join("a0")))?;
    let (pid, pb) = frame(&c, out, &pc, "p1", Some(&out.join("p0")))?;
    ensure!(
        ai == aid && ab == au && pi == pid && pb == pu,
        "Arm {}/{} PC {}/{}",
        ab.len(),
        au.len(),
        pb.len(),
        pu.len()
    );
    deny(
        &c,
        &format!("aos-capture --usb {a} AOS-LAB {pi} 0"),
        "different management boot",
    )?;
    deny(
        &c,
        &format!("aos-capture --usb {p} PC-LAB {ai} 0"),
        "different management boot",
    )?;
    let wrong = out.join("wrong-cursor");
    let rejected = reader(&c, Some(&out.join("p1")), &wrong)
        .env("MGMT_USB", &arm)
        .output()?;
    ensure!(!rejected.status.success() && !wrong.exists());
    monitor.write_all(b"device_del pcadapter\n")?;
    sleep(Duration::from_secs(2));
    deny(
        &c,
        &format!("aos-capture --usb {p} PC-LAB"),
        "collector unavailable",
    )?;
    drop(x86);
    drop(first);
    // Do not match a previous boot before QEMU opens the new logfile.
    fs::remove_file(arm_dir.join("uart"))?;
    let mut second = console_arm(&arm_dir, &out.join("second.log"))?;
    let su = wait_uart(
        &arm_dir.join("uart"),
        "AOS node management UART ready",
        &mut second,
    )?;
    sleep(Duration::from_secs(1));
    fs::write(out.join("second.uart"), &su)?;
    let (same, sb) = frame(&c, out, &arm, "a2", Some(&out.join("a1")))?;
    ensure!(same == ai && su == sb && management_boot(&c)? == boot);
    drop(second);
    poweroff(&mut manager, &mut monitor)?;
    check(&image.join("installer.raw"), &pin)?;
    scratch.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"physical":false,"installer":pin,"host":host,"manager":boot,"arm":arm,"pc":pc,"arm_session":ai,"pc_session":pi,"arm_bytes":au.len(),"pc_bytes":pu.len(),"survivor_bytes":su.len()}),
        )?,
    )?;
    Ok(())
}

#[test]
#[ignore = "private UEFI manager, PC99 and Arm virt via separate FTDI adapters"]
fn paired() -> Result<()> {
    report("MGMT_RESULT", exercise)
}

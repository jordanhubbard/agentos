//! Build an offline fixture with Anaconda. Only the subsequent Intel
//! firmware test exercises the guest through agentOS.
use super::*;
use std::io::Read;
pub(super) const BYTES: u64 = 8 << 30;
const ISO: &str = "56772c6c07464ea8e55b64cb5ec2448d16e1b4673b8041678dacfd540131401c";

pub(super) fn root_region(sector: &[u8; 512], capacity: u64) -> Result<(u64, u64)> {
    ensure!(
        sector[510..] == [0x55, 0xaa] && sector[450] == 0x83,
        "expected DOS Linux partition"
    );
    let field = |i| u32::from_le_bytes(sector[i..i + 4].try_into().unwrap()) as u64;
    let (start, count) = (field(454), field(458));
    ensure!(
        start >= 2048
            && count >= 6 * 1024 * 1024 * 2
            && start + count <= capacity / 512
            && [466, 482, 498].iter().all(|&i| sector[i] == 0),
        "unexpected partition layout"
    );
    Ok((start, count))
}
fn inspect(run: &Run, disk: &Path, booted: bool) -> Result<String> {
    let mut sector = [0; 512];
    let mut file = File::open(disk)?;
    file.read_exact(&mut sector)?;
    if booted && run.dir.join("efi.mbr").try_exists()? {
        disk_efi::verify_boot(run, disk, "root")?;
        // Only remove the verified second entry in the local parser copy.
        sector[462..478].fill(0);
    } else {
        ensure!(file.metadata()?.len() == BYTES, "wrong disk size");
    }
    let (start, count) = root_region(&sector, BYTES)?;
    let tmp = private_dir().tempdir()?;
    let part = tmp.path().join("root.ext4");
    run.step(
        if booted { "copy-booted" } else { "copy-root" },
        Command::new("dd")
            .arg(format!("if={}", disk.display()))
            .arg(format!("of={}", part.display()))
            .args([
                "bs=1M",
                "iflag=skip_bytes,count_bytes",
                "conv=sparse,excl",
                &format!("skip={}", start * 512),
                &format!("count={}", count * 512),
            ]),
        120,
    )?;
    let view = |query: &str| output(Command::new("debugfs").args(["-R", query]).arg(&part));
    if booted {
        return installed_session::pin(run, &part);
    }
    if rocky_kernel::enabled() {
        rocky_kernel::stage(run, &part, disk, start * 512, count * 512)?;
    }
    let release = view("cat /etc/rocky-release")?;
    let boot = view("ls -p /boot")?;
    ensure!(
        release.starts_with("Rocky Linux release 9.9")
            && boot.contains("/vmlinuz-5.")
            && boot.contains("/initramfs-5."),
        "unverified root or boot files: {release} {boot}"
    );
    run.event(json!({"release":release,"boot":boot,"start_sector":start,"sectors":count}))?;
    Ok(release)
}

pub(super) fn test(run: &Run, session: bool, disk_efi: bool) -> Result<Value> {
    ensure!(
        !rocky_kernel::enabled()
            || (session && disk_efi && std::env::var_os("AOS_TEST_EFI_MOVE").is_none()),
        "kernel trial needs local EFI session"
    );
    let exe = std::env::current_exe()?;
    run.step(
        "fetch",
        Command::new(&exe).args(["fetch-guest", "--profile", "rocky-amd64-media.toml"]),
        600,
    )?;
    let inputs = run.root.join("_build/guest-images/rocky");
    let iso = inputs.join("medium.iso");
    for (file, digest) in [
        ("medium.iso", ISO),
        (
            "vmlinuz",
            "d527e7002f40dfcf56e5e87481e8bed3439343e74a509aa68e9e78c248665a9a",
        ),
        (
            "initrd",
            "44c0f32206df0b917067c28445c990e9a12a512aa34073503faef04f7cbead9f",
        ),
    ] {
        ensure!(
            output(Command::new("sha256sum").arg(inputs.join(file)))?
                .split_whitespace()
                .next()
                == Some(digest),
            "wrong {file}"
        );
    }
    let disk = run.dir.join("target.raw");
    let ks = run.dir.join("config");
    let oem = run.dir.join("oem.iso");
    for p in [&disk, &iso, &oem] {
        ensure!(
            !p.to_str().context("invalid path")?.contains(','),
            "invalid QEMU path"
        );
    }
    fs::create_dir(&ks)?;
    let tmp = private_dir().tempdir()?;
    let key = tmp.path().join("client");
    let mut config = include_str!("rocky-root.ks").to_owned();
    if session {
        run.step("prior-rpm",Command::new("curl").args(["-fsSL","--proto","=https","--max-time","60","-o"]).arg(tmp.path().join("old.rpm"))
            .arg("https://dl.rockylinux.org/vault/rocky/9.4/BaseOS/x86_64/os/Packages/w/which-2.21-29.el9.x86_64.rpm"),75)?;
        run.step(
            "release-rpm",
            Command::new("xorriso")
                .args(["-osirrox", "on", "-indev"])
                .arg(&iso)
                .args([
                    "-extract",
                    "/Minimal/Packages/w/which-2.21-30.el9_6.x86_64.rpm",
                ])
                .arg(tmp.path().join("new.rpm")),
            30,
        )?;
        let public = installed_session::generate(run, &key, "client-key")?;
        config = config
            .replace(
                "rootpw --lock",
                &format!(
                    "rootpw --lock\nsshkey --username=root \"{}\"",
                    public.trim()
                ),
            )
            .replace("openssh-server\n", "openssh-server\ntree\n");
    }
    fs::write(ks.join("ks.cfg"), config)?;
    run.step(
        "oem",
        Command::new("xorriso")
            .args(["-as", "mkisofs", "-quiet", "-V", "OEMDRV", "-J", "-R", "-o"])
            .arg(&oem)
            .arg(&ks),
        30,
    )?;
    File::create_new(&disk)?.set_len(BYTES)?;
    let serial = run.dir.join("installer.serial");
    run.step("installer",Command::new("qemu-system-x86_64")
        .args(["-machine","q35,accel=kvm","-cpu","host","-smp","2","-m","4096","-display","none","-monitor","none","-serial",&format!("file:{}",serial.display()),"-no-reboot","-nic","none",
        "-drive",&format!("if=virtio,format=raw,file={}",disk.display()),
        "-drive",&format!("if=ide,index=0,media=cdrom,readonly=on,file={}",iso.display()),
        "-drive",&format!("if=ide,index=1,media=cdrom,readonly=on,file={}",oem.display())])
        .arg("-kernel").arg(inputs.join("vmlinuz")).arg("-initrd").arg(inputs.join("initrd"))
        .args(["-append","console=ttyS0,115200 inst.ks=hd:LABEL=OEMDRV:/ks.cfg inst.stage2=hd:LABEL=Rocky-9-9-x86_64-dvd inst.cmdline inst.notmux rd.neednet=0"]),1200)?;
    let log = fs::read(&serial)?;
    let text = String::from_utf8_lossy(&log);
    ensure!(
        text.contains("Starting automated install") && text.contains("Installation complete"),
        "missing installer success"
    );
    let release = inspect(run, &disk, false)?;
    if disk_efi {
        let digest = disk_efi::rocky(run, &disk)?;
        let pid = installed_session::boot(run, &disk, "rocky-amd64-efi.toml")?;
        let console = fs::read_to_string(run.dir.join("root.console"))?;
        ensure!(
            console.contains("aos_disk_boot=1")
                && console.contains("vda: vda1 vda2")
                && console.contains("login:"),
            "missing EFI boot proof"
        );
        if session {
            let public = inspect(run, &disk, true)?;
            installed_session::prove(
                run,
                pid,
                &disk,
                &key,
                &public,
                "rocky-amd64-efi-session.toml",
            )?;
        }
        return Ok(
            json!({"release":release,"installer":"offline QEMU KVM","root":"agentOS Intel VMX","authenticated":session,"disk_efi":digest,"pid":pid,"login_prompt":true,"console":sha256_file(&run.dir.join("root.console"))?}),
        );
    }
    let first = installed_session::boot(run, &disk, "rocky-amd64-root.toml")?;
    if session {
        let public = inspect(run, &disk, true)?;
        installed_session::prove(run, first, &disk, &key, &public, "rocky-amd64-session.toml")?;
    }
    Ok(
        json!({"release":release,"installer":"offline QEMU KVM","root":"agentOS Intel VMX","login_prompt":true,"authenticated":session,"console":sha256_file(&run.dir.join("root.console"))?}),
    )
}

#[test]
fn fixture_requires_one_in_bounds_linux_partition() {
    let mut mbr = [0; 512];
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    mbr[450] = 0x83;
    mbr[454..458].copy_from_slice(&2048u32.to_le_bytes());
    let count = BYTES / 512 - 2048;
    mbr[458..462].copy_from_slice(&(count as u32).to_le_bytes());
    assert_eq!(root_region(&mbr, BYTES).unwrap(), (2048, count));
    for (i, bad) in [(511, 0), (450, 0xee), (466, 0x83), (455, 0), (461, 0xff)] {
        let mut corrupt = mbr;
        corrupt[i] = bad;
        assert!(root_region(&corrupt, BYTES).is_err());
    }
}

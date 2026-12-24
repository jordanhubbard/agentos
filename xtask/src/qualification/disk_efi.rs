//! Append a private EFI system partition without changing the installed root.
use super::rocky_root::{root_region, BYTES};
use super::*;
use std::io::{Read, Seek, SeekFrom, Write};

const ESP_BYTES: u64 = 128 << 20;
pub(super) const VERSION: &str = "5.14.0-741.22.1.el9_9.x86_64";
const CMDLINE: &str = "earlycon=uart8250,io,0x3f8 keep_bootcon console=hvc0 root=/dev/vda1 rootfstype=ext4 rw rd.driver.pre=virtio_pci,virtio_console,virtio_blk,virtio_net panic=0 aos_disk_boot=1";

fn entry(mbr: &[u8; 512], capacity: u64) -> Result<[u8; 16]> {
    root_region(mbr, capacity)?;
    ensure!(
        mbr[462..510].iter().all(|&b| b == 0),
        "occupied MBR entries"
    );
    let mut part = [0; 16];
    part[4] = 0xef;
    part[8..12].copy_from_slice(&u32::try_from(capacity / 512)?.to_le_bytes());
    part[12..].copy_from_slice(&u32::try_from(ESP_BYTES / 512)?.to_le_bytes());
    Ok(part)
}

pub(super) fn rocky(run: &Run, disk: &Path) -> Result<String> {
    prepare(
        run,
        disk,
        BYTES,
        &format!("vmlinuz-{VERSION}"),
        &format!("initramfs-{VERSION}.img"),
        CMDLINE,
    )
}

fn prepare(
    run: &Run,
    disk: &Path,
    capacity: u64,
    kernel: &str,
    initrd: &str,
    params: &str,
) -> Result<String> {
    let mut raw = fs::OpenOptions::new().read(true).write(true).open(disk)?;
    let meta = raw.metadata()?;
    ensure!(
        meta.is_file() && meta.len() == capacity,
        "wrong EFI fixture"
    );
    let mut mbr = [0; 512];
    raw.read_exact(&mut mbr)?;
    let partition = entry(&mbr, capacity)?;
    let config = run.dir.join("grub.cfg");
    let loader = run.dir.join("BOOTX64.EFI");
    let selection = if nix_kernel::enabled() {
        ensure!(params.contains(nix_kernel::BASE), "wrong NixOS parameters");
        let next = params.replace(nix_kernel::BASE, nix_kernel::NEXT);
        format!("set root=(hd0,msdos1)\nif [ -s /boot/aos-new ]; then\nlinux /boot/kernel-next {next}\ninitrd /boot/initrd-next\nelse\nlinux /boot/kernel {params}\ninitrd /boot/initrd\nfi\nboot\n")
    } else if capacity == BYTES && rocky_kernel::enabled() {
        ensure!(
            kernel == format!("vmlinuz-{VERSION}"),
            "invalid kernel trial profile"
        );
        format!("set root=(hd0,msdos1)\nset ver={VERSION}\nif [ -s /boot/aos-new ]; then set ver={}; fi\nlinux /boot/vmlinuz-$ver {params}\ninitrd /boot/initramfs-$ver.img\nboot\n", rocky_kernel::NEXT)
    } else {
        format!(
            "set root=(hd0,msdos1)\nlinux /boot/{kernel} {params}\ninitrd /boot/{initrd}\nboot\n"
        )
    };
    if grub::enabled() {
        grub::build(run, &selection, &loader)?;
    } else {
        fs::write(&config, selection)?;
        run.step(
            "loader",
            Command::new("grub-mkstandalone")
                .args([
                    "-O",
                    "x86_64-efi",
                    "--modules=part_msdos ext2 linux",
                    "--locales=",
                    "--fonts=",
                    "-o",
                ])
                .arg(&loader)
                .arg(format!("boot/grub/grub.cfg={}", config.display())),
            60,
        )?;
    }
    let esp = run.dir.join("esp.fat");
    File::create_new(&esp)?.set_len(ESP_BYTES)?;
    run.step(
        "format-esp",
        Command::new("mkfs.fat")
            .args(["-F", "32", "-s", "1"])
            .arg(&esp),
        30,
    )?;
    run.step(
        "directories",
        Command::new("mmd")
            .arg("-i")
            .arg(&esp)
            .args(["::/EFI", "::/EFI/BOOT"]),
        30,
    )?;
    run.step(
        "copy-loader",
        Command::new("mcopy")
            .arg("-i")
            .arg(&esp)
            .arg(&loader)
            .arg("::/EFI/BOOT/"),
        30,
    )?;
    raw.seek(SeekFrom::Start(capacity))?;
    ensure!(
        std::io::copy(&mut File::open(&esp)?, &mut raw)? == ESP_BYTES,
        "short ESP"
    );
    raw.seek(SeekFrom::Start(462))?;
    raw.write_all(&partition)?;
    raw.sync_all()?;
    mbr[462..478].copy_from_slice(&partition);
    fs::write(run.dir.join("efi.mbr"), mbr)?;
    let digest = sha256_file(&loader)?;
    run.event(json!({"esp_start":capacity/512,"esp_bytes":ESP_BYTES,"efi_sha256":digest,"grub_config":sha256_file(&config)?,"kernel_file":kernel,"initrd_file":initrd}))?;
    Ok(digest)
}

#[test]
fn only_append_to_empty_partition_table_slot() {
    let mut mbr = [0; 512];
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    mbr[450] = 0x83;
    mbr[454..458].copy_from_slice(&2048u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&((BYTES / 512 - 2048) as u32).to_le_bytes());
    assert_eq!(
        entry(&mbr, BYTES).unwrap(),
        [0, 0, 0, 0, 0xef, 0, 0, 0, 0, 0, 0, 1, 0, 0, 4, 0]
    );
    for i in 462..510 {
        mbr[i] = 1;
        assert!(entry(&mbr, BYTES).is_err());
        mbr[i] = 0;
    }
}

#[cfg(target_os = "linux")]
pub(super) fn nixos(run: &Run, root: &Path, system: &str) -> Result<(PathBuf, String)> {
    let disk = run.dir.join("installed.raw");
    ensure!(
        root.is_file() && root.metadata()?.len() == BYTES,
        "wrong NixOS filesystem"
    );
    run.step(
        "partition",
        Command::new("dd")
            .arg(format!("if={}", root.display()))
            .arg(format!("of={}", disk.display()))
            .args(["bs=1M", "seek=1", "conv=excl,sparse"]),
        120,
    )?;
    let mut mbr = [0; 512];
    mbr[450] = 0x83;
    mbr[454..458].copy_from_slice(&2048u32.to_le_bytes());
    mbr[458..462].copy_from_slice(&u32::try_from(BYTES / 512)?.to_le_bytes());
    mbr[510..].copy_from_slice(&[0x55, 0xaa]);
    fs::OpenOptions::new()
        .write(true)
        .open(&disk)?
        .write_all(&mbr)?;
    let digest=prepare(run,&disk,BYTES+(1<<20),"kernel","initrd",
        &format!("earlycon=uart8250,io,0x3f8 keep_bootcon console=hvc0 init={system}/init nohibernate root=fstab loglevel=7 lsm=landlock,yama,bpf panic=0 aos_disk_boot=1"))?;
    Ok((disk, digest))
}

// Compare the offline builder's records only after QEMU has exited.
pub(super) fn verify_boot(run: &Run, disk: &Path, stage: &str) -> Result<()> {
    use sha2::{Digest, Sha256};
    let mut raw = File::open(disk)?;
    let mut mbr = [0; 512];
    raw.read_exact(&mut mbr)?;
    ensure!(
        fs::read(run.dir.join("efi.mbr"))? == mbr,
        "partition table changed at {stage}"
    );
    let offset = u64::from(u32::from_le_bytes(mbr[470..474].try_into().unwrap())) * 512;
    ensure!(
        raw.metadata()?.len() == offset + ESP_BYTES,
        "wrong EFI disk length"
    );
    raw.seek(SeekFrom::Start(offset))?;
    let mut esp = Vec::new();
    raw.take(ESP_BYTES).read_to_end(&mut esp)?;
    let mut baseline = fs::read(run.dir.join("esp.fat"))?;
    if grub::enabled() {
        grub::expect_slot(run, &mut baseline, stage)?;
    }
    ensure!(
        expected_vars(&baseline, &esp, stage),
        "EFI partition changed at {stage}"
    );
    let hash = format!("{:x}", Sha256::digest(&esp));
    let console = fs::read_to_string(run.dir.join(format!("{stage}.console")))?;
    if grub::enabled() {
        let marker = if stage == "restart" {
            "aos_loader=2.14"
        } else {
            "aos_loader=2.12"
        };
        ensure!(
            console.split_whitespace().any(|s| s == marker),
            "missing EFI selector {marker}"
        );
    }
    ensure!(
        console.contains("aos_disk_boot=1")
            && console.contains("vda: vda1 vda2")
            && console.contains("EXT4-fs (vda1): mounted filesystem"),
        "missing disk boot at {stage}"
    );
    run.event(json!({"efi_checked":stage,"esp_sha256":hash,"mbr_sha256":format!("{:x}",Sha256::digest(mbr))}))
}

#[test]
fn reject_altered_boot_records_before_accepting_console() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let run = Run {
        root: tmp.path().into(),
        dir: tmp.path().into(),
        start: Instant::now(),
    };
    let image = run.dir.join("disk");
    let mut raw = File::create_new(&image)?;
    let mut mbr = [0; 512];
    mbr[470..474].copy_from_slice(&2048u32.to_le_bytes());
    raw.write_all(&mbr)?;
    raw.set_len((1 << 20) + ESP_BYTES)?;
    fs::write(run.dir.join("efi.mbr"), mbr)?;
    File::create_new(run.dir.join("esp.fat"))?.set_len(ESP_BYTES)?;
    raw.seek(SeekFrom::Start(446))?;
    raw.write_all(&[1])?;
    assert!(verify_boot(&run, &image, "root")
        .unwrap_err()
        .to_string()
        .contains("partition table changed"));
    raw.seek(SeekFrom::Start(0))?;
    raw.write_all(&mbr)?;
    raw.seek(SeekFrom::End(-1))?;
    raw.write_all(&[1])?;
    assert!(verify_boot(&run, &image, "root")
        .unwrap_err()
        .to_string()
        .contains("EFI partition changed"));
    assert!(!run.dir.join("events.jsonl").exists());
    Ok(())
}

// Pinned dosfstools 4.2 layout and OVMF NvVars allocation only. Compare
// every untouched byte with the original ESP, including the EFI program.
// The digest covers FSInfo, both 20-cluster FAT chains, the long and
// short directory entries except FAT write time, and the entire variable
// file. Fail closed on a different layout or firmware variable store.
fn expected_vars(before: &[u8], after: &[u8], stage: &str) -> bool {
    use sha2::{Digest, Sha256};
    if before.len() != ESP_BYTES as usize || before.len() != after.len() {
        return false;
    }
    let mut pinned = Sha256::new();
    let mut last = 0;
    for (offset, count) in [
        (1000, 8),
        (46580, 80),
        (1079284, 80),
        (2081824, 64),
        (5945856, 10240),
    ] {
        if before[last..offset] != after[last..offset] {
            return false;
        }
        last = offset + count;
        let bytes = &after[offset..last];
        if offset == 2081824 {
            let time = u16::from_le_bytes([bytes[54], bytes[55]]);
            if time >> 11 >= 24 || (time >> 5) & 63 >= 60 || time & 31 >= 30 {
                return false;
            }
            pinned.update(&bytes[..54]);
            pinned.update(&bytes[56..]);
        } else {
            pinned.update(bytes);
        }
    }
    // The first reboot changes OVMF variable ordering and leaves data
    // past logical EOF. Pin the entire allocated chain, including slack.
    let expected = match stage {
        "root" => "08946cdaea7a351da0532cfabb5fe756219064d703591b1cd30d0c4a68427eb3",
        "session" | "restart" | "rollback" => {
            "0fd78b7c399c6dd5cf39770504bb025408891eeaeb56e67b729e56e246617347"
        }
        _ => return false,
    };
    before[last..] == after[last..] && format!("{:x}", pinned.finalize()) == expected
}

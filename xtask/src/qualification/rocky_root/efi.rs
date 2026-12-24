//! Append a private EFI system partition without changing the installed root.
use super::*;
use std::io::{Seek, SeekFrom, Write};

const ESP_BYTES: u64 = 128 << 20;
const VERSION: &str = "5.14.0-741.22.1.el9_9.x86_64";
const CMDLINE: &str = "earlycon=uart8250,io,0x3f8 keep_bootcon console=hvc0 root=/dev/vda1 rootfstype=ext4 rw rd.driver.pre=virtio_pci,virtio_console,virtio_blk,virtio_net panic=0 aos_disk_boot=1";

fn entry(mbr: &[u8; 512]) -> Result<[u8; 16]> {
    root_region(mbr)?;
    ensure!(
        mbr[462..510].iter().all(|&b| b == 0),
        "occupied MBR entries"
    );
    let mut part = [0; 16];
    part[4] = 0xef;
    part[8..12].copy_from_slice(&u32::try_from(BYTES / 512)?.to_le_bytes());
    part[12..].copy_from_slice(&u32::try_from(ESP_BYTES / 512)?.to_le_bytes());
    Ok(part)
}

pub(super) fn prepare(run: &Run, disk: &Path) -> Result<String> {
    let mut raw = fs::OpenOptions::new().read(true).write(true).open(disk)?;
    let meta = raw.metadata()?;
    ensure!(meta.is_file() && meta.len() == BYTES, "wrong EFI fixture");
    let mut mbr = [0; 512];
    raw.read_exact(&mut mbr)?;
    let partition = entry(&mbr)?;
    let config = run.dir.join("grub.cfg");
    let loader = run.dir.join("BOOTX64.EFI");
    fs::write(&config,format!("set root=(hd0,msdos1)\nlinux /boot/vmlinuz-{VERSION} {CMDLINE}\ninitrd /boot/initramfs-{VERSION}.img\nboot\n"))?;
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
    raw.seek(SeekFrom::Start(BYTES))?;
    ensure!(
        std::io::copy(&mut File::open(&esp)?, &mut raw)? == ESP_BYTES,
        "short ESP"
    );
    raw.seek(SeekFrom::Start(462))?;
    raw.write_all(&partition)?;
    raw.sync_all()?;
    let digest = sha256_file(&loader)?;
    run.event(json!({"esp_start":BYTES/512,"esp_bytes":ESP_BYTES,"efi_sha256":digest,"grub_config":sha256_file(&config)?,"kernel_release":VERSION}))?;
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
        entry(&mbr).unwrap(),
        [0, 0, 0, 0, 0xef, 0, 0, 0, 0, 0, 0, 1, 0, 0, 4, 0]
    );
    for i in 462..510 {
        mbr[i] = 1;
        assert!(entry(&mbr).is_err());
        mbr[i] = 0;
    }
}

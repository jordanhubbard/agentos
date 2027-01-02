// SPDX-License-Identifier: BSD-2-Clause
//! Inventory only independently pinned keyboard kits. Never mount
//! a received disk or extract paths supplied by tar or cpio onto the host.
use super::*;
use anyhow::Context;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io::Read};

type Files = BTreeMap<String, Vec<u8>>;
const MANIFEST: &[u8] = include_bytes!("../../../docs/qualification/jan01/usb-transfer/media.json");
const PINS: &str = include_str!("../../../docs/qualification/jan01/usb-transfer/embedded.sha256");

fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn file<'a>(files: &'a Files, name: &str) -> Result<&'a [u8]> {
    Ok(files.get(name).with_context(|| format!("missing {name}"))?)
}

fn output(cmd: &mut Command) -> Result<Vec<u8>> {
    let o = cmd.env("LC_ALL", "C").env_remove("TAR_OPTIONS").output()?;
    ensure!(
        o.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(o.stdout)
}

fn fat(path: &Path) -> Result<Files> {
    let list = String::from_utf8(output(
        Command::new("mdir")
            .arg("-i")
            .arg(path)
            .args(["-/", "-b", "::"]),
    )?)?;
    let mut files = Files::new();
    for entry in list.lines().filter(|s| !s.ends_with('/')) {
        let name = entry.strip_prefix("::/").context("FAT path")?;
        let bytes = output(Command::new("mcopy").arg("-i").arg(path).args([entry, "-"]))?;
        ensure!(files.insert(name.into(), bytes).is_none());
    }
    Ok(files)
}

// The GRUB tar offsets and simple whitespace-free paths are properties
// of these exact EFI binaries. Ask GNU tools for ordered lengths and
// concatenate regular files to stdout, checking the final boundary.
fn members(path: &Path) -> Result<Files> {
    let run = |list: bool| {
        output(
            Command::new("tar")
                .args([if list { "-tvf" } else { "-xOf" }])
                .arg(path),
        )
    };
    let list = String::from_utf8(run(true)?)?;
    let all = run(false)?;
    let mut bytes = &all[..];
    let mut files = Files::new();
    for row in list.lines() {
        ensure!(row.starts_with('-'), "unexpected entry {row}");
        let fields: Vec<_> = row.split_whitespace().collect();
        let (col, n) = (2, 6);
        ensure!(fields.len() == n, "unexpected listing {row}");
        let size = fields[col].parse::<usize>()?;
        let body = bytes.get(..size).context("short archive")?;
        ensure!(files.insert(fields[n - 1].into(), body.to_vec()).is_none());
        bytes = &bytes[size..];
    }
    ensure!(bytes.is_empty(), "extra archive data");
    Ok(files)
}

fn match_board(initrd: &Files, board: &str, packed: &[u8], raw: &str, size: u64) -> Result<()> {
    ensure!(
        file(initrd, &format!("etc/{board}.zst"))? == packed
            && file(initrd, &format!("etc/{board}.info"))? == format!("{raw}\t{size}\n").as_bytes(),
        "embedded {board} transfer mismatch"
    );
    Ok(())
}

fn inventory(out: &Path, manifest: &[u8], components: &str) -> Result<()> {
    inventory_sized(
        out,
        manifest,
        components,
        (8_000_000_000, 16_000_000_000),
        128 << 20,
        None,
    )
}

fn inventory_sized(
    out: &Path,
    manifest: &[u8],
    components: &str,
    sizes: (u64, u64),
    setup_bytes: u64,
    programs: Option<&str>,
) -> Result<()> {
    let pin = env::var("TRANSFER_SHA256")?;
    ensure!(
        pin == digest(manifest),
        "inventory requires the selected keyboard kit"
    );
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let source = PathBuf::from(env::var("TRANSFER_DIR")?);
    if setup_bytes != 128 << 20 {
        // The decoder opens all four required names from this directory.
        // Reject additional members in the fitted input before decoding.
        ensure!(
            fs::read_dir(&source)?.take(5).count() == 4,
            "expected only four fitted transfer files"
        );
    }
    let pins = xtask::media_transfer::transfer_sized(root, &source, &pin, sizes, setup_bytes)?;
    let mut rows = BTreeMap::new();
    let mut record = |stage: &str, files: &Files| {
        for (name, bytes) in files {
            rows.insert(
                format!("{stage}/{name}"),
                json!({"sha256":digest(bytes),"bytes":bytes.len()}),
            );
        }
    };
    let (setup, grub) = setup_grub(root)?;
    record("setup", &setup);
    record("setup/grub", &grub);
    let ram = initrd_files(file(&grub, "initrd")?)?;
    ensure!(ram.len() == 23);
    record("setup/initrd", &ram);
    if let Some(pins) = programs {
        check_programs(&ram, pins)?;
    }
    for line in components.lines() {
        let (sum, name) = line.split_once("  ").context("pin")?;
        let bytes = match name {
            "BOOTX64.EFI" => file(&setup, "EFI/BOOT/BOOTX64.EFI")?,
            "linux" | "initrd" => file(&grub, name)?,
            "installer.raw" => {
                ensure!(sum == pins[0]);
                continue;
            }
            _ => file(&ram, name)?,
        };
        ensure!(digest(bytes) == sum, "component mismatch {name}");
    }
    for (board, size, index, mib) in [("pc99", sizes.0, 1, 64), ("pi5b", sizes.1, 2, 95)] {
        let packed = fs::read(root.join(format!("agentos-{board}.raw.zst")))?;
        match_board(&ram, board, &packed, &pins[index], size)?;
        // Stream only the verified FAT range into private scratch.
        let mut disk = zstd::Decoder::new(&packed[..])?;
        disk.window_log_max(23)?;
        disk.read_exact(&mut vec![0; 1 << 20])?;
        let path = root.join(board);
        ensure!(
            std::io::copy(&mut disk.take(mib << 20), &mut File::create_new(&path)?)? == mib << 20
        );
        let files = fat(&path)?;
        record(board, &files);
        if board == "pc99" {
            ensure!(files.len() == 1);
            let pc = root.join("pc.efi");
            fs::write(&pc, file(&files, "EFI/BOOT/BOOTX64.EFI")?)?;
            check(
                &pc,
                "853d5427f47177df1ee31171c6b3e033a87157703b2da87feb225d3b222c9795",
            )?;
            let boot = tar_members(&pc, 140192)?;
            ensure!(boot.len() == 305);
            let kernel = digest(file(&boot, "boot/sel4_32.elf")?);
            ensure!(include_str!("../../../docs/qualification/sdk.sha256")
                .lines()
                .any(|s| s == format!("{kernel}  board/x86_64_generic/release/elf/sel4_32.elf")));
            let mut shared = 0;
            for (name, data) in &grub {
                if name.starts_with("boot/grub/x86_64-efi/") {
                    ensure!(file(&boot, name)? == data, "GRUB support mismatch {name}");
                    shared += 1;
                }
            }
            ensure!(shared == 302);
            file(&boot, "boot/root_task.elf")?;
            record("pc99/grub", &boot);
        } else {
            ensure!(
                files.len() == 7
                    && file(&files, "config.txt")?
                        == include_bytes!("../../../boards/rpi5/config.txt")
            );
            for line in include_str!("../../../boards/rpi5/inputs.sha256").lines() {
                if let Some((sum, name)) = line.split_once("  fw/") {
                    ensure!(
                        digest(file(&files, name)?) == sum,
                        "firmware mismatch {name}"
                    );
                }
            }
            let payload = file(&files, "agentos.img")?;
            let loader = file(&files, "u-boot.bin")?;
            ensure!(
                digest(loader)
                    == "fc417e0eb513759a7a0b3073adabb05e95dbdce6eb00b7ef27797384401a7e0e"
            );
            let expected = digest(payload);
            ensure!(expected == "1cfe15c839bd0d8676557b88561f7eff410e7e6ad4b99bdf58c8205e07b4f0d5");
            let cmd=format!("if test x$filesize = x{:x}; then if hash -v sha256 0x10000000 $filesize {expected};",payload.len());
            ensure!(loader.windows(cmd.len()).any(|w| w == cmd.as_bytes()));
        }
    }
    if programs.is_some() {
        // Export only the four already-verified files from private staging.
        // Never reopen a caller-controlled transfer path after validation.
        let transfer = out.join("transfer");
        fs::create_dir(&transfer)?;
        for name in [
            "media.json",
            "agentos-setup-x86_64.raw.zst",
            "agentos-pc99.raw.zst",
            "agentos-pi5b.raw.zst",
        ] {
            fs::copy(root.join(name), transfer.join(name))?;
        }
    }
    tmp.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(&json!({
            "passed":true,"physical":false,"embedded_match":true,"manifest":pin,"files":rows
        }))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "requires pinned keyboard transfer and mtools, GNU tar"]
fn standard() -> Result<()> {
    report("MGMT_RESULT", |out| inventory(out, MANIFEST, PINS))
}

#[test]
#[ignore = "requires pinned standalone rebuild transfer and mtools, GNU tar"]
fn rebuilt() -> Result<()> {
    const MEDIA: &[u8] =
        include_bytes!("../../../docs/qualification/jan01/rebuilt-menu/media.json");
    const COMPONENTS: &str =
        include_str!("../../../docs/qualification/jan01/rebuilt-menu/embedded.sha256");
    report("MGMT_RESULT", |out| inventory(out, MEDIA, COMPONENTS))
}

#[test]
#[ignore = "requires pinned same-terminal transfer and mtools, GNU tar"]
fn terminal() -> Result<()> {
    const MEDIA: &[u8] =
        include_bytes!("../../../docs/qualification/jan01/writer-display/media.json");
    const COMPONENTS: &str =
        include_str!("../../../docs/qualification/jan01/writer-display/embedded.sha256");
    report("MGMT_RESULT", |out| inventory(out, MEDIA, COMPONENTS))
}

// Use the same pins as the independent source rebuild. The operator
// readback binary must stay off the keyboard installer.
fn check_programs(ram: &Files, pins: &str) -> Result<()> {
    let mut lines = pins.lines();
    for name in [
        "bin/agentos-install",
        "bin/agentos-write",
        "bin/agentos-readback",
    ] {
        let (hash, label) = lines
            .next()
            .context("missing program")?
            .split_once("  ")
            .context("program pin")?;
        ensure!(label == name && hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()));
        if name == "bin/agentos-readback" {
            ensure!(!ram.contains_key(name), "unexpected readback on setup");
        } else {
            ensure!(digest(file(ram, name)?) == hash, "rebuild mismatch {name}");
        }
    }
    ensure!(lines.next().is_none());
    Ok(())
}

#[test]
fn source_rebuild_requires_both_embedded_programs() -> Result<()> {
    let mut ram = Files::from([
        ("bin/agentos-install".into(), vec![1]),
        ("bin/agentos-write".into(), vec![2]),
    ]);
    let pins = format!(
        "{}  bin/agentos-install\n{}  bin/agentos-write\n{}  bin/agentos-readback\n",
        digest(&[1]),
        digest(&[2]),
        digest(&[3])
    );
    check_programs(&ram, &pins)?;
    ensure!(check_programs(&ram, &pins.replacen(&digest(&[2]), &digest(&[1]), 1)).is_err());
    ensure!(check_programs(&ram, &format!("{pins}{pins}")).is_err());
    ram.insert("bin/agentos-readback".into(), vec![3]);
    ensure!(check_programs(&ram, &pins).is_err());
    ram.remove("bin/agentos-readback");
    ram.remove("bin/agentos-install");
    ensure!(check_programs(&ram, &pins).is_err());
    Ok(())
}

#[test]
#[ignore = "requires pinned compact writer transfer and mtools, GNU tar"]
fn writer() -> Result<()> {
    report("MGMT_RESULT", |out| {
        inventory_sized(
            out,
            WRITER,
            include_str!("../../../docs/qualification/jan01/writer-rebuild/embedded.sha256"),
            WRITER_TARGETS,
            128 << 20,
            Some(include_str!(
                "../../../boards/installer/local-rebuild.sha256"
            )),
        )
    })
}

const WRITER: &[u8] = include_bytes!("../../../docs/qualification/jan01/writer-source/media.json");
const WRITER_TARGETS: (u64, u64) = (136_315_392, 251_659_776);
const FITTED: &[u8] =
    include_bytes!("../../../docs/qualification/jan01/fitted-inventory/media.json");
const TESTED: &[u8] =
    include_bytes!("../../../docs/qualification/jan01/fitted-inventory/tested.json");
const DISKS: &str = include_str!("../../../docs/qualification/jan01/fitted-inventory/disks.sha256");
const SETUP: u64 = 8_000_000_000;
const TARGETS: (u64, u64) = (8_000_000_000, 16_000_000_000);

// Bind the independent keyboard run and operator checksums to the three
// decoded roles. In particular, setup and PC have identical capacities.
fn fitted_evidence(manifest: &Value, tested: &Value, disks: &str) -> Result<()> {
    ensure!(
        manifest["ssh_enrollment"] == false
            && manifest["physical"] == false
            && tested["passed"] == true
            && tested["physical"] == false
            && tested["targets"].as_array().is_some_and(|t| t.len() == 2)
    );
    let mut lines = disks.lines();
    for (i, (role, size)) in [("setup", SETUP), ("pc99", TARGETS.0), ("pi5b", TARGETS.1)]
        .into_iter()
        .enumerate()
    {
        let media = &manifest["media"][i];
        let hash = media["sha256"].as_str().context("disk hash")?;
        let expected = format!("{hash}  raw/{role}.raw");
        ensure!(media["bytes"] == size && lines.next() == Some(expected.as_str()));
        if i == 0 {
            ensure!(tested["installer"] == hash);
        } else {
            let t = &tested["targets"][i - 1];
            ensure!(
                t["board"] == role
                    && t["bytes"] == size
                    && t["sha256"] == hash
                    && t["cancel_wr_bytes"] == 0
                    && t["written"].as_u64().is_some_and(|n| n > 0)
                    && t["read"].as_u64().is_some_and(|n| n >= size)
            );
        }
    }
    ensure!(lines.next().is_none());
    Ok(())
}

#[test]
fn fitted_roles() -> Result<()> {
    let m: Value = serde_json::from_slice(FITTED)?;
    let t: Value = serde_json::from_slice(TESTED)?;
    fitted_evidence(&m, &t, DISKS)?;
    for key in ["installer", "passed", "physical", "targets"] {
        let mut bad = t.clone();
        bad[key] = Value::Null;
        ensure!(fitted_evidence(&m, &bad, DISKS).is_err());
    }
    let mut bad = t.clone();
    bad["targets"][0]["sha256"] = t["installer"].clone();
    ensure!(fitted_evidence(&m, &bad, DISKS).is_err());
    let mut bad = m.clone();
    bad["ssh_enrollment"] = json!(true);
    ensure!(fitted_evidence(&bad, &t, DISKS).is_err());
    ensure!(fitted_evidence(&m, &t, &DISKS.replace("setup.raw", "pc99.raw")).is_err());
    Ok(())
}

#[test]
#[ignore = "requires the reviewed fitted keyboard transfer and mtools, GNU tar"]
fn fitted() -> Result<()> {
    report("MGMT_RESULT", |out| {
        fitted_evidence(
            &serde_json::from_slice(FITTED)?,
            &serde_json::from_slice(TESTED)?,
            DISKS,
        )?;
        inventory_sized(
            out,
            FITTED,
            include_str!("../../../docs/qualification/jan01/fitted-inventory/embedded.sha256"),
            TARGETS,
            SETUP,
            Some(include_str!(
                "../../../boards/installer/local-rebuild.sha256"
            )),
        )?;
        fs::write(out.join("tested.json"), TESTED)?;
        fs::write(out.join("disks.sha256"), DISKS)?;
        Ok(())
    })
}

fn tar_members(efi: &Path, start: usize) -> Result<Files> {
    // Give tar a zero-based stream so its record seeks stay aligned.
    let path = efi.with_extension("tar");
    fs::write(&path, fs::read(efi)?.get(start..).context("short EFI")?)?;
    members(&path)
}

#[test]
fn embedded_metadata_and_content_must_agree() -> Result<()> {
    let files = Files::from([
        ("etc/pc99.info".into(), b"hash\t512\n".to_vec()),
        ("etc/pc99.zst".into(), vec![1]),
    ]);
    match_board(&files, "pc99", &[1], "hash", 512)?;
    ensure!(match_board(&files, "pc99", &[2], "hash", 512).is_err());
    ensure!(match_board(&files, "pc99", &[1], "hash", 513).is_err());
    ensure!(match_board(&files, "pc99", &[1], "other", 512).is_err());
    ensure!(match_board(&files, "pi5b", &[1], "hash", 512).is_err());
    Ok(())
}

// The pinned newc archive stores the install command as a zero-size
// hardlink followed by its data in init. Confirm device and inode before
// counting the installed content under both names.
fn initrd_files(data: &[u8]) -> Result<Files> {
    parse_newc(data, InitLayout::Hardlink)
}

#[derive(PartialEq)]
enum InitLayout {
    Hardlink,
    Separate,
}

fn parse_newc(mut data: &[u8], layout: InitLayout) -> Result<Files> {
    let mut files = Files::new();
    let mut link = None;
    let mut resolved = false;
    let mut run = false;
    loop {
        let header = data.get(..110).context("short newc header")?;
        ensure!(&header[..6] == b"070701");
        let field = |index: usize| -> Result<usize> {
            let off = 6 + 8 * index;
            Ok(u32::from_str_radix(std::str::from_utf8(&header[off..off + 8])?, 16)? as usize)
        };
        let end = 110usize.checked_add(field(11)?).context("name overflow")?;
        let name = std::ffi::CStr::from_bytes_with_nul(data.get(110..end).context("short name")?)?
            .to_str()?;
        let start = end.next_multiple_of(4);
        let limit = start.checked_add(field(6)?).context("size overflow")?;
        let body = data.get(start..limit).context("truncated newc data")?;
        data = data
            .get(limit.next_multiple_of(4)..)
            .context("short padding")?;
        if name == "TRAILER!!!" {
            ensure!(data.iter().all(|b| *b == 0) && run);
            match layout {
                InitLayout::Hardlink => ensure!(resolved),
                InitLayout::Separate => {
                    ensure!(link.is_none());
                    let init = file(&files, "init")?;
                    let installer = file(&files, "bin/agentos-install")?;
                    ensure!(!init.is_empty() && !installer.is_empty() && init != installer);
                }
            }
            return Ok(files);
        }
        match field(1)? & 0o170000 {
            0o040000 => continue,
            0o120000 => {
                ensure!(!run && name == "var/run" && body == b"/run");
                run = true;
                continue;
            }
            0o100000 => (),
            _ => anyhow::bail!("unexpected newc type"),
        }
        let key = (field(7)?, field(8)?, field(0)?);
        match (name, field(4)?) {
            ("bin/agentos-install", 2) if body.is_empty() && link.is_none() => {
                link = Some(key);
                continue;
            }
            ("init", 2) if link == Some(key) && !body.is_empty() => {
                ensure!(files
                    .insert("bin/agentos-install".into(), body.to_vec())
                    .is_none());
                resolved = true;
            }
            (_, 1) => (),
            _ => anyhow::bail!("unexpected newc link {name}"),
        }
        ensure!(files.insert(name.into(), body.to_vec()).is_none());
    }
}

#[test]
fn newc_links_bind_device_inode_and_payload() -> Result<()> {
    fn fixture(dev: u32, ino: u32, separate: Option<&[u8]>) -> Vec<u8> {
        let mut buf = Vec::new();
        let mut add = |name: &str, mode: u32, links: u32, device: u32, inode: u32, data: &[u8]| {
            buf.extend_from_slice(b"070701");
            for n in [
                inode,
                mode,
                0,
                0,
                links,
                0,
                data.len() as u32,
                1,
                device,
                0,
                0,
                name.len() as u32 + 1,
                0,
            ] {
                buf.extend_from_slice(format!("{n:08x}").as_bytes());
            }
            buf.extend_from_slice(name.as_bytes());
            buf.push(0);
            buf.resize(buf.len().next_multiple_of(4), 0);
            buf.extend_from_slice(data);
            buf.resize(buf.len().next_multiple_of(4), 0);
        };
        add("var/run", 0o120777, 1, 1, 1, b"/run");
        let links = if separate.is_some() { 1 } else { 2 };
        add(
            "bin/agentos-install",
            0o100700,
            links,
            1,
            2,
            separate.unwrap_or_default(),
        );
        add("init", 0o100700, links, dev, ino, b"test");
        add("TRAILER!!!", 0, 1, 0, 0, b"");
        buf
    }
    let split = fixture(1, 3, Some(b"installer"));
    let separate = parse_newc(&split, InitLayout::Separate)?;
    ensure!(
        file(&separate, "bin/agentos-install")? == b"installer"
            && file(&separate, "init")? == b"test"
    );
    ensure!(initrd_files(&split).is_err());
    for invalid in [b"".as_slice(), b"test"] {
        ensure!(parse_newc(&fixture(1, 3, Some(invalid)), InitLayout::Separate).is_err());
    }
    let good = fixture(1, 2, None);
    let files = initrd_files(&good)?;
    ensure!(parse_newc(&good, InitLayout::Separate).is_err());
    ensure!(file(&files, "bin/agentos-install")? == b"test" && file(&files, "init")? == b"test");
    for n in 0..good.len() {
        ensure!(initrd_files(&good[..n]).is_err());
    }
    ensure!(
        initrd_files(&fixture(1, 3, None)).is_err() && initrd_files(&fixture(2, 2, None)).is_err()
    );
    Ok(())
}

// Stage only the four fixed transfer members, never the kit executable.
// Select sizes from the reviewed profile, independently of the input.
pub(super) fn archive_transfer(source: &Path, scratch: &Path) -> Result<([String; 3], (u64, u64))> {
    let archive = scratch.join("private.tar");
    copy_input(source, &archive, 34 << 20)?;
    let hash = digest(&fs::read(&archive)?);
    let pins = include_str!("../../../docs/qualification/jan01/verified-media/archives.sha256");
    let (manifest, sizes, setup) = match pins
        .lines()
        .filter_map(|line| line.split_once("  "))
        .find(|(pin, _)| *pin == hash)
        .map(|(_, name)| name)
    {
        Some("one-writer/private.tar" | "two-writer/private.tar") => {
            (WRITER, WRITER_TARGETS, 128 << 20)
        }
        Some("one-fitted/private.tar" | "two-fitted/private.tar") => (FITTED, TARGETS, SETUP),
        _ => anyhow::bail!("unreviewed keyboard archive"),
    };
    let root = scratch.join("transfer");
    fs::create_dir(&root)?;
    for name in [
        "media.json",
        "agentos-setup-x86_64.raw.zst",
        "agentos-pc99.raw.zst",
        "agentos-pi5b.raw.zst",
    ] {
        let data = output(
            Command::new("tar")
                .arg("-xOf")
                .arg(&archive)
                .arg(format!("./transfer/{name}")),
        )?;
        fs::write(root.join(name), data)?;
    }
    let pins =
        xtask::media_transfer::transfer_sized(scratch, &root, &digest(manifest), sizes, setup)?;
    Ok((pins, sizes))
}

#[test]
fn reject_unknown_keyboard_archive_before_extraction() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("input");
    fs::write(&input, b"not the pinned archive")?;
    let err = archive_transfer(&input, dir.path()).unwrap_err();
    ensure!(err.to_string() == "unreviewed keyboard archive");
    ensure!(!dir.path().join("transfer").try_exists()?);
    Ok(())
}

// This GRUB layout belongs to the reviewed keyboard kits only. Authenticate
// both the transfer and the receiver's actual output before parsing FAT.
#[test]
#[ignore = "boots the extracted offline keyboard installer on disposable USB files"]
fn offline_keyboard() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let (scratch, [pin, pc, pi], sizes) = offline_input()?;
        write_by_keyboard(
            out,
            scratch.path(),
            &pin,
            diagnostic_targets(sizes, &pc, &pi),
        )?;
        Ok(())
    })
}

#[test]
#[ignore = "requires the private offline receiver and Arm reader"]
fn offline_targets() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let (scratch, pins, sizes) = offline_input()?;
        exercise_written(WrittenProfile::Diagnostic.into(), out, scratch, pins, sizes)
    })
}

fn offline_input() -> Result<(tempfile::TempDir, [String; 3], (u64, u64))> {
    const REVIEWED: &[u8] =
        include_bytes!("../../../docs/qualification/jan02/offline-keyboard/source-media.json");
    let received = PathBuf::from(env::var("RECEIVED")?);
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    let sizes = (136315904, 251660288);
    let packed = root.join("transfer");
    fs::create_dir(&packed)?;
    let [pin, pc, pi] = xtask::media_transfer::transfer_sized(
        &packed,
        &received.join("client/transfer"),
        &digest(REVIEWED),
        sizes,
        128 << 20,
    )?;
    for (role, dest, size, expected) in [
        ("setup", "installer.raw", 128 << 20, &pin),
        ("pc99", "pc99.raw", sizes.0, &pc),
        ("pi5b", "pi5b.raw", sizes.1, &pi),
    ] {
        let path = root.join(dest);
        copy_input(&received.join(format!("extracted/{role}.raw")), &path, size)?;
        check(&path, expected).with_context(|| format!("offline {role} digest"))?;
    }
    let ram = setup_ram(root)?;
    for (board, size, raw) in [("pc99", sizes.0, &pc), ("pi5b", sizes.1, &pi)] {
        let payload = fs::read(packed.join(format!("agentos-{board}.raw.zst")))?;
        match_board(&ram, board, &payload, raw, size)?;
    }
    Ok((scratch, [pin, pc, pi], sizes))
}

fn setup_grub(root: &Path) -> Result<(Files, Files)> {
    let setup = fat(&root.join("installer.raw@@1048576"))?;
    ensure!(setup.len() == 1);
    let efi = root.join("setup.efi");
    fs::write(&efi, file(&setup, "EFI/BOOT/BOOTX64.EFI")?)?;
    let grub = tar_members(&efi, 621168)?;
    ensure!(grub.len() == 305);
    Ok((setup, grub))
}

fn setup_ram(root: &Path) -> Result<Files> {
    let (_, grub) = setup_grub(root)?;
    let initrd = file(&grub, "initrd")?;
    let path = root.join("initrd");
    fs::write(&path, initrd)?;
    let listing = String::from_utf8(output(
        Command::new("cpio")
            .args(["-it", "--quiet"])
            .stdin(File::open(path)?),
    )?)?;
    let mut names: Vec<_> = listing.lines().collect();
    names.sort_unstable();
    ensure!(
        names
            .into_iter()
            .eq(include_str!("../../../tools/management/local.files").lines()),
        "offline initrd inventory"
    );
    parse_newc(initrd, InitLayout::Separate)
}

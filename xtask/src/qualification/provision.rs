//! Offline boot disk installation. Source images never become writable targets.
use super::*;
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::OpenOptionsExt;
mod efi;
pub(super) mod installed;
pub(super) mod kit;
mod transfer;

const MIB: u64 = 1 << 20;
const ESP: &str = "C12A7328-F81F-11D2-BA4B-00A0C93EC93B";
pub(super) struct PiPin {
    disk: &'static str,
    fat: &'static str,
    reader: &'static str,
    pub(super) sd_loader: Option<&'static str>,
    pub(super) payload: &'static str,
    pub(super) bytes: u64,
}

pub(super) const PI: PiPin = PiPin {
    disk: "2a5e416d970c4b4194e4caca75618b63d9c3daaa5d8d9bbf016aa4c929e67499",
    fat: "8900bf121ab60e751f27d48485fde8744a3edfc725839fa901d341bfac945f43",
    reader: "c6388652c48ed2303be1f90bd54d5487d5a4b2a4bd9fddea5a5d11bdae484a51",
    sd_loader: Some("6baa3020cf91235cd2f1e9262a623f2d593c4a6a3ddcb9cf832a966d0aeaeab3"),
    payload: "5de76f644a859b9f8b7d5ff9c457b90a0ad6044c08e9e0b8bddfcebd8811b9a9",
    bytes: 2843660,
};
pub(super) const ADMISSION: PiPin = PiPin {
    disk: "e7c5f29e0f5cdb007ba4787d0611a824ba2072563aa3b08b0968811989d0b58f",
    fat: "0e8273fa7220bd9df040dbd71be41eb56601ad424132cbf09d1ce69941e016a9",
    reader: "9bd7009d0aa66278126cf2de4b3656804e7eb4356de0cc97ac1fb6f708168e3e",
    sd_loader: Some("fc417e0eb513759a7a0b3073adabb05e95dbdce6eb00b7ef27797384401a7e0e"),
    payload: "1cfe15c839bd0d8676557b88561f7eff410e7e6ad4b99bdf58c8205e07b4f0d5",
    bytes: 2825196,
};
// Release MCS image with an administrative binary protocol on serial10.
// Never select it implicitly through a diagnostic or virt profile.
const PI_CONTROL: PiPin = PiPin {
    disk: "7fd07cf4b6de33e593473a3c8e9700135f4fe9512bae2d46d7708c1a7b496aef",
    fat: "24cb4d4232d8967d91469caa14d2f975932ff6b6a419f1d167d5f8f53ab6b6e1",
    reader: "1a3084344bdba3c26b0e862ea0baf5b4f5b6042e9321e81665aac480706e6e69",
    sd_loader: Some("e615c1b9a64d1cd72beb338c9731c96c3fc3e6fd6fa9be6f1528c39391613925"),
    payload: "0c201e1dab3322e34754cfec1e405ce9b661f4ffa16cf24dd59ccd8d5c40408e",
    bytes: 2727076,
};

fn check_pi_control(source: &str, mode: Option<&std::ffi::OsStr>) -> Result<()> {
    let control = match mode.and_then(|s| s.to_str()) {
        None if mode.is_none() => false,
        Some("0") => false,
        Some("1") => true,
        _ => bail!("invalid Pi control selection"),
    };
    ensure!(
        control == (source == PI_CONTROL.disk),
        "Pi control profile mismatch"
    );
    Ok(())
}

const TURNOVER: PiPin = PiPin {
    disk: "f35575affcc9f8568a8f7965e1e869328f3c9c11d50fa4062b0682367dc82d82",
    fat: "90a0ce3c7deff206f4b927adbf7bc18043f544efae62efb82116e727604ee5a4",
    reader: "8c96ce7bafbe6876c809ebb6144f227ed292be1f0cc89cdba5cdecf770e39ae9",
    sd_loader: None,
    payload: "444fc97bcc5b6a83a22f6c8a907fe98962c45be4d70dc26d070a083c0019c900",
    bytes: 2828660,
};
const PI_PINS: &[PiPin] = &[
    PI,
    TURNOVER,
    ADMISSION,
    PI_CONTROL,
    PiPin {
        disk: "62abe8532b85806e3981af25ab88fa93e020c1cfefa72d118a6038452d57de87",
        fat: "58654760914f4b1da00aebfe98b4eeec014f6df946d590e7a7bb04b7d67ad9bb",
        reader: "65cbea82b55b22f150cd284e14040efe23ba0ae8f9ce0dbfe7f78070ef46e580",
        sd_loader: None,
        payload: "ed8a291452745afb74b81e8e530f9428e521a5512549925c359dfc97cc234184",
        bytes: 2813332,
    },
];

fn pi_profile(fat: &str, reader: &str) -> Result<&'static PiPin> {
    PI_PINS
        .iter()
        .find(|p| p.fat == fat && p.reader == reader)
        .context("unqualified Pi FAT and reader combination")
}
// Bind disk and ESP as a pair. Previously shipped diagnostics remain readable.
struct PcPin {
    profile: PcMedia,
    disk: &'static str,
    fat: &'static str,
}

const DESKTOP_FAT: &str = "4f846ff9caa413b0b295495409f84dd2a9dd00d538043c925b0696a819ebd16b";
const REFRESHED_DESKTOP: &str = "69927172cb5c4b40f976e51276b713c3f0ff33bc8a5dfd45458f12454b3cb90b";
// v0.9.0 optical, port and USB survivor checks. Keep this pair out of
// cluster_pc's distinct membership inputs until that path is exercised.
const RELEASE_DESKTOP: PcPin = PcPin {
    profile: PcMedia::Survive,
    disk: "705ef26debf01d7b0eca16207e42457124fa29362a5ecd976191a2dd03c39729",
    fat: "67553deef2ff2c8ea1a89fde9fe80f8b4cdb79adb58784156dbad669a23f174f",
};

// Full HD survivor with the debug sections removed from the GRUB
// module only. Like the release profile, this grants no cluster role.
const COMPACT_DESKTOP: PcPin = PcPin {
    profile: PcMedia::Survive,
    disk: "f243496e97fb36e0fbe2f80ceaa6874e8139ecb2cbe7e297a622530789dfb151",
    fat: "f4c25dda445182522d56bb428b625b9ba01d49c35166ec8012bddaed0e20f0f9",
};

const LOCAL_KEYS: PcPin = PcPin {
    profile: PcMedia::Survive,
    disk: "bfc28b5468e6bd1f799b31b42d277ce6b1ea287c689ce2bfb8bcbce11ff7c0dc",
    fat: "fd4ec0f9528c9bce0939736f5974788c8ae390b59ded5e4f2369ae13d7b644be",
};

fn provision_pins() -> impl Iterator<Item = &'static PcPin> {
    PC_PINS
        .iter()
        .chain([&RELEASE_DESKTOP, &COMPACT_DESKTOP, &LOCAL_KEYS])
}

fn desktop_fat(digest: &str) -> bool {
    matches!(digest, DESKTOP_FAT | REFRESHED_DESKTOP)
        || digest == RELEASE_DESKTOP.fat
        || digest == COMPACT_DESKTOP.fat
        || digest == LOCAL_KEYS.fat
}
const PC_PINS: &[PcPin] = &[
    PcPin {
        profile: PcMedia::Survive,
        disk: "cfd1180042b78c330b9d956547d608239f18abe6ac2fd25673816a24be57ba07",
        fat: "8de1c9be15911154df679f387ff5685dbca19278a808a76d05b9a57f18346acc",
    },
    PcPin {
        profile: PcMedia::Survive,
        disk: "6998f28ceb96aa7a5a96f9e951ca5ec5fef9ec9a9f6b8eff13f517e10d17d33c",
        fat: REFRESHED_DESKTOP,
    },
    // Rebuilt alongside the standalone recycling diagnostic. No recycling
    // image is accepted by provisioning, readback or cluster membership.
    PcPin {
        profile: PcMedia::Foundation,
        disk: "9a285fb7f208db6e5b9b3fc1f3244f0fd7f08cfe19188d30e1e8ce94cb5d8c17",
        fat: "3e89b1101faedf3336aa25bde11633bdeb71f5e98ec6f68243a0e393545327d4",
    },
    PcPin {
        profile: PcMedia::Service,
        disk: "858bd9c435089bed3c8df2555851ff51dd733b1db37c0d57e687b4330beb84dd",
        fat: "a21c4c45fdde0562b9919be66c1deafd2575ca2dd5505f1dea5bbfe5687d01a4",
    },
    PcPin {
        profile: PcMedia::Revoke,
        disk: "ec174fd80acde7811bff2ade270785612909efa73747985fc145e4e8d2bbe7f7",
        fat: "20c308ae9ad911bb3d27da1328c3231146a544b6781770b1d650f52dac041650",
    },
    PcPin {
        profile: PcMedia::Survive,
        disk: "f39d4f162bd9b199c321a90235c63bfe4cf6d6bd0ea2d99d30e5389af324f78b",
        fat: "d6f21b7f06f9b0b50bc8bf8060ba2f86a0bf91c1003e9191490a8c55ba405e07",
    },
    PcPin {
        profile: PcMedia::Foundation,
        disk: "dbaf1a4440836beac80036eaff9deb3ca74884770bcfbafab5746c2b2ed7fa11",
        fat: "705a26bc21575efdb93fcb3c454849aebec3b2a4b1d5deaa07d74fe3b93d4cb9",
    },
    PcPin {
        profile: PcMedia::Foundation,
        disk: "c2b8362512f939288a658d67444e2fd3d02cce39641c2fe16f51ebc674d507a9",
        fat: "f3fa41cfe903bcb2f75b1858b7936d585f69565d20157caea659b8647baad466",
    },
    PcPin {
        profile: PcMedia::Foundation,
        disk: "53edd3aff773405c1b4b8ff6d2906e93e8f04a5159b30db187621611b7003dc2",
        fat: "cddf2692b9acf29b91068aa6c23c6da2a5b316f4edde10377d7b468dc98f5a4a",
    },
    PcPin {
        profile: PcMedia::Service,
        disk: "ea17b2d2ec821c1dfaa564be9fcdca2b272fcb10765a4b2cd71fd44aeaf3df39",
        fat: "e1cbc360547b633ef7c43483774146fb70d5d20d515a0e9428af1567e18559f9",
    },
    PcPin {
        profile: PcMedia::Service,
        disk: "186d2a4d459cea6e5b01c3e1fd3ba75f77c9933c3c4a1be63e2eeafb2b3acf53",
        fat: "1ef9ae214dbd6a43d4605e2d5b7a03f44be82a4a2587502a08f41cef849f7716",
    },
    PcPin {
        profile: PcMedia::Revoke,
        disk: "4e816f86231ad54f39fe996819071f95abb277ac7d7d2d4c85cb1f2f9f032571",
        fat: "de13143c1a7287c2cd96ffde5d5067003502993bac07ae148dcd80db61f99af2",
    },
    PcPin {
        profile: PcMedia::Foundation,
        disk: "262418ce2445f91503aea7ea1f15d1c4d7adfc0d1e52ce17bc2ffbd06ef9d006",
        fat: "71b096c425e751262350c2cb53cf8276548b35486df5702ca2cbfe851ebced7b",
    },
    PcPin {
        profile: PcMedia::Service,
        disk: "93d41d7e8cc2ce066c20e358f88b312e0dc22dcfd6414fa3df8603c81c8a3b00",
        fat: "94e2b6d185170d8365db067862462226aa2b92e9e4fcc141719b34dc1ebd4b6e",
    },
    PcPin {
        profile: PcMedia::Revoke,
        disk: "8180e39cc7bf692242d5efcbb3bbb425c7402ee553c192f78a46ab113e8781a5",
        fat: "bffd02ef14676759e6a1461f5a4fb2e071a0dfa32d31b824a25026568e57185e",
    },
    PcPin {
        profile: PcMedia::Survive,
        disk: "945bd2a61b7d4c63d22bf6f27e2a52220ece41a189af4143eb6d9197ee2bc181",
        fat: "338b48cb023cfe4e4e1417aae7a563d54ce0d59b1fae0d6e3ea5a1d09a46d31c",
    },
    PcPin {
        profile: PcMedia::Survive,
        disk: "158d894bc998270b44d9bf6ac636b934b2b7fdacc511fa4ab7ec6800e21737eb",
        fat: DESKTOP_FAT,
    },
];

fn pc_profile(digest: &str) -> Option<PcMedia> {
    provision_pins()
        .find(|p| p.fat == digest)
        .map(|p| p.profile)
}

fn accepted_partition(pc: bool, digest: &str) -> bool {
    if pc {
        pc_profile(digest).is_some()
    } else {
        PI_PINS.iter().any(|p| p.fat == digest)
    }
}

fn check_display(digest: &str) -> Result<()> {
    if let Some(mode) = std::env::var_os("AOS_PC99_DISPLAY") {
        ensure!(
            mode == "1080p" && desktop_fat(digest),
            "wrong PC99 display profile"
        );
    }
    Ok(())
}

pub(super) fn cluster_pc(src: &Path, dest: &Path) -> Result<&'static str> {
    let digest = copy_source(src, dest, 66 * MIB)?;
    let pin = PC_PINS
        .iter()
        .find(|p| p.disk == digest)
        .context("unqualified PC99 disk")?;
    check_display(pin.fat)?;
    match (service_media()?, pin.profile) {
        (PcMedia::Survive, PcMedia::Survive) if desktop_fat(pin.fat) => Ok("desktop-port"),
        (PcMedia::Survive, PcMedia::Survive) => Ok("survive-port"),
        (PcMedia::Revoke, PcMedia::Revoke) => Ok("revoke-port"),
        (PcMedia::Foundation | PcMedia::Service, PcMedia::Service) => Ok("ipc-port"),
        _ => bail!("wrong PC99 cluster profile"),
    }
}

// Authenticate the private copy. Retain each archived profile's restrictions
// independently of the longer ARM build accompanying the new PC99 disks.
pub(super) fn cluster_arm(src: &Path, dest: &Path) -> Result<String> {
    let len = src.symlink_metadata()?.len();
    ensure!(matches!(len, 7281928 | 7281944), "unknown ARM size");
    let digest = copy_source(src, dest, len)?;
    ensure!(
        arm_companion(service_media()?, len, &digest),
        "wrong ARM virt companion"
    );
    Ok(digest)
}

fn arm_companion(profile: PcMedia, len: u64, digest: &str) -> bool {
    if digest == "0ca9e54050190c6075ea4e3eb70eca87149f1324073a1f380383d065d94b69e3" {
        return len == 7281944 && profile == PcMedia::Survive;
    }
    if len == 7281944 {
        return matches!(
            profile,
            PcMedia::Survive | PcMedia::Service | PcMedia::Revoke
        ) && digest == "ed8a3d8631fd0498a2504b4ed7ff1d632e2b6d006ee3d9833183aed2d96f900e";
    }
    if len != 7281928 {
        return false;
    }
    const ORIGINAL: &str = "76436dfc7ed117b1087be93eaa8e780ba15f0d8b1d0c2e23029e843499c0dfce";
    const EARLIER: &str = "5abea993832d3f68ead7cd9431e4323229f6fb8d1f9bd68bc469912e79f92a87";
    const CURRENT: &str = "51cb1569103559299173e91fa0b0bda46d26037ac1ad47896a7c3725bc162d3f";
    match profile {
        PcMedia::Survive => digest == CURRENT,
        PcMedia::Recycle => false,
        PcMedia::Service | PcMedia::Revoke => matches!(digest, EARLIER | CURRENT),
        PcMedia::Foundation => digest == ORIGINAL,
    }
}

fn desktop_boots(digest: &str) -> [&'static str; 2] {
    if digest == LOCAL_KEYS.fat {
        ["desktop-refuse-usb", "desktop-grant-usb"]
    } else {
        ["desktop-port", "desktop-usb"]
    }
}

fn exercise_pc(run: &Run, disk: &Path, digest: &str) -> Result<[&'static str; 2]> {
    let modes = match pc_profile(digest).context("unknown PC99 partition")? {
        PcMedia::Survive if desktop_fat(digest) => desktop_boots(digest),
        PcMedia::Survive => ["survive-port", "survive-usb"],
        PcMedia::Recycle => bail!("recycle is a standalone QEMU lab"),
        PcMedia::Revoke => ["revoke-port", "revoke-usb"],
        PcMedia::Service => ["ipc-port", "ipc-usb"],
        PcMedia::Foundation => ["installed", "amd-usb"],
    };
    for mode in modes {
        media::boot(run, disk, mode, None)?;
    }
    Ok(modes)
}

pub(super) fn capacity(text: &str, minimum: u64) -> Result<u64> {
    let bytes: u64 = text.parse()?;
    ensure!(
        crate::media_capacity::valid_capacity(bytes, minimum),
        "expected 512-byte aligned disk size from {minimum} bytes to 128 GiB"
    );
    Ok(bytes)
}

// Copy once and only consume the authenticated private snapshot. Bound the
// copy even if someone grows the input file during acquisition.
pub(super) fn snapshot(src: &Path, dest: &Path, len: u64, pin: &str) -> Result<()> {
    ensure!(
        copy_source(src, dest, len)? == pin,
        "source digest mismatch"
    );
    Ok(())
}

// Bridge the two standalone builds to the existing provision layout. Pin
// both private copies before starting either potentially large disk build.
pub(super) fn rebuilt_pair(
    pc: &Path,
    pi: &Path,
    selected: WrittenProfile,
) -> Result<tempfile::TempDir> {
    let profile = WrittenPair::from(selected).pi;
    let pair = private_dir().tempdir()?;
    let dir = pair.path().join("diagnostics");
    fs::create_dir(&dir)?;
    for (name, source, mib, expected) in [
        (
            "pc99",
            pc,
            66,
            if selected == WrittenProfile::LocalKeys {
                LOCAL_KEYS.disk
            } else {
                COMPACT_DESKTOP.disk
            },
        ),
        ("pi5b", pi, 96, profile.disk),
    ] {
        let dest = dir.join(format!("agentos-{name}.raw"));
        ensure!(
            copy_source(source, &dest, mib * MIB)? == expected,
            "unexpected {name} rebuild digest"
        );
    }
    // The Pi build also produces the QEMU reader. It validates the
    // installed payload and is never installed on the Pi target.
    let arm = pair.path().join("arm");
    fs::create_dir(&arm)?;
    let reader = pi
        .parent()
        .context("missing Pi build directory")?
        .join("virtboot/u-boot.bin");
    ensure!(
        copy_source(&reader, &arm.join("virtboot.bin"), 1058456)? == profile.reader,
        "unexpected Pi reader digest"
    );
    Ok(pair)
}

fn copy_source(src: &Path, dest: &Path, len: u64) -> Result<String> {
    ensure!(src.symlink_metadata()?.is_file(), "expected regular input");
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(src)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() == len, "wrong source length");
    let mut out = File::create_new(dest)?;
    ensure!(
        std::io::copy(&mut file.take(len + 1), &mut out)? == len,
        "short or growing input"
    );
    sha256_file(dest)
}

fn partition(file: &Path, size: u64, out: &mut File) -> Result<()> {
    let mut input = File::open(file)?;
    input.seek(SeekFrom::Start(MIB))?;
    ensure!(
        std::io::copy(&mut input.take(size), out)? == size,
        "short partition"
    );
    Ok(())
}

fn layout(table: &Value, pc: bool, bytes: u64) -> Result<()> {
    let parts = table["partitions"].as_array().context("no partitions")?;
    ensure!(
        table["unit"] == "sectors" && table["sectorsize"] == 512 && parts.len() == 1,
        "unexpected disk geometry"
    );
    let p = &parts[0];
    ensure!(p["start"] == 2048, "misplaced boot partition");
    if pc {
        ensure!(
            table["label"] == "gpt"
                && table["lastlba"] == bytes / 512 - 34
                && p["type"] == ESP
                && p["size"] == 131072,
            "invalid GPT or ESP"
        );
    } else {
        ensure!(
            table["label"] == "dos"
                && p["type"] == "c"
                && p["size"] == 194560
                && p["bootable"] == true,
            "invalid Pi boot partition"
        );
    }
    Ok(())
}

fn install(
    run: &Run,
    stage: &Path,
    input: &Path,
    pc: bool,
    enrolled: Option<&Value>,
) -> Result<Value> {
    let (name, key, original, fat) = if pc {
        ("pc99", "PC99_BYTES", 66 * MIB, 64 * MIB)
    } else {
        ("pi5b", "PI5B_BYTES", 96 * MIB, 95 * MIB)
    };
    let bytes = capacity(
        &std::env::var(key).with_context(|| format!("set {key}"))?,
        original,
    )?;
    let filename = format!("agentos-{name}.raw");
    let source = run.dir.join(format!("{name}.source"));
    let pin = copy_source(
        &input.join("diagnostics").join(&filename),
        &source,
        original,
    )?;
    if let Some(record) = enrolled {
        ensure!(
            record["bytes"] == bytes && record["source_sha256"] == pin,
            "wrong compact {name} source or capacity"
        );
    }
    if !pc {
        check_pi_control(&pin, std::env::var_os("AOS_PI_CONTROL").as_deref())?;
    }
    let expected_fat = if pc {
        let profile = service_media()?;
        let keys = std::env::var_os("AOS_EFI_PROVISION").is_some_and(|m| m == "local-keys");
        ensure!(
            keys == (pin == LOCAL_KEYS.disk),
            "unexpected PC startup profile"
        );
        provision_pins()
            .find(|p| p.profile == profile && p.disk == pin)
            .context("wrong PC99 diagnostic or disk digest")?
            .fat
    } else {
        PI_PINS
            .iter()
            .find(|p| p.disk == pin)
            .context("source digest mismatch")?
            .fat
    };

    let disk = stage.join(&filename);
    let mut out = File::create_new(&disk)?;
    out.set_len(bytes)?;
    if pc {
        // Build both headers in place. Copying the old GPT and padding
        // would leave a stale backup table at the former end of disk.
        let mut gpt = Command::new("sgdisk");
        gpt.args(["-n", "1:2048:+64M", "-t", "1:ef00"]);
        if let Some(record) = enrolled {
            // Only the private compact replica uses the historical GPT IDs.
            gpt.arg("-U")
                .arg(record["disk_id"].as_str().context("compact GPT")?)
                .args(["-u", "1:68044938-BD2A-4DE1-A5E6-42D52835A383"]);
        }
        run.step("gpt", gpt.arg(&disk), 30)?;
        out.seek(SeekFrom::Start(MIB))?;
        partition(&source, fat, &mut out)?;
    } else {
        // MBR contains no backup header. Retain the firmware layout.
        ensure!(
            std::io::copy(&mut File::open(&source)?, &mut out)? == original,
            "short Pi copy"
        );
    }
    out.sync_all()?;
    ensure!(out.metadata()?.len() == bytes, "capacity changed");
    drop(out);
    let expected = run.dir.join(format!("{name}.expected"));
    partition(&source, fat, &mut File::create_new(&expected)?)?;
    ensure!(
        sha256_file(&expected)? == expected_fat,
        "unqualified source FAT"
    );
    let (id, digest) = inspect_disk(run, &disk, pc, bytes)?;
    if pc {
        exercise_pc(run, &disk, &digest)?;
    } else {
        let bios = reader_firmware(run, input)?;
        pi_readback(run, &bios, &disk, &digest)?;
    }
    let hash = disk_hash(run, &disk, name)?;
    let archive = format!("{filename}.zst");
    let packed = stage.join(&archive);
    run.step(
        &format!("{name}-compress"),
        Command::new("zstd")
            .args(["-q", "-3", "--single-thread", "--check", "-o"])
            .arg(&packed)
            .arg(&disk),
        1200,
    )?;
    File::open(&packed)?.sync_all()?;
    let tmp = private_dir().tempdir()?;
    let decoded = tmp.path().join("decoded.raw");
    capture(&packed, &decoded, bytes, true)?;
    ensure!(
        disk_hash(run, &decoded, &format!("{name}-decoded"))? == hash,
        "archive round trip failed"
    );
    let packed_hash = disk_hash(run, &packed, &format!("{name}-archive"))?;
    Ok(
        json!({"file":filename,"bytes":bytes,"source_sha256":pin,"fat_sha256":digest,
        "archive":archive,"archive_sha256":packed_hash,"archive_bytes":packed.metadata()?.len(),
        "disk_id":id,"sha256":hash}),
    )
}

fn inspect_disk(run: &Run, disk: &Path, pc: bool, bytes: u64) -> Result<(Value, String)> {
    let (name, fat) = if pc {
        ("pc99", 64 * MIB)
    } else {
        ("pi5b", 95 * MIB)
    };
    if pc {
        run.step(
            "check-gpt",
            Command::new("sgdisk")
                .env("LC_ALL", "C")
                .arg("-v")
                .arg(disk),
            30,
        )?;
        // sgdisk can exit zero while reporting a misplaced secondary GPT.
        let log = fs::read_to_string(run.dir.join("check-gpt.log"))?;
        ensure!(
            log.trim_start().starts_with("No problems found."),
            "GPT verification failed"
        );
    }
    let inspect = format!("{name}-layout");
    run.launch_query(
        &mut Command::new("sfdisk").arg("--json").arg(disk),
        &inspect,
    )?
    .finish(30)?;
    let report: Value =
        serde_json::from_reader(File::open(run.dir.join(format!("{inspect}.log")))?)?;
    let table = &report["partitiontable"];
    layout(table, pc, bytes)?;
    let readback = run.dir.join(format!("{name}.fat"));
    partition(disk, fat, &mut File::create_new(&readback)?)?;
    let digest = sha256_file(&readback)?;
    ensure!(accepted_partition(pc, &digest), "boot partition mismatch");
    if pc {
        let expected = service_media()?;
        check_display(&digest)?;
        ensure!(
            expected == PcMedia::Foundation || pc_profile(&digest) == Some(expected),
            "wrong PC99 diagnostic"
        );
    }
    run.step(
        &format!("{name}-fsck"),
        Command::new("fsck.fat").arg("-n").arg(&readback),
        30,
    )?;
    Ok((table["id"].clone(), digest))
}

fn disk_hash(run: &Run, disk: &Path, name: &str) -> Result<String> {
    let check = format!("{name}-sha256");
    run.launch_query(Command::new("sha256sum").arg(disk), &check)?
        .finish(1200)?;
    let text = fs::read_to_string(run.dir.join(format!("{check}.log")))?;
    let hash = text
        .split_whitespace()
        .next()
        .context("missing disk hash")?;
    ensure!(
        hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()),
        "invalid disk digest"
    );
    Ok(hash.to_owned())
}

// Decode at most one disk plus an EOF probe. Sparse holes keep a returned
// capacity-sized image cheap to inspect on the private scratch filesystem.
fn capture(src: &Path, dest: &Path, bytes: u64, compressed: bool) -> Result<()> {
    let format = if compressed {
        Capture::Archive
    } else {
        Capture::Raw
    };
    capture_limited(src, dest, bytes, format)
}

#[derive(PartialEq)]
enum Capture {
    Raw,
    Archive,
    Installer,
}

fn capture_limited(src: &Path, dest: &Path, bytes: u64, format: Capture) -> Result<()> {
    let compressed = format != Capture::Raw;
    let installer = format == Capture::Installer;
    ensure!(
        src.symlink_metadata()?.is_file(),
        "expected regular capture"
    );
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(src)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file()
            && if compressed {
                meta.len() <= bytes + MIB
            } else {
                meta.len() == bytes
            },
        "wrong capture size or type"
    );
    let mut input: Box<dyn Read> = if compressed {
        let mut decoder = zstd::Decoder::new(file.take(meta.len()))?;
        decoder.window_log_max(if installer { 23 } else { 27 })?;
        Box::new(decoder)
    } else {
        Box::new(file)
    };
    let mut out = File::create_new(dest)?;
    let mut buf = vec![0; MIB as usize];
    let zero = vec![0; buf.len()];
    let start = Instant::now();
    let mut pos = 0;
    let mut resident = 0;
    while pos < bytes {
        ensure!(
            start.elapsed() < Duration::from_secs(1200),
            "capture timeout"
        );
        let n = (bytes - pos).min(MIB) as usize;
        input
            .read_exact(&mut buf[..n])
            .context("short disk capture")?;
        if buf[..n] != zero[..n] {
            resident += n as u64;
            ensure!(
                !installer || resident <= 128 * MIB,
                "dense installer archive"
            );
            out.seek(SeekFrom::Start(pos))?;
            out.write_all(&buf[..n])?;
        }
        pos += n as u64;
    }
    ensure!(input.read(&mut buf[..1])? == 0, "excess disk capture");
    out.set_len(bytes)?;
    out.sync_all()?;
    Ok(())
}

#[cfg(test)]
const PI_FAT: &str = PI.fat;

pub(super) fn readback(run: &Run) -> Result<Value> {
    let board = std::env::var("READBACK_BOARD")?;
    let (pc, min) = match board.as_str() {
        "pc99" => (true, 66 * MIB),
        "pi5b" => (false, 96 * MIB),
        _ => bail!("expected pc99 or pi5b"),
    };
    let bytes = capacity(&std::env::var("READBACK_BYTES")?, min)?;
    let expected = std::env::var("READBACK_SHA256")?;
    ensure!(
        expected.len() == 64 && expected.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid trusted disk digest"
    );
    let src = PathBuf::from(std::env::var_os("READBACK_FILE").context("set READBACK_FILE")?);
    let compressed = src.extension().is_some_and(|ext| ext == "zst");
    let tmp = private_dir().tempdir()?;
    let disk = tmp.path().join("capture.raw");
    run.event(json!({"board":board,"bytes":bytes,"expected_sha256":expected,"zstd":compressed}))?;
    capture(&src, &disk, bytes, compressed)?;
    let hash = disk_hash(run, &disk, &board)?;
    ensure!(expected.eq_ignore_ascii_case(&hash), "whole disk mismatch");
    let (id, digest) = inspect_disk(run, &disk, pc, bytes)?;
    Ok(
        json!({"board":board,"disk_id":id,"sha256":hash,"bytes":bytes,"fat_sha256":digest,
        "desktop_full_hd":desktop_fat(&digest),"pc99_service_ipc":matches!(pc_profile(&digest),Some(PcMedia::Service | PcMedia::Revoke | PcMedia::Survive)),"slot_and_write_denial":matches!(pc_profile(&digest),Some(PcMedia::Revoke|PcMedia::Survive)),"survivor":pc_profile(&digest)==Some(PcMedia::Survive),"zstd":compressed,"physical_write":false,"physical_boot_tested":false,"capture_origin_verified":false}),
    )
}

pub(super) fn test(run: &Run) -> Result<Value> {
    let input = PathBuf::from(
        std::env::var_os("PAIR_INPUT").context("set PAIR_INPUT to the pair evidence directory")?,
    );
    match std::env::var_os("AOS_EFI_PROVISION") {
        None => provision_pair(run, &input),
        Some(mode) if mode == "local-keys" => provision_pair(run, &input),
        Some(mode) if mode == "1" => efi::sized(run, &input),
        Some(mode) if mode == "rebuild-compact" => kit::rebuild(run, &input),
        _ => bail!("invalid EFI provision mode"),
    }
}

fn provision_pair(run: &Run, input: &Path) -> Result<Value> {
    let stage = run.dir.join("incomplete");
    fs::create_dir(&stage)?;
    let pc = install(run, &stage, input, true, None)?;
    let pi = install(run, &stage, input, false, None)?;
    let mut sums = File::create_new(stage.join("SHA256SUMS"))?;
    let mut archives = File::create_new(stage.join("SHA256SUMS.zst-files"))?;
    for d in [&pc, &pi] {
        writeln!(
            archives,
            "{}  {}",
            d["archive_sha256"].as_str().unwrap(),
            d["archive"].as_str().unwrap()
        )?;
        writeln!(
            sums,
            "{}  {}",
            d["sha256"].as_str().unwrap(),
            d["file"].as_str().unwrap()
        )?;
    }
    sums.sync_all()?;
    archives.sync_all()?;
    let bundle = run.dir.join("boot-disks");
    fs::rename(stage, &bundle)?;
    Ok(
        json!({"bundle":bundle,"pc99":pc,"pi5b":pi,"physical_write":false,
        "physical_boot_tested":false,"cluster_installer":false}),
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn companion_length_is_bound_to_build_and_profile() {
        let refreshed = "0ca9e54050190c6075ea4e3eb70eca87149f1324073a1f380383d065d94b69e3";
        assert!(arm_companion(PcMedia::Survive, 7281944, refreshed));
        assert!(!arm_companion(PcMedia::Survive, 7281928, refreshed));
        for profile in [
            PcMedia::Service,
            PcMedia::Revoke,
            PcMedia::Recycle,
            PcMedia::Foundation,
        ] {
            assert!(!arm_companion(profile, 7281944, refreshed));
        }
        let archived = "51cb1569103559299173e91fa0b0bda46d26037ac1ad47896a7c3725bc162d3f";
        let current = "ed8a3d8631fd0498a2504b4ed7ff1d632e2b6d006ee3d9833183aed2d96f900e";
        for (size, digest) in [(7281928, archived), (7281944, current)] {
            for profile in [PcMedia::Survive, PcMedia::Service, PcMedia::Revoke] {
                assert!(arm_companion(profile, size, digest));
                assert!(!arm_companion(profile, size, "unknown"));
            }
            assert!(!arm_companion(PcMedia::Recycle, size, digest));
            assert!(!arm_companion(PcMedia::Foundation, size, digest));
        }
        assert!(!arm_companion(PcMedia::Survive, 7281928, current));
        assert!(!arm_companion(PcMedia::Survive, 7281944, archived));
        assert!(!accepted_partition(
            true,
            "d5f9b6ed8f6b6e453281197521f33ce194a1248bba7535f29f74442874dc50b3"
        ));
    }
    #[test]
    fn release_desktop_is_provisioning_only() {
        for pin in [&RELEASE_DESKTOP, &COMPACT_DESKTOP, &LOCAL_KEYS] {
            assert!(desktop_fat(pin.fat));
            assert!(!desktop_fat(pin.disk));
            assert!(!PC_PINS
                .iter()
                .any(|p| p.disk == pin.disk || p.fat == pin.fat));
            assert!(pc_profile(pin.fat) == Some(PcMedia::Survive));
            assert!(!accepted_partition(false, pin.fat));
        }
    }
    #[test]
    fn service_and_foundation_are_pc_only() {
        for pin in provision_pins() {
            let hash = pin.fat;
            assert!(pc_profile(hash) == Some(pin.profile));
            assert!(!accepted_partition(true, pin.disk));
            assert_eq!(
                provision_pins()
                    .filter(|p| p.disk == pin.disk || p.fat == pin.fat)
                    .count(),
                1
            );
            assert!(accepted_partition(true, hash));
            assert!(!accepted_partition(false, hash));
        }
        assert!(!accepted_partition(true, PI_FAT));
        assert!(!accepted_partition(
            false,
            "6527e71a65b8caddabfe76459e06572f513d7dd59ab95212c770dd46b4eedecb"
        ));
    }
    #[test]
    fn rehearsal_requires_a_successful_board_specific_receipt() -> Result<()> {
        let mut receipt: Value = serde_json::from_str(include_str!(
            "../../../docs/qualification/dec20/provision-Y1kXvC.json"
        ))?;
        assert!(provision_record(&receipt, "pi5b").is_err());
        // Only a parser fixture. Actual disk contents are checked by verify_pair.
        receipt["evidence"]["pi5b"]["fat_sha256"] = json!(PI_FAT);
        receipt["evidence"]["pi5b"]["source_sha256"] = json!(PI_PINS[1].disk);
        assert!(provision_record(&receipt, "pi5b").is_err());
        receipt["evidence"]["pi5b"]["source_sha256"] = json!(PI.disk);
        for (board, bytes) in [("pc99", 8_000_000_000), ("pi5b", 16_000_000_000)] {
            let (size, pin) = provision_record(&receipt, board)?;
            assert_eq!(size, bytes);
            assert_eq!(receipt["evidence"][board]["sha256"], pin);
            for (field, value) in [
                ("file", json!("../other.raw")),
                ("disk_id", Value::Null),
                ("bytes", json!(bytes - 1)),
                (
                    "fat_sha256",
                    json!(if board == "pc99" {
                        PI_FAT
                    } else {
                        PC_PINS[0].fat
                    }),
                ),
                ("sha256", json!("")),
            ] {
                let mut bad = receipt.clone();
                bad["evidence"][board][field] = value;
                assert!(provision_record(&bad, board).is_err(), "{field}");
            }
        }
        for (field, value) in [
            ("suite", json!("readback")),
            ("passed", json!(false)),
            ("error", json!("failed")),
            ("schema", json!(2)),
        ] {
            let mut bad = receipt.clone();
            bad[field] = value;
            assert!(provision_record(&bad, "pc99").is_err(), "{field}");
        }
        Ok(())
    }
    use super::*;

    #[test]
    fn installer_requires_one_sized_frame() -> Result<()> {
        let data = [1; 4096];
        let frame = zstd::bulk::compress(&data, 1)?;
        installer_frame(&frame, 4096)?;
        assert!(installer_frame(&frame, 4608).is_err());
        assert!(installer_frame(&frame[..frame.len() - 1], 4096).is_err());
        assert!(installer_frame(&[&frame[..], &frame[..]].concat(), 4096).is_err());
        let unknown = zstd::encode_all(&data[..], 1)?;
        assert!(installer_frame(&unknown, 4096).is_err());
        Ok(())
    }

    #[test]
    fn capture_bounds_and_sparse_round_trip() -> Result<()> {
        let dir = private_dir().tempdir()?;
        let src = dir.path().join("disk");
        let n = 3 * MIB + 512;
        let mut data = vec![0; n as usize];
        data[MIB as usize] = 7;
        data[n as usize - 1] = 42;
        for compressed in [false, true] {
            let out = dir.path().join(format!("copy-{compressed}"));
            let mut bytes = if compressed {
                zstd::encode_all(&data[..], 1)?
            } else {
                data.clone()
            };
            fs::write(&src, &bytes)?;
            capture(&src, &out, n, compressed)?;
            assert_eq!(fs::read(&out)?, data);
            assert!(capture(&src, &out, n, compressed).is_err());
            for limit in [n - 512, n + 512] {
                let bad = dir.path().join(format!("bad-{compressed}-{limit}"));
                assert!(capture(&src, &bad, limit, compressed).is_err());
            }
            bytes.pop();
            fs::write(&src, bytes)?;
            assert!(capture(
                &src,
                &dir.path().join(format!("short-{compressed}")),
                n,
                compressed
            )
            .is_err());
        }
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&src, &link)?;
        assert!(capture(&link, &dir.path().join("linked"), n, true).is_err());
        Ok(())
    }

    #[test]
    fn pi_control_is_explicit_and_matches_the_release_build() -> Result<()> {
        let pins = include_str!("../../../boards/rpi5/primary.sha256");
        for (file, hash) in [
            ("rpi5b_2gb.raw", PI_CONTROL.disk),
            ("rpi5b_2gb/agentos.img", PI_CONTROL.payload),
            ("virtboot/u-boot.bin", PI_CONTROL.reader),
            ("u-boot-2024.07/u-boot.bin", PI_CONTROL.sd_loader.unwrap()),
        ] {
            ensure!(pins.lines().any(|line| line == format!("{hash}  {file}")));
        }
        for pin in PI_PINS {
            let control = pin.disk == PI_CONTROL.disk;
            for mode in [None, Some(std::ffi::OsStr::new("0"))] {
                assert_eq!(check_pi_control(pin.disk, mode).is_err(), control);
            }
            assert_eq!(
                check_pi_control(pin.disk, Some("1".as_ref())).is_ok(),
                control
            );
            ensure!(check_pi_control(pin.disk, Some("01".as_ref())).is_err());
        }
        Ok(())
    }

    #[test]
    fn firmware_requires_complete_read_and_matching_digest() {
        for p in PI_PINS {
            let valid = format!(
                "load\n{} bytes read in 1 ms\nsha256 for 70000000 ... {:x} ==> {}\naosdigest={}\n",
                p.bytes,
                0x70000000 + p.bytes - 1,
                p.payload,
                p.payload
            );
            for other in PI_PINS {
                assert_eq!(verify_read(&valid, other).is_ok(), p.disk == other.disk);
                assert_eq!(
                    pi_profile(p.fat, other.reader).is_ok(),
                    p.disk == other.disk
                );
            }
            for bad in [
                valid.replace(&p.bytes.to_string(), &(p.bytes + 1).to_string()),
                valid.replace("70000000", "70000001"),
                valid.replacen(p.payload, "00", 1),
                valid.replace("aosdigest=", ""),
                valid[..valid.len() - 2].to_owned(),
            ] {
                assert!(verify_read(&bad, p).is_err());
            }
        }
    }
    #[test]
    fn require_bounded_sector_count() {
        for size in [
            "",
            "-1",
            "96M",
            "0",
            "100663295",
            "100663297",
            "137438953984",
        ] {
            assert!(capacity(size, 96 * MIB).is_err(), "{size}");
        }
        assert_eq!(capacity("100663808", 96 * MIB).unwrap(), 96 * MIB + 512);
    }

    #[test]
    fn reject_stale_secondary_and_wrong_boot_type() {
        let mut t = json!({"label":"gpt","unit":"sectors","sectorsize":512,"lastlba":135134,
            "partitions":[{"start":2048,"size":131072,"type":ESP}]});
        assert!(layout(&t, true, 66 * MIB).is_ok());
        assert!(layout(&t, true, 128 * MIB).is_err());
        t["lastlba"] = json!(262110);
        assert!(layout(&t, true, 128 * MIB).is_ok());
        t["partitions"][0]["type"] = json!("c");
        assert!(layout(&t, true, 128 * MIB).is_err());
        t["partitions"][0]["size"] = json!(194560);
        t["label"] = json!("dos");
        assert!(layout(&t, false, 128 * MIB).is_err());
        t["partitions"][0]["bootable"] = json!(true);
        assert!(layout(&t, false, 128 * MIB).is_ok());
        t["sectorsize"] = json!(4096);
        assert!(layout(&t, false, 128 * MIB).is_err());
    }

    #[test]
    fn pin_the_copy_and_refuse_links_or_overwrite() -> Result<()> {
        let dir = private_dir().tempdir()?;
        let at = |name: &str| dir.path().join(name);
        fs::write(at("src"), b"boot")?;
        let hash = sha256_file(&at("src"))?;
        std::os::unix::fs::symlink(at("src"), at("link"))?;
        assert!(snapshot(&at("link"), &at("out"), 4, &hash).is_err());
        assert!(snapshot(&at("src"), &at("out"), 5, &hash).is_err());
        assert!(snapshot(&at("src"), &at("link"), 4, &hash).is_err());
        snapshot(&at("src"), &at("out"), 4, &hash)?;
        fs::write(at("src"), b"BOOT")?;
        assert!(snapshot(&at("src"), &at("other"), 4, &hash).is_err());
        assert!(snapshot(&at("src"), &at("out"), 4, &hash).is_err());
        assert_eq!(fs::read(at("out"))?, b"boot");
        Ok(())
    }
}

// The virt firmware expects a different, shorter image at power-on.
// After its automatic refusal, ask it to read the real Pi payload without
// jumping to it. No expected digest is sent to the firmware.
fn reader_firmware(run: &Run, input: &Path) -> Result<PathBuf> {
    let bios = run.dir.join("virtboot.bin");
    copy_reader(&input.join("arm/virtboot.bin"), &bios)?;
    Ok(bios)
}

fn copy_reader(src: &Path, dest: &Path) -> Result<()> {
    let digest = copy_source(src, dest, 1058456)?;
    ensure!(
        PI_PINS.iter().any(|p| p.reader == digest),
        "unqualified firmware reader"
    );
    Ok(())
}

fn pi_readback(run: &Run, bios: &Path, disk: &Path, fat: &str) -> Result<&'static str> {
    use std::os::fd::OwnedFd;
    let pin = pi_profile(fat, &sha256_file(bios)?)?;
    let sockets = private_dir().tempdir()?;
    let qmp = sockets.path().join("qmp");
    let mut cmd = Command::new("qemu-system-aarch64");
    cmd.args([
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
        "stdio",
        "-qmp",
    ])
    .arg(format!("unix:{},server=on,wait=off", qmp.display()))
    .arg("-bios")
    .arg(bios)
    .arg("-drive")
    .arg(format!(
        "if=none,id=media,format=raw,readonly=on,file={}",
        disk.display().to_string().replace(',', ",,")
    ))
    .args(["-device", "virtio-blk-pci,drive=media"]);
    let (rx, mut tx) = UnixStream::pair()?;
    tx.set_write_timeout(Some(Duration::from_secs(2)))?;
    let mut child =
        run.launch_input(&mut cmd, "pi-reader", Stdio::from(OwnedFd::from(rx)), true)?;
    let mut monitor = Monitor::open(&qmp, &mut child)?;
    let start = Instant::now();
    let mut sent = false;
    loop {
        ensure!(
            start.elapsed() < Duration::from_secs(30) && child.0.try_wait()?.is_none(),
            "Pi FAT reader failed"
        );
        let bytes = fs::read(run.dir.join("pi-reader.log"))?;
        let text = String::from_utf8_lossy(&bytes).replace('\r', "");
        ensure!(
            !text.contains("Starting application") && !text.contains("AOS payload matched"),
            "unexpected payload jump"
        );
        if let Some((boot, tail)) = text.split_once("\n=> ") {
            ensure!(
                boot.contains("U-Boot 2024.07") && boot.contains("AOS length refused"),
                "missing cross-board refusal"
            );
            if !sent {
                write!(tx,"if fatload virtio 0:1 70000000 agentos.img {:x}; then hash sha256 70000000 {:x} aosdigest && printenv aosdigest; fi\r",pin.bytes+1,pin.bytes)?;
                sent = true;
            } else if let Some((output, _)) = tail.split_once("\n=> ") {
                verify_read(output, pin)?;
                break;
            }
        }
        sleep(Duration::from_millis(50));
    }
    monitor.quit(&mut child)?;
    run.event(json!({"pi_firmware_read":pin.bytes,"pi_payload_sha256":pin.payload,"pi_payload_executed":false,"shutdown":"QMP quit"}))?;
    Ok(pin.payload)
}

fn verify_read(output: &str, pin: &PiPin) -> Result<()> {
    let (_, tail) = output
        .split_once(&format!("\n{} bytes read in ", pin.bytes))
        .context("wrong Pi payload length")?;
    let mut lines = tail.lines().skip(1);
    ensure!(
        lines.next().and_then(|s| s.strip_prefix(&format!(
            "sha256 for 70000000 ... {:x} ==> ",
            0x70000000 + pin.bytes - 1
        ))) == Some(pin.payload)
            && lines.next().and_then(|s| s.strip_prefix("aosdigest=")) == Some(pin.payload)
            && lines.next().is_none(),
        "wrong Pi payload digest"
    );
    Ok(())
}

// Never take paths, executables or firmware pins from the transported bundle.
pub(super) fn provision_record(receipt: &Value, board: &str) -> Result<(u64, String)> {
    reviewed_record(
        receipt,
        board,
        std::env::var_os("AOS_PI_CONTROL").as_deref(),
    )
}

// Menu callers must use the reviewed profile for both the child and receipt.
pub(super) fn reviewed_record(
    receipt: &Value,
    board: &str,
    mode: Option<&std::ffi::OsStr>,
) -> Result<(u64, String)> {
    ensure!(
        receipt["schema"] == 1
            && receipt["suite"] == "provision"
            && receipt["passed"] == true
            && receipt["error"].is_null(),
        "expected a successful provision receipt"
    );
    let record = &receipt["evidence"][board];
    let min = match board {
        "pc99" => 66 * MIB,
        "pi5b" => 96 * MIB,
        _ => bail!("unknown disk"),
    };
    let bytes = capacity(
        &record["bytes"]
            .as_u64()
            .context("missing size")?
            .to_string(),
        min,
    )?;
    let pin = record["sha256"].as_str().context("missing disk hash")?;
    if board == "pc99"
        && (record["source_sha256"] == LOCAL_KEYS.disk || record["fat_sha256"] == LOCAL_KEYS.fat)
    {
        ensure!(
            record["source_sha256"] == LOCAL_KEYS.disk && record["fat_sha256"] == LOCAL_KEYS.fat,
            "local keys source and partition disagree"
        );
    }
    if board == "pi5b" {
        check_pi_control(
            record["source_sha256"]
                .as_str()
                .context("missing Pi source")?,
            mode,
        )?;
        ensure!(
            PI_PINS
                .iter()
                .any(|p| record["source_sha256"] == p.disk && record["fat_sha256"] == p.fat),
            "Pi source and partition disagree"
        );
    }
    ensure!(
        pin.len() == 64
            && pin.bytes().all(|b| b.is_ascii_hexdigit())
            && record["file"] == format!("agentos-{board}.raw")
            && record["fat_sha256"]
                .as_str()
                .is_some_and(|hash| accepted_partition(board == "pc99", hash))
            && record["disk_id"].is_string(),
        "unexpected {board} receipt"
    );
    Ok((bytes, pin.to_owned()))
}

pub(super) fn rehearse(run: &Run) -> Result<Value> {
    if std::env::var_os("BOOT_KIT_EXPORT").as_deref() == Some(std::ffi::OsStr::new("admission")) {
        let src = std::env::var_os("ADMISSION_ARCHIVE").context("set ADMISSION_ARCHIVE")?;
        for key in [
            "BOOT_KIT",
            "BOOT_KIT_SHA256",
            "AOS_SD_DTB",
            "BOOT_DISKS",
            "BOOT_RECEIPT",
            "PAIR_INPUT",
        ] {
            ensure!(
                std::env::var_os(key).is_none(),
                "archive conflicts with {key}"
            );
        }
        return kit::admission(run, Path::new(&src));
    }
    let optional = |name| {
        std::env::var_os(name)
            .map(|v| {
                v.into_string()
                    .map_err(|_| anyhow::anyhow!("invalid {name}"))
            })
            .transpose()
    };
    let pin = optional("BOOT_KIT_SHA256")?;
    let export = optional("BOOT_KIT_EXPORT")?;
    if export.as_deref() == Some("inventory") {
        ensure!(
            pin.is_none() && std::env::var_os("BOOT_KIT").is_none(),
            "inventory takes no kit"
        );
        return efi::inventory(run);
    }
    if let Some(kit) = std::env::var_os("BOOT_KIT") {
        return kit::rehearse(run, &PathBuf::from(kit), pin.as_deref(), export.as_deref());
    }
    ensure!(
        pin.is_none() && export.is_none(),
        "kit pin and export require BOOT_KIT"
    );
    let path = |key| {
        std::env::var_os(key)
            .map(PathBuf::from)
            .with_context(|| format!("set {key}"))
    };
    let bundle = path("BOOT_DISKS")?;
    let data = receipt_bytes(&path("BOOT_RECEIPT")?)?;
    let receipt: Value = serde_json::from_slice(&data)?;
    let bios = reader_firmware(run, &path("PAIR_INPUT")?)?;
    rehearse_pair(run, &bundle, &receipt, &bios)
}

fn receipt_bytes(path: &Path) -> Result<Vec<u8>> {
    let receipt = File::options()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)?;
    ensure!(receipt.metadata()?.is_file(), "expected regular receipt");
    let mut data = Vec::new();
    receipt.take(MIB + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= MIB as usize, "oversized receipt");
    Ok(data)
}

// Apply the hosted writer's single-frame and declared-size requirements
// before allocating any capacity-sized scratch file.
fn installer_frame(packed: &[u8], bytes: u64) -> Result<()> {
    ensure!(
        zstd::zstd_safe::find_frame_compressed_size(packed) == Ok(packed.len()),
        "expected one complete installer frame"
    );
    ensure!(
        matches!(zstd::zstd_safe::get_frame_content_size(packed), Ok(Some(size)) if size == bytes),
        "installer capacity differs from frame"
    );
    Ok(())
}

// Private staging only. The trusted operator supplies the original provision
// receipt and the local USB test output. Neither is a signed attestation.
pub(super) fn local_kit(run: &Run) -> Result<Value> {
    let path = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("set {name}"))
    };
    let image = path("INSTALLER_OUT")?;
    let pin = std::env::var("INSTALLER_SHA256")?;
    let receipt = receipt_bytes(&path("BOOT_RECEIPT")?)?;
    ensure!(
        receipt == receipt_bytes(&image.join("provision.json"))?,
        "different provision receipt"
    );
    let original: Value = serde_json::from_slice(&receipt)?;
    let pi_control = original["evidence"]["pi5b"]["source_sha256"] == PI_CONTROL.disk;
    let export =
        std::env::var_os("INSTALLER_TRANSFER").as_deref() == Some(std::ffi::OsStr::new("1"));
    ensure!(
        !(pi_control && export),
        "generic transfer omits Pi control warning"
    );
    let keyboard = receipt_bytes(&path("MGMT_RESULT")?.join("result.json"))?;
    let proof: Value = serde_json::from_slice(&keyboard)?;
    ensure!(
        proof["passed"] == true
            && proof["physical"] == false
            && proof["installer"] == pin
            && proof["targets"].as_array().is_some_and(|a| a.len() == 2),
        "expected successful local keyboard result for this installer"
    );
    let stage = run.dir.join("incomplete");
    fs::create_dir(&stage)?;
    snapshot(
        &image.join("installer.raw"),
        &stage.join("installer.raw"),
        128 * MIB,
        &pin,
    )?;
    let mut sums = format!("{pin}  installer.raw\n");
    for (i, board) in ["pc99", "pi5b"].into_iter().enumerate() {
        let (bytes, raw) = provision_record(&original, board)?;
        let row = &proof["targets"][i];
        ensure!(
            row["board"] == board
                && row["bytes"] == bytes
                && row["sha256"] == raw
                && row["cancel_wr_bytes"] == 0
                && row["written"].as_u64().is_some_and(|v| v > 0)
                && row["read"].as_u64().is_some_and(|v| v >= 3 * bytes),
            "missing verified {board} write"
        );
        let record = &original["evidence"][board];
        let name = format!("agentos-{board}.raw.zst");
        let len = record["archive_bytes"].as_u64().context("archive length")?;
        ensure!(
            record["archive"] == name && (1..=16 * MIB).contains(&len),
            "invalid archive"
        );
        let digest = record["archive_sha256"].as_str().context("archive hash")?;
        let target = stage.join(&name);
        snapshot(
            &image.join(format!("rootfs/etc/{board}.zst")),
            &target,
            len,
            digest,
        )?;
        installer_frame(&fs::read(&target)?, bytes)?;
        sums.push_str(&format!("{digest}  {name}\n"));
    }
    for (name, data) in [("provision.json", receipt), ("keyboard.json", keyboard)] {
        let file = stage.join(name);
        File::create_new(&file)?.write_all(&data)?;
        sums.push_str(&format!("{}  {name}\n", sha256_file(&file)?));
    }
    if pi_control {
        let warning = stage.join("CONTROL.txt");
        File::create_new(&warning)?
            .write_all(include_bytes!("../../../boards/rpi5/CONTROL.txt"))?;
        sums.push_str(&format!("{}  CONTROL.txt\n", sha256_file(&warning)?));
    }
    File::create_new(stage.join("SHA256SUMS"))?.write_all(sums.as_bytes())?;
    let digest = sha256_file(&stage.join("SHA256SUMS"))?;
    let transfer = if export {
        transfer::package(&image.join("initrd"), run, &stage, &original, &pin)?
    } else {
        Value::Null
    };
    let kit = run.dir.join("local-kit");
    fs::rename(stage, &kit)?;
    Ok(
        json!({"transfer":transfer,"kit":kit,"manifest_sha256":digest,"physical":false,"installer_arch":"x86_64","diagnostic_only":true,"pi_uart_control":pi_control}),
    )
}

pub(super) fn installer_inputs(run: &Run) -> Result<Value> {
    let path = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .with_context(|| format!("set {name}"))
    };
    let stage = path("USB_STAGE")?;
    let bundle = path("BOOT_DISKS")?;
    let data = receipt_bytes(&path("BOOT_RECEIPT")?)?;
    let receipt: Value = serde_json::from_slice(&data)?;
    let menu = stage.join("rootfs/etc");
    let scratch = private_dir().tempdir()?;
    let mut proofs = json!({});
    for board in ["pc99", "pi5b"] {
        let (bytes, pin) = provision_record(&receipt, board)?;
        let source = &receipt["evidence"][board];
        let name = format!("agentos-{board}.raw.zst");
        ensure!(source["archive"] == name, "wrong {board} archive name");
        let length = source["archive_bytes"]
            .as_u64()
            .context("missing archive length")?;
        ensure!((1..=16 * MIB).contains(&length), "invalid archive length");
        let archive = menu.join(format!("{board}.zst"));
        snapshot(
            &bundle.join(name),
            &archive,
            length,
            source["archive_sha256"]
                .as_str()
                .context("missing archive pin")?,
        )?;
        installer_frame(&fs::read(&archive)?, bytes)?;
        let (_, proof) = verify_disk(run, &receipt, board, &archive, scratch.path(), true)?;
        proofs[board] = proof;
        writeln!(
            File::create_new(menu.join(format!("{board}.info")))?,
            "{pin}\t{bytes}"
        )?;
    }
    File::create_new(stage.join("provision.json"))?.write_all(&data)?;
    Ok(proofs)
}

fn rehearse_pair(run: &Run, bundle: &Path, receipt: &Value, bios: &Path) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    verify_pair(run, bundle, receipt, bios, tmp.path())
}

fn verify_disk(
    run: &Run,
    receipt: &Value,
    board: &str,
    archive: &Path,
    dest: &Path,
    installer: bool,
) -> Result<(PathBuf, Value)> {
    let (bytes, pin) = provision_record(receipt, board)?;
    let disk = dest.join(format!("{board}.raw"));
    capture_limited(
        archive,
        &disk,
        bytes,
        if installer {
            Capture::Installer
        } else {
            Capture::Archive
        },
    )?;
    let hash = disk_hash(run, &disk, board)?;
    ensure!(hash == pin, "{board} whole disk mismatch");
    let (id, digest) = inspect_disk(run, &disk, board == "pc99", bytes)?;
    ensure!(
        receipt["evidence"][board]["fat_sha256"] == digest,
        "{board} profile mismatch"
    );
    ensure!(
        receipt["evidence"][board]["disk_id"] == id,
        "{board} disk ID mismatch"
    );
    let proof =
        json!({"verified_disk":board,"bytes":bytes,"sha256":hash,"disk_id":id,"fat_sha256":digest});
    run.event(proof.clone())?;
    Ok((disk, proof))
}

fn verify_pair(
    run: &Run,
    bundle: &Path,
    receipt: &Value,
    bios: &Path,
    dest: &Path,
) -> Result<Value> {
    let verify = |board: &str| {
        verify_disk(
            run,
            receipt,
            board,
            &bundle.join(format!("agentos-{board}.raw.zst")),
            dest,
            false,
        )
    };
    let (pc, pc99) = verify("pc99")?;
    let (pi, pi5b) = verify("pi5b")?;
    run.event(json!({"pair_verified":true,"reader_sha256":sha256_file(bios)?}))?;
    let profile = pc99["fat_sha256"]
        .as_str()
        .context("missing verified PC99 FAT")?;
    exercise_pc(run, &pc, profile)?;
    let payload = pi_readback(
        run,
        bios,
        &pi,
        pi5b["fat_sha256"]
            .as_str()
            .context("missing verified Pi FAT")?,
    )?;
    Ok(
        json!({"pc99":pc99,"pi5b":pi5b,"amd_usb_marker":true,"pc99_serial":pc_profile(profile)==Some(PcMedia::Foundation),
    "desktop_full_hd":desktop_fat(profile),"pc99_service_ipc":matches!(pc_profile(profile),Some(PcMedia::Service | PcMedia::Revoke | PcMedia::Survive)),"slot_and_write_denial":matches!(pc_profile(profile),Some(PcMedia::Revoke|PcMedia::Survive)),"survivor":pc_profile(profile)==Some(PcMedia::Survive),
    "pi_payload_sha256":payload,"pi_payload_executed":false,"physical_boot_tested":false,
    "physical_write":false,"cluster_installer":false}),
    )
}

/// Exercise only the two diagnostic disks created by the private keyboard
/// harness. The caller holds both original files and checks whole-disk
/// identity and hashes on each side of this operation.
pub fn keyboard_targets(
    out: &Path,
    scratch: &tempfile::TempDir,
    reader: &Path,
    sizes: (u64, u64),
) -> Result<Value> {
    WrittenProfile::Diagnostic.exercise(out, scratch, reader, sizes)
}

/// Selected by the calling scenario. Never infer UART authority from
/// disk contents, the environment or an untrusted capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenProfile {
    Diagnostic,
    LocalKeys,
    PiControl,
}

impl WrittenProfile {
    pub fn check_report(self, report: &Value) -> Result<()> {
        WrittenPair::from(self).check_report(report)
    }

    pub fn exercise(
        self,
        out: &Path,
        scratch: &tempfile::TempDir,
        reader: &Path,
        sizes: (u64, u64),
    ) -> Result<Value> {
        WrittenPair::from(self).exercise(out, scratch, reader, sizes)
    }
}

/// Only reviewed desktop and Pi inputs can construct a pair. The public
/// archive and SSH profiles retain their stricter fixed image bindings.
#[derive(Clone, Copy)]
pub struct WrittenPair {
    pc_fat: &'static str,
    pi: &'static PiPin,
}

impl From<WrittenProfile> for WrittenPair {
    fn from(profile: WrittenProfile) -> Self {
        Self {
            pc_fat: if profile == WrittenProfile::LocalKeys {
                LOCAL_KEYS.fat
            } else {
                COMPACT_DESKTOP.fat
            },
            pi: match profile {
                WrittenProfile::Diagnostic | WrittenProfile::LocalKeys => &ADMISSION,
                WrittenProfile::PiControl => &PI_CONTROL,
            },
        }
    }
}

impl WrittenPair {
    pub fn keyboard_receipt(path: &Path) -> Result<Self> {
        Self::menu_receipt(path, WrittenProfile::Diagnostic)
    }

    pub fn menu_receipt(path: &Path, profile: WrittenProfile) -> Result<Self> {
        Ok(Self::menu_input(path, profile)?.0)
    }

    // Keep the same bounded receipt through the post-install checks.
    pub fn menu_input(path: &Path, profile: WrittenProfile) -> Result<(Self, Value)> {
        let receipt = serde_json::from_slice(&receipt_bytes(path)?)?;
        Ok((Self::menu(&receipt, profile)?, receipt))
    }

    pub fn check_menu_disks(receipt: &Value, disks: &Value) -> Result<()> {
        for name in ["pc99", "pi5b"] {
            let expected = &receipt["evidence"][name];
            ensure!(
                expected["sha256"].is_string()
                    && expected["bytes"].is_u64()
                    && disks[name]["sha256"] == expected["sha256"]
                    && disks[name]["bytes"] == expected["bytes"],
                "wrong SSH {name} target"
            );
        }
        Ok(())
    }

    pub(super) fn menu(receipt: &Value, profile: WrittenProfile) -> Result<Self> {
        let evidence = &receipt["evidence"];
        let control = profile == WrittenProfile::PiControl;
        for name in ["pc99", "pi5b"] {
            reviewed_record(
                receipt,
                name,
                Some(std::ffi::OsStr::new(if control { "1" } else { "0" })),
            )?;
        }
        let matches = |name: &str, disk: &str, fat: &str| {
            evidence[name]["source_sha256"] == disk && evidence[name]["fat_sha256"] == fat
        };
        let pc = provision_pins()
            .find(|p| desktop_fat(p.fat) && matches("pc99", p.disk, p.fat))
            .context("unreviewed menu PC source")?;
        ensure!(
            (pc.disk == LOCAL_KEYS.disk) == (profile == WrittenProfile::LocalKeys),
            "wrong PC startup profile"
        );
        let pi = PI_PINS
            .iter()
            .find(|p| matches("pi5b", p.disk, p.fat))
            .context("unreviewed menu Pi source")?;
        Ok(Self { pc_fat: pc.fat, pi })
    }

    pub fn pi_control(self) -> bool {
        self.pi.disk == PI_CONTROL.disk
    }

    pub fn check_installed(
        receipt: &Value,
        profile: WrittenProfile,
        targets: &Value,
    ) -> Result<()> {
        let pair = Self::menu(receipt, profile)?;
        for name in ["pc99", "pi5b"] {
            let id = receipt["evidence"][name]["disk_id"]
                .as_str()
                .context("missing provision disk ID")?;
            ensure!(
                !id.is_empty() && targets[name]["disk_id"] == id,
                "different installed {name} disk"
            );
        }
        pair.check_report(targets)
    }

    pub fn check_report(self, report: &Value) -> Result<()> {
        let pi = &report["pi5b"];
        let pin = self.pi;
        ensure!(
            report["physical"] == false
                && report["pc99"]["fat_sha256"] == self.pc_fat
                && report["pc99"]["boots"] == json!(desktop_boots(self.pc_fat))
                && pi["fat_sha256"] == pin.fat
                && pi["reader_sha256"] == pin.reader
                && pi["payload_sha256"] == pin.payload
                && pi["payload_executed"] == false,
            "written targets disagree with selected profile"
        );
        Ok(())
    }

    pub fn exercise(
        self,
        out: &Path,
        scratch: &tempfile::TempDir,
        reader: &Path,
        sizes: (u64, u64),
    ) -> Result<Value> {
        let run = Run {
            root: repo_root()?,
            dir: out.join("targets"),
            start: Instant::now(),
        };
        fs::create_dir(&run.dir)?;
        let dir = scratch.path().canonicalize()?;
        ensure!(
            !dir.to_string_lossy().contains(','),
            "comma in QEMU drive path"
        );
        let pc = dir.join("pc99");
        let pi = dir.join("pi5b");
        for (file, bytes) in [(&pc, sizes.0), (&pi, sizes.1)] {
            let meta = file.symlink_metadata()?;
            ensure!(
                meta.is_file() && meta.len() == bytes,
                "unexpected written disk"
            );
        }
        let bios = run.dir.join("virtboot.bin");
        copy_reader(reader, &bios)?;
        let (pc_id, pc_fat) = inspect_disk(&run, &pc, true, sizes.0)?;
        let (pi_id, pi_fat) = inspect_disk(&run, &pi, false, sizes.1)?;
        ensure!(
            pc_fat == self.pc_fat && pi_fat == self.pi.fat,
            "written FAT differs from selected profile"
        );
        let reader_hash = sha256_file(&bios)?;
        pi_profile(&pi_fat, &reader_hash)?;
        let boots = exercise_pc(&run, &pc, &pc_fat)?;
        let payload = pi_readback(&run, &bios, &pi, &pi_fat)?;
        let report = json!({
            "pc99":{"disk_id":pc_id,"fat_sha256":pc_fat,"boots":boots},
            "pi5b":{"disk_id":pi_id,"fat_sha256":pi_fat,"reader_sha256":reader_hash,
                "payload_sha256":payload,"payload_executed":false},
            "physical":false
        });
        self.check_report(&report)?;
        Ok(report)
    }
}

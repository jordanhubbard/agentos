// SPDX-License-Identifier: BSD-2-Clause
//! Local test capture only. No manager can access the target monitor.
use super::*;
use anyhow::Context;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader},
    os::unix::net::UnixStream,
};

const SCREEN: &str = "7aca92f4e11ad74c43a3d1f7b8699af18fc46b7efdd3e6ac849dcd2e87f2ef68";

#[test]
#[ignore = "requires two pinned PC profiles and management dependencies"]
fn live() -> Result<()> {
    report("MGMT_RESULT", |out| qualify(out, false))
}

#[test]
#[ignore = "requires pinned compact EFI writer and management dependencies"]
fn installed() -> Result<()> {
    report("MGMT_RESULT", |out| qualify(out, true))
}

fn qualify(out: &Path, install: bool) -> Result<()> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let work = tempfile::Builder::new()
        .prefix("aos-view-")
        .tempdir_in("/var/tmp")?;
    let dir = work.path();
    prepare_manager_inputs(dir)?;
    let disk = dir.join("pc.raw");
    let compact = profile(Some("compact".as_ref()))?;
    let held = if install {
        stage_writer(dir, Path::new(&env::var("MGMT_WRITER")?), &compact)?;
        let mut held = File::create_new(&disk)?;
        held.set_len(8_000_000_000)?;
        write!(held, "agentOS blank v1 pc99 {}", compact.pc99)?;
        held.sync_all()?;
        held
    } else {
        let media = dir.join("inventory.img");
        copy_input(Path::new(&env::var("MGMT_INVENTORY")?), &media, 64 << 20)?;
        check(
            &media,
            include_str!("../../../docs/qualification/dec31/efi-console/media.sha256")
                .split_whitespace()
                .next()
                .unwrap(),
        )?;
        let pack = dir.join("pc.raw.zst");
        copy_input(Path::new(&env::var("MGMT_PC_PACK")?), &pack, 8 << 20)?;
        check(
            &pack,
            "57d1799533961c30d4756b31adb786cf9f928827aa56fe5ccf12b6f90a91ccc6",
        )?;
        ok(Command::new("zstd")
            .current_dir(dir)
            .args(["-d", "--sparse", "pc.raw.zst"])
            .output()?)?;
        let held = File::open(&disk)?;
        installed_arm::verify(&held, &disk, compact.pc99)?;
        held
    };
    let mut results = Vec::new();
    for (stage, other) in [("installer", "runtime"), ("runtime", "installer")] {
        let (admin, client, _, _) = start_manager(repo, out, dir, stage, other)?;
        let boot = management_boot(&client)?;
        let mut target = launch(out, dir, stage, install)?;
        results.extend(frames(
            out,
            dir,
            &dir.join(stage),
            stage,
            install,
            &mut target,
            &client,
            &boot,
        )?);
        client.command("rm /root/.ssh/authorized_keys")?;
        client.deny(&client.key, "Permission denied")?;
        if stage == "installer" {
            let start = Instant::now();
            while target.0.try_wait()?.is_none() {
                ensure!(start.elapsed().as_secs() < 35, "EFI shutdown overdue");
                sleep(Duration::from_millis(150));
            }
            ensure!(target.0.wait()?.success());
        }
        drop(target);
        drop(admin);
        installed_arm::verify(&held, &disk, compact.pc99)?;
    }
    drop(held);
    work.close()?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"installed":install,"pc99_sha256":compact.pc99,"same_inode":true,"frames":results,"scratch_removed":true}),
        )?,
    )?;
    Ok(())
}

fn launch(out: &Path, dir: &Path, stage: &str, install: bool) -> Result<Vm> {
    let mut q = Command::new("qemu-system-x86_64");
    q.current_dir(dir).args([
        "-machine",
        if stage == "consent" {
            "q35,accel=tcg,i8042=off"
        } else {
            "q35,accel=tcg"
        },
        "-cpu",
        "EPYC-Milan-v2",
        "-m",
        "1024",
        "-no-reboot",
        "-display",
        "none",
        "-nic",
        "none",
        "-monitor",
        "none",
        "-serial",
        "none",
        "-drive",
        "if=pflash,format=raw,readonly=on,file=OVMF_CODE_4M.fd",
        "-drive",
        "if=pflash,format=raw,snapshot=on,file=OVMF_VARS_4M.fd",
        "-qmp",
        &format!("unix:{stage}.sock,server=on,wait=off"),
    ]);
    if stage == "installer" {
        for (disk, size) in [("sata", 64 << 20), ("nvme", 64 << 20), ("usb", 101187072)] {
            File::create_new(dir.join(disk))?.set_len(size)?;
        }
        q.args([
            "-drive",
            if install {
                "if=none,id=boot,format=raw,readonly=on,file=writer.img"
            } else {
                "if=none,id=boot,format=raw,readonly=on,file=inventory.img"
            },
            "-device",
            "qemu-xhci,id=xhci",
            "-device",
            "usb-storage,bus=xhci.0,drive=boot,bootindex=1",
            "-drive",
            "if=none,id=sata,format=raw,file=sata",
            "-device",
            "ide-hd,bus=ide.0,drive=sata,bootindex=4",
            "-drive",
            "if=none,id=nvme,format=raw,file=nvme",
            "-device",
            "nvme,drive=nvme,serial=LABONLY,bootindex=5",
            "-drive",
            if install {
                "if=none,id=t0,format=raw,file=pc.raw"
            } else {
                "if=none,id=t0,format=raw,file=usb"
            },
            "-device",
            "usb-storage,bus=xhci.0,drive=t0,bootindex=2",
        ]);
    } else if matches!(stage, "usb-runtime" | "consent") {
        q.args([
            "-device",
            "qemu-xhci,id=xhci",
            "-drive",
            "if=none,id=installed,format=raw,readonly=on,file=pc.raw",
            "-device",
            "usb-storage,bus=xhci.0,drive=installed,bootindex=1,removable=on,serial=AOS-pc99",
        ]);
    } else {
        q.args(["-drive", "if=ide,format=raw,snapshot=on,file=pc.raw"]);
    }
    if stage == "consent" {
        q.args(["-device", "usb-kbd,bus=xhci.0"]);
    }
    q.args(["-vga", "none", "-device", "VGA,xres=1920,yres=1080"]);
    fs::write(out.join(format!("{stage}.launch")), format!("{q:?}\n"))?;
    vm(&mut q, &out.join(format!("{stage}.qemu")))
}

fn monitor(dir: &Path, target: &mut Vm, stage: &str) -> Result<impl FnMut(Value) -> Result<()>> {
    let start = Instant::now();
    let socket = loop {
        ensure!(start.elapsed().as_secs() < 10 && target.0.try_wait()?.is_none());
        if let Ok(s) = UnixStream::connect(dir.join(format!("{stage}.sock"))) {
            break s;
        }
        sleep(Duration::from_millis(50));
    };
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut q = BufReader::new(socket);
    let mut greeting = String::new();
    q.read_line(&mut greeting)?;
    ensure!(serde_json::from_str::<Value>(&greeting)?
        .get("QMP")
        .is_some());
    let mut call = move |message: Value| -> Result<()> {
        writeln!(q.get_mut(), "{message}")?;
        for _ in 0..32 {
            let mut line = String::new();
            q.read_line(&mut line)?;
            let row: Value = serde_json::from_str(&line)?;
            if row.get("event").is_some() {
                continue;
            }
            ensure!(row.get("return").is_some(), "{row}");
            return Ok(());
        }
        anyhow::bail!("monitor event flood")
    };
    call(json!({"execute":"qmp_capabilities"}))?;
    Ok(call)
}
fn marker(data: &[u8]) -> bool {
    let Some(pixels) = data.strip_prefix(b"P6\n1920 1080\n255\n") else {
        return false;
    };
    pixels.len() == 1920 * 1080 * 3
        && pixels.chunks_exact(1920 * 3).take(16).all(|row| {
            row.chunks_exact(3).take(512).enumerate().all(|(x, p)| {
                p == if x / 8 % 2 == 0 {
                    [0, 255, 0]
                } else {
                    [255, 255, 255]
                }
            })
        })
}
fn screen(dir: &Path, target: &mut Vm, stage: &str, n: usize, install: bool) -> Result<PathBuf> {
    let start = Instant::now();
    let mut call = monitor(dir, target, stage)?;
    let path = dir.join(format!("{stage}-source-{n}.ppm"));
    loop {
        ensure!(
            start.elapsed().as_secs()
                < (if install && stage == "installer" {
                    380
                } else {
                    65
                })
                && target.0.try_wait()?.is_none(),
            "missing {stage} screen"
        );
        sleep(Duration::from_millis(300));
        call(json!({"execute":"screendump","arguments":{"filename":path}}))?;
        let data = fs::read(&path)?;
        if stage == "installer" {
            let expected = if install {
                "e25cf2150d030457d5673dbe91f064915079d5b7fa94d9e1ee125bdfcf6f91ab"
            } else {
                SCREEN
            };
            if format!("{:x}", Sha256::digest(&data)) == expected {
                return Ok(path);
            }
        } else if marker(&data) {
            return Ok(path);
        }
    }
}

fn replay_frame(dir: &Path, stage: &str, frames: &[Value], i: usize) -> Result<String> {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir()?;
    fs::set_permissions(tmp.path(), fs::Permissions::from_mode(0o700))?;
    let path = tmp.path().join("packet");
    let output = tmp.path().join("decoded.ppm");
    let n = i % 2;
    let item = &frames[i];
    ensure!(item["stage"] == stage && item["index"] == n);
    let actual = item["received"]["boot_id"].as_str().context("manager id")?;
    let pin = item["sent"]["packet_sha256"]
        .as_str()
        .context("packet pin")?;
    let data = fs::read(dir.join(format!("{stage}-{n}.frame")))?;
    let mut parts = data.splitn(2, |b| *b == b'\n');
    let header: Value = serde_json::from_slice(parts.next().unwrap())?;
    let body = parts.next().context("no payload")?;
    ensure!(
        header["length"] == body.len()
            && item["sent"]["bytes"] == body.len()
            && header["schema"] == n + 1
            && header["capture"]["rotations"] == 0
    );
    if n == 1 {
        ensure!(header["offset"] == frames[i - 1]["sent"]["bytes"] && header["skipped"] == 0);
    }
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_agentos-console"))
            .arg("--extract-display")
            .env("MGMT_ARCHIVE", &path)
            .env("MGMT_PPM", &output)
            .env("MGMT_MANAGER", actual)
            .env("MGMT_DISPLAY_SHA256", pin)
            .output()
    };
    fs::write(&path, &data)?;
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
    let observed: Value = serde_json::from_str(&ok(run()?)?)?;
    let hash = format!("{:x}", Sha256::digest(fs::read(&output)?));
    ensure!(
        observed == item["received"]
            && observed["ppm_sha256"] == hash
            && item["sent"]["ppm_sha256"] == hash
    );
    fs::remove_file(&output)?;
    let mut bad = data.clone();
    *bad.last_mut().context("empty frame")? ^= 1;
    for bytes in [&bad[..], &data[..data.len() - 1]] {
        fs::write(&path, bytes)?;
        let failed = run()?;
        ensure!(
            failed.status.code() == Some(1) && failed.stdout.is_empty() && !output.try_exists()?
        );
    }
    Ok(hash)
}
// Replay private, single-link copies. Git cannot retain private file modes.
#[test]
fn archived_display() -> Result<()> {
    let base =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec31/ssh-display");
    let mut pins = std::collections::HashSet::new();
    let mut boots = std::collections::HashSet::new();
    for name in ["installed", "view"] {
        let dir = base.join(name);
        let report: Value = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
        ensure!(
            report["passed"] == true
                && report["same_inode"] == true
                && report["scratch_removed"] == true
                && report["installed"] == (name == "installed")
                && report["pc99_sha256"] == profile(Some("compact".as_ref()))?.pc99
        );
        let frames = report["frames"].as_array().context("no frames")?;
        ensure!(frames.len() == 4);
        for (i, item) in frames.iter().enumerate() {
            let stage = if i < 2 { "installer" } else { "runtime" };
            let n = i % 2;
            let actual = item["received"]["boot_id"].as_str().context("manager id")?;
            let pin = item["sent"]["packet_sha256"]
                .as_str()
                .context("packet pin")?;
            ensure!(pins.insert(pin.to_owned()));
            if n == 0 {
                ensure!(boots.insert(actual.to_owned()));
            } else {
                ensure!(frames[i - 1]["received"]["boot_id"] == actual);
            }
            let hash = replay_frame(&dir, stage, frames, i)?;
            ensure!(
                hash == match (name, stage) {
                    (_, "runtime") =>
                        "1e8ee83b822e0614bfcb889c2c0f9d80fc866d74f123391d29d02739582a8bda",
                    ("view", _) => SCREEN,
                    _ => "e25cf2150d030457d5673dbe91f064915079d5b7fa94d9e1ee125bdfcf6f91ab",
                }
            );
        }
    }
    Ok(())
}

fn frames(
    out: &Path,
    dir: &Path,
    channel: &Path,
    stage: &str,
    install: bool,
    target: &mut Vm,
    client: &Client,
    boot: &str,
) -> Result<Vec<Value>> {
    relay(
        out,
        dir,
        channel,
        stage,
        target,
        client,
        boot,
        2,
        |vm, n| screen(dir, vm, stage, n, install),
    )
}

fn relay(
    out: &Path,
    dir: &Path,
    channel: &Path,
    stage: &str,
    target: &mut Vm,
    client: &Client,
    boot: &str,
    count: usize,
    mut sample: impl FnMut(&mut Vm, usize) -> Result<PathBuf>,
) -> Result<Vec<Value>> {
    let mut results = Vec::new();
    let mut previous = None;
    let mut stream = if matches!(stage, "usb-runtime" | "consent") {
        let socket = UnixStream::connect(channel.join(if stage == "consent" {
            "probe"
        } else {
            "channel"
        }))?;
        socket.set_write_timeout(Some(Duration::from_secs(5)))?;
        Some(socket)
    } else {
        None
    };
    let mut end = 0;
    let mut last = None;
    for n in 0..count {
        let frame = sample(target, n)?;
        let mut sender = Command::new(env!("CARGO_BIN_EXE_agentos-console"));
        let packet = dir.join(format!("packet-{n}"));
        if stream.is_some() {
            sender.arg("--pack-display").env("MGMT_PACKET", &packet);
        } else {
            sender.arg("--send-display").env("MGMT_OUT", channel);
        }
        sender.env("MGMT_PPM", &frame);
        let token: Value = serde_json::from_str(&ok(sender.output()?)?)?;
        let digest = token["packet_sha256"].as_str().context("send")?;
        end += token["bytes"].as_u64().context("bytes")? as usize;
        if let Some(socket) = &mut stream {
            let wire = fs::read(&packet)?;
            ensure!(
                token["bytes"] == wire.len() && format!("{:x}", Sha256::digest(&wire)) == digest
            );
            ensure!(!sender.output()?.status.success() && fs::read(&packet)? == wire);
            socket.write_all(&wire)?;
            usb_boot::wait_usb_end(client, end)?;
        }
        let capture = out.join(format!("{stage}-{n}.frame"));
        let payload = archive_read(client, previous.as_deref(), &capture)?;
        ensure!(
            format!("{:x}", Sha256::digest(&payload)) == digest,
            "packet did not arrive intact"
        );
        let path = dir.join(format!("{stage}-{n}.ppm"));
        let extract = |id: &str, pin: &str| {
            Command::new(env!("CARGO_BIN_EXE_agentos-console"))
                .arg("--extract-display")
                .env("MGMT_PPM", &path)
                .env("MGMT_ARCHIVE", &capture)
                .env("MGMT_MANAGER", id)
                .env("MGMT_DISPLAY_SHA256", pin)
                .output()
        };
        for o in [
            extract("wrong", digest)?,
            extract(boot, last.as_deref().unwrap_or("wrong"))?,
        ] {
            ensure!(o.status.code() == Some(1) && o.stdout.is_empty() && !path.try_exists()?);
        }
        let decoded: Value = serde_json::from_str(&ok(extract(boot, digest)?)?)?;
        ensure!(decoded["boot_id"] == boot && decoded["ppm_sha256"] == token["ppm_sha256"]);
        ensure!(!extract(boot, digest)?.status.success());
        ensure!(fs::read(&path)? == fs::read(&frame)? && target.0.try_wait()?.is_none());
        println!("{stage} frame {n} retrieved {}", decoded["ppm_sha256"]);
        last = Some(digest.to_owned());
        previous = Some(capture);
        results.push(json!({"stage":stage,"index":n,"sent":token,"received":decoded}));
    }

    Ok(results)
}

pub(crate) use consent::ARMED;

pub(crate) fn boot_keys(
    out: &Path,
    disk: &Path,
    held: &File,
    pin: &str,
    client: &Client,
    session: &str,
    channel: &Path,
) -> Result<()> {
    let dir = tempfile::tempdir_in(channel)?;
    prepare_firmware(dir.path())?;
    let raw = dir.path().join("pc.raw");
    fs::hard_link(disk, &raw)?;
    installed_arm::verify(held, &raw, pin)?;
    let start = Instant::now();
    let (captures, ms) = consent::observe_disk(out, dir.path(), channel, client, session, true)?;
    let initial = format!("{:x}", Sha256::digest(fs::read(out.join("pc.ppm"))?));
    same_raster(&initial, &captures[1..])?;
    installed_arm::verify(held, &raw, pin)?;
    installed_arm::verify(held, disk, pin)?;
    fs::write(
        out.join("frames.json"),
        serde_json::to_vec_pretty(&captures)?,
    )?;
    fs::write(
        out.join("display.json"),
        serde_json::to_vec_pretty(&json!({
            "pc_sha256":pin,"frame_sha256":initial,"elapsed_ms":start.elapsed().as_millis(),
            "observed_ms":ms,"pc_local_keys":true,"physical":false,"bars":64,"serial":false,"network":false
        }))?,
    )?;
    dir.close()?;
    Ok(())
}

// Only the test harness has QMP access. The manager either powered off
// or released the installed disk before this read-only boot.
pub(super) fn boot_usb(
    out: &Path,
    disk: &Path,
    held: &File,
    pin: &str,
    observer: Option<(&Client, &str, &Path)>,
) -> Result<()> {
    let dir = tempfile::tempdir_in(disk.parent().unwrap())?;
    prepare_firmware(dir.path())?;
    let raw = dir.path().join("pc.raw");
    fs::rename(disk, &raw)?;
    installed_arm::verify(held, &raw, pin)?;
    let start = Instant::now();
    let mut target = launch(out, dir.path(), "usb-runtime", false)?;
    let frame = screen(dir.path(), &mut target, "usb-runtime", 2, false)?;
    let elapsed = start.elapsed().as_millis();
    // Keep the first matching raster independent of transport samples 0 and 1.
    let bytes = fs::read(frame)?;
    fs::write(out.join("pc.ppm"), &bytes)?;
    let initial = format!("{:x}", Sha256::digest(&bytes));
    ensure!(target.0.try_wait()?.is_none());
    if let Some((client, session, channel)) = observer {
        let captures = frames(
            out,
            dir.path(),
            channel,
            "usb-runtime",
            false,
            &mut target,
            client,
            session,
        )?;
        same_raster(&initial, &captures)?;
        fs::write(
            out.join("frames.json"),
            serde_json::to_vec_pretty(&captures)?,
        )?;
    }
    drop(target);
    installed_arm::verify(held, &raw, pin)?;
    fs::rename(&raw, disk)?;
    fs::write(
        out.join("display.json"),
        serde_json::to_vec_pretty(&json!({
            "pc_sha256": pin, "frame_sha256": initial,
            "elapsed_ms":elapsed, "physical":false, "bars":64, "serial":false, "network":false
        }))?,
    )?;
    dir.close()?;
    Ok(())
}

#[test]
fn pack_display() -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    fs::set_permissions(root, fs::Permissions::from_mode(0o700))?;
    let ppm = root.join("source.ppm");
    let packet = root.join("packet");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/usb-no-com/second/pc.ppm.gz");
    let source = Command::new("gzip").arg("-dc").arg(fixture).output()?;
    ensure!(source.status.success());
    fs::write(&ppm, &source.stdout)?;
    let send = |src: &Path, dest: &Path| {
        Command::new(env!("CARGO_BIN_EXE_agentos-console"))
            .arg("--pack-display")
            .env("MGMT_PACKET", dest)
            .env("MGMT_PPM", src)
            .env_remove("MGMT_OUT")
            .output()
    };
    let deny = |src: &Path, dest: &Path| -> Result<()> {
        let result = send(src, dest)?;
        ensure!(result.status.code() == Some(1) && result.stdout.is_empty());
        Ok(())
    };
    let link = root.join("link");
    std::os::unix::fs::symlink(&ppm, &link)?;
    deny(&link, &packet)?;
    deny(&ppm, Path::new("relative"))?;
    let public = root.join("public");
    fs::create_dir(&public)?;
    fs::set_permissions(&public, fs::Permissions::from_mode(0o755))?;
    deny(&ppm, &public.join("packet"))?;
    ensure!(!packet.try_exists()? && !public.join("packet").try_exists()?);
    let first: Value = serde_json::from_str(&ok(send(&ppm, &packet)?)?)?;
    let bytes = fs::read(&packet)?;
    ensure!(
        first["packet_sha256"] == format!("{:x}", Sha256::digest(&bytes))
            && first["ppm_sha256"] == format!("{:x}", Sha256::digest(&source.stdout))
            && first["bytes"] == bytes.len()
            && bytes.len() <= 1 << 20
            && fs::metadata(&packet)?.permissions().mode() & 0o777 == 0o600
    );
    deny(&ppm, &packet)?;
    ensure!(fs::read(&packet)? == bytes);
    let second: Value = serde_json::from_str(&ok(send(&ppm, &root.join("another"))?)?)?;
    ensure!(
        second["packet_sha256"] != first["packet_sha256"]
            && second["ppm_sha256"] == first["ppm_sha256"]
    );
    Ok(())
}

// Only the static USB survivor has this invariant. Installer screens may change.
pub(super) fn same_raster(initial: &str, captures: &[Value]) -> Result<()> {
    ensure!(captures.len() == 2, "expected two display packets");
    for (index, frame) in captures.iter().enumerate() {
        ensure!(
            frame["sent"]["ppm_sha256"] == initial && frame["received"]["ppm_sha256"] == initial,
            "USB snapshot {index} differs from initial diagnostic raster"
        );
    }
    Ok(())
}

#[test]
fn static_usb_requires_both_directions_and_samples() -> Result<()> {
    let captures = vec![json!({"sent":{"ppm_sha256":"a"},"received":{"ppm_sha256":"a"}}); 2];
    let frames = &captures;
    same_raster("a", frames)?;
    ensure!(same_raster("b", frames).is_err() && same_raster("a", &frames[..1]).is_err());
    for i in 0..2 {
        for role in ["sent", "received"] {
            let mut wrong = frames.clone();
            wrong[i][role]["ppm_sha256"] = json!("b");
            ensure!(same_raster("a", &wrong).is_err());
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires rebuilt PC99 source disk and QEMU"]
fn rebuilt_usb() -> Result<()> {
    const DISK: &str = "f243496e97fb36e0fbe2f80ceaa6874e8139ecb2cbe7e297a622530789dfb151";
    const FRAME: &str = "1037428d574d77f1c386527adfc8dd163a2c5edf090c6c166d4b3e49350262ea";
    report("MGMT_RESULT", |out| {
        let scratch = tempfile::tempdir()?;
        let image = scratch.path().join("disk.raw");
        copy_input(Path::new(&env::var("PC_REBUILT")?), &image, 66 << 20)?;
        check(&image, DISK)?;
        let held = File::open(&image)?;
        boot_usb(out, &image, &held, DISK, None)?;
        check(&out.join("pc.ppm"), FRAME)?;
        drop(held);
        scratch.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "passed":true,"physical":false,"source_disk":DISK,"frame":FRAME
            }))?,
        )?;
        Ok(())
    })
}
#[path = "consent.rs"]
mod consent;
pub(super) use consent::observed as observed_consent;

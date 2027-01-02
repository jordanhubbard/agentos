// SPDX-License-Identifier: BSD-2-Clause
//! QMP only drives the private lab keyboard and samples the display.
use super::*;

pub(crate) const ARMED: &str = "8a12efc26dc65bad092a4ab3d84e73757fc67207fffe74d692d6a1564e2a72ea";
const REFUSED: &str = "cef529c5f814eb693cb25c4636914195791e25ec72509798288812d04961d1c0";
const DISK: &str = "bfc28b5468e6bd1f799b31b42d277ce6b1ea287c689ce2bfb8bcbce11ff7c0dc";

fn install(out: &Path, dir: &Path) -> Result<(File, String)> {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    prepare_firmware(dir)?;
    let disk = dir.join("pc.raw");
    copy_input(
        &PathBuf::from(env::var("CONSENT_OUT")?).join("consent.raw"),
        &disk,
        installed_arm::PC_BYTES,
    )?;
    // The writer embeds the pinned input and removes this staged copy.
    let writer = installed_arm::writer(repo, dir, &disk, DISK, true)?;
    let mut held = File::create_new(&disk)?;
    held.set_len(installed_arm::PC_BYTES)?;
    write!(held, "agentOS blank v1 pc99 {DISK}")?;
    held.sync_all()?;
    let mut installer = launch(out, dir, "installer", true)?;
    let start = Instant::now();
    while installer.0.try_wait()?.is_none() {
        ensure!(start.elapsed().as_secs() < 65, "writer timeout");
        sleep(Duration::from_millis(150));
    }
    ensure!(installer.0.wait()?.success());
    drop(installer);
    installed_arm::verify(&held, &disk, DISK)?;
    check(&dir.join("writer.img"), &writer)?;
    fs::remove_file(dir.join("writer.img"))?;
    Ok((held, writer))
}

struct Disk<'a> {
    path: &'a Path,
    held: &'a File,
    pin: &'a str,
}
fn send_keys(call: &mut impl FnMut(Value) -> Result<()>, keys: &[&str]) -> Result<()> {
    for key in keys {
        call(
            json!({"execute":"send-key","arguments":{"keys":[{"type":"qcode","data":key}],"hold-time":80}}),
        )?;
        sleep(Duration::from_millis(280));
    }
    Ok(())
}

fn trial(
    out: &Path,
    installed: &Disk,
    name: &str,
    keys: &[&str],
    delay_ms: u64,
    grant: bool,
) -> Result<Value> {
    let log = out.join(name);
    fs::create_dir(&log)?;
    let tmp = tempfile::tempdir_in("/var/tmp")?;
    let dir = tmp.path();
    prepare_firmware(dir)?;
    let disk = dir.join("pc.raw");
    fs::hard_link(installed.path, &disk)?;
    installed_arm::verify(installed.held, &disk, installed.pin)?;
    let mut vm = launch(&log, dir, "consent", false)?;
    let mut call = monitor(dir, &mut vm, "consent")?;
    let frame = dir.join("frame.ppm");
    let start = Instant::now();
    let mut armed = None;
    let hash = loop {
        ensure!(
            start.elapsed().as_secs() < 45 && vm.0.try_wait()?.is_none(),
            "missing verdict in {name}"
        );
        sleep(Duration::from_millis(180));
        call(json!({"execute":"screendump","arguments":{"filename":frame}}))?;
        let bytes = fs::read(&frame)?;
        let hash = format!("{:x}", Sha256::digest(&bytes));
        if marker(&bytes) || hash == REFUSED {
            ensure!(
                armed.is_some() && grant == marker(&bytes),
                "wrong verdict in {name}"
            );
            fs::write(log.join("verdict.ppm"), bytes)?;
            break hash;
        }
        if armed.is_none() && hash == ARMED {
            armed = Some(Instant::now());
            fs::write(log.join("armed.ppm"), bytes)?;
            sleep(Duration::from_millis(delay_ms));
            send_keys(&mut call, keys)?;
        }
    };
    let elapsed = armed.unwrap().elapsed().as_millis();
    if !grant {
        if keys.is_empty() || delay_ms > 0 {
            ensure!(
                (10_000..=16_000).contains(&elapsed),
                "timer observation {elapsed} ms"
            );
        } else {
            ensure!(elapsed < 5000, "wrong input waited {elapsed} ms");
        }
    }
    if grant {
        ensure!(vm.0.try_wait()?.is_none());
    } else {
        let exit = Instant::now();
        loop {
            if let Some(status) = vm.0.try_wait()? {
                ensure!(status.success());
                break;
            }
            ensure!(exit.elapsed().as_secs() < 8, "refusal failed to shut down");
            sleep(Duration::from_millis(50));
        }
    }
    drop(vm);
    installed_arm::verify(installed.held, &disk, installed.pin)?;
    tmp.close()?;
    println!("{name}: {hash} {elapsed}ms");
    Ok(
        json!({"name":name,"keys":keys,"delay_ms":delay_ms,"marker":grant,"elapsed_ms":elapsed,"verdict":hash}),
    )
}

#[test]
#[ignore = "isolated UEFI boot with emulated USB keyboard"]
fn boot() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let work = tempfile::tempdir_in("/var/tmp")?;
        let (held, writer) = install(out, work.path())?;
        let disk = work.path().join("pc.raw");
        let mut rows = vec![];
        for (name, keys, delay_ms, grant) in [
            ("first", &["f10", "f6"][..], 0, true),
            ("wrong", &["f6"], 0, false),
            ("repeat", &["f10", "f10"], 0, false),
            ("partial", &["f10"], 6000, false),
            ("silent", &[], 0, false),
            ("last", &["f10", "f6"], 0, true),
        ] {
            rows.push(trial(
                out,
                &Disk {
                    path: &disk,
                    held: &held,
                    pin: DISK,
                },
                name,
                keys,
                delay_ms,
                grant,
            )?);
        }
        installed_arm::verify(&held, &disk, DISK)?;
        drop(held);
        work.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"physical":false,"writer":writer,"same_inode":true,"disk":DISK,"armed":ARMED,"trials":rows}),
            )?,
        )?;
        Ok(())
    })
}

#[test]
#[ignore = "private fitted PC image on the same filesystem as /var/tmp"]
fn fitted() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let bytes = env::var("PC99_BYTES")?.parse::<u64>()?;
        let dest = PathBuf::from(env::var("TRANSFER_RAW")?);
        let parent = xtask::media_transfer::private_parent(&dest)?;
        ensure!(
            !dest.try_exists()? && !dest.is_symlink(),
            "PC destination exists"
        );
        let tmp = tempfile::tempdir_in(parent)?;
        let src = tmp.path().join("source.raw");
        copy_input(
            &PathBuf::from(env::var("CONSENT_OUT")?).join("consent.raw"),
            &src,
            installed_arm::PC_BYTES,
        )?;
        check(&src, DISK)?;
        let image = local::fit_setup::prepare_pc(&dest, bytes, &src)?;
        let pin = installed_arm::digest(image.path())?;
        let disk = Disk {
            path: image.path(),
            held: image.as_file(),
            pin: &pin,
        };
        let refused = trial(out, &disk, "wrong", &["f6"], 0, false)?;
        let granted = trial(out, &disk, "grant", &["f10", "f6"], 0, true)?;
        tmp.close()?;
        let file = image.persist_noclobber(&dest)?;
        File::open(parent)?.sync_all()?;
        installed_arm::verify(&file, &dest, &pin)?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(&json!({
                "passed":true,"physical":false,"bytes":bytes,"source":DISK,
                "sha256":pin,"refused":refused,"granted":granted
            }))?,
        )?;
        Ok(())
    })
}

pub(crate) fn observed(out: &Path, channel: &Path, c: &Client, collector: &str) -> Result<Value> {
    let tmp = tempfile::tempdir_in("/var/tmp")?;
    let dir = tmp.path();
    let (held, writer) = install(out, dir)?;
    let disk = dir.join("pc.raw");
    let (rows, observed_ms) = observe_disk(out, dir, channel, c, collector, false)?;
    installed_arm::verify(&held, &disk, DISK)?;
    drop(held);
    tmp.close()?;
    Ok(json!({"writer":writer,"disk":DISK,"frames":rows,"observed_ms":observed_ms}))
}

pub(super) fn observe_disk(
    out: &Path,
    dir: &Path,
    channel: &Path,
    c: &Client,
    collector: &str,
    installed: bool,
) -> Result<(Vec<Value>, u128)> {
    let mut vm = launch(out, dir, "consent", false)?;
    let mut call = monitor(dir, &mut vm, "consent")?;
    let mut armed = None;
    let mut observed_ms = None;
    let rows = relay(
        out,
        dir,
        channel,
        if installed { "usb-runtime" } else { "consent" },
        &mut vm,
        c,
        collector,
        if installed { 3 } else { 2 },
        |vm, n| {
            // relay asks for sample 1 only after decoding sample 0 over SSH,
            // rejecting the wrong collector and pin and checking every pixel.
            if n == 1 {
                let start: Instant = armed.context("no prior screen")?;
                observed_ms = Some(start.elapsed().as_millis());
                ensure!(
                    start.elapsed() < Duration::from_secs(10),
                    "insufficient time for the lab gesture"
                );
                send_keys(&mut call, &["f10", "f6"])?;
            }
            let frame = dir.join(format!("sample-{n}.ppm"));
            let start = Instant::now();
            loop {
                ensure!(
                    start.elapsed().as_secs() < 40 && vm.0.try_wait()?.is_none(),
                    "missing live screen {n}"
                );
                sleep(Duration::from_millis(180));
                call(json!({"execute":"screendump","arguments":{"filename":frame}}))?;
                let bytes = fs::read(&frame)?;
                if n == 0 {
                    ensure!(!marker(&bytes), "unexpected early marker");
                    if format!("{:x}", Sha256::digest(&bytes)) == ARMED {
                        armed = Some(Instant::now());
                        return Ok(frame);
                    }
                } else if marker(&bytes) {
                    if installed && n == 1 && !out.join("pc.ppm").try_exists()? {
                        fs::write(out.join("pc.ppm"), &bytes)?;
                        continue;
                    }
                    return Ok(frame);
                }
            }
        },
    )?;
    ensure!(
        rows[0]["received"]["ppm_sha256"] == ARMED
            && rows[0]["received"]["ppm_sha256"] != rows[1]["received"]["ppm_sha256"]
    );
    Ok((rows, observed_ms.context("missing key timing")?))
}

#[test]
fn replay_observer() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/pc-consent/observer");
    let row: Value = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
    let capture = &row["capture"];
    let collector = row["collector"].as_str().context("collector")?;
    ensure!(
        row["passed"] == true
            && row["physical"] == false
            && row["revoked"] == true
            && collector.len() == 36
            && collector != row["manager"]
            && capture["disk"] == DISK
            && capture["observed_ms"].as_u64().is_some_and(|ms| ms < 10000)
    );
    let frames = capture["frames"].as_array().context("samples")?;
    ensure!(frames.len() == 2);
    for (n, expected) in [
        ARMED,
        "e2afb66a68c9369b15bc9d987c782fd4cabec0be445ef778c9226fa1f3a86ab7",
    ]
    .iter()
    .enumerate()
    {
        ensure!(frames[n]["received"]["boot_id"] == collector);
        ensure!(replay_frame(&dir, "consent", frames, n)? == *expected);
    }
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! Two-member admission with immutable Arm virt media. No installed journal.
use super::*;
pub(super) const DISK_ARGS: [&str; 6] = [
    "-bios",
    "port-boot.bin",
    "-drive",
    "if=none,id=media,format=raw,readonly=on,file=port.raw",
    "-device",
    "virtio-blk-pci,drive=media",
];
const CANDIDATE: &str =
    include_str!("../../../../docs/qualification/jan02/arm-release-disk/candidate.sha256");
pub(super) fn prepare(dir: &Path) -> Result<()> {
    prepare_manager_inputs(dir)?;
    stage_disk(dir)
}
fn stage_disk(dir: &Path) -> Result<()> {
    let root = PathBuf::from(env::var("ARM_DISK_OUT")?);
    for line in CANDIDATE.lines().take(2) {
        let (digest, name) = line.split_once("  ").context("disk pin")?;
        copy_input(&root.join(name), &dir.join(name), 96 << 20)?;
        check(&dir.join(name), digest)?;
    }
    Ok(())
}

pub(super) fn record(out: &Path, profile: &str, pid: u32, boot: &str) -> Result<()> {
    fs::write(
        out.join("launch.json"),
        serde_json::to_vec(&json!({
            "profile":profile,"pid":pid,"manager":boot,"digest":pin(profile)?,
            "argv":installed_pc::cmdline(pid)?
        }))?,
    )?;
    Ok(())
}

#[test]
#[ignore = "two private QEMU boards and both Linux managers"]
fn placement() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let profile = env::var("ARM_DISK_PROFILE")?;
        fs::write(out.join("mode"), "disk-pc")?;
        ensure!(
            matches!(profile.as_str(), "debug" | "release-uart")
                && env::var_os("AOS_TEST_ADDRESS").is_none()
        );
        trial(
            out,
            &profile,
            Some(topology::Trial {
                disk: true,
                paired: true,
                cpu: None,
                clocks: None,
            }),
        )
    })
}

pub(super) fn verify(console: &str, profile: &str, job: &Value, launch: &Value) -> Result<()> {
    let mut argv = vec!["qemu-system-aarch64"];
    argv.extend(target_args(profile));
    argv.extend(DISK_ARGS);
    ensure!(job["arm_pid"].as_u64().is_some_and(|p| p > 1));
    ensure!(
        *launch
            == json!({"profile":profile,"manager":job["boot"],"pid":job["arm_pid"],"digest":pin(profile)?,"argv":argv})
    );
    let (before, after) = console
        .split_once("## Starting application at 0x70000000 ...")
        .context("missing handoff")?;
    ensure!(
        before
            .lines()
            .filter(|l| *l == "AOS payload matched")
            .count()
            == 1
            && console.matches("AOS payload matched").count() == 1
    );
    ensure!(
        console.matches("## Starting application").count() == 1 && !console.contains("refused")
    );
    let bytes = if profile == "debug" { 2831076 } else { 2702500 };
    ensure!(before
        .lines()
        .any(|l| l.starts_with(&format!("{bytes} bytes read in "))));
    if profile == "debug" {
        ensure!(after.contains("AOS node management UART ready"));
    }
    Ok(())
}

fn evaluate_disk(root: &Path) -> Result<Value> {
    let order = [
        "debug",
        "release-uart",
        "release-uart",
        "debug",
        "release-uart",
        "debug",
        "debug",
        "release-uart",
    ];
    let report = topology::series_for(root, false, &["disk-pc"; 8], Some(&order))?;
    summarize(report, &order, ["debug", "release-uart"])
}

pub(super) fn summarize(mut report: Value, order: &[&str; 8], labels: [&str; 2]) -> Result<Value> {
    let mut passes = [0; 2];
    let mut min = [u64::MAX; 2];
    let mut max = [0; 2];
    for (i, profile) in order.iter().enumerate() {
        let arm = labels
            .iter()
            .position(|s| s == profile)
            .context("unknown treatment")?;
        let row = &mut report["rows"][i];
        row["profile"] = json!(profile);
        passes[arm] += usize::from(row["passed"] == true);
        min[arm] = min[arm].min(row["after"].as_u64().context("count")?);
        let elapsed = row["elapsed_ns"].as_u64().context("elapsed")?;
        ensure!(elapsed > 0);
        max[arm] = max[arm].max(elapsed);
    }
    Ok(
        json!({"order":labels,"passes":passes,"min_after":min,"max_elapsed_ns":max,
        "rows":report["rows"],"passed":passes[1]==4 && min[1]>min[0] && max[1]<=max[0]}),
    )
}

#[test]
#[ignore = "eight paired boots"]
fn screen() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let report = evaluate_disk(&root)?;
    fs::write(
        root.join("screen.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    ensure!(report["passed"] == true, "paired disk screen missed");
    Ok(())
}

#[test]
fn replay_disk_pair() -> Result<()> {
    let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/arm-release-disk/live");
    let summary = evaluate_disk(&archive)?;
    ensure!(summary == serde_json::from_slice::<Value>(&fs::read(archive.join("screen.json"))?)?);
    ensure!(
        fs::read_to_string(archive.join("series.rc"))?
            == if summary["passed"] == true {
                "0\n"
            } else {
                "2\n"
            }
    );
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    copy_period_archive(&archive, root)?;
    ensure!(evaluate_disk(root)? == summary);
    for (name, profile) in [("1-debug", "debug"), ("2-release-uart", "release-uart")] {
        let dir = root.join(name);
        let read = |file: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(file))?)?)
        };
        let job = read("arm-submission.json")?;
        let launch = read("launch.json")?;
        let console = String::from_utf8(read_gzip_64k(&dir, "console.gz")?)?;
        for bad in [
            console.replace("AOS payload matched", "AOS hash refused"),
            console.replace(
                "AOS payload matched",
                "AOS payload matched\nAOS payload matched",
            ),
            console.replace("bytes read in", "bytes omitted"),
            console.replace("0x70000000", "0x70000004"),
        ] {
            ensure!(verify(&bad, profile, &job, &launch).is_err());
        }
        let mut wrong = launch.clone();
        wrong["argv"] = json!(["qemu-system-aarch64", "-device", LOADER]);
        ensure!(verify(&console, profile, &job, &wrong).is_err());
        let mut wrong = launch;
        wrong["digest"] = json!(pin(if profile == "debug" {
            "release-uart"
        } else {
            "debug"
        })?);
        ensure!(verify(&console, profile, &job, &wrong).is_err());
        let pc = dir.join("reconciled.json");
        let original = fs::read(&pc)?;
        let mut wrong = read("reconciled.json")?;
        wrong["receipt"]["challenge"] = json!(0);
        fs::write(&pc, serde_json::to_vec(&wrong)?)?;
        ensure!(evaluate_disk(root).is_err());
        fs::write(pc, original)?;
    }
    ensure!(evaluate_disk(root)? == summary);
    Ok(())
}

#[test]
#[ignore = "disposable U-Boot fault boots"]
fn refusals() -> Result<()> {
    report("MGMT_RESULT", |out| {
        for (name, reason, size) in [
            ("changed", "AOS hash refused", 2702500),
            ("extended", "AOS length refused", 2702501),
            ("debug", "AOS length refused", 2702501),
        ] {
            let tmp = tempfile::tempdir()?;
            let dir = tmp.path();
            stage_disk(dir)?;
            let fat = "port.raw@@1048576";
            ok(Command::new("mcopy")
                .current_dir(dir)
                .args(["-i", fat, "::agentos.img", "payload"])
                .output()?)?;
            let file = dir.join("payload");
            check(&file, pin("release-uart")?)?;
            let mut data = fs::read(&file)?;
            match name {
                "changed" => data[0] ^= 1,
                "extended" => data.push(0),
                _ => {
                    let stock = dir.join("debug");
                    copy_input(
                        &Path::new(&env::var("ARM_PERIOD_OUT")?).join("stock/port.img"),
                        &stock,
                        3 << 20,
                    )?;
                    check(&stock, pin("debug")?)?;
                    data = fs::read(stock)?;
                }
            }
            fs::write(&file, data)?;
            ok(Command::new("mcopy")
                .current_dir(dir)
                .args(["-o", "-i", fat, "payload", "::agentos.img"])
                .output()?)?;
            let log = out.join(format!("{name}.serial"));
            let mut machine=vm(Command::new("qemu-system-aarch64").current_dir(dir)
                .args("-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none -serial stdio".split_whitespace())
                .args(DISK_ARGS),&log)?;
            let start = Instant::now();
            loop {
                ensure!(
                    machine.0.try_wait()?.is_none() && start.elapsed().as_secs() < 20,
                    "missing {name} U-Boot prompt"
                );
                let text = fs::read_to_string(&log)?;
                if text.contains("\n=> ") {
                    break;
                }
                sleep(Duration::from_millis(50));
            }
            drop(machine);
            let text = fs::read_to_string(log)?;
            let (prefix, end) = text.split_once(reason).context("wrong refusal")?;
            ensure!(
                prefix.contains("U-Boot 2024.07")
                    && prefix.contains(&format!("\n{size} bytes read in "))
                    && end.trim() == "=>"
                    && text.matches(" bytes read in ").count() == 1
                    && !text.contains("AOS payload matched")
                    && !text.contains("Starting application")
            );
            tmp.close()?;
        }
        fs::write(
            out.join("result.json"),
            serde_json::to_vec(
                &json!({"passed":true,"physical":false,"cases":["changed","extended","debug"]}),
            )?,
        )?;
        Ok(())
    })
}

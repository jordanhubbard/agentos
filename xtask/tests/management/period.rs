// SPDX-License-Identifier: BSD-2-Clause
//! Host-only screen. The direct loader never supplies an installed disk.
use super::*;
use anyhow::Context;
use serde_json::Value;
const ID: &str = "0123456789abcdef0123456789abcdef";

fn pin(profile: &str) -> Result<&'static str> {
    Ok(match profile {
        "stock" | "debug" | "stores" | "set-a" | "set-b" | "tcg-single" | "tcg-multi"
        | "util-0" | "util-1024" => {
            "981323a19b10e8f4d637299729651d3fcf945cfb6711970c2212b44705122436"
        }
        "release-uart" => "0ac7cfad488895f20e453b119532813268cb2f2e8f7e4c34d1852a31b0dc8309",
        "release" => "f6f9ab141bd618ed5fb34db2bb49cfc8e454f026dfde936b4aff93b630a4ab0a",
        "uart" => "be52cc6e0a2c65dc4f896ff8ae8445d52f7febb7c1608422b360079c3bce59c4",
        "half" => "f05f4c05c13b272250312fe086ec6643208cfaf9323cb5d61f3dd370b3bc285e",
        "burst" => "34d9a6aabfd0218e89c2fa67b9d62858e48ba32704ea51320b802ddaa05aeecd",
        _ => anyhow::bail!("unknown Arm period"),
    })
}

#[test]
#[ignore = "requires private KVM management VM and direct-loader Arm image"]
fn placement() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let profile = env::var("ARM_PERIOD_PROFILE")?;
        trial(out, &profile, None)
    })
}

#[path = "period/fixed.rs"]
mod fixed;

#[path = "period/disk.rs"]
mod disk;

#[path = "period/clock.rs"]
mod clock;

#[path = "period/stores.rs"]
mod stores;

#[path = "period/topology.rs"]
mod topology;

const LOADER: &str = "loader,file=port.img,addr=0x70000000,cpu-num=0,force-raw=on";

fn target_args(profile: &str) -> Vec<&'static str> {
    let accel = match profile {
        "tcg-multi" | "util-0" | "util-1024" => "tcg,thread=multi",
        "tcg-single" => Tcg::Single.accel(),
        _ => Tcg::Default.accel(),
    };
    "-machine virt,virtualization=on,secure=off,highmem=off -name debug-threads=on -cpu cortex-a57 -accel"
        .split_whitespace().chain([accel])
        .chain("-m 2G -smp 1 -nodefaults -display none -monitor none -serial unix:arm-runtime/channel -chardev socket,id=ctrl,path=arm-runtime/control,logfile=control.tx -serial chardev:ctrl".split_whitespace())
        .collect()
}

fn verify_threads(dir: &Path, profile: &str, job: &Value) -> Result<()> {
    let launch: Value = serde_json::from_slice(&fs::read(dir.join("threads.json"))?)?;
    let mut argv = vec!["qemu-system-aarch64"];
    argv.extend(target_args(profile));
    argv.extend(["-device", LOADER]);
    ensure!(
        launch == json!({"pid":job["arm_pid"],"argv":argv}),
        "different Arm launcher"
    );
    let name = if profile == "tcg-single" {
        "ALL CPUs/TCG"
    } else {
        "CPU 0/TCG"
    };
    for sample in ["before", "after"] {
        ensure!(job[sample]["thread"] == name, "unexpected TCG thread");
    }
    Ok(())
}

fn trial(out: &Path, profile: &str, topology: Option<topology::Trial>) -> Result<()> {
    let disk = topology.is_some_and(|t| t.disk);
    let paired = topology.is_some_and(|t| t.paired);
    let digest = pin(profile)?;
    let mask = fixed::mask(profile);
    if mask.is_some() {
        ensure!(
            topology.is_none() && topology::affinity("/proc/thread-self/status")? == fixed::MANAGER,
            "fixed manager requires taskset -c 0,2,4,6"
        );
    }
    let source = PathBuf::from(env::var("ARM_PERIOD_OUT")?)
        .join(if mask.is_some() || matches!(profile, "debug" | "stores") {
            "stock"
        } else {
            profile
        })
        .join("port.img");
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let image = dir.join("port.img");
    copy_input(&source, &image, 3 << 20)?;
    check(&image, digest)?;
    if disk {
        if profile == "release-uart" {
            disk::prepare(dir)?;
        } else {
            prepare_inputs(dir)?;
        }
        ok(Command::new("mcopy")
            .current_dir(dir)
            .args(["-i", "port.raw@@1048576", "::agentos.img", "extracted"])
            .output()?)?;
        check(&dir.join("extracted"), digest)?;
    } else {
        prepare_manager_inputs(dir)?;
    }
    if paired {
        let pc = dir.join("installed.raw");
        copy_input(
            Path::new(&env::var("PC99_ADMIT_DISK")?),
            &pc,
            installed_arm::PC_BYTES,
        )?;
        check(&pc, installed_pc::DISK)?;
    }
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let (mut admin, c, _, _) = start_manager(repo, out, dir, "arm-runtime", "arm-installer")?;
    let boot = management_boot(&c)?;
    let restricted = topology.and_then(|t| t.cpu).map(|cpu| cpu.to_string());
    let mut cmd = match mask
        .or(restricted.as_deref())
        .or_else(|| topology.and_then(|t| t.clocks).map(clock::Set::mask))
    {
        Some(cpu) => {
            let mut restricted = Command::new("taskset");
            restricted.args(["--cpu-list", cpu]);
            if let Some(min) = fixed::minimum(profile) {
                restricted.args(["uclampset", "-m", &min.to_string(), "-M", "1024"]);
            }
            restricted.arg("qemu-system-aarch64");
            restricted
        }
        None => Command::new("qemu-system-aarch64"),
    };
    cmd.current_dir(dir).args(target_args(profile));
    if profile == "stores" {
        ensure!(topology.is_none());
        let probe = PathBuf::from(env::var("ARM_PROBE_WORK")?).join("stores.so");
        copy_input(&probe, &dir.join("stores.so"), 1 << 20)?;
        cmd.args(["-plugin", "./stores.so"]);
    }
    if disk {
        cmd.args(disk::DISK_ARGS);
    } else {
        cmd.args(["-device", LOADER]);
    }
    let mut target = vm(&mut cmd, &out.join("target.qemu"))?;
    let pid = target.0.id();
    if !disk && matches!(profile, "debug" | "release" | "release-uart") {
        // Release has no debug output. Give all arms the same delay.
        // Only the six validated frames can establish progress.
        sleep(Duration::from_secs(1));
        ensure!(target.0.try_wait()?.is_none());
    } else {
        let start = Instant::now();
        loop {
            let text = c.command("if test -f /run/target; then cat /run/target; fi")?;
            let marker = if profile == "release-uart" {
                "## Starting application at 0x70000000 ..."
            } else {
                "AOS node management UART ready"
            };
            if text.contains(marker) {
                ensure!(text.matches("AOS payload matched").count() == usize::from(disk));
                fs::write(out.join("console"), text)?;
                break;
            }
            ensure!(target.0.try_wait()?.is_none() && start.elapsed().as_secs() < 30);
            sleep(Duration::from_millis(100));
        }
    }
    if matches!(profile, "tcg-single" | "tcg-multi") || fixed::minimum(profile).is_some() {
        fs::write(
            out.join("threads.json"),
            serde_json::to_vec(&json!({
                "pid":pid, "argv":installed_pc::cmdline(pid)?
            }))?,
        )?;
    }
    let single = || -> Result<()> {
        let call = |op: &str, id: &str| -> Result<Output> {
            Ok(Command::new(env!("CARGO_BIN_EXE_agentos-place"))
                .env_remove("MGMT_JOURNAL")
                .arg(op)
                .env("MGMT_MANAGER", &boot)
                .env("MGMT_REQUEST", id)
                .env(
                    "MGMT_POOL",
                    json!([addressed::member(None, &c, &boot)]).to_string(),
                )
                .output()?)
        };
        let job = installed_pair::submit_arm(
            out,
            &boot,
            pid,
            || call("arm-progress", ID),
            |id| call("arm-reconcile", id),
        )?;
        fs::write(out.join("placement.json"), ok(job)?)?;
        let inspection = ok(call("arm-reconcile", ID)?)?;
        fs::write(out.join("inspection.json"), inspection)?;

        Ok(())
    };
    let mut launch = || -> Result<()> {
        if paired {
            installed_pc::run_pc(
                repo,
                out,
                dir,
                &c,
                &mut target,
                installed_pc::Scenario::Both,
                None,
                None,
            )?;
            Ok(())
        } else {
            single()
        }
    };
    if disk && matches!(profile, "debug" | "release-uart") {
        disk::record(out, profile, pid, &boot)?;
    } else if topology.is_none() {
        fs::write(
            out.join("launch.json"),
            serde_json::to_vec(&json!({
                "manager":boot,"arm_pid":pid,"profile":profile,"digest":digest
            }))?,
        )?;
    }
    let result = if mask.is_some() {
        fixed::capture(out, admin.0.id(), pid, &boot, profile, launch)
    } else if let Some(t) = topology {
        topology::observe(out, dir, pid, t, launch)
    } else {
        launch()
    };
    let wire = fs::read(dir.join("control.tx"))?;
    fs::write(out.join("control.tx"), &wire)?;
    if profile == "stores" {
        copy_input(&dir.join("stores.txt"), &out.join("stores.txt"), 16 << 20)?;
    }
    result?;
    ensure!(admin.0.try_wait()?.is_none() && target.0.try_wait()?.is_none());
    ensure!(fs::read(dir.join("control.tx"))? == wire);
    drop(target);
    drop(admin);
    tmp.close()?;
    let row = if paired {
        topology::paired_result(out)?
    } else {
        measurement(out, profile)?
    };
    fs::write(out.join("result.json"), serde_json::to_vec_pretty(&row)?)?;
    Ok(())
}

fn measurement(dir: &Path, profile: &str) -> Result<Value> {
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?) };
    let submission = read("arm-submission.json")?;
    let job = read("placement.json")?;
    let receipt = &job["receipt"];
    let boot = job["manager"].as_str().context("manager")?;
    ensure!(job["job"] == "arm-progress" && job["members"] == 1 && receipt["request"] == ID);
    ensure!(receipt["epoch"] == 2 && receipt["retired"] == 1 && receipt["seq"] == 6);
    ensure!(
        submission["boot"] == boot
            && submission["status"] == 0
            && submission["stdout_bytes"] == fs::metadata(dir.join("placement.json"))?.len()
            && submission["diagnostic"]
                == format!("Arm submission MGMT_MANAGER={boot} MGMT_REQUEST={ID}\n")
    );
    ensure!(
        read("inspection.json")?
            == json!({"manager":boot,"job":"arm-reconcile","members":1,"receipt":receipt})
    );
    let wire = fs::read(dir.join("control.tx"))?;
    ensure!(wire.len() == 6 * 39);
    primary::verify_progress(dir, &wire)?;
    Ok(
        json!({"passed":true,"manager":boot,"profile":profile,"digest":pin(profile)?,
        "before":receipt["before"],"after":receipt["after"],"elapsed_ns":submission["elapsed_ns"],"physical":false}),
    )
}

fn rejected(dir: &Path, profile: &str, id: &str, rc: &str, result: &Value) -> Result<Value> {
    let read =
        |name: &str| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?) };
    let counts = short::counts(&fs::read(dir.join("control.tx"))?)?;
    let job = read("arm-submission.json")?;
    let refusal = read("arm-refusal.json")?;
    let boot = job["boot"].as_str().context("manager")?;
    let text = job["diagnostic"].as_str().context("short submission")?;
    let reason = format!(
        "(short before={} after={}) interval_ns=",
        counts[2], counts[3]
    );
    ensure!(
        rc == "101\n"
            && result["passed"] == false
            && refusal["request"] == id
            && job["boot"] == refusal["boot"]
    );
    let interval = text
        .split_once(&reason)
        .context("counter mismatch")?
        .1
        .lines()
        .next()
        .context("interval")?
        .parse::<u64>()?;
    ensure!((500_000_000..10_000_000_000).contains(&interval));
    ensure!(result["error"] == format!("exit status: 1 {text}"));
    ensure!(text.starts_with(&format!(
        "Arm submission MGMT_MANAGER={boot} MGMT_REQUEST={id}\n"
    )));
    let detail = format!("{reason}{interval}\n");
    for r in [&job, &refusal] {
        ensure!(
            r["status"] == 1
                && r["stdout_bytes"] == 0
                && r["diagnostic"]
                    .as_str()
                    .context("diagnostic")?
                    .contains(&detail)
        );
    }
    Ok(
        json!({"profile":profile,"manager":job["boot"],"passed":false,"before":counts[2],"after":counts[3],"elapsed_ns":job["elapsed_ns"]}),
    )
}

fn evaluate(root: &Path, candidate: &str) -> Result<Value> {
    let profiles: &[&str] = match candidate {
        "burst" => &["stock", "burst"],
        "uart" => &["stock", "uart"],
        "half" => &["stock", "half"],
        "set-b" => &["set-a", "set-b"],
        "tcg-single" => &["tcg-multi", "tcg-single"],
        "util-1024" => &["util-0", "util-1024"],
        "stores" => &["stock", "stores"],
        "release" => &["debug", "release"],
        "release-uart" => &["debug", "release", "release-uart"],
        _ => anyhow::bail!("unknown candidate"),
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut rows = vec![];
    let mut min = vec![u64::MAX; profiles.len()];
    let mut max = vec![0; profiles.len()];
    let mut passes = vec![0; profiles.len()];
    let order: &[usize] = if candidate == "release-uart" {
        &[0, 1, 2, 2, 1, 0, 1, 2, 0, 0, 2, 1]
    } else {
        &[0, 1, 1, 0, 1, 0, 0, 1]
    };
    for (index, &arm) in order.iter().enumerate() {
        let profile = profiles[arm];
        let name = format!("{}-{profile}", index + 1);
        let dir = root.join(&name);
        let rc = fs::read_to_string(root.join(format!("{name}.rc")))?;
        let read = |name: &str| -> Result<Value> {
            Ok(serde_json::from_slice(&fs::read(dir.join(name))?)?)
        };
        let result = read("result.json")?;
        let mut row = if rc == "0\n" {
            let m = measurement(&dir, profile)?;
            ensure!(m == result);
            passes[arm] += 1;
            m
        } else {
            rejected(&dir, profile, ID, &rc, &result)?
        };
        let manager = row["manager"].as_str().context("manager")?;
        // Legacy burst/release captures predate the launch record.
        if matches!(
            candidate,
            "release-uart" | "uart" | "half" | "stores" | "set-b" | "tcg-single" | "util-1024"
        ) || dir.join("launch.json").try_exists()?
        {
            let submission = read("arm-submission.json")?;
            if fixed::mask(profile).is_some() {
                fixed::verify(&dir, profile, &submission)?;
            }
            if matches!(candidate, "tcg-single" | "util-1024") {
                verify_threads(&dir, profile, &submission)?;
            }
            let pid = submission["arm_pid"].as_u64().context("Arm PID")?;
            ensure!(
                pid > 1
                    && read("launch.json")?
                        == json!({"manager":manager,"arm_pid":pid,"profile":profile,"digest":pin(profile)?}),
                "mismatched launch in {name}"
            );
        }
        ensure!(manager.len() == 36 && seen.insert(manager.to_owned()));
        ensure!(row["elapsed_ns"].as_u64().context("elapsed")? > 0);
        min[arm] = min[arm].min(row["after"].as_u64().context("after")?);
        max[arm] = max[arm].max(row["elapsed_ns"].as_u64().context("elapsed")?);
        if profile == "stores" {
            row["stores"] = stores::report(&dir)?;
        } else if matches!(candidate, "release-uart" | "stores") || fixed::mask(profile).is_some() {
            ensure!(
                !dir.join("stores.txt").try_exists()? && !dir.join("stores.txt.gz").try_exists()?
            );
        }
        rows.push(row);
    }
    let mut summary =
        json!({"rows":rows,"order":profiles,"passes":passes,"min_after":min,"max_elapsed_ns":max});
    if candidate == "release-uart" {
        summary["passed"] = json!(
            passes[2] == 4
                && min[2] > min[0]
                && min[2] >= min[1]
                && max[2] <= max[0]
                && max[2] <= max[1]
        );
    } else if candidate != "stores" {
        summary["passed"] = json!(passes[1] == 4 && min[1] > min[0] && max[1] <= max[0]);
    }
    Ok(summary)
}

#[test]
#[ignore = "requires fresh period runs"]
fn screen() -> Result<()> {
    let root = PathBuf::from(env::var("MGMT_RESULT")?);
    let result = evaluate(&root, &env::var("ARM_PERIOD_CANDIDATE")?)?;
    fs::write(
        root.join("screen.json"),
        serde_json::to_vec_pretty(&result)?,
    )?;
    ensure!(result["passed"] == true, "period screen missed");
    Ok(())
}

#[test]
fn replay_progress_series() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-progress-period");
    for candidate in ["burst", "release"] {
        let dir = base.join(candidate);
        let report = evaluate(&dir, candidate)?;
        ensure!(report == serde_json::from_slice::<Value>(&fs::read(dir.join("screen.json"))?)?);
        ensure!(report["passed"] == false && fs::read_to_string(dir.join("series.rc"))? == "2\n");
        ensure!(evaluate(
            &dir,
            if candidate == "burst" {
                "release"
            } else {
                "burst"
            }
        )
        .is_err());
    }
    // Corrupt a frame and repair its XOR. The receipt must still disagree.
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path();
    let stock = base.join("burst/1-stock");
    for name in [
        "placement.json",
        "inspection.json",
        "arm-submission.json",
        "control.tx",
    ] {
        fs::copy(stock.join(name), dir.join(name))?;
    }
    measurement(dir, "stock")?;
    let mut wire = fs::read(dir.join("control.tx"))?;
    wire[3 * 39 + 6] ^= 1;
    wire[3 * 39 + 38] ^= 1;
    fs::write(dir.join("control.tx"), wire)?;
    ensure!(measurement(dir, "stock").is_err());
    Ok(())
}

#[test]
fn replay_half_period_launches() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-progress-half/live");
    let report = evaluate(&base, "half")?;
    ensure!(report == serde_json::from_slice::<Value>(&fs::read(base.join("screen.json"))?)?);
    ensure!(report["passed"] == false && fs::read_to_string(base.join("series.rc"))? == "2\n");
    // The first candidate was refused. Its profile cannot be inferred
    // from a completion receipt. Challenge the launch evidence itself.
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    copy_period_archive(&base, root)?;
    ensure!(evaluate(root, "half")? == report && report["rows"][1]["passed"] == false);
    let path = root.join("2-half/launch.json");
    let launch: Value = serde_json::from_slice(&fs::read(&path)?)?;
    for (key, value) in [
        ("digest", json!(pin("stock")?)),
        ("profile", json!("stock")),
        ("manager", report["rows"][0]["manager"].clone()),
        ("arm_pid", json!(1)),
    ] {
        let mut altered = launch.clone();
        altered[key] = value;
        fs::write(&path, serde_json::to_vec(&altered)?)?;
        ensure!(evaluate(root, "half").is_err(), "accepted changed {key}");
    }
    fs::remove_file(path)?;
    ensure!(evaluate(root, "half").is_err());
    Ok(())
}

#[test]
fn replay_uart_period_launches() -> Result<()> {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/arm-uart-period");
    let mut boots = std::collections::BTreeSet::new();
    for (name, passed, counts, rc) in [
        ("live", false, [4, 2], "2\n"),
        ("repeat", true, [4, 4], "0\n"),
    ] {
        let base = root.join(name);
        let report = evaluate(&base, "uart")?;
        ensure!(report == serde_json::from_slice::<Value>(&fs::read(base.join("screen.json"))?)?);
        ensure!(report["passed"] == passed && report["passes"] == json!(counts));
        ensure!(fs::read_to_string(root.join(format!("{name}.rc")))? == rc);
        for row in report["rows"].as_array().context("UART rows")? {
            ensure!(boots.insert(row["manager"].as_str().context("manager")?.to_owned()));
        }
    }
    ensure!(boots.len() == 16);
    Ok(())
}

#[test]
fn replay_tcg_threads() -> Result<()> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/arm-tcg-threads/live");
    let summary = evaluate(&root, "tcg-single")?;
    let read = |path: PathBuf| -> Result<Value> { Ok(serde_json::from_slice(&fs::read(path)?)?) };
    ensure!(summary == read(root.join("screen.json"))?);
    let rc = fs::read_to_string(root.join("series.rc"))?;
    ensure!(
        rc == if summary["passed"] == true {
            "0\n"
        } else {
            "2\n"
        }
    );
    for (name, profile, other) in [
        ("1-tcg-multi", "tcg-multi", "tcg-single"),
        ("2-tcg-single", "tcg-single", "tcg-multi"),
    ] {
        let dir = root.join(name);
        let job = read(dir.join("arm-submission.json"))?;
        verify_threads(&dir, profile, &job)?;
        ensure!(verify_threads(&dir, other, &job).is_err());
        for phase in ["before", "after"] {
            let mut wrong = job.clone();
            wrong[phase]["thread"] = json!("unobserved");
            ensure!(verify_threads(&dir, profile, &wrong).is_err());
        }
        let tmp = tempfile::tempdir()?;
        let argv = read(dir.join("threads.json"))?;
        for key in ["/pid", "/argv/8", "/argv/13", "/argv/25"] {
            let mut wrong = argv.clone();
            *wrong.pointer_mut(key).context("argv field")? = Value::Null;
            fs::write(tmp.path().join("threads.json"), serde_json::to_vec(&wrong)?)?;
            ensure!(verify_threads(tmp.path(), profile, &job).is_err());
        }
    }
    Ok(())
}
fn copy_period_archive(base: &Path, root: &Path) -> Result<()> {
    for entry in fs::read_dir(&base)? {
        let entry = entry?;
        let dest = root.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            fs::create_dir(&dest)?;
            for record in fs::read_dir(entry.path())? {
                let record = record?;
                fs::copy(record.path(), dest.join(record.file_name()))?;
            }
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

#[test]
fn replay_release_uart() -> Result<()> {
    let archive = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan02/arm-release-uart/live");
    let report = evaluate(&archive, "release-uart")?;
    ensure!(report == serde_json::from_slice::<Value>(&fs::read(archive.join("screen.json"))?)?);
    let expected = if report["passed"] == true {
        "0\n"
    } else {
        "2\n"
    };
    ensure!(fs::read_to_string(archive.join("series.rc"))? == expected);
    let scratch = tempfile::tempdir()?;
    let root = scratch.path();
    copy_period_archive(&archive, root)?;
    ensure!(evaluate(root, "release-uart")? == report);
    for (index, other) in [(1, "release"), (2, "release-uart"), (3, "debug")] {
        let row = &report["rows"][index - 1];
        let profile = row["profile"].as_str().context("profile")?;
        let path = root.join(format!("{index}-{profile}/launch.json"));
        let original = fs::read(&path)?;
        let mut launch: Value = serde_json::from_slice(&original)?;
        launch["digest"] = json!(pin(other)?);
        fs::write(&path, serde_json::to_vec(&launch)?)?;
        ensure!(evaluate(root, "release-uart").is_err());
        fs::remove_file(&path)?;
        ensure!(evaluate(root, "release-uart").is_err());
        fs::write(&path, original)?;
    }
    ensure!(evaluate(root, "release-uart")? == report);
    Ok(())
}

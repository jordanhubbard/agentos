// SPDX-License-Identifier: BSD-2-Clause
//! Reconcile sampled host placement with each paired guest timing series.
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

fn verify_threads(log: &str, sample: &str, cpu: &str, minimum: &str) -> Result<()> {
    let mut pids = log
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid = pids.next().context("missing QEMU pid")?.parse::<u32>()?;
    ensure!(pid > 1 && pids.next().is_none(), "ambiguous QEMU pid");
    let mut tasks = BTreeSet::new();
    let mut lines = sample.lines();
    lines.next().context("missing sample time")?;
    while let Some(tid) = lines.next() {
        ensure!(tasks.insert(tid.parse::<u32>()?), "duplicate thread");
        for (key, value) in [
            ("Name", "qemu-system-aar"),
            ("Cpus_allowed_list", cpu),
            ("effective uclamp.min", minimum),
            ("effective uclamp.max", "1024"),
            ("policy", "0"),
            ("prio", "120"),
        ] {
            let (field, observed) = lines
                .next()
                .and_then(|s| s.split_once(':'))
                .context("short placement sample")?;
            ensure!(
                field.trim() == key && observed.trim() == value,
                "unexpected {key}"
            );
        }
    }
    ensure!(
        tasks.len() == 3 && tasks.contains(&pid),
        "wrong thread group sample"
    );
    Ok(())
}

#[test]
fn paired_placement_receipts() -> Result<()> {
    let archive = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24");
    let dir = archive.join("trace-placement");
    let image = fs::read_to_string(archive.join("trace-deadline/live.image"))?;
    let data = fs::read_to_string(dir.join("data.jsonl"))?;
    let mut rows = data.lines().map(serde_json::from_str::<Value>);
    let temp = private_dir().tempdir()?;
    let mut seen = BTreeSet::new();
    for run in "e1 p1 h1 p2 h2 e2 h3 e3 p3 u1 u2 u3".split_whitespace() {
        let path = |ext: &str| dir.join(format!("{run}.{ext}"));
        assert_eq!(fs::read_to_string(path("sha256"))?, image);
        let mut raw = String::new();
        GzDecoder::new(File::open(path("log.gz"))?)
            .take(8 * 1024 * 1024 + 1)
            .read_to_string(&mut raw)?;
        let threads = fs::read_to_string(path("thread"))?;
        let (cpu, minimum) = match run.as_bytes()[0] {
            b'e' => ("28", "0"),
            b'p' => ("8", "0"),
            b'h' => ("8", "1024"),
            b'u' => ("28", "1024"),
            _ => unreachable!(),
        };
        verify_threads(&raw, &threads, cpu, minimum)?;
        assert!(verify_threads(&raw, &threads, "0", minimum).is_err());
        assert!(verify_threads(&raw, &threads, cpu, "512").is_err());
        assert!(verify_threads(&raw, &format!("{threads}{threads}"), cpu, minimum).is_err());
        assert!(verify_threads(
            &raw.replace("QEMU pid=", "QEMU pid=1\n"),
            &threads,
            cpu,
            minimum
        )
        .is_err());
        fs::write(temp.path().join("1.log"), &raw)?;
        fs::copy(path("rc"), temp.path().join("1.rc"))?;
        let boot = read_boot(temp.path(), 1, &mut seen, Profile::Paired);
        if matches!(run, "u1" | "u2") {
            let (generation, ticks) = if run == "u1" {
                (24, 96862445)
            } else {
                (4, 87564604)
            };
            assert_eq!(fs::read_to_string(path("rc"))?.trim(), "2");
            let error = boot.unwrap_err().to_string();
            assert!(error.contains(&format!("generation={generation},")));
            assert!(error.contains(&format!("total_ticks={ticks},")));
            continue;
        }
        let report = boot?;
        for k in [
            "functional",
            "pressure_verified",
            "authority_verified",
            "schedule_verified",
        ] {
            assert_eq!(report[k], true, "{run} {k}");
        }
        for k in ["publication", "batch", "combined"] {
            let mut actual = report[k].clone();
            actual["run"] = json!(run);
            let normalized: Value = serde_json::from_slice(&serde_json::to_vec(&actual)?)?;
            assert_eq!(
                rows.next().context("missing measurement")??,
                normalized,
                "{run} {k}"
            );
        }
    }
    assert_eq!(seen.len(), 10);
    assert!(rows.next().is_none());
    Ok(())
}

// The plugin reads its own affinity at install and vCPU initialization.
// Cross-check independent Linux thread snapshots while QEMU is running.
fn verify_split(log: &str, mode: &str, startup: &str, samples: &str) -> Result<[u64; 2]> {
    let header = log
        .split_once("=== Serial output ===\n")
        .context("missing serial")?
        .0;
    let one = |prefix: &str| -> Result<&str> {
        let mut matches = header.lines().filter_map(|line| line.strip_prefix(prefix));
        let value = matches.next().context("missing launcher field")?;
        ensure!(matches.next().is_none());
        Ok(value)
    };
    ensure!(one("[xtask:test] diagnostic TCG placement ")? == mode);
    let pid = one("[xtask:test] QEMU pid=")?.parse::<u32>()?;
    ensure!(pid > 1);
    let expected = match mode {
        "shared" => [("1", "1", "4,6"), ("1", "1", "4,6")],
        "split" => [("0", "1", "6"), ("1", "0", "4")],
        _ => bail!("unknown placement"),
    };
    let mut ids = [0; 2];
    let mut rows = startup.lines();
    for (i, role) in ["main", "vcpu"].into_iter().enumerate() {
        let fields: Vec<_> = rows.next().context("missing startup")?.split(',').collect();
        let [name, process, tid, cpu4, cpu6, current] = fields[..] else {
            bail!("bad startup row")
        };
        ids[i] = tid.parse::<u32>()?;
        ensure!(name == role && process.parse::<u32>()? == pid && ids[i] > 1);
        ensure!((cpu4, cpu6) == (expected[i].0, expected[i].1));
        ensure!(expected[i].2.split(',').any(|cpu| cpu == current));
    }
    ensure!(ids[0] == pid && ids[1] != pid && rows.next().is_none());
    let mut last = [[0u64; 3]; 2];
    let mut initial = [0; 2];
    let mut rows = samples.lines();
    for n in 1..=3 {
        for i in 0..2 {
            let fields: Vec<_> = rows
                .next()
                .context("missing thread")?
                .split_whitespace()
                .collect();
            let [seq, process, tid, mask, run, wait, slices] = fields[..] else {
                bail!("bad schedstat")
            };
            ensure!(
                seq.parse::<usize>()? == n
                    && process.parse::<u32>()? == pid
                    && tid.parse::<u32>()? == ids[i]
                    && mask == expected[i].2
            );
            let now = [run.parse()?, wait.parse()?, slices.parse()?];
            ensure!(now.iter().zip(last[i]).all(|(new, prior)| *new >= prior));
            last[i] = now;
            if n == 1 {
                initial[i] = now[1];
            }
        }
    }
    ensure!(rows.next().is_none());
    Ok([last[0][1] - initial[0], last[1][1] - initial[1]])
}

#[test]
fn replay_split_placement() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-split");
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    for id in [
        "shared-1", "split-1", "split-2", "shared-2", "shared-3", "split-3",
    ] {
        let mode = id.split_once('-').unwrap().0;
        let failed = id == "split-3";
        let raw = calls::read_boot_log(&dir, id, if failed { 2 } else { 0 })?;
        let startup = fs::read_to_string(dir.join(format!("{id}.csv")))?;
        let samples = fs::read_to_string(dir.join(format!("{id}.sched")))?;
        let wait = verify_split(&raw, mode, &startup, &samples)?;
        let other = if mode == "shared" { "split" } else { "shared" };
        assert!(verify_split(&raw, other, &startup, &samples).is_err());
        assert!(verify_split(&raw, mode, &startup, &samples.repeat(2)).is_err());
        assert!(verify_split(
            &raw,
            mode,
            &startup,
            &samples.lines().skip(1).collect::<Vec<_>>().join("\n")
        )
        .is_err());
        for (field, bad) in [(2, "0"), (3, "0-31")] {
            let mut rows = samples.lines();
            let mut fields = rows.next().unwrap().split_whitespace().collect::<Vec<_>>();
            fields[field] = bad;
            let altered = format!(
                "{}\n{}",
                fields.join(" "),
                rows.collect::<Vec<_>>().join("\n")
            );
            assert!(verify_split(&raw, mode, &startup, &altered).is_err());
        }
        images.push(trace_image::parse(&raw));
        if failed {
            assert_eq!(batch_timeout(&raw), Some((8, false, 63_042_069)));
            let temp = tempfile::tempdir()?;
            fs::write(temp.path().join("1.log"), &raw)?;
            fs::write(temp.path().join("1.rc"), "2\n")?;
            let error = read_boot(temp.path(), 1, &mut seen, Profile::Paired).unwrap_err();
            assert!(error
                .to_string()
                .contains("generation=8, traced=false, ticks=63042069"));
            println!(
                "PLACEMENT {}",
                json!({"id":id,"runqueue_ns":wait,"failure":error.to_string()})
            );
            continue;
        }
        let serial = framed_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        super::super::super::check_child_authority(serial, false)?;
        super::super::super::check_fixed_pressure(serial, true)?;
        let (costs, key) = tests::replay_diagnostic(&raw, serial)?;
        remember_capture(&mut seen, key, serial)?;
        println!(
            "PLACEMENT {}",
            json!({"id":id,"runqueue_ns":wait,"costs":costs})
        );
    }
    ensure!(trace_image::homogeneous(&images, 6));
    Ok(())
}

#[test]
fn batch_deadline_needs_matching_reports() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-split");
    let raw = calls::read_boot_log(&dir, "split-3", 2)?;
    let fields = "8 0 63042069";
    let row = format!("batch overrun generation/traced/ticks {fields}");
    for replacement in [
        "0 0 63042069",
        "101 0 63042069",
        "100 1 62500000",
        "08 0 63042069",
        "8 2 63042069",
        "8 0 0",
        "8 0 62499999",
        "8 0 63042069 0",
    ] {
        assert!(batch_timeout(&raw.replace(fields, replacement)).is_none());
    }
    for altered in [
        raw.replace(raw.lines().find(|l| l.contains("batch 007 ")).unwrap(), ""),
        raw.replacen("batch 001 A", "batch 001 D", 1),
        raw.replace(fields, "1 0 63042069"),
        raw.replace(&row, ""),
        raw.replace(&row, &format!("{row}\n{row}")),
        raw.replace(&row, &format!("peer-expired\n{row}")),
        raw.replace("FAIL [board=", "PASS [board="),
        raw.replacen("FAIL batch deadline", "FAIL unrelated", 1),
        format!("{}\n{row}", raw.replace(&row, "")),
    ] {
        assert!(batch_timeout(&altered).is_none());
    }
    assert_eq!(
        batch_timeout(&raw.replace(fields, "8 0 62500000")),
        Some((8, false, 62_500_000))
    );
    Ok(())
}

#[test]
fn direct_deadline_checks_phase_and_fifo() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-ringbuf");
    let tmp = tempfile::tempdir()?;
    let mut seen = BTreeSet::new();
    for (id, generation, mode, ipc, post, boundary) in [
        ("service", 2, 0, 62_611_023, 52, "ipc_return"),
        ("publication", 3, 1, 2_882_341, 59_617_714, "direct_end"),
    ] {
        let raw = calls::read_boot_log(&dir, id, 2)?;
        let phase = format!("peer-phases {generation} {mode} {ipc} {post} 0");
        let total = ipc + post;
        let row = format!("peer overrun generation/traced/ticks {generation} {mode} {total}");
        let expected = json!({"generation":generation,"traced":mode==1,"ipc":ipc,
            "validation_and_publish":post,"total":total,"first_expired":boundary});
        fs::write(tmp.path().join("1.rc"), "2\n")?;
        fs::write(tmp.path().join("1.log"), &raw)?;
        let mut launch = Launch::default();
        let err = read_capture(tmp.path(), 1, &mut seen, Profile::Paired, &mut launch)
            .unwrap_err()
            .to_string();
        ensure!(err.contains("serial direct deadline") && launch.direct_cutoff == Some(expected));
        ensure!(launch.images.is_some() && launch.cutoff.is_none() && seen.is_empty());
        for bad in [
            raw.replace(&phase, &format!("peer-phases 99 {mode} {ipc} {post} 0"))
                .replace(
                    &row,
                    &format!("peer overrun generation/traced/ticks 99 {mode} {total}"),
                ),
            raw.replace(&phase, ""),
            raw.replace(&phase, &format!("{phase}\n{phase}")),
            raw.replace(
                &phase,
                &format!("peer-phases {generation} {mode} 18446744073709551615 1 0"),
            ),
            raw.replace(
                &phase,
                &format!("peer-phases {generation} {mode} {ipc} {post} 1"),
            ),
            raw.replace(&row, &format!("{row}0")),
            raw.replace(&row, &format!("{row}\nbatch overrun")),
            raw.replace(&row, &format!("{row}\npeer-expired")),
            raw.replacen("batch 001 A", "batch 001 D", 1),
            raw.replace("FAIL [board=", "PASS [board="),
            raw.replace(
                &format!("{generation} {mode} {ipc} {post} 0"),
                "1 0 62499999 0 0",
            )
            .replace(&row, "peer overrun generation/traced/ticks 1 0 62499999"),
        ] {
            ensure!(direct_failure(&bad).is_none());
        }
    }
    Ok(())
}

#[test]
fn serial_backend_comparison() -> Result<()> {
    use super::super::super as launcher;
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-ringbuf");
    let tiny = calls::read_boot_log(&dir, "tiny", 2)?;
    ensure!(tiny.contains("FAIL [board=qemu_virt_aarch64]: serial ring saturated at 1024 bytes"));
    ensure!(tiny.contains("[xtask:test] serial ring reads 1 bytes 1024 peak 1024"));
    let mut images = vec![trace_image::parse(&tiny)];
    let mut seen = BTreeSet::new();
    for mode in ["ring", "file"] {
        for n in 1..=3 {
            let id = format!("{mode}-{n}");
            let raw = calls::read_boot_log(&dir, &id, 0)?;
            images.push(trace_image::parse(&raw));
            let serial = framed_serial(&raw)?;
            launcher::check_fixed_pressure(serial, true)?;
            launcher::check_child_authority(serial, false)?;
            launcher::live_trace_schedule(serial)?;
            launcher::verify_status_receipt(serial)?;
            let (row, key) = if mode == "ring" {
                let label = "[xtask:test] diagnostic serial ring 1048576";
                ensure!(raw.matches(label).count() == 1);
                let mut reports = raw
                    .lines()
                    .filter_map(|s| s.strip_prefix("[xtask:test] serial ring reads "));
                let report = reports.next().context("missing ring report")?;
                let fields = report.split(' ').collect::<Vec<_>>();
                ensure!(fields.len() == 5 && fields[1] == "bytes" && fields[3] == "peak");
                let count = fields[0].parse::<usize>()?;
                let bytes = fields[2].parse::<usize>()?;
                let peak = fields[4].parse::<usize>()?;
                ensure!(
                    count > 0
                        && peak > 0
                        && peak <= bytes
                        && peak < 1048576
                        && bytes == serial.len() + 1
                );
                ensure!(reports.eq(["1 bytes 0 peak 0"]));
                ensure!(verified_serial(&raw.replace(label, "")).is_err());
                tests::replay_diagnostic(&raw, serial)?
            } else {
                let (row, key) = measurements(&raw, Profile::Paired)?;
                tests::reported_metrics(&raw, row, key)?
            };
            ensure!(seen.insert(key));
            let pass = ["publication", "batch", "combined"].map(|s| &row[s]["within_cost_target"]);
            println!("{id} {pass:?}");
        }
    }
    ensure!(trace_image::homogeneous(&images, 7));
    Ok(())
}

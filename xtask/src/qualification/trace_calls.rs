// SPDX-License-Identifier: BSD-2-Clause
//! Replay only. Counter reads change scheduling in these private builds.
#[path = "trace_batch_budget.rs"]
mod batch_budget;
#[path = "trace_budget.rs"]
mod budget;
#[path = "trace_periods.rs"]
mod periods;
#[path = "trace_syscalls.rs"]
mod syscalls;
use super::*;
use flate2::read::GzDecoder;
use std::io::Read;

const LONG: u32 = 62_500_000 / 40; // half of the 50 ms service period

#[derive(Debug, Default, serde::Serialize)]
struct Stats {
    total: u64,
    inside: u64,
    long_ticks: u64,
    long_calls: u32,
    denied_long: u32,
    peak: u32,
    generation: usize,
    slot: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    phases: Option<Phases>,
}

#[derive(Debug, Default, serde::Serialize)]
struct Phases {
    // Request through receipt, receipt through reply preparation, through return.
    all: [u64; 3],
    long: [u64; 3],
    // Long calls by largest interval. Resolve ties in execution order.
    dominant: [u32; 3],
    peak_parts: [u32; 3],
}

fn replay(serial: &str, first: usize, plain: &[u32], traced: &[u32]) -> Result<[Stats; 2]> {
    decode::<1>(serial, first, plain, traced)
}

fn decode<const N: usize>(
    serial: &str,
    first: usize,
    plain: &[u32],
    traced: &[u32],
) -> Result<[Stats; 2]> {
    let stride = match N {
        1 => 16,
        3 => 8,
        _ => anyhow::bail!("unknown timestamp layout"),
    };
    ensure!(plain.len() == traced.len() && !plain.is_empty());
    let mut rows = serial.lines().filter(|s| s.starts_with("lab-calls "));
    let mut stats = [Stats::default(), Stats::default()];
    for (offset, (&base, &trace)) in plain.iter().zip(traced).enumerate() {
        let generation = first + offset;
        for (mode, budget) in [base, trace].into_iter().enumerate() {
            let s = &mut stats[mode];
            let start = s.inside;
            for index in (0..64).step_by(stride) {
                let prefix = format!("lab-calls {generation} {mode} {index} ");
                let hex = rows
                    .next()
                    .and_then(|l| l.strip_prefix(&prefix))
                    .context("missing or out of order call group")?;
                ensure!(hex.len() == stride * N * 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
                for i in 0..stride {
                    let mut parts = [0u32; 3];
                    let mut ticks = 0u32;
                    for (j, part) in parts.iter_mut().take(N).enumerate() {
                        let start = (i * N + j) * 8;
                        *part = u32::from_str_radix(&hex[start..start + 8], 16)?;
                        ticks = ticks.checked_add(*part).context("call time overflow")?;
                    }
                    ensure!(ticks != 0);
                    if N == 3 {
                        let phases = s.phases.get_or_insert_with(Phases::default);
                        let mut largest = 0;
                        for (j, &t) in parts.iter().enumerate() {
                            phases.all[j] += u64::from(t);
                            if ticks >= LONG {
                                phases.long[j] += u64::from(t);
                                if t > parts[largest] {
                                    largest = j;
                                }
                            }
                        }
                        if ticks >= LONG {
                            phases.dominant[largest] += 1;
                        }
                        if ticks > s.peak {
                            phases.peak_parts = parts;
                        }
                    }
                    let slot = index + i;
                    if ticks > s.peak {
                        s.peak = ticks;
                        s.generation = generation;
                        s.slot = slot;
                    }
                    if ticks >= LONG {
                        s.long_calls += 1;
                        s.long_ticks += u64::from(ticks);
                        s.denied_long += u32::from((generation + slot) % 16 == 0);
                    }
                    s.inside += u64::from(ticks);
                }
            }
            ensure!(
                s.inside - start <= u64::from(budget),
                "calls exceed enclosing batch"
            );
            s.total += u64::from(budget);
        }
    }
    ensure!(rows.next().is_none());
    Ok(stats)
}

fn archive() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-calls")
}

fn read(name: &str, status: u32) -> Result<String> {
    read_at(&archive(), name, status)
}

fn read_at(dir: &Path, name: &str, status: u32) -> Result<String> {
    let raw = read_receipt(dir, name, status)?;
    ensure!(measurements(&raw, Profile::Paired).is_err());
    Ok(raw)
}

fn read_receipt(dir: &Path, name: &str, status: u32) -> Result<String> {
    let raw = read_boot_log(dir, name, status)?;
    let image = trace_image::parse(&raw).context("launch receipt")?.marker();
    let hash = image.split_whitespace().last().context("image")?;
    let path = dir.join(format!("{name}.sha256"));
    ensure!(
        fs::read_to_string(&path).with_context(|| path.display().to_string())?
            == format!("{hash}  _build/qemu_virt_aarch64/agentos.img\n"),
        "image receipt mismatch for {name}"
    );
    Ok(raw)
}

pub(super) fn read_boot_log(dir: &Path, name: &str, status: u32) -> Result<String> {
    let path = dir.join(format!("{name}.rc"));
    ensure!(
        fs::read_to_string(&path).with_context(|| path.display().to_string())?
            == format!("{status}\n"),
        "unexpected exit status for {name}, expected {status}"
    );
    read_transcript(&dir.join(format!("{name}.log.gz")))
}

pub(super) fn read_transcript(path: &Path) -> Result<String> {
    use std::io::{BufRead, BufReader};
    // Each receipt is one compressed transcript. The read adapter can
    // consume bytes beyond its member, hiding appended failure records.
    let mut input =
        BufReader::new(fs::File::open(path).with_context(|| path.display().to_string())?);
    let mut raw = String::new();
    flate2::bufread::GzDecoder::new(&mut input)
        .take(8 * 1024 * 1024 + 1)
        .read_to_string(&mut raw)?;
    ensure!(raw.len() <= 8 * 1024 * 1024);
    ensure!(
        input.fill_buf()?.is_empty(),
        "trailing data after {}",
        path.display()
    );
    Ok(raw)
}

#[test]
fn boot_log_requires_one_complete_member() -> Result<()> {
    use std::io::Write;

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("sample.log.gz");
    fs::write(dir.path().join("sample.rc"), "0\n")?;
    let read = || read_boot_log(dir.path(), "sample", 0);
    let compress = |body: &[u8]| {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), Default::default());
        encoder.write_all(body)?;
        encoder.finish()
    };
    let good = compress(b"completed\n")?;
    fs::write(&path, &good)?;
    assert_eq!(read()?, "completed\n");
    for suffix in [
        compress(b"[child-spawn-parent] FAIL batch deadline\n")?,
        vec![0],
    ] {
        fs::write(&path, [good.as_slice(), &suffix].concat())?;
        assert!(read().unwrap_err().to_string().contains("trailing data"));
    }
    fs::write(&path, &good[..good.len() - 1])?;
    assert!(read().is_err());
    Ok(())
}

#[test]
fn call_groups() -> Result<()> {
    let failed = read("timed-1", 2)?;
    let (last, detail) = drain_timeout(&failed).context("deadline")?;
    assert_eq!(last, 14);
    assert!(detail.contains("generation=14, direct=3317, plain_batch=40435191"));
    assert!(
        detail.contains("batch_with_drain=25016932, total_ticks=65455882, before_signal=24988626")
    );
    let serial = failed
        .split_once("=== Serial output ===\n")
        .unwrap()
        .1
        .split_once("\n=====================\n")
        .unwrap()
        .0;
    let stats = replay(serial, 14, &[40435191], &[24988626])?;
    let mut results = vec![stats];
    assert!(replay(serial, 14, &[1], &[24988626]).is_err());
    assert!(replay(
        &serial.replacen("14 0 16 ", "14 0 32 ", 1),
        14,
        &[40435191],
        &[24988626]
    )
    .is_err());
    for name in ["timed-2", "timed-3"] {
        let raw = read(name, 0)?;
        let serial = verified_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        ensure!(serial.contains("[child-spawn-parent] lab call counter pairs"));
        ensure!(measurements(
            &raw.replace("[child-spawn-parent] lab call counter pairs\n", ""),
            Profile::Paired
        )
        .is_err());
        let (_, [_, (plain, traced)]) = tests::replay_diagnostic(&raw, serial)?;
        results.push(replay(serial, 1, &plain, &traced)?);
    }
    let expected: Value = serde_json::from_slice(&fs::read(archive().join("observations.json"))?)?;
    assert_eq!(json!(results), expected);
    Ok(())
}

#[test]
fn sporadic_service() -> Result<()> {
    let timings = fs::read_to_string(archive().join("pilots.jsonl"))?;
    let mut saved = timings.lines();
    let mut seen = BTreeSet::new();
    let mut profiles = BTreeSet::new();
    for role in ["serial", "endpoints"] {
        let mut images = Vec::new();
        for n in 1..=3 {
            let name = format!("{role}-{n}");
            let raw = read(&name, 0)?;
            images.push(trace_image::parse(&raw));
            let serial = verified_serial(&raw)?;
            super::super::super::live_trace_schedule(serial)?;
            let marker = format!("[rt] lab {role} sporadic");
            ensure!(!serial.contains("lab-calls "));
            ensure!(serial
                .lines()
                .filter(|l| l.starts_with("[rt] lab ")
                    || l.starts_with("[child-spawn-parent] lab ")
                    || l.starts_with("[serial_pd] lab "))
                .eq([marker.as_str()]));
            let (mut row, key) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(seen.insert(key));
            for metric in ["publication", "batch", "combined"] {
                row[metric]["run"] = json!(name);
                let archived: Value = serde_json::from_str(saved.next().context("pilot timing")?)?;
                assert_eq!(row[metric], archived);
            }
        }
        ensure!(trace_image::homogeneous(&images, 3));
        ensure!(profiles.insert(images[0].as_ref().context("missing receipt")?.marker()));
    }
    ensure!(saved.next().is_none());
    Ok(())
}

#[test]
fn roundtrip_parts() -> Result<()> {
    let dir = archive().join("../trace-roundtrip");
    let mut results = Vec::new();
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    for boot in 1..=3 {
        let name = format!("stamp-{boot}");
        let raw = read_at(&dir, &name, 0)?;
        images.push(trace_image::parse(&raw));
        let serial = verified_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[child-spawn-parent] lab ")
                || l.starts_with("[rt] lab ")
                || l.starts_with("[serial_pd] lab "))
            .eq(["[child-spawn-parent] lab roundtrip counters"]));
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let (plain, traced) = &key[1];
        let pair = decode::<3>(serial, 1, plain, traced)?;
        if boot == 1 {
            let mut bad = serial.to_owned();
            let prefix = "lab-calls 1 0 0 ";
            let pos = bad.find(prefix).context("first row")? + prefix.len();
            bad.replace_range(pos..pos + 16, "ffffffff00000001");
            assert!(decode::<3>(&bad, 1, plain, traced).is_err());
            assert!(decode::<1>(serial, 1, plain, traced).is_err());
        }
        results.push(pair);
        ensure!(seen.insert(key));
    }
    ensure!(trace_image::homogeneous(&images, 3));
    let expected: Value = serde_json::from_slice(&fs::read(dir.join("results.json"))?)?;
    assert_eq!(json!(results), expected);
    Ok(())
}

#[test]
fn accelerator_crossover() -> Result<()> {
    let dir = archive().join("../trace-roundtrip");
    let mut pilots = Pilots::default();
    let topology = fs::read_to_string(dir.join("topology.txt"))?;
    for name in [
        "single-1", "multi-1", "multi-2", "single-2", "single-3", "multi-3",
    ] {
        let mode = name.split_once('-').context("mode")?.0;
        let raw = read_at(&dir, name, 0)?;
        let (prefix, _) = raw
            .split_once("=== Serial output ===\n")
            .context("boot header")?;
        let marker = format!("[xtask:test] lab accelerator tcg,thread={mode}");
        ensure!(prefix
            .lines()
            .filter(|l| l.starts_with("[xtask:test] lab "))
            .eq([&marker]));
        let pid = prefix
            .lines()
            .find_map(|l| l.strip_prefix("[xtask:test] QEMU pid="))
            .context("launch pid")?;
        let launch = format!("{name} {pid}\n-machine\nvirt,virtualization=on,highmem=off,secure=off\n-cpu\ncortex-a57\n--\n-smp\n1\n--\n-accel\ntcg,thread={mode}\nCpus_allowed_list:\t20-23\n");
        ensure!(topology.matches(&launch).count() == 1);
        let serial = framed_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        ensure!(measurements(&raw.replace(&marker, ""), Profile::Paired).is_ok());
        pilots.record(name, &raw, serial)?;
    }
    pilots.verify(6, &dir.join("crossover.jsonl"))
}

// Other IPC can run between the markers. Keep ambiguous windows separate.
fn paths(csv: &str) -> Result<[usize; 5]> {
    let mut counts = [0; 5];
    for (i, line) in csv.lines().enumerate() {
        let [ordinal, call_slow, call_fast, reply_slow, reply_fast]: [usize; 5] = line
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<_>, _>>()?
            .try_into()
            .map_err(|_| anyhow::anyhow!("expected five kernel path fields"))?;
        ensure!(ordinal == i + 1 && ordinal <= 12_800);
        ensure!((call_slow | call_fast) != 0 && (reply_slow | reply_fast) != 0);
        let class = match (call_slow, call_fast, reply_slow, reply_fast) {
            (1, 0, 1, 0) => 0,
            (1, 0, 0, 1) => 1,
            (0, 1, 1, 0) => 2,
            (0, 1, 0, 1) => 3,
            _ => 4,
        };
        counts[class] += 1;
    }
    ensure!(counts.iter().sum::<usize>() == 12800);
    Ok(counts)
}

#[test]
fn batch_kernel_paths() -> Result<()> {
    let dir = archive().join("../trace-roundtrip");
    let mut images = BTreeSet::new();
    for (name, expected) in [
        ("legacy", [12073, 0, 0, 0, 727]),
        ("compact", [12222, 0, 0, 0, 578]),
        ("passive", [0, 0, 0, 12731, 69]),
    ] {
        let raw = read_at(&dir, name, 0)?;
        ensure!(images.insert(trace_image::parse(&raw).context("image")?.marker()));
        let serial = verified_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        let mut markers = vec![];
        if name != "legacy" {
            markers.push("[child-spawn-parent] lab status register v1 verified".to_owned());
        }
        markers.push(format!("[child-spawn-parent] lab {name} kernel paths"));
        if name == "passive" {
            markers.push("[rt] lab serial IRQ budget bound".to_owned());
        }
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[rt] lab ")
                || l.starts_with("[child-spawn-parent] lab ")
                || l.starts_with("[serial_pd] lab "))
            .eq(markers));
        tests::replay_diagnostic(&raw, serial)?;
        let mut csv = String::new();
        GzDecoder::new(fs::File::open(dir.join(format!("{name}.csv.gz")))?)
            .take(1024 * 1024 + 1)
            .read_to_string(&mut csv)?;
        ensure!(csv.len() <= 1024 * 1024);
        assert_eq!(paths(&csv)?, expected);
        assert!(paths(&csv.replacen("1,", "2,", 1)).is_err());
        assert!(paths(&csv.replacen(csv.lines().next().unwrap(), "1,0,0,1,0", 1)).is_err());
    }
    Ok(())
}

#[test]
fn caller_funded_single_thread() -> Result<()> {
    let dir = archive().join("../trace-roundtrip");
    let mut pilots = Pilots::default();
    for i in 1..=3 {
        let name = format!("combined-{i}");
        let raw = read_at(&dir, &name, 0)?;
        ensure!(raw
            .lines()
            .filter(|l| l.starts_with("[xtask:test] lab "))
            .eq(["[xtask:test] lab accelerator tcg,thread=single"]));
        let serial = framed_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        ensure!(serial
            .lines()
            .filter(|l| l.starts_with("[rt] lab ")
                || l.starts_with("[child-spawn-parent] lab ")
                || l.starts_with("[serial_pd] lab "))
            .eq([
                "[child-spawn-parent] lab status register v1 verified",
                "[rt] lab serial IRQ budget bound",
            ]));
        pilots.record(&name, &raw, serial)?;
    }
    pilots.verify(3, &dir.join("combined.jsonl"))
}

#[derive(Default)]
struct Pilots {
    seen: BTreeSet<CaptureKey>,
    images: Vec<Option<trace_image::Identity>>,
    rows: Vec<Value>,
}

impl Pilots {
    fn record(&mut self, name: &str, raw: &str, serial: &str) -> Result<Option<bounds::Bounds>> {
        self.images.push(trace_image::parse(raw));
        let (mut row, key) = tests::replay_diagnostic(raw, serial)?;
        let ipc = bounds::estimate(&row["publication"], &key[0].1)?;
        remember_capture(&mut self.seen, key, serial)?;
        for metric in ["publication", "batch", "combined"] {
            row[metric]["run"] = json!(name);
            self.rows.push(row[metric].take());
        }
        Ok(ipc)
    }

    fn verify(self, count: usize, file: &Path) -> Result<()> {
        ensure!(trace_image::homogeneous(&self.images, count));
        let reported = fs::read_to_string(file)?
            .lines()
            .map(serde_json::from_str::<Value>)
            .collect::<Result<Vec<_>, _>>()?;
        assert_eq!(self.rows, reported);
        Ok(())
    }
}

#[test]
fn full_frame_codec_profiles() -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let dir = archive().join("../trace-codec");
    let mut seen = BTreeSet::new();
    let mut images = BTreeSet::new();
    let mut metrics = Vec::new();
    for (profile, label, boots) in [
        ("words", Some("word codec"), 3),
        ("original", None, 1),
        ("outline", Some("outlined word codec"), 3),
        ("halves", Some("split word codec"), 3),
        ("alias", Some("alias word codec"), 3),
    ] {
        let mut image = None;
        for boot in 1..=boots {
            let name = format!("{profile}-{boot}");
            let raw = read_receipt(&dir, &name, 0)?;
            let identity = trace_image::parse(&raw).context("launch")?;
            if let Some(first) = &image {
                assert_eq!(first, &identity);
            } else {
                ensure!(images.insert(identity.marker()));
                image = Some(identity);
            }
            let serial = verified_serial(&raw)?;
            live_trace_schedule(serial)?;
            check_fixed_pressure(serial, true)?;
            check_child_authority(serial, false)?;
            let markers = serial
                .lines()
                .filter_map(|line| line.strip_prefix("[child-spawn-parent] lab "));
            ensure!(markers.eq(label));
            let (mut row, key) = if label.is_some() {
                ensure!(measurements(&raw, Profile::Paired).is_err());
                segment_costs(serial, Profile::Paired)?
            } else {
                measurements(&raw, Profile::Paired)?
            };
            ensure!(summaries_match(&raw, &row));
            ensure!(seen.insert(key));
            for metric in ["publication", "batch", "combined"] {
                row[metric]["run"] = json!(name);
                metrics.push(row[metric].take());
            }
        }
    }
    // Normalize through the same JSON reader as the saved metrics.
    let replay: Value = serde_json::from_slice(&serde_json::to_vec(&metrics)?)?;
    let saved = fs::read_to_string(dir.join("data.jsonl"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(replay, Value::Array(saved));
    Ok(())
}

#[test]
fn paired_tcg_execution_modes() -> Result<()> {
    let dir = archive().join("../trace-tcg");
    let observed = fs::read_to_string(dir.join("observation.txt"))?;
    let mut pilots = Pilots::default();
    let mut limits = Vec::new();
    for name in [
        "single-1", "multi-1", "multi-2", "single-2", "single-3", "multi-3",
    ] {
        let mode = name.split_once('-').context("mode")?.0;
        let raw = read_receipt(&dir, name, 0)?;
        let host = raw
            .split_once("=== Serial output ===\n")
            .context("serial")?
            .0;
        let marker = format!("[xtask:test] paired TCG {mode}");
        ensure!(host
            .lines()
            .filter(|l| l.starts_with("[xtask:test] paired TCG"))
            .eq([&marker]));
        let pid = host
            .lines()
            .find_map(|l| l.strip_prefix("[xtask:test] QEMU pid="))
            .context("missing QEMU pid")?;
        // Procfs sampling began after the first launch finished.
        if name != "single-1" {
            let record = format!(
                "{name} {pid}\n-smp\n1\n--\n-accel\ntcg,thread={mode}\nCpus_allowed_list:\t4-7\n"
            );
            ensure!(observed.matches(&record).count() == 1);
        }
        let serial = framed_serial(&raw)?;
        super::super::super::live_trace_schedule(serial)?;
        super::super::super::check_fixed_pressure(serial, true)?;
        super::super::super::check_child_authority(serial, false)?;
        measurements(&raw.replace(&marker, ""), Profile::Paired)?;
        let bound = pilots
            .record(name, &raw, serial)?
            .context("missing IPC phases")?;
        limits.push(json!([name, bound]));
    }
    let expected: Value = serde_json::from_slice(&fs::read(dir.join("limits.json"))?)?;
    assert_eq!(json!(limits), expected);
    pilots.verify(6, &dir.join("data.jsonl"))
}

#[test]
fn static_serial_dispatch_pilots() -> Result<()> {
    serial_pilots("switch", "static serial dispatch")
}

#[test]
fn txfe_serial_pilots() -> Result<()> {
    serial_pilots("txfe", "TXFE window 16")?;
    let dir = archive().join("../trace-txfe");
    for (name, count) in [("isolation", 3), ("rings", 1), ("fault", 1)] {
        let raw = read_boot_log(&dir, name, 0)?;
        let boots = raw.split("=== Serial output ===\n").skip(1);
        ensure!(boots.clone().count() == count);
        for boot in boots {
            let (serial, verdict) = boot
                .split_once("\n=====================\n")
                .context("serial footer")?;
            ensure!(verdict.matches("PASS [board=qemu_virt_aarch64]").count() == 1);
            if name == "fault" {
                ensure!(
                    serial.contains("[rt] log isolation: collector config write fault verified")
                );
                ensure!(
                    serial
                        .matches("[cc_pd] collector fault: retained full ring after 32 drops")
                        .count()
                        >= 2
                );
            } else {
                ensure!(serial.contains("\nTX\n[log_drain] unconfirmed serial messages=0x00000001\n[log_drain] partial TX receipt verified and output recovered\n"));
                ensure!(serial.contains("[cc_pd] legacy log status and registration denied"));
                ensure!(
                    serial.contains("[rt] log isolation: expected client data fault verified")
                        == (name == "isolation")
                );
            }
        }
    }
    Ok(())
}

fn serial_pilots(profile: &str, marker: &str) -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let dir = archive().join(format!("../trace-{profile}"));
    let mut pilots = Pilots::default();
    for name in (1..=3)
        .map(|n| format!("{profile}-{n}"))
        .chain(["rx".to_owned()])
    {
        let raw = read_receipt(&dir, &name, 0)?;
        let serial = framed_serial(&raw)?;
        check_child_authority(serial, false)?;
        ensure!(measurements(&raw, Profile::Paired).is_err());
        let markers = serial
            .lines()
            .filter_map(|line| line.strip_prefix("[child-spawn-parent] lab "));
        if name == "rx" {
            ensure!(markers.eq([
                "first IRQ payload OK",
                "second IRQ payload OK",
                "overflow IRQ payload OK",
                "recovery IRQ payload OK",
                "private serial page intact",
                marker
            ]));
            ensure!(serial.contains("OK: malformed headers denied, slot intact"));
        } else {
            ensure!(markers.eq([marker]));
            check_fixed_pressure(serial, true)?;
            live_trace_schedule(serial)?;
            pilots.record(&name, &raw, serial)?;
        }
    }
    pilots.verify(3, &dir.join("data.jsonl"))
}

#[test]
fn two_span_trace_append() -> Result<()> {
    let dir = archive().join("../trace-wrap");
    append_pilots(&dir, "wrap", "two span append", "data.jsonl")?;
    append_benchmarks(&dir)
}

#[test]
fn empty_short_trace_append() -> Result<()> {
    let dir = archive().join("../trace-empty");
    append_pilots(&dir, "empty", "empty short record", "data.jsonl")?;
    append_pilots(&dir, "forced", "forced short record", "forced.jsonl")?;
    append_benchmarks(&dir)
}

fn append_pilots(dir: &Path, prefix: &str, label: &str, timing: &str) -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let mut pilots = Pilots::default();
    let marker = format!("[child-spawn-parent] lab {label}");
    for i in 1..=3 {
        let run = format!("{prefix}-{i}");
        let raw = read_receipt(dir, &run, 0)?;
        let serial = verified_serial(&raw)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        live_trace_schedule(serial)?;
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab "))
            .eq([marker.as_str()]));
        pilots.record(&run, &raw, serial)?;
    }
    pilots.verify(3, &dir.join(timing))
}

fn append_benchmarks(dir: &Path) -> Result<()> {
    for compiler in ["clang", "gcc"] {
        for variant in ["candidate", "original"] {
            let raw = fs::read_to_string(dir.join(format!("{variant}-{compiler}.jsonl")))?;
            ensure!(raw.lines().count() == 32 * 8);
            for (i, line) in raw.lines().enumerate() {
                let row: Value = serde_json::from_str(line)?;
                let round = i / 8;
                let mode = (round + i % 8) % 8;
                assert_eq!(row["round"], round);
                assert_eq!(row["length"], if mode & 1 == 0 { 19 } else { 75 });
                assert_eq!(row["wrap"], (mode >> 1) & 1);
                assert_eq!(row["partial"], mode >> 2);
                assert_eq!(row["operations"], 100000);
                ensure!(row["elapsed_ns"].as_u64().is_some_and(|n| n > 0));
            }
        }
    }
    Ok(())
}

#[test]
fn successful_child_idle() -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let dir = archive().join("../trace-park");
    let mut pilots = Pilots::default();
    for run in ["park-1", "park-2", "park-3", "wfe", "yield"] {
        let raw = read_receipt(&dir, run, 0)?;
        let serial = verified_serial(&raw)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        live_trace_schedule(serial)?;
        let observed = matches!(run, "wfe" | "yield");
        let label = if observed { "observer" } else { "yield" };
        let marker = format!("[child-spawn-parent] lab child {label}");
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab "))
            .eq([marker.as_str()]));
        if !observed {
            pilots.record(run, &raw, serial)?;
            continue;
        }
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        let csv = fs::read_to_string(dir.join(format!("{run}.csv")))?;
        ensure!(csv.lines().count() == 400);
        let mut previous = 0;
        let mut idle = 0u64;
        // Per scope, count neither, long only, idle only, both.
        let mut counts = [[0u32; 4]; 2];
        for (i, line) in csv.lines().enumerate() {
            let scope = i % 4 / 2;
            let generation = i / 4 + 1;
            let mut row = line.split(',');
            ensure!(row.next() == Some(["direct", "batch"][scope]));
            let signals = row.next().context("signals")?.parse::<usize>()?;
            let between = row.next().context("between")?.parse::<u32>()?;
            let during = row.next().context("during")?.parse::<u32>()?;
            ensure!(row.next().is_none());
            // The parent waits for this child only after both batches.
            ensure!(signals >= previous && (generation - 1..=generation).contains(&signals));
            previous = signals;
            idle += u64::from(between) + u64::from(during);
            let (plain, traced) = &key[scope];
            let ticks = if (generation + i) % 2 == 1 {
                traced
            } else {
                plain
            };
            let bin = usize::from(ticks[generation - 1] >= LONG) + 2 * usize::from(during > 0);
            counts[scope][bin] += 1;
        }
        ensure!(idle > 0);
        eprintln!("{run} visits={idle} counts={counts:?}");
    }
    pilots.verify(3, &dir.join("data.jsonl"))
}

fn slack_marker(raw: &str, csv: &str, requested: u32) -> Result<String> {
    let host = raw
        .split_once("=== Serial output ===\n")
        .context("serial")?
        .0;
    let marker = format!("[xtask:test] timer slack ns={requested}");
    ensure!(host
        .lines()
        .filter(|s| s.starts_with("[xtask:test] timer slack"))
        .eq([&marker]));
    let mut pids = host
        .lines()
        .filter_map(|s| s.strip_prefix("[xtask:test] QEMU pid="));
    let pid: u32 = pids.next().context("missing launch pid")?.parse()?;
    ensure!(pid != 0 && pids.next().is_none());
    let mut lines = csv.lines();
    for stage in ["install", "vcpu"] {
        let mut fields = lines.next().context("probe stage")?.split(',');
        ensure!(fields.next() == Some(stage));
        ensure!(fields.next().context("pid")?.parse::<u32>()? == pid);
        let tid = fields.next().context("tid")?.parse::<u32>()?;
        ensure!(tid != 0 && (tid == pid) == (stage == "install"));
        // Both launcher settings gave the same observed value.
        ensure!(fields.eq(["1", "qemu-system-aar"]));
    }
    ensure!(lines.next().is_none());
    Ok(marker)
}

#[test]
fn paired_timer_slack() -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let dir = archive().join("../trace-slack");
    let mut pilots = Pilots::default();
    for run in [
        "default-1",
        "tight-1",
        "tight-2",
        "default-2",
        "default-3",
        "tight-3",
    ] {
        let requested = if run.starts_with("default") { 50000 } else { 1 };
        let raw = read_receipt(&dir, run, 0)?;
        let csv = fs::read_to_string(dir.join(format!("{run}.csv")))?;
        let marker = slack_marker(&raw, &csv, requested)?;
        ensure!(slack_marker(&raw, &csv, 0).is_err());
        ensure!(slack_marker(&raw, &csv.replace(",1,qemu", ",50000,qemu"), requested).is_err());
        ensure!(slack_marker(&raw, &csv.replace("vcpu,", "vcpu,0,"), requested).is_err());
        ensure!(slack_marker(&raw, &csv.repeat(2), requested).is_err());
        let serial = framed_serial(&raw)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        live_trace_schedule(serial)?;
        measurements(&raw.replace(&marker, ""), Profile::Paired)?;
        pilots.record(run, &raw, serial)?;
    }
    pilots.verify(6, &dir.join("data.jsonl"))
}

#[test]
fn direct_status_frame() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-direct");
    let mut images = Vec::new();
    let mut seen = BTreeSet::new();
    for id in [
        "paired-1",
        "paired-2",
        "paired-3",
        "candidate",
        "base",
        "first/candidate",
    ] {
        let log = read_boot_log(&dir, id, 0)?;
        let serial = framed_serial(&log)?;
        super::super::super::live_trace_schedule(serial)?;
        super::super::super::check_child_authority(serial, false)?;
        super::super::super::check_fixed_pressure(serial, true)?;
        let marker = "[child-spawn-parent] lab direct status frame v1";
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab "))
            .eq([marker]));
        let (row, key) = tests::replay_diagnostic(&log, serial)?;
        ensure!(seen.insert(key));
        if id == "candidate" || id.starts_with("paired-") {
            images.push(trace_image::parse(&log));
        }
        let instrumented = !id.starts_with("paired");
        ensure!(
            log.matches("[xtask:test] diagnostic status instructions")
                .count()
                == usize::from(instrumented)
        );
        if !instrumented {
            println!("DIRECT {}", json!({"id":id,"observed":row}));
            continue;
        }
        ensure!(measurements(&log.replace(marker, ""), Profile::Paired).is_err());
        // Count complete paths only. Interruption and missing samples
        // must not produce invented instruction counts.
        let mut csv = String::new();
        GzDecoder::new(fs::File::open(dir.join(format!("{id}.csv.gz")))?)
            .take(1 << 20)
            .read_to_string(&mut csv)?;
        ensure!(csv.len() < 1 << 20 && csv.ends_with('\n'));
        let (success, denial) = if id == "base" {
            ("0,321", "4,211")
        } else {
            ("0,70", "4,67")
        };
        let mut totals = [0; 2];
        for path in csv.lines() {
            ensure!(path == success || path == denial);
            totals[usize::from(path == denial)] += 1;
        }
        println!("PATHS {id} {totals:?}");
        assert_eq!(
            totals,
            if id == "base" {
                [12134, 798]
            } else {
                if id == "candidate" {
                    [12188, 800]
                } else {
                    [12194, 800]
                }
            }
        );
    }
    ensure!(trace_image::homogeneous(&images, 4));
    Ok(())
}

#[test]
fn reserved_batch() -> Result<()> {
    use super::super::super::{check_child_authority, check_fixed_pressure, live_trace_schedule};
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-reserve");
    let mut pilots = Pilots::default();
    for n in 1..=3 {
        let id = format!("paired-{n}");
        let raw = read_boot_log(&dir, &id, 0)?;
        let serial = framed_serial(&raw)?;
        live_trace_schedule(serial)?;
        check_child_authority(serial, false)?;
        check_fixed_pressure(serial, true)?;
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab "))
            .eq(["[child-spawn-parent] lab reserved batch v1"]));
        pilots.record(&id, &raw, serial)?;

        // Model a torn record at the page boundary. The initial ready
        // line is 25 bytes. Each pair then publishes 19 and 75 bytes.
        let head = (25 + 86 * 94 + 19) % 4080;
        let split = 4080 - head - "batch 087 ".len();
        let (_, suffix) = serial.split_once(" batch 087 ").context("batch 87")?;
        let codes = suffix.lines().next().context("decisions")?;
        ensure!(codes.len() == 64 && split == 22);
        for damaged in [
            codes[..split].to_string(),
            format!("{}{}", &codes[..split], &codes[split + 1..]),
            format!("{}{}", &codes[..split], &codes[split - 1..]),
        ] {
            let torn = serial.replacen(
                &format!(" batch 087 {codes}"),
                &format!(" batch 087 {damaged}"),
                1,
            );
            let err = segment_costs(&torn, Profile::Paired).unwrap_err();
            ensure!(
                err.to_string().contains("unordered batch trace 87"),
                "{err}"
            );
        }
    }
    pilots.verify(3, &dir.join("data.jsonl"))
}

/// Optimistic bound with all post-return direct costs and all costs
/// after decision 64 removed. Keep the actual controls, per-generation
/// pairing and both sets of in-loop work. Never qualify with these rows.
#[test]
fn publication_floor() -> Result<()> {
    use super::super::super::{summarize_ticks, timing_rows, trace_slices};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec25/trace-reservations");
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    let mut observed_passes = [0; 3];
    let mut reduced_passes = [0; 3];
    let mut all = Vec::new();
    for profile in ["slice", "slow"] {
        for i in 1..=3 {
            let id = format!("{profile}{i}");
            let raw = read_boot_log(&dir, &id, 0)?;
            let serial = framed_serial(&raw)?;
            budget::verify_schedule(serial, false)?;
            trace_slices::replay(serial)?.context("missing slices")?;
            images.push(trace_image::parse(&raw));
            let (observed, key) = tests::replay_diagnostic(&raw, serial)?;
            ensure!(seen.insert(key));
            let (direct, charged) = timing_rows(serial, "peer-ticks ")?;
            let (_, ipc) = timing_rows(serial, "peer-ipc ")?;
            let (batch, totals) = timing_rows(serial, "batch-ticks ")?;
            // The slice reader already verified all 100 generation indices,
            // field counts, cumulative ordering and corresponding totals.
            let decisions = serial
                .lines()
                .filter_map(|line| line.strip_prefix("traced-slices "))
                .map(|line| {
                    line.split(' ')
                        .next_back()
                        .context("missing decision")?
                        .parse::<u32>()
                        .map_err(Into::into)
                })
                .collect::<Result<Vec<_>>>()?;
            ensure!(decisions.len() == 100);
            let mut control = vec![];
            let mut floor = vec![];
            for j in 0..100 {
                ensure!(ipc[j] <= charged[j] && decisions[j] <= totals[j]);
                control.push(direct[j] + batch[j]);
                floor.push(ipc[j] + decisions[j]);
            }
            let mut passed = true;
            for (index, (name, reduced)) in [
                ("publication", summarize_ticks(direct, ipc, 1)),
                ("batch", summarize_ticks(batch, decisions, 64)),
                ("combined", summarize_ticks(control, floor, 65)),
            ]
            .into_iter()
            .enumerate()
            {
                let actual = observed[name]["within_cost_target"]
                    .as_bool()
                    .context("observed verdict")?;
                let possible = reduced["within_cost_target"]
                    .as_bool()
                    .context("floor verdict")?;
                ensure!(!actual || possible);
                observed_passes[index] += usize::from(actual);
                reduced_passes[index] += usize::from(possible);
                passed &= possible;
                for field in ["baseline_median", "baseline_p99"] {
                    assert_eq!(observed[name][field], reduced[field]);
                }
                for field in ["traced_median", "traced_p99"] {
                    ensure!(
                        reduced[field].as_f64().context("floor")?
                            <= observed[name][field].as_f64().context("original")?
                    );
                }
                println!(
                    "FLOOR {id} {name} {} {reduced}",
                    observed[name]["within_cost_target"]
                );
            }
            if passed {
                all.push(id);
            }
        }
    }
    ensure!(trace_image::homogeneous(&images, 6));
    assert_eq!(observed_passes, [1, 3, 3]);
    assert_eq!(reduced_passes, [3, 3, 3]);
    assert_eq!(all, ["slice3"]);
    Ok(())
}

#[test]
fn split_decision_loops() -> Result<()> {
    use super::super::super::{batch_costs, paired_costs};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec25/trace-loop");
    let mut seen = BTreeSet::new();
    let mut images = Vec::new();
    for id in ["1", "2", "3"] {
        let raw = read_boot_log(&dir, id, 0)?;
        let serial = framed_serial(&raw)?;
        budget::verify_schedule(serial, false)?;
        ensure!(serial
            .lines()
            .filter(|s| s.starts_with("[child-spawn-parent] lab "))
            .eq(["[child-spawn-parent] lab split decision loops v1"]));
        let (_, key) = tests::replay_diagnostic(&raw, serial)?;
        ensure!(seen.insert(key));
        images.push(trace_image::parse(&raw));
    }
    ensure!(trace_image::homogeneous(&images, 3));

    // The diagnostic image changes one real denial into an approval
    // immediately before publication. The launcher rejects the batch.
    // Check combined costs independently, even without the batch parser.
    let raw = read_boot_log(&dir, "torn", 2)?;
    ensure!(raw.contains("FAIL [board=qemu_virt_aarch64]: missing or unordered batch trace 32"));
    ensure!(!raw.contains("[xtask:test] paired timing "));
    let mut serial = String::new();
    GzDecoder::new(fs::File::open(dir.join("torn.serial.gz"))?)
        .take(1 << 20)
        .read_to_string(&mut serial)?;
    ensure!(!serial.is_empty() && serial.len() < 1 << 20 && raw.contains(serial.trim_end()));
    budget::verify_schedule(&serial, false)?;
    assert_eq!(
        batch_costs(&serial).unwrap_err().to_string(),
        "batch trace 32 decision 1 expected D got A"
    );
    assert_eq!(
        paired_costs(&serial, true).unwrap_err().to_string(),
        "batch trace 32 decision 1 expected D got A"
    );
    Ok(())
}

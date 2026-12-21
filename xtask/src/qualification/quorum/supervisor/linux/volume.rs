//! The custodian holds the same file descriptor across the writer crash.
//! Scratch mode discards a counter. Durable mode returns the locked disk.
use super::*;
use handoff::volume::journal;
use sha2::{Digest, Sha256};

const OFFSET: u64 = 6 << 20;

fn counter(file: &File, id: &str) -> Result<u32> {
    let mut sector = [0; 512];
    file.read_exact_at(&mut sector, OFFSET)?;
    let n = std::str::from_utf8(&sector)?
        .trim_end_matches('\0')
        .strip_suffix('\n')
        .and_then(|s| s.strip_prefix(id))
        .and_then(|s| s.strip_prefix('-'))
        .and_then(|s| s.parse::<u32>().ok())
        .context("invalid scratch record")?;
    let line = format!("{id}-{n}\n");
    ensure!(
        (2..=256).contains(&n)
            && sector.starts_with(line.as_bytes())
            && sector[line.len()..].iter().all(|&b| b == 0),
        "invalid scratch counter"
    );
    Ok(n)
}

fn masked_digest(file: &File) -> Result<String> {
    let mut hash = Sha256::new();
    let mut block = vec![0; 65536];
    for offset in (0..64u64 << 20).step_by(block.len()) {
        file.read_exact_at(&mut block, offset)?;
        if offset == OFFSET {
            block[..512].fill(0);
        }
        hash.update(&block);
    }
    Ok(format!("{:x}", hash.finalize()))
}

pub(in super::super::super::super) fn fence_writer(
    run: &Run,
    cluster: &mut Cluster,
    worker: &mut Process,
    tmp: &Path,
    source: &Value,
    dispatch: (&str, &str),
    durable: Option<&Path>,
) -> Result<Option<(File, u32, String)>> {
    let stopped = jail::stopped(worker)?;
    let pid = stopped.pid;
    let root = run.dir.join("first-volume/destination");
    let dir: PathBuf = serde_json::from_reader(handoff::volume::move_lab::recovery::output_file(
        &root,
        "writer.json",
    )?)?;
    ensure!(
        dir.parent() == Some(tmp) && dir.file_name().is_some(),
        "writer outside scratch"
    );
    let parent = File::options()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
        .open(durable.map_or_else(|| dir, |p| p.join(".stage-writer")))?;
    let work = disk(&PathBuf::from(format!(
        "/proc/self/fd/{}/work.raw",
        parent.as_raw_fd()
    )))?;
    let meta = work.metadata()?;
    let kids = children(pid)?;
    ensure!(kids.len() == 2, "unexpected writer children");
    let mut writer = None;
    let mut switch = None;
    for child in &kids {
        let exe = fs::read_link(format!("/proc/{child}/exe"))?;
        match exe.file_name().and_then(|s| s.to_str()) {
            Some("qemu-system-x86_64") => switch = Some(*child),
            Some("qemu-system-aarch64") => writer = Some(*child),
            _ => bail!("unexpected writer child"),
        }
    }
    let writer = writer.context("missing board")?;
    let switch = switch.context("missing switch")?;
    let holds = |child: i32| -> Result<bool> {
        for entry in fs::read_dir(format!("/proc/{child}/fd"))? {
            if let Ok(m) = fs::metadata(entry?.path()) {
                if (m.dev(), m.ino()) == (meta.dev(), meta.ino()) {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    };
    ensure!(
        holds(writer)? && !holds(switch)? && !exclusive(&work)?,
        "ambiguous live volume lock"
    );
    let id = cluster.instance.clone();
    let origin = source["volume"]["manifest_sha256"]
        .as_str()
        .context("source digest")?;
    let observe = || {
        if durable.is_some() {
            Ok(journal::scan(&work, &id)?.0)
        } else {
            counter(&work, &id)
        }
    };
    let (first, acknowledged) = if durable.is_some() {
        let (count, hash) = journal::scan(&work, &id)?;
        work.sync_all()?;
        let mut prefix = vec![0; count as usize * 512];
        work.read_exact_at(&mut prefix, OFFSET)?;
        ensure!(
            format!("{:x}", Sha256::digest(&prefix)) == hash,
            "prefix changed before acknowledgement"
        );
        let guard = format!(
            r#"value("owner") = "{id}-target-2"
value("move/{id}/initial") = "{origin}"
value("fence/{id}/source-1") = "{origin}"
version("move/{id}/prefix") = "0"
version("move/{id}/reaped") = "0"
version("move/{id}/replacement") = "0""#
        );
        let op = format!("put move/{id}/prefix {count}-{hash}");
        cluster.transition(
            run,
            Some("target-2"),
            Some("prefix-synced"),
            true,
            &guard,
            &op,
        )?;
        run.event(json!({"provider_ack":count,"prefix_sha256":hash}))?;
        (count, hash)
    } else {
        (observe()?, String::new())
    };
    cluster.transition(
        run,
        Some("target-2"),
        Some("live-dispatch"),
        false,
        dispatch.0,
        dispatch.1,
    )?;
    let start = Instant::now();
    let last = loop {
        let n = observe()?;
        if n > first {
            break n;
        }
        ensure!(start.elapsed() < Duration::from_secs(12), "writer stalled");
        sleep(Duration::from_millis(20));
    };
    ensure!(last < 256 && !exclusive(&work)?, "writer finished early");
    run.event(json!({"live_writer":writer,"switch":switch,"worker":pid,"before":first,"after":last,"live_dispatch_denied":true}))?;
    let kill = Instant::now();
    let handles = kids
        .iter()
        .map(|&p| jail::Handle::open(p as u32))
        .collect::<Result<Vec<_>>>()?;
    stopped.kill()?;
    jail::finish(worker, 10, true)?;
    for handle in handles {
        handle.exited()?;
    }
    let elapsed = kill.elapsed().as_micros();
    ensure!(exclusive(&work)?, "writer lock survived");
    if durable.is_some() {
        work.sync_all()?;
        let end = observe()?;
        ensure!(end >= last, "lost journal tail");
        run.event(json!({"reaped_writers":kids,"kill_to_reap_us":elapsed,"observed":end,"exclusive":true}))?;
        if let Some(fault) = std::env::var_os("AOS_JOURNAL_FAULT") {
            if fault == "prefix" || fault == "tail" {
                let index = if fault == "prefix" { 0 } else { end - 1 };
                work.write_all_at(&[0xff], OFFSET + 512 * u64::from(index) + 511)?;
                work.sync_all()?;
                run.event(json!({"damaged_record":index+1}))?;
            }
        }
        return Ok(Some((work, first, acknowledged)));
    }
    let end = counter(&work, &id)?;
    let digest = masked_digest(&work)?;
    run.event(json!({"reaped_writers":kids,"kill_to_reap_us":elapsed,"discarded_counter":end,"masked_sha256":digest,"exclusive":true}))?;
    ensure!(
        end >= last && source["volume"]["disk_sha256"] == digest,
        "unexplained scratch delta"
    );
    ensure!(
        std::env::var_os("AOS_MOVE_SCRATCH_FAULT").is_none(),
        "scratch fault missed"
    );
    let pin = source["volume"]["manifest_sha256"]
        .as_str()
        .context("source digest")?;
    let compare = format!(
        r#"value("owner") = "{id}-target-2"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "{pin}"
value("move/{id}/initial") = "{pin}"
version("move/{id}/ack") = "0"
version("move/{id}/replacement") = "0"
version("move/{id}/reaped") = "0""#
    );
    let op = format!("put move/{id}/reaped {pin}");
    for expected in [true, false] {
        cluster.transition(
            run,
            Some("target-2"),
            Some("writer-reaped"),
            expected,
            &compare,
            &op,
        )?;
    }
    Ok(None)
}

#[test]
fn scratch_record_is_canonical() -> Result<()> {
    let file = tempfile::tempfile()?;
    file.set_len(OFFSET + 512)?;
    for data in [
        "demo-2\n",
        "demo-02\n",
        "demo-1\n",
        "other-2\n",
        "demo-257\n",
        "demo-2\n\0x",
    ] {
        let mut block = [0; 512];
        block[..data.len()].copy_from_slice(data.as_bytes());
        file.write_all_at(&block, OFFSET)?;
        assert_eq!(counter(&file, "demo").is_ok(), data == "demo-2\n");
    }
    Ok(())
}

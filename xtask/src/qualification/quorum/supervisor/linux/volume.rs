//! The custodian holds the same file descriptor across the writer crash.
//! A counter in one scratch sector is the only permitted uncommitted delta.
use super::*;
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
) -> Result<()> {
    wait_stop(worker)?;
    let pid = worker.0.id();
    let root = run.dir.join("first-volume/destination");
    let dir: PathBuf = serde_json::from_reader(File::open(root.join("writer.json"))?)?;
    ensure!(
        dir.canonicalize()?.parent() == Some(tmp.canonicalize()?.as_path()),
        "writer outside scratch"
    );
    let work = disk(&dir.join("work.raw"))?;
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
    let first = counter(&work, &id)?;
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
        let n = counter(&work, &id)?;
        if n > first {
            break n;
        }
        ensure!(start.elapsed() < Duration::from_secs(12), "writer stalled");
        sleep(Duration::from_millis(20));
    };
    ensure!(last < 256 && !exclusive(&work)?, "writer finished early");
    run.event(json!({"live_writer":writer,"switch":switch,"worker":pid,"before":first,"after":last,"live_dispatch_denied":true}))?;
    let kill = Instant::now();
    worker.0.kill()?;
    ensure!(
        worker.0.wait()?.signal() == Some(libc::SIGKILL),
        "worker survived"
    );
    for child in &kids {
        reap(*child)?;
    }
    let elapsed = kill.elapsed().as_micros();
    ensure!(exclusive(&work)?, "writer lock survived");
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
    Ok(())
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

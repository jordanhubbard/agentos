//! Bounded deterministic guest write log for controller-loss qualification.
//! The exact raw disk is published. No replay or repair is performed.
use super::*;
use std::os::unix::fs::DirBuilderExt;
const OFFSET: u64 = 6 << 20;
const LIMIT: usize = 256;

fn region(file: &File) -> Result<Vec<u8>> {
    let mut data = vec![0; 512 * LIMIT];
    file.read_exact_at(&mut data, OFFSET)?;
    Ok(data)
}

pub(super) fn record(id: &str, n: u32) -> [u8; 512] {
    let line = format!("{id}-log-{n}\n");
    let mut bytes = [0; 512];
    bytes[..line.len()].copy_from_slice(line.as_bytes());
    bytes
}

pub(in super::super::super::super) fn scan(file: &File, id: &str) -> Result<(u32, String)> {
    let bytes = region(file)?;
    let mut count = 0;
    for (i, sector) in bytes.chunks_exact(512).enumerate() {
        if sector == [0; 512] {
            continue;
        }
        ensure!(
            i == count && sector == record(id, i as u32 + 1),
            "invalid durable record {}",
            i + 1
        );
        count += 1;
    }
    ensure!(count >= 2, "missing durable writes");
    Ok((
        count as u32,
        format!("{:x}", Sha256::digest(&bytes[..512 * count])),
    ))
}

pub(super) fn check_space(path: &Path, m: &Manifest) -> Result<()> {
    let disk = File::open(path)?;
    if let Some(n) = m.journal {
        ensure!(
            scan(&disk, &m.instance)?.0 == n && n as usize <= LIMIT - 16,
            "insufficient journal capacity"
        );
    } else {
        ensure!(
            region(&disk)?.iter().all(|&b| b == 0),
            "journal area in use"
        );
    }
    Ok(())
}

pub(super) fn prepare(store: &Store, path: &Path, m: &Manifest) -> Result<PathBuf> {
    check_space(path, m)?;
    let dir = store.path().join(".stage-writer");
    fs::DirBuilder::new().mode(0o700).create(&dir)?;
    let disk = dir.join("work.raw");
    let mut file = File::create_new(&disk)?;
    ensure!(
        std::io::copy(&mut File::open(path)?, &mut file)? == BYTES,
        "short working disk"
    );
    file.sync_all()?;
    directory(&dir)?.sync_all()?;
    store.0.sync_all()?;
    ensure!(
        sha256_file(&disk)? == m.disk_sha256,
        "working copy mismatch"
    );
    disk.canonicalize().map_err(Into::into)
}

pub(super) fn stats(node: &mut Node) -> Result<(u64, u64)> {
    let reply = node.monitor.call("query-blockstats", json!({}))?;
    let dev = reply
        .as_array()
        .context("block stats")?
        .iter()
        .find(|d| d["device"] == "hd0")
        .context("missing hd0")?;
    let stats = &dev["stats"];
    ensure!(
        stats["failed_wr_operations"] == 0 && stats["failed_flush_operations"] == 0,
        "failed block requests: {stats}"
    );
    Ok((
        stats["wr_operations"].as_u64().context("write stats")?,
        stats["flush_operations"].as_u64().context("flush stats")?,
    ))
}

pub(super) fn publish(
    run: &Run,
    store: &Store,
    origin: &str,
    work: &File,
    ack: u32,
    hash: &str,
) -> Result<Value> {
    let tmp = private_dir().tempdir()?;
    let mut m = store.stage(origin, tmp.path())?;
    let previous = m.journal.unwrap_or(0);
    ensure!(ack >= previous + 2, "insufficient new acknowledgements");
    let disk = store.path().join(".stage-writer/work.raw");
    let meta = fs::symlink_metadata(&disk)?;
    let held = work.metadata()?;
    ensure!(
        meta.is_file() && meta.nlink() == 1 && (meta.dev(), meta.ino()) == (held.dev(), held.ino()),
        "writer disk changed"
    );
    let (count, digest) = scan(work, &m.instance)?;
    let data = region(work)?;
    ensure!(
        count >= ack && format!("{:x}", Sha256::digest(&data[..512 * ack as usize])) == hash,
        "lost acknowledged prefix"
    );
    let expected = tmp.path().join("work.raw");
    let check = File::options().read(true).write(true).open(&expected)?;
    ensure!(
        region(&check)?[..previous as usize * 512] == data[..previous as usize * 512],
        "previous records changed"
    );
    check.write_all_at(&data, OFFSET)?;
    m.generation = m.generation.checked_add(1).context("generation overflow")?;
    let mut sector = [0; 512];
    let line = format!("{}-{}\n", m.instance, m.generation);
    sector[..line.len()].copy_from_slice(line.as_bytes());
    check.write_all_at(&sector, 5 << 20)?;
    m.disk_sha256 = sha256_file(&expected)?;
    ensure!(
        sha256_file(&disk)? == m.disk_sha256,
        "unexpected durable disk delta"
    );
    m.journal = Some(count);
    m.parent = Some(origin.to_owned());
    let receipt = store.publish(run, &m, &disk, &tmp.path().join(RecoveryBoot::BOARD), false)?;
    run.event(json!({"durable_records":count,"provider_ack":ack,"complete_tail":count-ack,"journal_sha256":digest,"manifest":receipt["manifest_sha256"]}))?;
    Ok(receipt)
}

#[test]
fn rejects_holes_duplicates_and_dirty_padding() -> Result<()> {
    let f = tempfile::tempfile()?;
    f.set_len(BYTES)?;
    for i in 1..=3 {
        f.write_all_at(&record("abc", i), OFFSET + 512 * (i - 1) as u64)?;
    }
    assert_eq!(scan(&f, "abc")?.0, 3);
    for sector in [[0; 512], record("abc", 1), record("xyz", 2), {
        let mut b = record("abc", 2);
        b[511] = 1;
        b
    }] {
        f.write_all_at(&sector, OFFSET + 512)?;
        assert!(scan(&f, "abc").is_err());
    }
    Ok(())
}

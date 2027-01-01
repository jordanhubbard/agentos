// Local trusted QMP lab only. A running pass can be internally inconsistent.
// Only the stopped pass can supply the RAM digest for the ownership cut.
use super::*;

const FRAME: usize = 2 << 20;
const PAGE: usize = 4096;
const SIZE: u64 = 512 << 20;

pub(super) fn layout(raw: &[u8], page: u64) -> Result<Vec<(u64, u64)>> {
    frame_map(raw, page, false)
}

// Root installs the GPA map and distributor address before guest launch.
// Never consume register or device fields from a running v7 source.
fn frame_map(raw: &[u8], page: u64, running_v7: bool) -> Result<Vec<(u64, u64)>> {
    ensure!(raw.len() == 4096, "short frame map");
    let w = |i: usize| u64::from_le_bytes(raw[i * 8..i * 8 + 8].try_into().unwrap());
    ensure!(
        w(0) == 0x414f534558503031
            && w(2) == 256
            && w(3) == 0x40000000
            && (w(1), w(6)) == if running_v7 { (7, 0) } else { (5, 1) },
        "invalid source RAM ABI"
    );
    let dist = w(399);
    let block = FRAME as u64;
    ensure!(
        (0x40000000..0xc0000000).contains(&dist) && dist % 4096 == 0 && dist != page,
        "invalid distributor"
    );
    let mut seen = std::collections::HashSet::new();
    let mut extents: Vec<(u64, u64)> = Vec::new();
    for i in 7..263 {
        let p = w(i);
        ensure!(
            (0x40000000..0xc0000000).contains(&p)
                && p % block == 0
                && page / block != p / block
                && dist / block != p / block
                && seen.insert(p),
            "invalid guest frame"
        );
        if let Some((base, len)) = extents.last_mut() {
            if *base + *len == p {
                *len += block;
                continue;
            }
        }
        extents.push((p, block));
    }
    Ok(extents)
}

struct StopRead {
    file: (u64, u64),
    rebuild: bool,
}

pub(super) struct Seed {
    stop_read: Option<StopRead>,
    layout: Vec<(u64, u64)>,
    receiver: (u64, Vec<u64>),
    digest: String,
    passes: u8,
    frozen: bool,
    pages: usize,
}

pub(super) fn convergence(input: Option<&std::ffi::OsStr>, allowed: bool) -> Result<Option<usize>> {
    let Some(value) = input else { return Ok(None) };
    let pages = refresh_limit(Some(value), allowed)?;
    ensure!(
        pages < 8192,
        "convergence target must be below the 8192-page ceiling"
    );
    Ok(Some(pages))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Online {
    Ready,
    Limited,
    Nonconvergent,
}

#[derive(Debug)]
struct RefreshLimit;
impl std::fmt::Display for RefreshLimit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("online RAM refresh page limit reached")
    }
}
impl std::error::Error for RefreshLimit {}

pub(super) enum Pass {
    Seed,
    Refresh(usize),
    Final,
}

pub(super) fn refresh_limit(input: Option<&std::ffi::OsStr>, allowed: bool) -> Result<usize> {
    let total = SIZE as usize / PAGE;
    let Some(raw) = input else {
        return Ok(total - 1);
    };
    ensure!(
        allowed,
        "RAM refresh limit requires a fenced v7 copy without fault injection"
    );
    let text = raw.to_str().context("non-UTF8 page limit")?;
    let pages = text.parse::<usize>()?;
    ensure!(
        pages > 0 && pages < total && pages.to_string() == text,
        "invalid RAM refresh page limit"
    );
    Ok(pages)
}

fn patch(mem: &File, offset: u64, old: &[u8], new: &[u8], remaining: usize) -> Result<usize> {
    ensure!(
        old.len() == new.len() && new.len() % PAGE == 0,
        "invalid RAM delta"
    );
    let mut count = 0;
    for (i, (a, b)) in old
        .chunks_exact(PAGE)
        .zip(new.chunks_exact(PAGE))
        .enumerate()
    {
        if a != b {
            if count == remaining {
                return Err(RefreshLimit.into());
            }
            mem.write_all_at(b, offset + (i * PAGE) as u64)?;
            count += 1;
        }
    }
    Ok(count)
}

pub(super) fn readback(mem: &File, frames: &[u64], expected: &str) -> Result<()> {
    if image_hash(mem, frames)? != expected {
        return Err(anyhow::Error::msg(import::RamMismatch));
    }
    Ok(())
}

fn image_hash(mem: &File, frames: &[u64]) -> Result<String> {
    // The standby stays paused until both the reader and hasher join.
    // Only the reader sees the descriptor. Feed one SHA-256 in GPA order.
    let mut hash = Sha256::new();
    import::pipeline_frames(
        frames,
        FRAME,
        |offset, buf| Ok(mem.read_exact_at(buf, offset)?),
        |buf| hash.update(buf),
    )?;
    Ok(format!("{:x}", hash.finalize()))
}

#[test]
fn standby_digest_follows_guest_order_and_fails_on_short_last_frame() -> Result<()> {
    let mem = tempfile::tempfile()?;
    let mut expected = Sha256::new();
    let frames = [2 * FRAME as u64, 0, FRAME as u64];
    for (i, offset) in frames.into_iter().enumerate() {
        let frame = vec![i as u8 + 1; FRAME];
        mem.write_all_at(&frame, offset)?;
        expected.update(&frame);
    }
    let pin = format!("{:x}", expected.finalize());
    readback(&mem, &frames, &pin)?;
    let mut swapped = frames;
    swapped.swap(0, 2);
    assert!(readback(&mem, &swapped, &pin)
        .unwrap_err()
        .is::<import::RamMismatch>());
    mem.set_len(3 * FRAME as u64 - 1)?;
    let error = readback(&mem, &swapped, &pin).unwrap_err();
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::UnexpectedEof
    );
    Ok(())
}

impl Seed {
    pub(super) fn rebuild(&self) -> bool {
        self.stop_read.as_ref().is_some_and(|check| check.rebuild)
    }
    pub(super) fn verify(&self, mem: &File, dist: u64, frames: &[u64], hash: &Value) -> Result<()> {
        self.check_map(dist, frames, hash)?;
        readback(mem, frames, &self.digest)
    }
    pub(super) fn check_map(&self, dist: u64, frames: &[u64], hash: &Value) -> Result<()> {
        ensure!(
            self.frozen
                && (3..=5).contains(&self.passes)
                && self.receiver.0 == dist
                && self.receiver.1 == frames
                && *hash == self.digest,
            "changed pre-copy state"
        );
        Ok(())
    }
}

// Publish only the guest portion of a fully seeded, disconnected board.
// Capture checks the instance token and independently hashes the output.
pub(super) fn archive(
    standby: &mut warm::Standby,
    output: &Path,
    id: &str,
    expected: &Value,
) -> Result<()> {
    standby.check_ready()?;
    let seed = standby.seed.as_ref().context("no final RAM pass")?;
    let map = import::receiver_frames(&standby.mem, standby.page)?;
    ensure!(
        seed.frozen
            && (3..=5).contains(&seed.passes)
            && seed.receiver == map
            && seed.digest == *expected
            && !id.is_empty()
            && id.len() <= 64,
        "unverified RAM archive source"
    );
    let spans: Vec<_> = map
        .1
        .iter()
        .map(|offset| (0x40000000 + offset, FRAME as u64))
        .collect();
    let (digest, count) =
        backing::capture(&standby.mem, &spans, output, id.as_bytes(), SIZE, false)?;
    ensure!(
        digest == seed.digest
            && count == 256
            && import::receiver_frames(&standby.mem, standby.page)? == map,
        "pre-copy archive mismatch"
    );
    standby.check_ready()
}

// Test-only observation of guest activity. Neither the tag nor its
// generation participates in deciding which pages to copy.
#[derive(Default)]
struct Changed {
    indices: std::collections::BTreeSet<u64>,
    min_delta: Option<u64>,
}

impl Changed {
    fn observe(&mut self, old: &[u8], new: &[u8], id: &[u8]) {
        for (a, b) in old.chunks_exact(PAGE).zip(new.chunks_exact(PAGE)) {
            if &a[..16] != id || a[..24] != b[..24] {
                continue;
            }
            let index = u64::from_le_bytes(a[16..24].try_into().unwrap());
            let before = u64::from_le_bytes(a[24..32].try_into().unwrap());
            let after = u64::from_le_bytes(b[24..32].try_into().unwrap());
            if index < 4096 && before > 0 && after > before {
                self.indices.insert(index);
                let delta = after - before;
                self.min_delta = Some(self.min_delta.map_or(delta, |v| v.min(delta)));
            }
        }
    }
}

// A guest frame can change during a running read. Hash the exact bytes
// applied, never a second read of the live source. The worker hashes the
// receiver independently, in GPA order, only after the writer hands off
// each complete frame. Both maps have already been checked for aliases.
fn direct(
    source: &File,
    mem: &File,
    extents: &[(u64, u64)],
    frames: &[u64],
    id: &[u8],
    seed: bool,
    budget: usize,
    damage: bool,
    mut observer: Option<&mut Changed>,
) -> Result<(String, usize)> {
    const BASE: u64 = 0x40000000;
    const BOARD: u64 = 2 << 30;
    let block = FRAME as u64;
    ensure!(source.metadata()?.len() == BOARD, "wrong source RAM length");
    ensure!(!id.is_empty() && id.len() <= 64, "bad instance token");
    let mut offsets = Vec::with_capacity(frames.len());
    for &(address, len) in extents {
        let start = address.checked_sub(BASE).context("below virt RAM")?;
        ensure!(
            len != 0
                && start % block == 0
                && len % block == 0
                && start < BOARD
                && len <= BOARD - start
                && len / block <= (frames.len() - offsets.len()) as u64,
            "invalid direct RAM range"
        );
        offsets.extend((start..start + len).step_by(FRAME));
    }
    ensure!(
        !frames.is_empty() && offsets.len() == frames.len(),
        "short direct RAM map"
    );
    ensure!(
        !seed || budget >= frames.len() * (FRAME / PAGE),
        "short seed budget"
    );
    std::thread::scope(|scope| {
        let (tx, rx) = std::sync::mpsc::sync_channel::<u64>(1);
        let verifier = std::thread::Builder::new().spawn_scoped(scope, move || -> Result<_> {
            let mut buf = vec![0; FRAME];
            let mut hash = Sha256::new();
            for offset in rx {
                mem.read_exact_at(&mut buf, offset)?;
                hash.update(&buf);
            }
            Ok(format!("{:x}", hash.finalize()))
        })?;
        // Hash the exact source bytes used for each patch. A running VM
        // can change its RAM before a second read. Transfer ownership
        // instead, keeping two frames in circulation and only one queued.
        // The digest worker receives no RAM files or control channels.
        let (ready, pending) = std::sync::mpsc::sync_channel::<Vec<u8>>(1);
        let (recycle, available) = std::sync::mpsc::sync_channel(2);
        for _ in 0..2 {
            recycle
                .send(vec![0; FRAME])
                .context("source buffer setup")?;
        }
        let hasher = std::thread::Builder::new().spawn_scoped(scope, move || -> Result<_> {
            let mut digest = RamDigest::default();
            for frame in pending {
                digest.update(&frame, id);
                // Both buffers fit even if the transfer stopped early.
                recycle.send(frame).context("return source frame")?;
            }
            Ok(digest)
        })?;
        let transfer = (|| -> Result<_> {
            let mut old = vec![0; FRAME];
            let mut pages = 0;
            for (i, (from, &to)) in offsets.into_iter().zip(frames).enumerate() {
                let mut next = available.recv().context("source hasher stopped")?;
                source.read_exact_at(&mut next, from)?;
                if seed {
                    mem.write_all_at(&next, to)?;
                    pages += FRAME / PAGE;
                } else {
                    mem.read_exact_at(&mut old, to)?;
                    if let Some(sample) = observer.as_deref_mut() {
                        sample.observe(&old, &next, id);
                    }
                    pages += patch(mem, to, &old, &next, budget - pages)?;
                }
                if damage && i + 1 == frames.len() {
                    mem.write_all_at(&[next[FRAME - 1] ^ 1], to + block - 1)?;
                }
                tx.send(to).context("receiver readback failed")?;
                ready.send(next).context("source hash failed")?;
            }
            Ok(pages)
        })();
        drop(tx);
        drop(ready);
        let source_result = hasher.join();
        let receiver_result = verifier.join();
        let pages = transfer?;
        let expected = source_result
            .map_err(|_| anyhow::anyhow!("source hasher panicked"))??
            .finish(frames.len() as u64 * block)?;
        let actual = receiver_result.map_err(|_| anyhow::anyhow!("RAM verifier panicked"))??;
        if actual != expected {
            return Err(anyhow::Error::msg(import::RamMismatch));
        }
        Ok((expected, pages))
    })
}

pub(super) fn sweep(
    run: &Run,
    dir: &Path,
    src: &mut Node,
    standby: &mut warm::Standby,
    id: &str,
    extents: &[(u64, u64)],
    pass: Pass,
) -> Result<(String, usize)> {
    let frozen = matches!(pass, Pass::Final);
    let start = Instant::now();
    let state = if frozen { "paused" } else { "running" };
    ensure!(src.status()? == state, "wrong source run state");
    standby.check_ready()?;
    let receiver = import::receiver_frames(&standby.mem, standby.page)?;
    let prior = standby.seed.as_ref();
    let round = prior.map_or(1, |p| p.passes + 1);
    ensure!(!prior.is_some_and(|p| p.frozen), "already frozen");
    let budget = match (round, pass) {
        (1, Pass::Seed) | (3..=5, Pass::Final) => SIZE as usize / PAGE,
        (2..=4, Pass::Refresh(limit)) => limit,
        _ => bail!("out-of-order RAM pass"),
    };
    if let Some(pin) = prior {
        ensure!(
            pin.layout == extents && pin.receiver == receiver,
            "changed pre-copy frame map"
        );
        if let Some(check) = &pin.stop_read {
            ensure!(
                frozen && import::file_id(&standby.mem)? == check.file,
                "changed stop readback binding"
            );
        } else {
            readback(&standby.mem, &receiver.1, &pin.digest)?;
        }
    }
    let mem = &standby.mem;
    let direct_mode = src.source_ram.is_some();
    let rebuild = prior.is_some_and(Seed::rebuild);
    ensure!(
        !rebuild || (direct_mode && frozen && round == 3),
        "invalid frozen rebuild"
    );
    let (digest, spans, pages) = if let Some((source, mode)) = &src.source_ram {
        ensure!(receiver.1.len() == 256, "wrong direct receiver frame count");
        let mut sample = (!frozen
            && round >= 2
            && (guest_clock::pages() || std::env::var_os("AOS_FP_DIRTY").is_some()))
        .then(Changed::default);
        let result = direct(
            source,
            mem,
            extents,
            &receiver.1,
            id.as_bytes(),
            prior.is_none() || rebuild,
            budget,
            frozen && mode == "damage",
            sample.as_mut(),
        );
        if let Some(sample) = sample {
            let limited = result.as_ref().is_err_and(|e| e.is::<RefreshLimit>());
            run.event(
                json!({"phase":"guest-page-pressure","round":round,"budget":budget,
                "advancing_indices":sample.indices.len(),"min_generation_delta":sample.min_delta,
                "limited":limited}),
            )?;
            if limited || result.is_ok() {
                ensure!(
                    (budget == 2048 && limited && sample.indices.len() >= 1024)
                        || (budget == 8192 && result.is_ok() && sample.indices.len() == 4096),
                    "guest memory pressure did not meet the requested scenario"
                );
            }
        }
        let (hash, pages) = result?;
        (hash, receiver.1.len(), pages)
    } else {
        let mut index = 0;
        let mut pages = 0;
        let mut old = vec![0; FRAME];
        let mut new = vec![0; FRAME];
        let path = dir.join("online-span");
        let (digest, spans) = read_ram(extents, None, id.as_bytes(), SIZE, |val, size| {
            ensure!(
                size % FRAME as u64 == 0 && !path.try_exists()?,
                "invalid online span"
            );
            src.monitor
                .call("pmemsave", json!({"val":val,"size":size,"filename":path}))?;
            let span = File::open(&path)?;
            fs::remove_file(&path)?;
            ensure!(span.metadata()?.len() == size, "short online dump");
            for from in (0..size).step_by(FRAME) {
                let &offset = receiver.1.get(index).context("too many guest frames")?;
                span.read_exact_at(&mut new, from)?;
                if prior.is_none() {
                    mem.write_all_at(&new, offset)?;
                    pages += FRAME / PAGE;
                } else {
                    mem.read_exact_at(&mut old, offset)?;
                    pages += patch(mem, offset, &old, &new, budget - pages)?;
                }
                index += 1;
            }
            Ok(span)
        })?;
        ensure!(
            index == receiver.1.len() && index == 256,
            "wrong RAM frame count"
        );
        readback(mem, &receiver.1, &digest)?;
        (digest, spans, pages)
    };
    ensure!(
        if round == 1 || rebuild {
            pages == SIZE as usize / PAGE
        } else {
            pages > 0 && pages < SIZE as usize / PAGE
        },
        "unexpected RAM delta"
    );
    ensure!(
        src.status()? == state
            && standby.node.status()? == "paused"
            && import::receiver_frames(mem, standby.page)? == receiver,
        "board changed during RAM pass"
    );
    warm::require_idle(&standby.port)?;
    run.event(
        json!({"phase":"ram-pass","round":round,"frozen":frozen,"spans":spans,"pages_written":pages,
        "bytes_written":pages*PAGE,"source_bytes":SIZE,"direct":direct_mode,
        "source_hash_buffers":if direct_mode {2}else{0},
        "sha256":digest,"elapsed_us":start.elapsed().as_micros()}),
    )?;
    standby.seed = Some(Seed {
        stop_read: None,
        layout: extents.to_vec(),
        receiver,
        digest: digest.clone(),
        passes: round,
        frozen,
        pages,
    });
    Ok((digest, spans))
}

pub(super) fn online(
    run: &Run,
    dir: &Path,
    src: &mut Node,
    cc: &mut CcClient,
    standby: &mut warm::Standby,
    id: &str,
    damage: bool,
    running_v7: bool,
    limit: usize,
    target: Option<usize>,
) -> Result<Online> {
    let pause = Instant::now();
    if !running_v7 {
        ensure!(
            suspend_guest_via_cc(cc, 0)? == 5,
            "layout suspension failed"
        );
    }
    let page = control_address(run, "source")?;
    let path = dir.join("online-control");
    src.monitor
        .call("pmemsave", json!({"val":page,"size":4096,"filename":path}))?;
    let extents = frame_map(&fs::read(&path)?, page, running_v7)?;
    fs::remove_file(path)?;
    if running_v7 {
        ensure!(
            src.status()? == "running",
            "source halted during layout read"
        );
        run.event(
            json!({"phase":"ram-layout","online_abi":7,"layout_us":pause.elapsed().as_micros()}),
        )?;
    } else {
        ensure!(resume_guest_via_cc(cc, 0)? == 4, "layout resume failed");
        run.event(json!({"phase":"ram-layout","pause_us":pause.elapsed().as_micros()}))?;
    }
    let source = File::open(dir.join("source.raw"))?;
    let before = writes::records(&source, id)?;
    sweep(run, dir, src, standby, id, &extents, Pass::Seed)?;
    // A fast seed can finish inside one writer period. Keep the source
    // running until a new sector is visible before starting the next pass.
    let at_seed = writes::records(&source, id)?;
    let dwell = Instant::now();
    while writes::records(&source, id)? <= before {
        ensure!(
            dwell.elapsed() < Duration::from_secs(12),
            "online writer stalled"
        );
        sleep(Duration::from_millis(20));
    }
    run.event(json!({"phase":"ram-between-passes","at_seed":at_seed,
        "before_refresh":writes::records(&source,id)?,"dwell_us":dwell.elapsed().as_micros()}))?;
    if damage {
        let offset = standby.seed.as_ref().context("no seed")?.receiver.1[255] + FRAME as u64 - 1;
        let mut byte = [0];
        standby.mem.read_exact_at(&mut byte, offset)?;
        byte[0] ^= 1;
        standby.mem.write_all_at(&byte, offset)?;
    }
    let mut outcome = Online::Ready;
    let result = loop {
        let result = sweep(run, dir, src, standby, id, &extents, Pass::Refresh(limit));
        let Some(goal) = target else { break result };
        if result.is_err() {
            break result;
        }
        let seed = standby.seed.as_ref().context("missing refresh")?;
        let attempt = seed.passes - 1;
        let met = seed.pages <= goal;
        run.event(
            json!({"phase":"ram-convergence","attempt":attempt,"goal":goal,
            "pages":seed.pages,"met":met}),
        )?;
        if met {
            break result;
        }
        if attempt == 3 {
            standby.check_ready()?;
            standby.seed = None;
            outcome = Online::Nonconvergent;
            break result;
        }
    };
    let exhausted = running_v7 && !damage && result.as_ref().is_err_and(|e| e.is::<RefreshLimit>());
    if damage {
        ensure!(
            result.is_err_and(|e| e.is::<import::RamMismatch>())
                && standby.node.status()? == "paused",
            "corruption was not rejected"
        );
        warm::require_idle(&standby.port)?;
    } else if exhausted {
        outcome = Online::Limited;
        standby.check_ready()?;
        standby.seed = None;
        run.event(json!({"phase":"refresh-limit","pages_written":limit,"first_refused":limit+1}))?;
    } else {
        result?;
    }
    let after = writes::records(&source, id)?;
    ensure!(
        after > before && src.status()? == "running",
        "no writer progress during online passes"
    );
    run.event(
        json!({"phase":"ram-online-progress","before":before,"after":after,"seed_rejected":damage}),
    )?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_requires_distinct_advancing_instance_pages() {
        let id = b"0123456789abcdef";
        let page = |index: u64, generation: u64| {
            let mut p = [0u8; PAGE];
            p[..16].copy_from_slice(id);
            p[16..24].copy_from_slice(&index.to_le_bytes());
            p[24..32].copy_from_slice(&generation.to_le_bytes());
            p
        };
        let mut sample = Changed::default();
        sample.observe(&page(1, 1), &page(1, 6), id);
        sample.observe(&page(1, 1), &page(1, 6), id);
        sample.observe(&page(2, 4), &page(2, 7), id);
        sample.observe(&page(3, 4), &page(3, 2), id);
        sample.observe(&page(4, 1), &page(5, 2), id);
        sample.observe(&page(4096, 1), &page(4096, 2), id);
        sample.observe(&page(6, 0), &page(6, 2), id);
        sample.observe(&page(7, 1), &page(7, 2), b"fedcba9876543210");
        assert_eq!(sample.indices.into_iter().collect::<Vec<_>>(), [1, 2]);
        assert_eq!(sample.min_delta, Some(3));
    }

    #[test]
    fn convergence_requires_a_stricter_goal_than_the_cap() {
        let parse = |v: &str, allowed| convergence(Some(std::ffi::OsStr::new(v)), allowed);
        assert_eq!(parse("8191", true).unwrap(), Some(8191));
        assert!(parse("2048", false).is_err());
        for v in ["", "8192", "0", "081", "-1", "9216"] {
            assert!(parse(v, true).is_err());
        }
    }

    #[test]
    fn direct_sweep_orders_frames_and_rejects_damage() -> Result<()> {
        let source = tempfile::tempfile()?;
        let dst = tempfile::tempfile()?;
        let block = FRAME as u64;
        let base = 0x40000000;
        let spans = [(base + block, block), (base, block)];
        let frames = [2 * block, 0];
        source.set_len(2 << 30)?;
        dst.set_len(3 * block)?;
        source.write_all_at(b"left", 2 * block - 4)?;
        source.write_all_at(b"right", 0)?;
        dst.write_all_at(b"untouched", block)?;
        let copy = |seed, budget, damage| {
            direct(
                &source,
                &dst,
                &spans,
                &frames,
                b"leftright",
                seed,
                budget,
                damage,
                None,
            )
        };
        let total = 2 * FRAME / PAGE;
        assert!(copy(true, total - 1, false).is_err());
        let (hash, pages) = copy(true, total, false)?;
        assert_eq!(pages, total);
        let mut expected = vec![0; 2 * FRAME];
        expected[FRAME - 4..FRAME + 5].copy_from_slice(b"leftright");
        assert_eq!(hash, format!("{:x}", Sha256::digest(&expected)));
        readback(&dst, &frames, &hash)?;
        source.write_all_at(b"x", block)?;
        source.write_all_at(b"y", block - 1)?;
        assert!(copy(false, 1, false).unwrap_err().is::<RefreshLimit>());
        let mut byte = [1];
        dst.read_exact_at(&mut byte, block - 1)?;
        assert_eq!(byte, [0]);
        let (new_hash, changed) = copy(false, 1, false)?;
        assert_eq!(changed, 1);
        expected[0] = b'x';
        expected[2 * FRAME - 1] = b'y';
        assert_eq!(new_hash, format!("{:x}", Sha256::digest(expected)));
        assert!(copy(false, total, true)
            .unwrap_err()
            .is::<import::RamMismatch>());
        let mut middle = [0; 9];
        dst.read_exact_at(&mut middle, block)?;
        assert_eq!(&middle, b"untouched");
        // Rebuilding a corrupted image replaces every frame, including
        // unchanged pages, and performs a full independent readback.
        assert_eq!(copy(true, total, false)?, (new_hash.clone(), total));
        readback(&dst, &frames, &new_hash)?;
        assert!(copy(true, total, true)
            .unwrap_err()
            .is::<import::RamMismatch>());
        assert!(image_hash(&dst, &[u64::MAX]).is_err());
        for bad in [
            (base - 1, block),
            (base, 1),
            (base, 0),
            (base, 3 * block),
            (0xc0000000 - block, 2 * block),
        ] {
            assert!(direct(
                &source,
                &dst,
                &[bad],
                &frames,
                b"x",
                true,
                total,
                false,
                None
            )
            .is_err());
        }
        assert!(
            direct(&source, &dst, &spans, &frames, b"missing", true, total, false, None).is_err()
        );
        source.set_len(block)?;
        assert!(copy(true, total, false).is_err());
        Ok(())
    }

    #[test]
    fn direct_recycles_frames_and_joins_on_partial_failure() -> Result<()> {
        let source = tempfile::tempfile()?;
        source.set_len(2 << 30)?;
        let receiver = tempfile::NamedTempFile::new()?;
        let mem = receiver.as_file();
        let block = FRAME as u64;
        let frames = [4 * block, 0, 3 * block, block, 2 * block];
        let spans = [(0x40000000, 5 * block)];
        let mut image = vec![0; 5 * FRAME];
        for i in 0..5 {
            image[i * FRAME + 123] = i as u8 + 1;
        }
        let token = b"recycled";
        image[4 * FRAME - 3..4 * FRAME + 5].copy_from_slice(token);
        source.write_all_at(&image, 0)?;
        let pages = image.len() / PAGE;
        let copy = |file: &File, seed, limit| {
            direct(
                &source, file, &spans, &frames, token, seed, limit, false, None,
            )
        };
        let expected = format!("{:x}", Sha256::digest(&image));
        assert_eq!(copy(mem, true, pages)?, (expected.clone(), pages));
        assert_eq!(copy(mem, false, 0)?, (expected, 0));
        source.write_all_at(b"x", 3 * block + 100)?;
        assert!(copy(mem, false, 0).unwrap_err().is::<RefreshLimit>());
        image[3 * FRAME + 100] = b'x';
        assert_eq!(
            copy(mem, false, 1)?,
            (format!("{:x}", Sha256::digest(&image)), 1)
        );
        let write_only = File::options().write(true).open(receiver.path())?;
        assert!(copy(&write_only, true, pages).is_err());
        let read_only = File::open(receiver.path())?;
        assert!(copy(&read_only, true, pages).is_err());
        Ok(())
    }

    #[test]
    fn refresh_stops_before_first_excess_page() -> Result<()> {
        let limit = |s: &str, ok| refresh_limit(Some(std::ffi::OsStr::new(s)), ok);
        assert_eq!(limit("1", true)?, 1);
        assert!(limit("1", false).is_err());
        for text in ["", "0", "01", "-1", "2 ", "131072", "18446744073709551616"] {
            assert!(limit(text, true).is_err());
        }
        let f = tempfile::tempfile()?;
        f.set_len((3 * PAGE) as u64)?;
        let first = patch(&f, 0, &[0; PAGE], &[1; PAGE], 1)?;
        assert_eq!(first, 1);
        assert!(patch(&f, PAGE as u64, &[0; PAGE], &[2; PAGE], 1 - first)
            .unwrap_err()
            .is::<RefreshLimit>());
        assert!(patch(&f, PAGE as u64, &[0; 2 * PAGE], &[3; 2 * PAGE], 1)
            .unwrap_err()
            .is::<RefreshLimit>());
        let mut bytes = [0; 3 * PAGE];
        f.read_exact_at(&mut bytes, 0)?;
        assert_eq!(bytes[..PAGE], [1; PAGE]);
        assert_eq!(bytes[PAGE..2 * PAGE], [3; PAGE]);
        assert_eq!(bytes[2 * PAGE..], [0; PAGE]);
        Ok(())
    }

    #[test]
    fn frame_map_rejects_aliases_and_preserves_guest_order() -> Result<()> {
        let mut words = [0u64; 512];
        words[..7].copy_from_slice(&[0x414f534558503031, 5, 256, 0x40000000, 36, 24, 1]);
        words[399] = 0x80201000;
        for i in 0..256 {
            words[7 + i] = 0x40000000 + i as u64 * FRAME as u64;
        }
        let parse = |w: &[u64]| {
            layout(
                &w.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>(),
                0x80000000,
            )
        };
        assert_eq!(parse(&words)?, [(0x40000000, SIZE)]);
        let mut header = words;
        let online = |w: &[u64]| {
            frame_map(
                &w.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>(),
                0x80000000,
                true,
            )
        };
        assert!(online(&header).is_err());
        header[1] = 7;
        assert!(online(&header).is_err());
        header[6] = 0;
        assert_eq!(online(&header)?, parse(&words)?);
        assert!(parse(&header).is_err());
        header[7] = header[8];
        assert!(online(&header).is_err());
        words.swap(7, 8);
        assert_eq!(
            parse(&words)?,
            [
                (0x40200000, FRAME as u64),
                (0x40000000, FRAME as u64),
                (0x40400000, SIZE - 2 * FRAME as u64)
            ]
        );
        for bad in [words[8], 0x40000001, 0x80000000, 0x80200000, 0xc0000000] {
            words[7] = bad;
            assert!(parse(&words).is_err());
        }
        Ok(())
    }

    #[test]
    fn final_pin_requires_exact_bytes_order_and_pass_count() -> Result<()> {
        let mem = tempfile::tempfile()?;
        mem.set_len(2 * FRAME as u64)?;
        let zero = vec![0; FRAME];
        let mut changed = zero.clone();
        changed[0] = 1;
        changed[PAGE - 1] = 2;
        changed[FRAME - 1] = 3;
        assert_eq!(patch(&mem, FRAME as u64, &zero, &changed, 2)?, 2);
        assert_eq!(patch(&mem, 0, &zero, &zero, 0)?, 0);
        assert!(patch(&mem, 0, &zero, &changed[1..], 2).is_err());
        let offsets = vec![FRAME as u64, 0];
        let digest = format!("{:x}", Sha256::digest([changed, zero].concat()));
        let mut seed = Seed {
            stop_read: None,
            receiver: (42, offsets.clone()),
            passes: 3,
            frozen: true,
            pages: 1,
            digest: digest.clone(),
            layout: vec![],
        };
        let hash = json!(digest);
        seed.verify(&mem, 42, &offsets, &hash)?;
        assert!(seed.verify(&mem, 42, &[0, FRAME as u64], &hash).is_err());
        assert!(seed.verify(&mem, 43, &offsets, &hash).is_err());
        assert!(seed.verify(&mem, 42, &offsets, &json!("wrong")).is_err());
        seed.passes = 2;
        assert!(seed.verify(&mem, 42, &offsets, &hash).is_err());
        seed.passes = 3;
        seed.frozen = false;
        assert!(seed.verify(&mem, 42, &offsets, &hash).is_err());
        seed.frozen = true;
        seed.passes = 5;
        seed.verify(&mem, 42, &offsets, &hash)?;
        mem.write_all_at(&[7], 0)?;
        assert!(seed
            .verify(&mem, 42, &offsets, &hash)
            .unwrap_err()
            .is::<import::RamMismatch>());
        Ok(())
    }
}

// The prior image remains private to this paused board. No transfer,
// QMP operations on the receiver or frame writes until both sides join.
pub(super) fn during_stop<T>(
    run: &Run,
    standby: &mut warm::Standby,
    allow_rebuild: bool,
    stop: impl FnOnce() -> Result<T>,
) -> Result<(T, bool)> {
    ensure!(
        standby.node.status()? == "paused",
        "receiver running before stop"
    );
    warm::require_idle(&standby.port)?;
    let seed = standby.seed.as_mut().context("missing previous RAM pass")?;
    let mem = &standby.mem;
    let file = import::file_id(mem)?;
    let mut observed = String::new();
    ensure!(
        !seed.frozen
            && seed.passes == 2
            && seed.stop_read.is_none()
            && import::receiver_frames(mem, standby.page)? == seed.receiver,
        "wrong receiver before stop"
    );
    let mut stopped = None;
    let start = Instant::now();
    let (stop_us, ram_us) = import::stage_pair(
        true,
        || {
            stopped = Some(stop()?);
            Ok(())
        },
        || {
            observed = image_hash(mem, &seed.receiver.1)?;
            Ok(())
        },
    )?;
    let total_us = start.elapsed().as_micros();
    let rebuild = observed != seed.digest;
    if rebuild && !allow_rebuild {
        return Err(anyhow::Error::msg(import::RamMismatch));
    }
    ensure!(
        standby.node.status()? == "paused",
        "receiver resumed during stop"
    );
    warm::require_idle(&standby.port)?;
    run.event(
        json!({"phase":"stop-read","sha256":seed.digest,"observed":observed,
        "stop_us":stop_us,"ram_us":ram_us,"total_us":total_us}),
    )?;
    if rebuild {
        run.event(json!({"phase":"reseed-required","expected":seed.digest,"observed":observed}))?;
    }
    seed.stop_read = Some(StopRead { file, rebuild });
    Ok((stopped.context("missing source stop result")?, rebuild))
}

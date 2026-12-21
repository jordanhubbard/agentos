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

pub(super) struct Seed {
    layout: Vec<(u64, u64)>,
    receiver: (u64, Vec<u64>),
    digest: String,
    passes: u8,
}

fn patch(mem: &File, offset: u64, old: &[u8], new: &[u8]) -> Result<usize> {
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
            mem.write_all_at(b, offset + (i * PAGE) as u64)?;
            count += 1;
        }
    }
    Ok(count)
}

fn readback(mem: &File, frames: &[u64], expected: &str) -> Result<()> {
    let mut buf = vec![0; FRAME];
    let mut hash = Sha256::new();
    for &offset in frames {
        mem.read_exact_at(&mut buf, offset)?;
        hash.update(&buf);
    }
    if format!("{:x}", hash.finalize()) != expected {
        return Err(anyhow::Error::msg(import::RamMismatch));
    }
    Ok(())
}

impl Seed {
    pub(super) fn verify(&self, mem: &File, dist: u64, frames: &[u64], hash: &Value) -> Result<()> {
        ensure!(
            self.passes == 3
                && self.receiver.0 == dist
                && self.receiver.1 == frames
                && *hash == self.digest,
            "changed pre-copy state"
        );
        readback(mem, frames, &self.digest)
    }
}

pub(super) fn sweep(
    run: &Run,
    dir: &Path,
    src: &mut Node,
    standby: &mut warm::Standby,
    id: &str,
    extents: &[(u64, u64)],
    frozen: bool,
) -> Result<(String, usize)> {
    let start = Instant::now();
    let state = if frozen { "paused" } else { "running" };
    ensure!(src.status()? == state, "wrong source run state");
    standby.check_ready()?;
    let receiver = import::receiver_frames(&standby.mem, standby.page)?;
    let prior = standby.seed.as_ref();
    let round = prior.map_or(1, |p| p.passes + 1);
    ensure!(
        matches!((round, frozen), (1 | 2, false) | (3, true)),
        "out-of-order RAM pass"
    );
    if let Some(pin) = prior {
        ensure!(
            pin.layout == extents && pin.receiver == receiver,
            "changed pre-copy frame map"
        );
        readback(&standby.mem, &receiver.1, &pin.digest)?;
    }
    let mem = &standby.mem;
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
                pages += patch(mem, offset, &old, &new)?;
            }
            index += 1;
        }
        Ok(span)
    })?;
    ensure!(
        index == receiver.1.len()
            && index == 256
            && pages > 0
            && (round == 1 || pages < SIZE as usize / PAGE),
        "unexpected RAM delta"
    );
    readback(mem, &receiver.1, &digest)?;
    ensure!(
        src.status()? == state
            && standby.node.status()? == "paused"
            && import::receiver_frames(mem, standby.page)? == receiver,
        "board changed during RAM pass"
    );
    warm::require_idle(&standby.port)?;
    run.event(json!({"phase":"ram-pass","round":round,"frozen":frozen,"spans":spans,"pages_written":pages,
        "bytes_written":pages*PAGE,"source_bytes":SIZE,"sha256":digest,"elapsed_us":start.elapsed().as_micros()}))?;
    standby.seed = Some(Seed {
        layout: extents.to_vec(),
        receiver,
        digest: digest.clone(),
        passes: round,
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
) -> Result<()> {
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
    sweep(run, dir, src, standby, id, &extents, false)?;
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
    let result = sweep(run, dir, src, standby, id, &extents, false);
    if damage {
        ensure!(
            result.is_err_and(|e| e.is::<import::RamMismatch>())
                && standby.node.status()? == "paused",
            "corruption was not rejected"
        );
        warm::require_idle(&standby.port)?;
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
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(patch(&mem, FRAME as u64, &zero, &changed)?, 2);
        assert_eq!(patch(&mem, 0, &zero, &zero)?, 0);
        assert!(patch(&mem, 0, &zero, &changed[1..]).is_err());
        let offsets = vec![FRAME as u64, 0];
        let digest = format!("{:x}", Sha256::digest([changed, zero].concat()));
        let mut seed = Seed {
            receiver: (42, offsets.clone()),
            passes: 3,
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
        mem.write_all_at(&[7], 0)?;
        assert!(seed
            .verify(&mem, 42, &offsets, &hash)
            .unwrap_err()
            .is::<import::RamMismatch>());
        Ok(())
    }
}

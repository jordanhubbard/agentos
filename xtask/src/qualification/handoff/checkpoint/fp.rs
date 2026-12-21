// Test workload for the stock AArch64 Linux guest. All endpoints are
// confined to this run's private switch. No persistent guest changes.
use super::*;

pub(in super::super) fn enabled(s: Suite) -> bool {
    matches!(
        s,
        Suite::CheckpointFpBoard
            | Suite::CheckpointFpDamage
            | Suite::CheckpointFpGuest
            | Suite::CheckpointFpReject
            | Suite::CheckpointFpAbort
    )
}

fn expected(id: &str) -> Result<Vec<u8>> {
    ensure!(
        id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid FP instance"
    );
    let mut data = Vec::new();
    for i in 0..32u8 {
        data.extend(id.bytes().map(|b| b ^ i));
    }
    data.extend(0x400000u64.to_le_bytes());
    data.extend(0x8000001u64.to_le_bytes());
    Ok(data)
}

pub(super) fn start(
    run: &Run,
    dir: &Path,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    relocated: bool,
) -> Result<()> {
    let base = if relocated { 0x420000u64 } else { 0x410000 };
    let link = format!("-Wl,-Ttext={base:#x},--build-id=none,-z,max-page-size=4096");
    let elf = run.dir.join("arm-fp");
    run.step(
        "fp-build",
        Command::new("clang")
            .args([
                "--target=aarch64-linux-gnu",
                "-nostdlib",
                "-static",
                "-fuse-ld=lld",
                &link,
                "-o",
            ])
            .arg(&elf)
            .arg("tests/guest/arm_fp.S"),
        30,
    )?;
    let mut packet = fs::read(&elf)?;
    ensure!(
        packet.len() <= 8192 && packet.get(24..32) == Some(base.to_le_bytes().as_slice()),
        "wrong probe layout"
    );
    packet.resize(12288, 0);
    packet[8208..8720].copy_from_slice(&expected(id)?[..512]);
    let pin = format!("{:x}", Sha256::digest(&packet));
    let mut stream = UnixStream::connect(dir.join("fp"))?;
    let timeout = Some(Duration::from_secs(15));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    super::super::super::super::cc_send_console_line(
        cc,
        0,
        format!("wget -q -O /tmp/fppkg http://10.0.2.100:82/{id}").as_bytes(),
    )?;
    let mut request = Vec::new();
    let start = Instant::now();
    while !request.ends_with(b"\r\n\r\n") {
        ensure!(
            start.elapsed() < Duration::from_secs(15),
            "FP request timeout"
        );
        ensure!(request.len() < 4096, "oversize FP request");
        let mut b = [0];
        stream.read_exact(&mut b)?;
        request.push(b[0]);
    }
    ensure!(
        request.starts_with(format!("GET /{id} HTTP/").as_bytes()),
        "wrong FP request"
    );
    write!(
        stream,
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
        packet.len()
    )?;
    stream.write_all(&packet)?;
    let setup=node.challenge(cc,profile,&format!(
        "if test \"$(sha256sum /tmp/fppkg | cut -c1-64)\" = {pin} && \
         dd if=/tmp/fppkg of=/tmp/fp bs=4096 count=2 && chmod +x /tmp/fp && \
         dd if=/tmp/fppkg of=/tmp/ctrl bs=4096 skip=2; then \
         /tmp/fp 3<>/tmp/ctrl >/tmp/out & fpid=$!; sleep 1; \
         if kill -0 $fpid && test \"$(dd if=/tmp/ctrl bs=1 count=1 2>/dev/null)\" = R; then echo armed-$fpid; fi; fi; printf 'probe-%s\\n' ready"),"probe-ready")?;
    fs::write(run.dir.join("fp-start.console"), &setup)?;
    let pid = setup
        .lines()
        .find_map(|l| l.trim().strip_prefix("armed-")?.parse::<u32>().ok())
        .context("FP probe did not start")?;
    run.event(json!({"phase":"fp-armed","pid":pid,"package_sha256":pin,"elf":sha256_file(&elf)?}))
}

pub(super) fn live(cpu: &[u8], id: &str) -> Result<bool> {
    live_at(cpu, id, 0x410100)
}
pub(super) fn live_at(cpu: &[u8], id: &str, pc: u64) -> Result<bool> {
    ensure!(cpu.len() >= 8 * 8 && id.len() == 16, "short FP witness");
    let word = |n: usize| u64::from_le_bytes(cpu[n * 8..n * 8 + 8].try_into().unwrap());
    Ok(matches!(word(0).wrapping_sub(pc), 0 | 4 | 8)
        && word(2) & 31 == 0
        && &cpu[48..64] == id.as_bytes())
}

pub(super) fn finish(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    damage: bool,
) -> Result<()> {
    let signal = if damage { "X" } else { "G" };
    let output = node.challenge(
        cc,
        profile,
        &format!(
            "if kill -0 $fpid && printf {signal} | dd of=/tmp/ctrl bs=1 conv=notrunc; then \
         wait $fpid && wc -c /tmp/out && sha256sum /tmp/out; od -An -tx1 -N16 /tmp/out; \
         od -An -tx1 -j496 /tmp/out; fi; printf 'probe-%s\\n' captured"
        ),
        "probe-captured",
    )?;
    fs::write(run.dir.join("fp-end.console"), &output)?;
    let observed = output
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let digest = parts.next()?;
            (digest.len() == 64
                && digest.bytes().all(|b| b.is_ascii_hexdigit())
                && parts.next() == Some("/tmp/out"))
            .then_some(digest)
        })
        .context("missing FP digest")?;
    let mut data = expected(id)?;
    let good = format!("{:x}", Sha256::digest(&data));
    data[496..512].fill(0);
    let bad = format!("{:x}", Sha256::digest(&data));
    run.event(json!({"phase":"fp-result","expected":good,"observed":observed,"damage":damage,"matched":good==observed}))?;
    if damage {
        ensure!(
            observed == bad && bad != good,
            "incorrect FP damage response"
        );
    } else {
        ensure!(observed == good, "FP/SIMD continuity failed");
    }
    Ok(())
}

pub(super) fn validate(run: &Run, raw: &[u8], id: &str, stage: &str) -> Result<String> {
    ensure!(
        raw.len() == 4096 && live(&raw[263 * 8..], id)?,
        "missing register witness"
    );
    let bank = &raw[439 * 8..505 * 8];
    let digest = format!("{:x}", Sha256::digest(bank));
    let matched = bank == expected(id)?;
    run.event(json!({"phase":"fp-bank","stage":stage,"sha256":digest,"matched":matched}))?;
    ensure!(matched, "unexpected FP bank at {stage}");
    Ok(digest)
}

// Convert packed v6 pending IDs back to the original interrupt file layout.
pub(super) fn normalize(
    run: &Run,
    raw: &mut [u8],
    id: &str,
    name: &str,
    dir: &Path,
) -> Result<Option<String>> {
    ensure!(raw.len() == 4096, "short control");
    if raw[8..16] != 6u64.to_le_bytes() {
        return Ok(None);
    }
    let digest = validate(run, raw, id, name)?;
    fs::write(dir.join("fp.bin"), &raw[439 * 8..505 * 8])?;
    raw.copy_within(438 * 8..439 * 8, 470 * 8);
    for i in (0..64).rev() {
        let pos = 406 * 8 + i * 4;
        let val = u32::from_le_bytes(raw[pos..pos + 4].try_into()?);
        raw[(406 + i) * 8..(407 + i) * 8].copy_from_slice(&u64::from(val).to_le_bytes());
    }
    raw[8..16].copy_from_slice(&5u64.to_le_bytes());
    Ok(Some(digest))
}

#[test]
fn witness_binds_both_tags_mode_and_instruction() -> Result<()> {
    let id = "0123456789abcdef";
    let mut cpu = [0; 64];
    cpu[48..].copy_from_slice(id.as_bytes());
    for offset in [0, 4, 8, 12] {
        cpu[..8].copy_from_slice(&(0x410100u64 + offset).to_le_bytes());
        assert_eq!(live(&cpu, id)?, offset < 12);
    }
    cpu[0] = 0;
    for mode in [4, 5, 16] {
        cpu[16] = mode;
        assert!(!live(&cpu, id)?);
    }
    cpu[16] = 0;
    assert!(live(&cpu, id)?);
    for byte in [48, 63] {
        cpu[byte] ^= 1;
        assert!(!live(&cpu, id)?);
        cpu[byte] ^= 1;
    }
    assert!(live(&cpu[..63], id).is_err());
    let data = expected(id)?;
    assert_eq!(data.len(), 528);
    assert_eq!(
        data[..512]
            .chunks_exact(16)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        32
    );
    Ok(())
}

pub(super) fn require_damage(run: &Run, raw: &[u8], id: &str) -> Result<()> {
    let mut altered = expected(id)?;
    altered[496] ^= 1;
    ensure!(
        raw.len() == 4096 && raw[8..16] == 6u64.to_le_bytes() && raw[439 * 8..505 * 8] == altered,
        "wrong FP damage readback"
    );
    let err = validate(run, raw, id, "damaged-target")
        .err()
        .context("damaged FP readback accepted")?;
    ensure!(
        err.to_string() == "unexpected FP bank at damaged-target",
        "wrong FP rejection"
    );
    Ok(())
}

// Test workload for the stock AArch64 Linux guest. All endpoints are
// confined to this run's private switch. No persistent guest changes.
use super::*;

pub(in super::super) fn enabled(s: Suite) -> bool {
    matches!(
        s,
        Suite::CheckpointFpBoard | Suite::CheckpointFpDamage | Suite::CheckpointFpGuest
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
) -> Result<()> {
    let elf = run.dir.join("arm-fp");
    run.step(
        "fp-build",
        Command::new("clang")
            .args([
                "--target=aarch64-linux-gnu",
                "-nostdlib",
                "-static",
                "-fuse-ld=lld",
                "-Wl,-Ttext=0x410000,--build-id=none,-z,max-page-size=4096",
                "-o",
            ])
            .arg(&elf)
            .arg("tests/guest/arm_fp.S"),
        30,
    )?;
    let mut packet = fs::read(&elf)?;
    ensure!(
        packet.len() <= 8192 && packet.get(24..32) == Some(0x410000u64.to_le_bytes().as_slice()),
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
    while !request.ends_with(b"\r\n\r\n") {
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
    ensure!(cpu.len() >= 8 * 8 && id.len() == 16, "short FP witness");
    let word = |n: usize| u64::from_le_bytes(cpu[n * 8..n * 8 + 8].try_into().unwrap());
    Ok(matches!(word(0), 0x410100 | 0x410104 | 0x410108)
        && word(2) & 15 == 0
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
         sleep 1; wc -c /tmp/out; sha256sum /tmp/out; od -An -tx1 -N16 /tmp/out; \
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

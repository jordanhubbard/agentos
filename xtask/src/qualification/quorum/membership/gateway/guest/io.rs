//! One private HTTP response, split across suspension, and one private
//! virtio disk. Never open an operator-supplied disk or listen on a LAN.
use super::*;
const HALF: usize = 16384;
const BYTES: usize = 64 << 20;
const SECTOR: usize = 16384;
pub(super) const RECORD_OFFSET: u64 = (SECTOR * 512) as u64;

fn content(id: &str, complete: bool) -> Vec<u8> {
    let mut data = id.repeat(HALF / 32).into_bytes();
    if complete {
        let suffix = format!("{:x}", Sha256::digest(id.as_bytes()));
        data.extend(suffix.repeat(HALF / 64).bytes());
    }
    data
}
fn digest(id: &str, complete: bool) -> String {
    format!("{:x}", Sha256::digest(content(id, complete)))
}

pub(super) fn connect(node: &Managed) -> Result<UnixStream> {
    let path = node._sockets.path().join("http");
    let stream = UnixStream::connect(&path)?;
    fs::remove_file(path)?;
    stream.set_read_timeout(Some(Duration::from_secs(120)))?;
    stream.set_write_timeout(Some(Duration::from_secs(10)))?;
    Ok(stream)
}
pub(super) fn send_prefix(run: &Run, s: &mut UnixStream, id: &str) -> Result<()> {
    let mut req = Vec::new();
    let start = Instant::now();
    while !req.ends_with(b"\r\n\r\n") {
        ensure!(
            req.len() < 4096 && start.elapsed() < Duration::from_secs(120),
            "request limit"
        );
        req.push(byte(s)?);
    }
    ensure!(
        req.starts_with(format!("GET /{id} HTTP/").as_bytes()),
        "wrong guest request"
    );
    fs::write(run.dir.join(format!("{id}.http")), &req)?;
    write!(s, "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n", 2 * HALF)?;
    s.write_all(&content(id, false))?;
    run.event(json!({"http_prefix":id,"bytes":HALF,"sha256":digest(id,false)}))
}
pub(super) fn send_tail(run: &Run, s: &mut UnixStream, id: &str) -> Result<()> {
    s.write_all(&content(id, true)[HALF..])?;
    run.event(json!({"http_tail_during_suspend":id,"bytes":HALF,"combined":digest(id,true)}))
}

pub(super) fn read_parent(
    cc: &mut CcClient,
    p: &HostProfilePlan,
    h: u32,
    old: &str,
) -> Result<String> {
    let mut sector = format!("{old}-{}\n", digest(old, false)).into_bytes();
    sector.resize(512, 0);
    let expected = format!("{:x}", Sha256::digest(&sector));
    let cmd=format!("test ! -e /tmp/owner && d=$(dd if=/dev/vda bs=512 skip={SECTOR} count=1 2>/dev/null | sha256sum) && printf 'prior-%s end\\n' ${{d%% *}}");
    cc_send_console_line(cc, h, cmd.as_bytes())?;
    ensure!(
        expect(cc, p, h, " end\r\n")?.contains(&format!("prior-{expected} end")),
        "missing inherited sector"
    );
    Ok(expected)
}
pub(super) fn launch(cc: &mut CcClient, h: u32, id: &str) -> Result<()> {
    // Restrict the write probe even if the expected device was not attached.
    let launch=format!("test \"$(cat /sys/block/vda/size)\" = 131072 && ifconfig eth0 10.0.2.15 up && (wget -q -O /tmp/body http://10.0.2.100/{id} && touch /tmp/fetched) &");
    cc_send_console_line(cc, h, launch.as_bytes())?;
    Ok(())
}
pub(super) fn transfer(
    cc: &mut CcClient,
    p: &HostProfilePlan,
    h: u32,
    id: &str,
    complete: bool,
    restored: bool,
) -> Result<()> {
    let wait = if complete {
        "test -e /tmp/fetched"
    } else {
        "test -f /tmp/body && test \"$(wc -c </tmp/body)\" -eq 16384"
    };
    let n = usize::from(complete);
    let sector = SECTOR + n + usize::from(restored);
    let cmd=format!("until {wait}; do sleep 1; done; d=$(sha256sum /tmp/body) && d=${{d%% *}} && echo {id}-$d | dd of=/dev/vda bs=512 seek={sector} 2>/dev/null && sync && printf 'received-%s-%s end\\n' {n} $d");
    let marker = format!("received-{n}-{}", digest(id, complete));
    ensure!(!cmd.contains(&marker), "echoable HTTP proof");
    cc_send_console_line(cc, h, cmd.as_bytes())?;
    let text = expect(cc, p, h, " end\r\n")?;
    ensure!(text.contains(&marker), "HTTP digest mismatch");
    Ok(())
}

pub(super) fn verify(
    run: &Run,
    s: &mut UnixStream,
    node: &Managed,
    id: &str,
    lose: bool,
) -> Result<String> {
    ensure!(s.read(&mut [0])? == 0, "extra network request");
    verify_disk(
        run,
        &node._sockets.path().join("guest.raw"),
        node.recovery.as_ref(),
        id,
        lose,
    )
}

pub(super) fn verify_disk(
    run: &Run,
    disk: &Path,
    recovery: Option<&Recovery>,
    id: &str,
    lose: bool,
) -> Result<String> {
    ensure!(
        disk.symlink_metadata()?.is_file() && fs::metadata(disk)?.len() == BYTES as u64,
        "unexpected disk"
    );
    let damage = !lose && std::env::var("AOS_CLUSTER_GUEST_DAMAGE").as_deref() == Ok("disk");
    use std::os::unix::fs::{FileExt, OpenOptionsExt};
    let mut file = File::options()
        .read(true)
        .write(damage)
        .custom_flags(libc::O_NOFOLLOW)
        .open(disk)?;
    if damage {
        file.write_all_at(&[0x5a], BYTES as u64 - 1)?;
        file.sync_all()?;
        run.event(json!({"damaged":id,"offset":BYTES-1}))?;
    }
    let inherited = usize::from(recovery.is_some());
    let mut buf = [0; 65536];
    let mut hash = Sha256::new();
    for i in 0..BYTES / buf.len() {
        file.read_exact(&mut buf)?;
        hash.update(buf);
        if i == RECORD_OFFSET as usize / buf.len() {
            if let Some(parent) = recovery {
                let record = format!("{}-{}\n", parent.id, digest(&parent.id, false));
                ensure!(
                    buf.starts_with(record.as_bytes()),
                    "inherited record changed"
                );
                buf[..record.len()].fill(0);
            }
            for n in 0..if lose { 1 } else { 2 } {
                let record = format!("{id}-{}\n", digest(id, n == 1));
                let start = (n + inherited) * 512;
                let bytes = &mut buf[start..start + record.len()];
                ensure!(bytes == record.as_bytes(), "disk record {n} differs");
                bytes.fill(0);
            }
        }
        ensure!(
            buf.iter().all(|b| *b == 0),
            "unexpected disk change in chunk {i}"
        );
    }
    let result = format!("{:x}", hash.finalize());
    run.event(json!({"verified_disk":id,"records":if lose{1}else{2+inherited},"bytes":BYTES,"sha256":result,"requests":1}))?;
    Ok(result)
}

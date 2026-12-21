// One-shot private block service. No address, pathname or local capability
// from the wire selects a file. Only the launcher owns the other endpoint.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::{
    fd::{AsFd, AsRawFd, OwnedFd},
    unix::fs::{FileExt, MetadataExt},
};

const SIZE: usize = 64 << 20;
const SECTOR: usize = 512;
const LOST: i32 = 86;
const MAX_ROUNDS: u32 = 5;

fn bind(id: &str, seq: u32) -> Result<[u8; 32]> {
    ensure!(
        id.len() == 16
            && id.bytes().all(|c| c.is_ascii_hexdigit())
            && (1..=MAX_ROUNDS).contains(&seq),
        "invalid replica binding"
    );
    let mut b = [0; 32];
    b[..4].copy_from_slice(b"AOB1");
    b[4..20].copy_from_slice(id.as_bytes());
    b[20..28].copy_from_slice(&1u64.to_be_bytes()); // reserved source epoch
    b[28..].copy_from_slice(&seq.to_be_bytes());
    Ok(b)
}

fn read<const N: usize>(s: &mut UnixStream) -> Result<[u8; N]> {
    let mut b = [0; N];
    s.read_exact(&mut b)?;
    Ok(b)
}

fn limits(s: &UnixStream) -> Result<()> {
    let timeout = Some(Duration::from_secs(20));
    s.set_read_timeout(timeout)?;
    s.set_write_timeout(timeout)?;
    Ok(())
}

fn apply(s: &mut UnixStream, file: &File, id: &str, seq: u32) -> Result<(bool, [u8; 32])> {
    ensure!(
        read::<32>(s).context("incomplete binding")? == bind(id, seq)?,
        "wrong replica instance, epoch or sequence"
    );
    let mode = read::<1>(s)?[0];
    let count = u32::from_be_bytes(read(s)?) as usize;
    ensure!(mode <= 1 && count <= SIZE / SECTOR, "invalid replica frame");
    let mut next = 0;
    for _ in 0..count {
        let index = u32::from_be_bytes(read(s)?) as usize;
        ensure!(
            index >= next && index < SIZE / SECTOR,
            "unordered or invalid sector"
        );
        file.write_all_at(
            &read::<SECTOR>(s).context("incomplete sector")?,
            (index * SECTOR) as u64,
        )?;
        next = index + 1;
    }
    let expected = read::<32>(s)?;
    file.sync_all()?;
    let mut data = vec![0; SIZE];
    file.read_exact_at(&mut data, 0)?;
    ensure!(
        file.metadata()?.len() == SIZE as u64 && Sha256::digest(&data)[..] == expected,
        "replica digest mismatch"
    );
    Ok((mode == 1, expected))
}

fn seal(id: &str, seq: u32, digest: &[u8; 32]) -> Result<Vec<u8>> {
    let mut bytes = bind(id, seq)?.to_vec();
    bytes.extend_from_slice(digest);
    Ok(bytes)
}

pub fn receive() -> Result<()> {
    let fd: OwnedFd = std::io::stdin().as_fd().try_clone_to_owned()?;
    let mut s = UnixStream::from(fd);
    #[cfg(target_os = "linux")]
    {
        let mut peer: libc::ucred = unsafe { std::mem::zeroed() };
        let mut len = std::mem::size_of_val(&peer) as libc::socklen_t;
        ensure!(
            unsafe {
                libc::getsockopt(
                    s.as_raw_fd(),
                    libc::SOL_SOCKET,
                    libc::SO_PEERCRED,
                    (&mut peer as *mut libc::ucred).cast(),
                    &mut len,
                )
            } == 0
                && peer.pid > 1
                && peer.pid == unsafe { libc::getppid() }
                && peer.uid == unsafe { libc::geteuid() },
            "foreign block controller"
        );
    }
    ensure!(
        cfg!(target_os = "linux"),
        "replica requires Linux credentials"
    );
    limits(&s)?;
    let id = std::env::var("AOS_REPLICA_ID")?;
    let dir =
        PathBuf::from(std::env::var_os("AOS_REPLICA_DIR").context("missing replica directory")?);
    let meta = dir.symlink_metadata()?;
    ensure!(
        meta.is_dir()
            && meta.mode() & 0o777 == 0o700
            && meta.uid() == unsafe { libc::geteuid() }
            && fs::read_dir(&dir)?.next().is_none(),
        "invalid replica directory"
    );
    let file = File::create_new(dir.join("disk"))?;
    file.set_len(SIZE as u64)?;
    for seq in 1..=MAX_ROUNDS {
        let (last, digest) = apply(&mut s, &file, &id, seq)?;
        let receipt = seal(&id, seq, &digest)?;
        if last {
            let mut barrier = File::create_new(dir.join("sealed"))?;
            barrier.write_all(&receipt)?;
            barrier.sync_all()?;
            File::open(&dir)?.sync_all()?;
            if std::env::var_os("AOS_DROP_REPLICA_ACK").is_some() {
                std::process::exit(LOST);
            }
        }
        s.write_all(&receipt)?;
        if last {
            return Ok(());
        }
    }
    bail!("replica round limit")
}

pub(super) struct Replica {
    child: Process,
    channel: UnixStream,
    dir: PathBuf,
    prior: Vec<u8>,
    seq: u32,
    id: String,
    lost: bool,
}

impl Replica {
    pub(super) fn start(run: &Run, id: &str, dir: &Path, lost: bool) -> Result<Self> {
        bind(id, 1)?;
        let path = dir.join("replica");
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&path)?;
        File::open(dir)?.sync_all()?;
        let (channel, other) = UnixStream::pair()?;
        limits(&channel)?;
        // Run the same image as the controller even if cargo relinks
        // xtask mid-transfer. A resolved pathname may now refer to a
        // different version or have a " (deleted)" suffix on Linux.
        #[cfg(target_os = "linux")]
        let mut cmd = Command::new("/proc/self/exe");
        #[cfg(not(target_os = "linux"))]
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.arg("qualification-replica")
            .env("AOS_REPLICA_ID", id)
            .env("AOS_REPLICA_DIR", &path)
            .env_remove("AOS_DROP_REPLICA_ACK");
        if lost {
            cmd.env("AOS_DROP_REPLICA_ACK", "1");
        }
        let child = run.launch_input(
            &mut cmd,
            "block-receiver",
            OwnedFd::from(other).into(),
            true,
        )?;
        Ok(Self {
            child,
            channel,
            dir: path,
            prior: vec![0; SIZE],
            seq: 0,
            id: id.into(),
            lost,
        })
    }

    fn wait(&mut self, code: i32) -> Result<()> {
        let start = Instant::now();
        loop {
            if let Some(status) = self.child.0.try_wait()? {
                ensure!(
                    status.code() == Some(code),
                    "unexpected receiver status {status}"
                );
                return Ok(());
            }
            ensure!(
                start.elapsed() < Duration::from_secs(5),
                "block receiver still live"
            );
            sleep(Duration::from_millis(5));
        }
    }

    pub(super) fn cancel(mut self, run: &Run, cut: bool) -> Result<()> {
        self.channel.shutdown(std::net::Shutdown::Write)?;
        self.wait(1)?;
        let error = fs::read_to_string(run.dir.join("block-receiver.stderr"))?;
        let reason = if cut {
            "incomplete sector"
        } else {
            "incomplete binding"
        };
        ensure!(
            error.contains(reason) && !self.dir.join("sealed").try_exists()?,
            "unconfirmed replica cancellation"
        );
        run.event(json!({"phase":"replica-cancelled","reason":reason,"sealed":false}))
    }

    pub(super) fn update(&mut self, run: &Run, input: &File, mode: Update) -> Result<usize> {
        let start = Instant::now();
        self.seq += 1;
        let binding = bind(&self.id, self.seq)?;
        let last = matches!(mode, Update::Final);
        let mut current = vec![0; SIZE];
        ensure!(input.metadata()?.len() == SIZE as u64, "bad source length");
        input.read_exact_at(&mut current, 0)?;
        let changed: Vec<_> = current
            .chunks_exact(SECTOR)
            .zip(self.prior.chunks_exact(SECTOR))
            .enumerate()
            .filter_map(|(i, (a, b))| (a != b).then_some(i))
            .collect();
        let count = if matches!(mode, Update::Slow) {
            ensure!(changed.len() > 1, "insufficient dirty sectors");
            1
        } else {
            changed.len()
        };
        let s = &mut self.channel;
        s.write_all(&binding)?;
        s.write_all(&[u8::from(last)])?;
        s.write_all(&(count as u32).to_be_bytes())?;
        for &index in changed.iter().take(count) {
            let range = index * SECTOR..(index + 1) * SECTOR;
            s.write_all(&(index as u32).to_be_bytes())?;
            if matches!(mode, Update::Cut) {
                s.write_all(&current[range.start..range.start + SECTOR / 2])?;
                return Ok(0);
            }
            if matches!(mode, Update::Slow) {
                sleep(Duration::from_secs(3));
            }
            s.write_all(&current[range.clone()])?;
            self.prior[range.clone()].copy_from_slice(&current[range]);
        }
        ensure!(!matches!(mode, Update::Cut), "no transfer to cut");
        let digest: [u8; 32] = Sha256::digest(&self.prior).into();
        let receipt = seal(&self.id, self.seq, &digest)?;
        s.write_all(&digest)?;
        let lost = last && self.lost;
        if lost {
            let mut b = [0];
            ensure!(s.read(&mut b)? == 0, "unexpected final reply");
        } else {
            ensure!(
                read::<64>(s)?[..] == receipt,
                "incorrect block acknowledgement"
            );
        }
        if last {
            self.wait(if lost { LOST } else { 0 })?;
            verify(&self.dir, &receipt)?;
        }
        run.event(json!({"phase":"replica-update","epoch":1,"seq":self.seq,"changed":changed.len(),"sent":count,
            "elapsed_us":start.elapsed().as_micros(),"sealed":last,"reply_lost":lost,"pid":self.child.0.id()}))?;
        Ok(count)
    }

    pub(super) fn finish(mut self, run: &Run, dir: &Path) -> Result<(String, u128)> {
        let start = Instant::now();
        let input = File::open(dir.join("source.raw"))?;
        input.sync_all()?;
        self.update(run, &input, Update::Final)?;
        let hash = sha256_file(&dir.join("source.raw"))?;
        ensure!(
            hash == sha256_file(&self.dir.join("disk"))?,
            "frozen source differs from replica"
        );
        Ok((hash, start.elapsed().as_millis()))
    }
}

pub(super) enum Update {
    Online,
    Slow,
    Cut,
    Final,
}

fn verify(dir: &Path, expected: &[u8]) -> Result<()> {
    for (name, size) in [("sealed", 64), ("disk", SIZE)] {
        let m = dir.join(name).symlink_metadata()?;
        ensure!(
            m.is_file() && m.nlink() == 1 && m.len() == size as u64,
            "invalid replica artifact"
        );
    }
    ensure!(
        expected.len() == 64 && fs::read(dir.join("sealed"))? == expected,
        "wrong durable seal"
    );
    let data = fs::read(dir.join("disk"))?;
    ensure!(
        Sha256::digest(data)[..] == expected[32..],
        "corrupt sealed disk"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "0123456789abcdef";

    #[test]
    fn rejects_foreign_epoch_replay_and_invalid_ranges() -> Result<()> {
        let temp = private_dir().tempdir()?;
        let file = File::create_new(temp.path().join("disk"))?;
        file.set_len(SIZE as u64)?;
        let reject = |request: &[u8], reason: &str| -> Result<()> {
            let (mut client, mut server) = UnixStream::pair()?;
            client.write_all(request)?;
            client.shutdown(std::net::Shutdown::Write)?;
            let err = apply(&mut server, &file, ID, 2).unwrap_err();
            ensure!(
                err.to_string().contains(reason),
                "unexpected rejection {err:#}"
            );
            Ok(())
        };
        let mut wrong = bind(ID, 2)?;
        wrong[27] = 2;
        for b in [wrong, bind("1123456789abcdef", 2)?, bind(ID, 1)?] {
            reject(&b, "wrong replica")?;
        }
        let frame =
            |count: u32| [bind(ID, 2).unwrap().as_slice(), &[0], &count.to_be_bytes()].concat();
        reject(&frame(u32::MAX), "invalid replica frame")?;
        let mut bytes = frame(1);
        bytes.extend_from_slice(&((SIZE / SECTOR) as u32).to_be_bytes());
        reject(&bytes, "invalid sector")?;
        let mut duplicate = frame(2);
        duplicate.extend_from_slice(&[0; 4 + SECTOR + 4]);
        reject(&duplicate, "unordered")?;
        let mut short = frame(1);
        short.extend_from_slice(&[0; 4 + SECTOR / 2]);
        reject(&short, "incomplete sector")?;
        let mut bad = frame(0);
        bad[32] = 1;
        bad.extend_from_slice(&[0; 32]);
        reject(&bad, "replica digest mismatch")?;
        assert!(!temp.path().join("sealed").exists());
        Ok(())
    }

    #[test]
    fn lost_ack_requires_the_original_seal_and_disk() -> Result<()> {
        let temp = private_dir().tempdir()?;
        let dir = temp.path();
        let disk = File::create_new(dir.join("disk"))?;
        disk.set_len(SIZE as u64)?;
        let digest = Sha256::digest(vec![0; SIZE]).into();
        let bytes = seal(ID, 3, &digest)?;
        assert!(verify(dir, &bytes).is_err());
        fs::write(dir.join("sealed"), seal(ID, 2, &digest)?)?;
        assert!(verify(dir, &bytes).is_err());
        fs::write(dir.join("sealed"), &bytes)?;
        verify(dir, &bytes)?;
        disk.write_all_at(&[1], SIZE as u64 - 1)?;
        assert!(verify(dir, &bytes).is_err());
        fs::hard_link(dir.join("disk"), dir.join("alias"))?;
        assert!(verify(dir, &bytes)
            .unwrap_err()
            .to_string()
            .contains("invalid replica artifact"));
        Ok(())
    }
}

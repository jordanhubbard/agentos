// Single-purpose admission service. Only the pinned replacement may
// request the observer's fixed transition. No key or operation strings
// are accepted from the caller.
use super::*;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};

fn frame(cut: &str, epoch: u64, slot: u64) -> [u8; 80] {
    let mut bytes = [0; 80];
    bytes[..64].copy_from_slice(cut.as_bytes());
    bytes[64..72].copy_from_slice(&epoch.to_be_bytes());
    bytes[72..].copy_from_slice(&slot.to_be_bytes());
    bytes
}

pub(super) fn bound(stream: &UnixStream) -> Result<()> {
    let timeout = Some(Duration::from_secs(12));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    Ok(())
}

pub(in super::super::super) fn request(
    socket: &Path,
    cut: &str,
    epoch: u64,
    slot: u64,
) -> Result<()> {
    let mut stream = UnixStream::connect(socket)?;
    // SAFETY: getppid only reads the observer PID.
    peer(&stream, unsafe { libc::getppid() } as u32)?;
    bound(&stream)?;
    for (e, expected) in [(epoch - 1, 0), (epoch, 1), (epoch, 0)] {
        stream.write_all(&frame(cut, e, slot))?;
        let mut answer = [0];
        stream.read_exact(&mut answer)?;
        ensure!(answer == [expected], "unexpected admission response");
    }
    Ok(())
}

pub(super) fn peer(stream: &UnixStream, pid: u32) -> Result<()> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut size = std::mem::size_of_val(&cred) as libc::socklen_t;
    // SAFETY: the socket and writable fixed-size credential buffer live
    // through getsockopt. The kernel reports the size copied.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast(),
            &mut size,
        )
    };
    ensure!(
        rc == 0
            && size as usize == std::mem::size_of_val(&cred)
            && cred.pid as u32 == pid
            && cred.uid == unsafe { libc::geteuid() },
        "unregistered admission peer"
    );
    Ok(())
}

pub(super) fn serve(
    run: &Run,
    store: &mut Cluster,
    child: &mut Process,
    listener: UnixListener,
    cut: &str,
    epoch: u64,
    slot: u64,
) -> Result<()> {
    listener.set_nonblocking(true)?;
    let mut stream = race::wait_for(
        child,
        || match listener.accept() {
            Ok((s, _)) => Ok(Some(s)),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
            Err(e) => Err(e.into()),
        },
        90,
    )?;
    drop(listener);
    let pid = child.0.id();
    peer(&stream, pid)?;
    bound(&stream)?;
    let wanted = frame(cut, epoch, slot);
    let mut consumed = false;
    for index in 0..3 {
        let mut message = [0; 80];
        stream.read_exact(&mut message)?;
        ensure!(
            index != 0 || message == frame(cut, epoch - 1, slot),
            "missing stale request"
        );
        ensure!(
            index == 0 || message == wanted,
            "unexpected admission binding"
        );
        let grant = !consumed && message == wanted;
        if grant {
            store.confirm_recovery(run, cut, (epoch, slot))?;
            consumed = true;
        }
        run.event(json!({"admission_peer":pid,"request":index,"granted":grant,"cut":cut}))?;
        stream.write_all(&[u8::from(grant)])?;
        ensure!(grant == (index == 1), "wrong admission sequence");
    }
    Ok(())
}

#[test]
fn check_connecting_process_and_all_fields() -> Result<()> {
    let (a, _) = UnixStream::pair()?;
    peer(&a, std::process::id())?;
    assert!(peer(&a, 0).is_err());
    let cut = "1".repeat(64);
    let wanted = frame(&cut, 1, 3);
    assert_ne!(wanted, frame(&cut, 2, 3));
    assert_ne!(wanted, frame(&cut, 1, 2));
    assert_ne!(wanted, frame(&"2".repeat(64), 1, 3));
    Ok(())
}

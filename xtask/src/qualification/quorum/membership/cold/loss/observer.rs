//! The harness survives the publisher. No exit status, numeric PID or
//! fence token is imported from the publisher's diagnostic records.
use super::*;
use crate::cmd_test::qualification::cleanup::{children, pin};
use std::os::fd::{AsRawFd, OwnedFd};

pub(super) struct Observer {
    proof: Fence,
    ids: [i32; 3],
    handles: [OwnedFd; 3],
}

fn topology(parent: i32) -> Result<[i32; 3]> {
    let [launcher]: [i32; 1] = children(parent)?
        .try_into()
        .map_err(|_| anyhow::anyhow!("expected one launcher"))?;
    ensure!(
        launcher > 1 && fs::read_link(format!("/proc/{launcher}/exe"))? == std::env::current_exe()?,
        "unexpected installed launcher"
    );
    let boards = children(launcher)?;
    ensure!(boards.len() == 2, "expected two live boards");
    let mut result = [launcher, 0, 0];
    for pid in boards {
        ensure!(pid > 1, "bad board pid");
        let path = fs::read_link(format!("/proc/{pid}/exe"))?;
        let slot = match path.file_name().and_then(|s| s.to_str()) {
            Some("qemu-system-x86_64") => 1,
            Some("qemu-system-aarch64") => 2,
            _ => bail!("unknown installed board"),
        };
        ensure!(result[slot] == 0, "duplicate board");
        result[slot] = pid;
    }
    Ok(result)
}

impl Observer {
    fn readiness(&self) -> Result<[i16; 3]> {
        let mut set = self.handles.each_ref().map(|fd| libc::pollfd {
            fd: fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        // SAFETY: three initialized entries, all handles owned through poll.
        if unsafe { libc::poll(set.as_mut_ptr(), set.len() as _, 0) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let flags = set.map(|p| p.revents);
        ensure!(
            flags
                .iter()
                .all(|v| v & !(libc::POLLIN | libc::POLLHUP) == 0),
            "unexpected pidfd readiness"
        );
        Ok(flags)
    }

    pub(super) fn publish(self, run: &Run, store: &mut Cluster) -> Result<()> {
        let flags = self.readiness()?;
        ensure!(all_reaped(flags), "missing process exit or reap");
        run.event(json!({"observed_reaped":self.ids,"poll":flags,"owner":self.proof.owner,"pair":self.proof.pair}))?;
        // The publish transaction compares both live tokens and the owner.
        self.proof.commit(run, store, false)?;
        self.proof.publish(run, store)
    }
}

fn all_reaped(flags: [i16; 3]) -> bool {
    flags == [libc::POLLIN | libc::POLLHUP; 3]
}

pub(super) fn observe(
    run: &Run,
    store: &Cluster,
    req: &Request,
    publisher: &mut Process,
) -> Result<Observer> {
    let deadline = Instant::now() + Duration::from_secs(150);
    let dir = run.dir.join("publisher");
    while !dir.join("active-loss/active").try_exists()? {
        ensure!(
            publisher.0.try_wait()?.is_none() && Instant::now() < deadline,
            "missing live publisher"
        );
        sleep(Duration::from_millis(50));
    }
    let parent = i32::try_from(publisher.0.id())?;
    let pair = tokens(store)?;
    ensure!(get(store, OWNER)? == req.nonce, "wrong observed owner");
    let ids = topology(parent)?;
    let handles = [pin(ids[0])?, pin(ids[1])?, pin(ids[2])?];
    let observer = Observer {
        proof: Fence {
            owner: req.nonce.clone(),
            pair,
        },
        ids,
        handles,
    };
    ensure!(
        topology(parent)? == ids
            && publisher.0.try_wait()?.is_none()
            && tokens(store)? == observer.proof.pair
            && get(store, OWNER)? == req.nonce,
        "live inventory changed"
    );
    let flags = observer.readiness()?;
    ensure!(flags == [0; 3] && !all_reaped(flags), "premature exit");
    run.event(
        json!({"observed_live":ids,"poll":flags,"owner":req.nonce,"pair":observer.proof.pair}),
    )?;
    File::create_new(dir.join("pinned"))?;
    Ok(observer)
}

#[test]
fn each_process_must_have_exited_and_been_reaped() {
    let good = [libc::POLLIN | libc::POLLHUP; 3];
    assert!(all_reaped(good));
    for index in 0..3 {
        for partial in [
            0,
            libc::POLLIN,
            libc::POLLHUP,
            libc::POLLNVAL,
            libc::POLLERR,
        ] {
            let mut bad = good;
            bad[index] = partial;
            assert!(!all_reaped(bad));
        }
    }
}

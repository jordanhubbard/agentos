// SPDX-License-Identifier: BSD-2-Clause
//! One private OpenSSH connection per attempt. No system daemon or user keys.
use super::{command, output, private_dir, JOB};
use anyhow::{ensure, Context, Result};
use std::{
    fs,
    io::{ErrorKind, Write},
    net::TcpListener,
    os::fd::OwnedFd,
    path::{Path, PathBuf},
    process::{Output, Stdio},
    time::{Duration, Instant},
};

pub(super) struct Receiver {
    dir: tempfile::TempDir,
    tool: PathBuf,
    dst: PathBuf,
    pin: String,
    sync_only: bool,
}

fn plain(path: &Path) -> Result<&str> {
    let text = path.to_str().context("non-UTF8 lab path")?;
    ensure!(
        path.is_absolute()
            && text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/.-_".contains(&b)),
        "unsafe forced-command path"
    );
    Ok(text)
}

impl Receiver {
    pub(super) fn new(tool: &str, dst: &Path, flag: Option<&str>, pin: &str) -> Result<Self> {
        ensure!(
            unsafe { libc::geteuid() } != 0,
            "run the SSH lab unprivileged"
        );
        // sshd checks every ancestor through the account home. Keep StrictModes.
        let state = std::env::home_dir()
            .context("missing home")?
            .join(".local/state/agentos");
        fs::create_dir_all(&state)?;
        let dir = private_dir().prefix("cm5-ssh-").tempdir_in(state)?;
        let path = dir.path();
        plain(path)?;
        for key in ["host", "sender", "other"] {
            output(
                command("/usr/bin/ssh-keygen")
                    .args(["-q", "-t", "ed25519", "-N", "", "-f"])
                    .arg(path.join(key)),
            )?;
        }
        for key in ["host", "other"] {
            let public = fs::read_to_string(path.join(format!("{key}.pub")))?;
            fs::write(
                path.join(format!("{key}.known")),
                format!("cm5-lab {public}"),
            )?;
        }
        let public = fs::read_to_string(path.join("sender.pub"))?;
        fs::write(path.join("authorized"), format!("restrict {public}"))?;
        let lab = Self {
            dir,
            tool: fs::canonicalize(tool)?,
            dst: dst.to_owned(),
            pin: pin.to_owned(),
            sync_only: false,
        };
        for (host, user, request, code, reason) in [
            (
                "other",
                "sender",
                "cm5-import-v1",
                255,
                "Host key verification failed",
            ),
            ("host", "other", "cm5-import-v1", 255, "Permission denied"),
            ("host", "sender", "id", 1, "restricted checkpoint receiver"),
        ] {
            let out = lab.attempt(&[], flag, host, user, request, Stdio::piped())?;
            let err = String::from_utf8_lossy(&out.stderr);
            ensure!(
                out.status.code() == Some(code)
                    && out.stdout.is_empty()
                    && err.contains(reason)
                    && !dst.try_exists()?,
                "unexpected SSH denial: {:?} {err}",
                out.status
            );
        }
        Ok(lab)
    }

    fn attempt(
        &self,
        data: &[u8],
        flag: Option<&str>,
        host: &str,
        user: &str,
        request: &str,
        stdout: Stdio,
    ) -> Result<Output> {
        let d = plain(self.dir.path())?;
        let tool = plain(&self.tool)?;
        let dst = plain(&self.dst)?;
        let flag = flag.unwrap_or("");
        let action = if self.sync_only { "sync" } else { "receive" };
        ensure!(
            matches!(flag, "" | "--native-v4" | "--v4")
                && self.pin.len() == 64
                && self.pin.bytes().all(|b| b.is_ascii_hexdigit())
        );
        fs::write(
            self.dir.path().join("config"),
            format!(
                "HostKey {d}/host
AuthorizedKeysFile {d}/authorized
AuthenticationMethods publickey
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
PermitUserRC no
PermitTTY no
DisableForwarding yes
MaxSessions 1
LoginGraceTime 8
ForceCommand /usr/bin/timeout -k 2 12 {tool} {flag} {action} {JOB} {} {dst}
",
                self.pin
            ),
        )?;
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        listener.set_nonblocking(true)?;
        let mut client = command("/usr/bin/timeout")
            .args([
                "-k",
                "2",
                "18",
                "/usr/bin/ssh",
                "-T",
                "-F",
                "/dev/null",
                "-oBatchMode=yes",
                "-oIdentitiesOnly=yes",
                "-oIdentityAgent=none",
                "-oStrictHostKeyChecking=yes",
                "-oGlobalKnownHostsFile=/dev/null",
                "-oHostKeyAlias=cm5-lab",
                "-oConnectTimeout=6",
                &format!("-oUserKnownHostsFile={d}/{host}.known"),
                "-i",
                &format!("{d}/{user}"),
                "-p",
                &listener.local_addr()?.port().to_string(),
                "127.0.0.1",
                request,
            ])
            .stdin(Stdio::piped())
            .stdout(stdout)
            .stderr(Stdio::piped())
            .spawn()?;
        let end = Instant::now() + Duration::from_secs(7);
        let accepted = (|| -> Result<_> {
            let socket = loop {
                match listener.accept() {
                    Ok((socket, _)) => break socket,
                    Err(e) if e.kind() == ErrorKind::WouldBlock && Instant::now() < end => {
                        std::thread::sleep(Duration::from_millis(5))
                    }
                    Err(e) => return Err(e.into()),
                }
            };
            drop(listener);
            let daemon = command("/usr/bin/timeout")
                .args(["-k", "2", "18", "/usr/sbin/sshd", "-i", "-e", "-f"])
                .arg(self.dir.path().join("config"))
                .stdin(OwnedFd::from(socket.try_clone()?))
                .stdout(OwnedFd::from(socket))
                .stderr(Stdio::piped())
                .spawn()?;
            let sent = client.stdin.take().context("ssh stdin")?.write_all(data);
            let server = daemon.wait_with_output()?;
            ensure!(
                !matches!(server.status.code(), Some(124 | 137)),
                "sshd timeout"
            );
            if host == "host" && user == "sender" {
                ensure!(
                    String::from_utf8_lossy(&server.stderr).contains("Accepted publickey"),
                    "missing sshd authentication evidence: {}",
                    String::from_utf8_lossy(&server.stderr)
                );
            }
            Ok(sent)
        })();
        drop(client.stdin.take());
        let result = client.wait_with_output()?;
        accepted??;
        Ok(result)
    }

    fn confirm(&self, flag: Option<&str>) -> Result<()> {
        let receipt = self.attempt(&[], flag, "host", "sender", "cm5-verify-v1", Stdio::piped())?;
        ensure!(
            receipt.status.success()
                && receipt.stdout == format!("cm5-verified-v1 {JOB} {}\n", self.pin).as_bytes(),
            "unconfirmed SSH checkpoint"
        );
        Ok(())
    }

    pub(super) fn send(&self, data: &[u8], flag: Option<&str>) -> Result<Output> {
        let result = self.attempt(
            data,
            flag,
            "host",
            "sender",
            "cm5-import-v1",
            Stdio::piped(),
        )?;
        if result.status.success() {
            ensure!(result.stdout == format!("cm5-stored-v1 {JOB} {}\n", self.pin).as_bytes());
            self.confirm(flag)?;
            println!("SSH checkpoint readback verified on a new connection");
            println!("SSH checkpoint receipt verified, wrong host, sender and command refused");
        } else {
            ensure!(result.stdout.is_empty(), "unexpected checkpoint receipt");
        }
        Ok(result)
    }
}

#[test]
#[ignore = "requires make qualification-cm5-ssh-replay"]
fn archived() -> Result<()> {
    ensure!(std::env::var("CM5_SSH_TRANSFER")? == "1");
    let src = PathBuf::from(std::env::var("CM5_TEST_LAB")?).join("parked/cut/job");
    let dir = private_dir().tempdir_in("/dev/shm")?;
    let pin = super::transfer_job(&src, &dir.path().join("job"), Some("--native-v4"))?;
    ensure!(pin == "1ee7dc6445f962a16a578d9e00f2d390ec61b2d6235eeea52cd2a2e9b00397cf");
    let tool = std::env::var("CM5_CHECKPOINT_TOOL")?;
    let dst = dir.path().join("unobserved");
    let flag = Some("--native-v4");
    let receiver = Receiver::new(&tool, &dst, flag, &pin)?;
    let mut admin = Receiver::new(&tool, &dst, flag, &pin)?;
    admin.sync_only = true;
    let sync =
        |body: &[u8]| admin.attempt(body, flag, "host", "sender", "cm5-sync-v1", Stdio::piped());
    let query = |body: &[u8]| {
        receiver.attempt(
            body,
            flag,
            "host",
            "sender",
            "cm5-verify-v1",
            Stdio::piped(),
        )
    };
    let denied = |result: Output, reason: &str| -> Result<()> {
        ensure!(
            result.status.code() == Some(1)
                && result.stdout.is_empty()
                && String::from_utf8_lossy(&result.stderr).contains(reason)
        );
        Ok(())
    };
    denied(query(&[])?, "checkpoint unconfirmed")?;
    denied(sync(&[])?, "checkpoint sync unconfirmed")?;
    denied(
        receiver.attempt(&[], flag, "host", "sender", "cm5-sync-v1", Stdio::piped())?,
        "restricted checkpoint receiver",
    )?;
    denied(
        admin.attempt(&[], flag, "host", "sender", "cm5-import-v1", Stdio::piped())?,
        "restricted checkpoint receiver",
    )?;
    ensure!(!dst.try_exists()?);
    let stream = command(&tool)
        .args(["--native-v4", "export", JOB])
        .arg(&src)
        .output()?;
    ensure!(stream.status.success() && String::from_utf8(stream.stderr)?.trim() == pin);
    let lost = receiver.attempt(
        &stream.stdout,
        flag,
        "host",
        "sender",
        "cm5-import-v1",
        Stdio::null(),
    )?;
    ensure!(lost.status.success() && lost.stdout.is_empty());
    let synced = || -> Result<()> {
        let result = sync(&[])?;
        ensure!(
            result.status.success()
                && result.stdout == format!("cm5-synced-v1 {JOB} {pin}\n").as_bytes()
        );
        Ok(())
    };
    synced()?;
    denied(sync(&[1])?, "unexpected sync input")?;
    let held = fs::File::open(&dst)?;
    held.try_lock()?;
    denied(sync(&[])?, "checkpoint sync unconfirmed")?;
    drop(held);
    receiver.confirm(flag)?;
    denied(query(&[1])?, "unexpected verification input")?;
    denied(
        receiver.attempt(
            &[],
            flag,
            "host",
            "sender",
            "cm5-verify-v1 extra",
            Stdio::piped(),
        )?,
        "restricted checkpoint receiver",
    )?;
    let extra = dst.join("extra");
    fs::write(&extra, b"unexpected")?;
    denied(sync(&[])?, "checkpoint sync unconfirmed")?;
    denied(query(&[])?, "checkpoint unconfirmed")?;
    fs::remove_file(extra)?;
    let tile = fs::read_dir(&dst)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|s| s == "tile"))
        .context("missing tile")?;
    let mut bytes = fs::read(&tile)?;
    bytes[0] ^= 1;
    fs::write(&tile, &bytes)?;
    denied(sync(&[])?, "checkpoint sync unconfirmed")?;
    denied(query(&[])?, "checkpoint unconfirmed")?;
    ensure!(fs::read(&tile)? == bytes);
    bytes[0] ^= 1;
    fs::write(tile, bytes)?;
    synced()?;
    println!("SSH sync verified after lost receipt and repair, role crossover, missing, busy, malformed and damaged checkpoints refused");
    receiver.confirm(flag)?;
    println!("SSH readback verified after discarded receipt, absent, body, command, extra and changed tile refused");
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-native-ssh-replay"]
fn native() -> Result<()> {
    ensure!(std::env::var("CM5_SSH_TRANSFER")? == "1");
    super::replay_transfers(true)?;
    let lab = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    for trial in ["parked", "cached"] {
        let src = lab.join(trial);
        let log = fs::read_to_string(src.join("quorum.log"))?;
        let mut events = log
            .lines()
            .filter(|line| line.contains("SSH checkpoint") || line.contains("\"devices\":"));
        let tmp = private_dir().tempdir_in("/dev/shm")?;
        let copy = tmp.path().join("job");
        let restored = private_dir().tempdir_in("/var/tmp")?;
        for (from, to) in [
            (src.join("cut/job"), copy.clone()),
            (copy, restored.path().join("job")),
        ] {
            ensure!(
                events.next()
                    == Some(
                        "SSH checkpoint receipt verified, wrong host, sender and command refused"
                    )
            );
            let row: serde_json::Value =
                serde_json::from_str(events.next().context("missing transfer")?)?;
            let digest = super::transfer_job(&from, &to, Some("--native-v4"))?;
            ensure!(row["sha256"] == digest);
        }
        ensure!(events.next().is_none());
    }
    Ok(())
}

// The initial controller has no etcd write grants. The observer drives
// the fixed sequence, discards every first reply, then answers a status
// request using the committed records. No client-supplied keys or CAS.
use super::*;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u8)]
pub(super) enum Step {
    Reserve = 1,
    Stage,
    Commit,
    Writer,
    Retire,
    ReplacementWriter,
    Activate,
    Cancel,
    Release,
    VerifySeal,
}

pub(super) type Frame = [u8; 70];

pub(super) fn frame(step: Step, cut: &str, pid: u32) -> Result<Frame> {
    ensure!(
        cut.len() == 64
            && cut
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            && matches!(
                step,
                Step::Writer | Step::ReplacementWriter | Step::Activate
            ) == (pid > 0),
        "invalid placement fields"
    );
    let mut msg = [0; 70];
    msg[0] = 1;
    msg[1] = step as u8;
    msg[2..66].copy_from_slice(cut.as_bytes());
    msg[66..].copy_from_slice(&pid.to_be_bytes());
    Ok(msg)
}

fn connect(path: &Path) -> Result<UnixStream> {
    let socket = UnixStream::connect(path)?;
    // SAFETY: getppid reads the parent PID.
    admission::peer(&socket, unsafe { libc::getppid() } as u32)?;
    admission::bound(&socket)?;
    Ok(socket)
}

fn exchange(stream: &mut UnixStream, request: &Frame, reply: u8) -> Result<()> {
    stream.write_all(request)?;
    let mut answer = [0];
    stream.read_exact(&mut answer)?;
    ensure!(answer == [reply], "wrong placement response");
    Ok(())
}

impl Cluster {
    fn place(&self, step: Step, cut: &str, pid: u32) -> Result<bool> {
        let Some(path) = self
            .admission_socket
            .as_ref()
            .filter(|_| self.storage_trial())
        else {
            return Ok(false);
        };
        Self::exchange_decision(path, step, cut, pid)?;
        Ok(true)
    }
    pub(super) fn exchange_decision(path: &Path, step: Step, cut: &str, pid: u32) -> Result<()> {
        let request = frame(step, cut, pid)?;
        let mut stream = connect(path)?;
        if step == Step::Reserve {
            stream.set_read_timeout(Some(Duration::from_secs(300)))?;
        }
        let mut malformed = request;
        malformed[0] = 255;
        exchange(&mut stream, &malformed, 0)?;
        stream.write_all(&request)?;
        ensure!(stream.read(&mut [0])? == 0, "expected dropped reply");
        drop(stream);
        let mut stream = connect(path)?;
        if step == Step::Reserve {
            stream.set_read_timeout(Some(Duration::from_secs(300)))?;
        }
        let mut status = request;
        status[0] = 2;
        let mut stale = status;
        stale[2] ^= 1;
        exchange(&mut stream, &stale, 0)?;
        exchange(&mut stream, &status, 1)?;
        exchange(&mut stream, &request, 0)?;
        Ok(())
    }
    pub(in super::super::super::super) fn delegated_cancel(&self, release: bool) -> Result<bool> {
        self.place(
            if release { Step::Release } else { Step::Cancel },
            &"0".repeat(64),
            0,
        )
    }
    pub(in super::super::super::super) fn delegated_reserve(&self) -> Result<bool> {
        self.place(Step::Reserve, &"0".repeat(64), 0)
    }
    pub(in super::super::super::super) fn delegated_seal(&self, cut: &str) -> Result<bool> {
        self.place(Step::VerifySeal, cut, 0)
    }
    pub(in super::super::super::super) fn delegated_stage(
        &self,
        cut: &str,
        mode: &str,
    ) -> Result<bool> {
        if self.admission_socket.is_some() && self.storage_trial() {
            ensure!(mode == "transfer", "invalid placement mode");
        }
        self.place(Step::Stage, cut, 0)
    }
    pub(in super::super::super::super) fn delegated_commit(
        &self,
        cut: &str,
        reload: bool,
        admission: Option<(u64, u64)>,
    ) -> Result<bool> {
        if self.admission_socket.is_some() && self.storage_trial() {
            ensure!(!reload && admission.is_none(), "invalid initial commit");
        }
        self.place(Step::Commit, cut, 0)
    }
    pub(in super::super::super::super::super) fn delegated_writer(
        &self,
        cut: &str,
        pid: u32,
    ) -> Result<bool> {
        self.place(Step::Writer, cut, pid)
    }
}

pub(super) struct Server(UnixListener);

pub(super) fn receive(stream: &mut UnixStream) -> Result<Frame> {
    let mut data = [0; 70];
    stream.read_exact(&mut data)?;
    Ok(data)
}

impl Server {
    pub(super) fn bind(tmp: &Path) -> Result<Self> {
        let listener = UnixListener::bind(tmp.join("placement"))?;
        listener.set_nonblocking(true)?;
        Ok(Self(listener))
    }
    pub(super) fn accept(&self, child: &mut Process) -> Result<UnixStream> {
        let socket = race::wait_for(
            child,
            || match self.0.accept() {
                Ok((s, _)) => Ok(Some(s)),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok(None),
                Err(e) => Err(e.into()),
            },
            300,
        )?;
        admission::peer(&socket, child.0.id())?;
        admission::bound(&socket)?;
        Ok(socket)
    }

    fn perform(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        step: Step,
        pid: u32,
        binding: impl FnOnce() -> Result<String>,
    ) -> Result<String> {
        let mut socket = self.accept(child)?;
        let cut = binding()?;
        let wanted = frame(step, &cut, pid)?;
        ensure!(receive(&mut socket)?[0] == 255, "missing invalid frame");
        socket.write_all(&[0])?;
        ensure!(receive(&mut socket)? == wanted, "foreign placement request");
        let id = store.instance.clone();
        let owner = match step {
            Step::Retire | Step::ReplacementWriter | Step::Activate => {
                bail!("wrong placement role")
            }
            Step::Cancel => {
                store.cancel_standby(run)?;
                "cancelled-1"
            }
            Step::Release => {
                store.release_cancelled(run)?;
                "released"
            }
            Step::Reserve => {
                store.reserve(run)?;
                handoff::prepare_storage_receiver(run)?;
                "reserved-1"
            }
            Step::Stage => {
                store.stage_storage(run, &cut, "transfer")?;
                "staged-1"
            }
            // No state transition. Only the fresh quorum read below can
            // acknowledge this request after the dropped first reply.
            Step::VerifySeal => "staged-1",
            Step::Commit => {
                store.commit_cut(run, &cut, false, None)?;
                "target-2"
            }
            Step::Writer => {
                let guard = format!(
                    r#"value("owner") = "{id}-target-2"
value("slots/3") = "{id}"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
version("fence/{id}/destination-2") = "0"
version("fence/{id}/retired-2") = "0"
version("activation/{id}/target-2") = "0""#
                );
                for expected in [true, false] {
                    store.transition(
                        run,
                        Some("target-2"),
                        Some("placement-writer"),
                        expected,
                        &guard,
                        &format!("put fence/{id}/destination-2 {pid}-{cut}"),
                    )?;
                }
                "target-2"
            }
        };
        drop(socket);
        let mut socket = self.accept(child)?;
        let mut status = wanted;
        status[0] = 2;
        let stale = receive(&mut socket)?;
        ensure!(stale[0] == 2 && stale != status, "missing stale query");
        socket.write_all(&[0])?;
        ensure!(receive(&mut socket)? == status, "status binding changed");
        let mut guard = format!(
            r#"value("owner") = "{id}-{owner}"
value("slots/3") = "{id}"
value("audit/{id}/reserved-1") = "admitted-1"
version("activation/{id}/target-2") = "0"
version("fence/{id}/retired-2") = "0""#
        );
        if step == Step::Cancel || step == Step::Release {
            if step == Step::Release {
                guard = format!(
                    r#"version("owner") = "0"
version("slots/3") = "0"
value("audit/{id}/reserved-1") = "admitted-1"
value("audit/{id}/released") = "cancelled-1""#
                );
            }
            guard.push_str(&format!(
                r#"
value("audit/{id}/cancelled-1") = "reserved-1"
version("audit/{id}/target-2") = "0"
version("fence/{id}/source-1") = "0"
version("activation/{id}/target-2") = "0""#
            ));
        } else if step != Step::Reserve {
            guard.push_str(&format!(
                r#"
value("audit/{id}/staged-1") = "reserved-1"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}""#
            ));
        }
        if step == Step::VerifySeal {
            guard.push_str(&format!("\nversion(\"audit/{id}/target-2\") = \"0\""));
        }
        if owner == "target-2" {
            guard.push_str(&format!(
                r#"
value("audit/{id}/target-2") = "staged-1"
value("cooldown/{id}") = "target-2""#
            ));
        }
        let writer = format!("fence/{id}/destination-2");
        guard.push_str(&if step == Step::Writer {
            format!("\n{}", published_once(&writer, &format!("{pid}-{cut}")))
        } else {
            format!("\nversion(\"{writer}\") = \"0\"")
        });
        store.transition(
            run,
            Some(owner),
            Some("placement-status"),
            true,
            &guard,
            "get owner",
        )?;
        socket.write_all(&[1])?;
        ensure!(receive(&mut socket)? == wanted, "expected replay");
        socket.write_all(&[0])?;
        run.event(json!({"placement":format!("{step:?}"),"controller":child.0.id(),"cut":cut,"pid":pid,"lost_reply":true,"confirmed":owner,"denied":["malformed","stale","replay"]}))?;
        Ok(cut)
    }
    pub(super) fn reserve(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
    ) -> Result<()> {
        self.perform(run, store, child, Step::Reserve, 0, || Ok("0".repeat(64)))?;
        Ok(())
    }
    pub(super) fn prepare(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        worker: &Path,
    ) -> Result<Option<String>> {
        let cancelled = race::wait_for(
            child,
            || {
                if worker.join("fence.json").is_file() {
                    return Ok(Some(false));
                }
                let rows = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
                Ok(rows
                    .iter()
                    .any(|v| v["phase"] == "fp-source-resumed")
                    .then_some(true))
            },
            300,
        )?;
        if cancelled {
            for request in [Step::Cancel, Step::Release] {
                self.perform(run, store, child, request, 0, || {
                    let rows = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
                    ensure!(
                        !worker.join("fence.json").try_exists()?
                            && one(&rows, "fp-source-resumed")?["attempts"] == 12,
                        "wrong cancellation point"
                    );
                    if request == Step::Release {
                        let revoked = one(&rows, "storage-revoked")?;
                        let pid = revoked["source_pid"]
                            .as_u64()
                            .context("missing revoked source")?;
                        ensure!(
                            pid > 1
                                && !Path::new(&format!("/proc/{pid}")).try_exists()?
                                && one(&rows, "cancelled-storage-revoked")?["after_source_exit"]
                                    == true
                                && revoked["retained_denied"]
                                    == json!(["write", "flush", "read", "reconnect"]),
                            "failed storage cancellation"
                        );
                    }
                    Ok("0".repeat(64))
                })?;
            }
            return Ok(None);
        }
        let id = store.instance.clone();
        let cut = self.perform(run, store, child, Step::Stage, 0, || {
            let fence: Value = serde_json::from_reader(File::open(worker.join("fence.json"))?)?;
            let events = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
            let revoked = one(&events, "storage-revoked")?;
            let pid = revoked["source_pid"].as_u64().context("missing source")?;
            ensure!(
                pid > 1
                    && !Path::new(&format!("/proc/{pid}")).try_exists()?
                    && fence["instance"] == id
                    && fence["source_reaped"] == true
                    && one(&events, "source-reaped")?["board_stream"] == false
                    && revoked["retained_denied"] == json!(["write", "flush", "read", "reconnect"]),
                "missing fenced source"
            );
            Ok(fence["cut"]
                .as_str()
                .context("missing staged digest")?
                .to_owned())
        })?;
        if std::env::var_os("AOS_FP_PRECOPY").is_some() {
            self.perform(run, store, child, Step::VerifySeal, 0, || Ok(cut.clone()))?;
        }
        Ok(Some(cut))
    }

    pub(super) fn promote(
        self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        cut: &str,
        pid: i32,
        provider: i32,
        sealed: &Path,
        pin: &str,
        hash: &str,
    ) -> Result<()> {
        for (step, point, writer) in [
            (Step::Commit, "early", 0),
            (Step::Writer, "committed", pid as u32),
        ] {
            self.perform(run, store, child, step, writer, || {
                let rows = race::complete(&fs::read(run.dir.join("worker/events.jsonl"))?)?;
                let read = rows
                    .iter()
                    .filter(|r| r["phase"] == "destination-readback")
                    .next_back()
                    .context("missing destination receipt")?;
                ensure!(
                    read["point"] == point
                        && read["provider"] == provider
                        && read["disk"] == hash
                        && read["probe_write_denied"] == true
                        && one(&rows, "storage-revoked")?["disk"] == hash
                        && one(&rows, "fp-sealed")?["manifest_sha256"] == pin
                        && sha256_file(&sealed.join("manifest.json"))? == pin,
                    "wrong placement binding"
                );
                if step == Step::Commit {
                    let verify = private_dir().tempdir()?;
                    let manifest = handoff::stage_checkpoint(sealed, pin, verify.path())?;
                    if std::env::var_os("AOS_FP_PRECOPY").is_some() {
                        ensure!(
                            manifest["cut"] == cut
                                && manifest["disk_sha256"] == hash
                                && one(&rows, "fp-fence-verified")?["observer"] == true
                                && one(&rows, "fp-sealed")?["cut"] == cut
                                && one(&rows, "storage-ack")?["cut"] == cut,
                            "pre-copy placement cut mismatch"
                        );
                        direct_receipt(
                            &rows,
                            cut,
                            manifest["guest"]["ram_sha256"]
                                .as_str()
                                .context("missing sealed RAM digest")?,
                            false,
                        )?;
                        run.event(
                            json!({"phase":"placement-precopy-verified","cut":cut,"pin":pin}),
                        )?;
                    }
                    ensure!(
                        manifest["execution_image"]
                            == sha256_file(&run.root.join("_build/qemu_virt_aarch64/agentos.img"))?,
                        "unbound receiver image"
                    );
                }
                Ok(cut.to_owned())
            })?;
        }
        Ok(())
    }
}

#[test]
fn require_placement_bindings() -> Result<()> {
    let cut = "a".repeat(64);
    assert!(frame(Step::Writer, &cut, 0).is_err());
    assert!(frame(Step::Commit, &cut, 1).is_err());
    assert!(frame(Step::VerifySeal, &cut, 1).is_err());
    assert_ne!(
        frame(Step::VerifySeal, &cut, 0)?,
        frame(Step::Stage, &cut, 0)?
    );
    assert!(frame(Step::Stage, &"X".repeat(64), 0).is_err());
    assert_ne!(frame(Step::Writer, &cut, 5)?, frame(Step::Writer, &cut, 6)?);
    assert_ne!(frame(Step::Commit, &cut, 0)?, frame(Step::Stage, &cut, 0)?);
    Ok(())
}

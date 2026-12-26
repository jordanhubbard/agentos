// On a recovery request the observer supplies all keys, values and
// comparisons. The worker never selects another instance or receiver.
use super::*;
use placement::{frame, receive, Frame, Server, Step};
use std::io::Write;
use std::os::unix::net::UnixStream;

impl Cluster {
    fn recovery_request(&self, step: Step, cut: &str, pid: u32) -> Result<bool> {
        let Some(path) = self.admission_socket.as_ref() else {
            return Ok(false);
        };
        ensure!(
            !self.storage_trial() && path.file_name().is_some_and(|n| n == "admit"),
            "wrong recovery role"
        );
        Self::exchange_decision(&path.with_file_name("placement"), step, cut, pid)?;
        Ok(true)
    }

    pub(super) fn request_retirement(&self, cut: &str) -> Result<()> {
        ensure!(
            self.recovery_request(Step::Retire, cut, 0)?,
            "missing retirement authority"
        );
        Ok(())
    }

    pub(in super::super::super::super::super) fn delegated_replacement_writer(
        &self,
        cut: &str,
        pid: u32,
    ) -> Result<bool> {
        self.recovery_request(Step::ReplacementWriter, cut, pid)
    }

    pub(in super::super::super::super::super) fn delegated_activation(
        &self,
        cut: &str,
        pid: u32,
    ) -> Result<bool> {
        self.recovery_request(Step::Activate, cut, pid)
    }
}

impl Server {
    pub(super) fn reject_foreign(
        &self,
        run: &Run,
        child: &mut Process,
        probe: UnixStream,
    ) -> Result<()> {
        // Queued before spawning the worker. Same UID, different PID.
        ensure!(
            self.accept(child)
                .is_err_and(|e| e.to_string() == "unregistered admission peer"),
            "foreign caller not rejected"
        );
        drop(probe);
        run.event(json!({"phase":"foreign-caller-denied","expected":child.0.id(),"caller":std::process::id()}))
    }
    fn begin(&self, child: &mut Process, wanted: Frame) -> Result<UnixStream> {
        let mut stream = self.accept(child)?;
        let mut invalid = wanted;
        invalid[0] = 255;
        ensure!(
            receive(&mut stream)? == invalid,
            "missing malformed recovery frame"
        );
        stream.write_all(&[0])?;
        ensure!(receive(&mut stream)? == wanted, "wrong recovery request");
        Ok(stream)
    }

    fn resolve(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        step: Step,
        wanted: Frame,
        guard: &str,
    ) -> Result<()> {
        let mut stream = self.accept(child)?;
        let mut status = wanted;
        status[0] = 2;
        let mut stale = status;
        stale[2] ^= 1;
        ensure!(
            receive(&mut stream)? == stale,
            "expected stale recovery query"
        );
        stream.write_all(&[0])?;
        ensure!(receive(&mut stream)? == status, "wrong recovery query");
        store.transition(run, None, Some("recovery-status"), true, guard, "get owner")?;
        stream.write_all(&[1])?;
        ensure!(receive(&mut stream)? == wanted, "missing recovery replay");
        stream.write_all(&[0])?;
        run.event(json!({"recovery_status":format!("{step:?}"),"peer":child.0.id(),"lost_reply":true,"denied":["malformed","stale","replay"]}))
    }

    pub(super) fn retirement(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        job: &dual::Job,
        mode: &str,
    ) -> Result<Option<UnixStream>> {
        let wanted = frame(Step::Retire, &job.cut, 0)?;
        let stream = self.begin(child, wanted)?;
        let id = &store.instance;
        let pending = job.pending(id);
        let confirmed = format!(
            "{pending}\nvalue(\"fence/{id}/retired-2\") = \"{}\"",
            job.cut
        );
        store.transition(run, Some("target-2"), None, true, &pending, "get owner")?;
        let committed = mode != "dual-before";
        if committed {
            job.retire(run, store, true)?;
        }
        let interrupt = matches!(mode, "dual-before" | "dual-reply");
        run.event(json!({"recovery_request":"Retire","cut":job.cut,"committed":committed,"interrupt":interrupt}))?;
        if interrupt {
            return Ok(Some(stream));
        }
        drop(stream);
        self.resolve(run, store, child, Step::Retire, wanted, &confirmed)?;
        Ok(None)
    }

    pub(super) fn authorize(
        &self,
        run: &Run,
        store: &mut Cluster,
        child: &mut Process,
        job: &dual::Job,
        pid: i32,
        dir: &Path,
        activate: bool,
        interrupt: bool,
    ) -> Result<Option<UnixStream>> {
        let step = if activate {
            Step::Activate
        } else {
            Step::ReplacementWriter
        };
        let cut = &job.cut;
        let wanted = frame(step, cut, pid.try_into()?)?;
        let stream = self.begin(child, wanted)?;
        let id = &store.instance;
        let writer = format!("fence/{id}/destination-3");
        let activation = format!("activation/{id}/recovered-3");
        let value = format!("{pid}-{cut}");
        let owner_revision = revision(store, "owner")?;
        let mut base = format!(
            r#"{}
value("owner") = "{id}-recovered-3"
mod("owner") = "{owner_revision}"
mod("audit/{id}/recovered-3") = "{owner_revision}"
value("audit/{id}/recovered-3") = "target-2"
value("fence/{id}/retired-2") = "{cut}""#,
            job.common(id)
        );
        let publication = dir.join("writer");
        let (key, label) = if activate {
            ensure!(
                fs::read(publication)? == i64::from(pid).to_ne_bytes(),
                "missing writer publication"
            );
            base.push('\n');
            base.push_str(&published_once(&writer, &value));
            (activation, "recovery-activation")
        } else {
            ensure!(!publication.try_exists()?, "early writer publication");
            base.push_str(&format!("\nversion(\"{activation}\") = \"0\""));
            (writer, "recovery-writer")
        };
        let guard = format!("{base}\nversion(\"{key}\") = \"0\"");
        let op = format!("put {key} {value}");
        for expected in [true, false] {
            store.transition(run, Some("recovered-3"), Some(label), expected, &guard, &op)?;
        }
        run.event(json!({"recovery_request":format!("{step:?}"),"cut":cut,"pid":pid,"committed":true,"interrupt":interrupt,"owner_revision":owner_revision}))?;
        // Keep the stream open until the injected kill. Closing early
        // would let the client reconnect before the crash boundary.
        if interrupt {
            return Ok(Some(stream));
        }
        drop(stream);
        let confirmed = format!("{base}\n{}", published_once(&key, &value));
        self.resolve(run, store, child, step, wanted, &confirmed)?;
        Ok(None)
    }
}

#[test]
fn recovery_frames_are_bound_to_operation_and_receiver() -> Result<()> {
    let cut = "b".repeat(64);
    let grant = frame(Step::ReplacementWriter, &cut, 3)?;
    assert_ne!(grant, frame(Step::Activate, &cut, 3)?);
    assert_ne!(grant, frame(Step::Writer, &cut, 3)?);
    assert_ne!(grant, frame(Step::ReplacementWriter, &cut, 4)?);
    assert!(frame(Step::Activate, &cut, 0).is_err());
    assert!(frame(Step::Retire, &cut, 3).is_err());
    Ok(())
}

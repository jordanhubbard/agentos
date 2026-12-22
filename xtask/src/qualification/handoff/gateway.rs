// The observer retains the gateway and the only HTTP connection. The
// original controller gets a bounded relay for exactly the first exchange.
use super::*;
use std::os::unix::{fs::symlink, net::UnixListener};

pub(in super::super) struct Gateway {
    switch: Process,
    peer: UnixStream,
    listener: UnixListener,
    dir: PathBuf,
    held: Option<Instant>,
}

pub(in super::super) fn check(storage: bool) -> Result<()> {
    if let Some(value) = std::env::var_os("AOS_RECOVERY_PIPELINE") {
        ensure!(
            value == "1" && std::env::var_os("AOS_RECOVERY_SCAN").is_some(),
            "AOS_RECOVERY_PIPELINE=1 requires a timed recovery scan"
        );
    }
    if let Some(scan) = std::env::var_os("AOS_RECOVERY_SCAN") {
        ensure!(
            storage
                && matches!(scan.to_str(), Some("compare-parallel" | "file"))
                && std::env::var("AOS_FP_GATEWAY").as_deref() == Ok("hold")
                && std::env::var_os("AOS_FP_PREBOOT").is_some()
                && std::env::var_os("AOS_FP_TARGET_SCAN").is_none(),
            "recovery scan requires a retained gateway, preboot and compare-parallel or file"
        );
    }
    checkpoint::job::profile()?;
    if let Some(mode) = std::env::var_os("AOS_FP_PREBOOT") {
        ensure!(
            storage
                && matches!(
                    mode.to_str(),
                    Some(
                        "1" | "damage"
                            | "direct"
                            | "ram-damage"
                            | "commit-damage"
                            | "commit-map"
                            | "commit-timer"
                    )
                )
                && std::env::var_os("AOS_FP_GATEWAY").is_some()
                && matches!(
                    std::env::var("AOS_FP_RECOVER").as_deref(),
                    Ok("granted" | "committed" | "dual-before" | "dual-reply")
                ),
            "preboot requires retained gateway and an available third slot"
        );
    }
    if let Some(option) = std::env::var_os("AOS_FP_GATEWAY") {
        ensure!(
            storage
                && matches!(option.to_str(), Some("hold" | "loss"))
                && matches!(
                    std::env::var("AOS_FP_RECOVER").as_deref(),
                    Ok("committed" | "granted" | "dual-before" | "dual-reply" | "dual-retired")
                )
                && std::env::var("AOS_FP_PRECOPY").as_deref() == Ok("copy"),
            "gateway custody requires supervised direct copy with a pre-admission loss"
        );
    }
    Ok(())
}

pub(super) fn attach(dir: &Path) -> Result<UnixStream> {
    let base = std::env::temp_dir().join("gateway");
    for name in ["source", "fp"] {
        symlink(base.join(name), dir.join(name))?;
    }
    let stream = UnixStream::connect(base.join("relay"))?;
    stream.set_read_timeout(Some(Duration::from_secs(12)))?;
    stream.set_write_timeout(Some(Duration::from_secs(12)))?;
    Ok(stream)
}

impl Gateway {
    pub(in super::super) fn pid(&self) -> i32 {
        self.switch.0.id() as i32
    }
    pub(in super::super) fn start(run: &Run, tmp: &Path) -> Result<Self> {
        let dir = tmp.join("gateway");
        fs::create_dir(&dir)?;
        let listener = UnixListener::bind(dir.join("relay"))?;
        listener.set_nonblocking(true)?;
        let (switch, peer) = private_network(run, &dir, true, true)?;
        Ok(Self {
            switch,
            peer,
            listener,
            dir,
            held: None,
        })
    }

    pub(in super::super) fn begin(
        &mut self,
        run: &Run,
        child: &mut Process,
        id: &str,
        check_peer: fn(&UnixStream, u32) -> Result<()>,
    ) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(600);
        let mut relay = loop {
            ensure!(
                Instant::now() < deadline
                    && child.0.try_wait()?.is_none()
                    && self.switch.0.try_wait()?.is_none(),
                "gateway startup failed"
            );
            match self.listener.accept() {
                Ok((port, _)) => break port,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    sleep(Duration::from_millis(50))
                }
                Err(e) => return Err(e.into()),
            }
        };
        check_peer(&relay, child.0.id())?;
        let mut request = Vec::new();
        let deadline = Instant::now() + Duration::from_secs(180);
        while !request.ends_with(b"\r\n\r\n") {
            ensure!(
                request.len() < 4096 && Instant::now() < deadline && child.0.try_wait()?.is_none(),
                "missing or oversized gateway request"
            );
            self.peer.set_read_timeout(Some(Duration::from_secs(1)))?;
            let mut byte = [0];
            match self.peer.read_exact(&mut byte) {
                Ok(()) => request.push(byte[0]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue
                }
                Err(e) => return Err(e.into()),
            }
        }
        ensure!(
            request.starts_with(format!("GET /{id} HTTP/").as_bytes()),
            "foreign gateway request"
        );
        relay.set_write_timeout(Some(Duration::from_secs(12)))?;
        relay.set_read_timeout(Some(Duration::from_secs(12)))?;
        relay.write_all(&request)?;
        let expected = format!(
            "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n{}",
            id.len() * 1024,
            id.repeat(512)
        );
        let mut bytes = vec![0; expected.len()];
        relay.read_exact(&mut bytes)?;
        ensure!(bytes == expected.as_bytes(), "wrong first HTTP half");
        self.peer.write_all(&bytes)?;
        self.held = Some(Instant::now());
        run.event(json!({"phase":"gateway-held","instance":id,"gateway":self.switch.0.id(),"bytes":id.len()*512}))
    }

    pub(in super::super) fn recover(
        &mut self,
        run: &Run,
    ) -> Result<(PathBuf, UnixStream, Instant)> {
        if std::env::var("AOS_FP_GATEWAY").as_deref() == Ok("loss") {
            self.switch.0.kill()?;
            self.switch.0.wait()?;
            run.event(json!({"phase":"gateway-killed","gateway":self.switch.0.id()}))?;
        }
        ensure!(self.switch.0.try_wait()?.is_none(), "original gateway lost");
        let held = self.held.take().context("missing HTTP prefix")?;
        run.event(json!({"phase":"gateway-retained","gateway":self.switch.0.id(),"held_us":held.elapsed().as_micros()}))?;
        Ok((self.dir.clone(), self.peer.try_clone()?, held))
    }
}

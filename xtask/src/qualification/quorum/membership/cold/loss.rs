//! Only a surviving Linux operator that adopted and reaped both exact
//! QEMU children can produce a Fence. Never reconstruct one from the log.
use super::*;
use std::os::unix::process::ExitStatusExt;

pub(super) struct Fence {
    owner: String,
    pair: [String; 2],
}

fn tokens(store: &Cluster) -> Result<[String; 2]> {
    let read = |name: &str| -> Result<String> {
        let token = get(store, &format!("nodes/{name}/state"))?;
        let cert = certificate(store.private.path(), name)?;
        ensure!(token.strip_prefix(&format!("{cert}-1-")).is_some_and(|tail|tail.len()==32 && tail.bytes().all(|b|b.is_ascii_hexdigit())),"wrong incarnation");
        ensure!(
            get(store, &format!("nodes/seen/{token}"))? == name,
            "unseen incarnation"
        );
        Ok(token)
    };
    Ok([read(PC)?, read(ARM)?])
}

pub(super) fn interrupt(
    run: &Run,
    store: &Cluster,
    req: &Request,
    child: &mut Process,
) -> Result<Fence> {
    let deadline = Instant::now() + Duration::from_secs(150);
    let pid = child.0.id();
    while !req.evidence.join("active").try_exists()? {
        ensure!(
            child.0.try_wait()?.is_none() && Instant::now() < deadline,
            "launcher failed before live cut"
        );
        sleep(Duration::from_millis(50));
    }
    let pair = tokens(store)?;
    ensure!(get(store, OWNER)? == req.nonce, "wrong live owner");
    let records = fs::read_to_string(req.evidence.join("events.jsonl"))?
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let mut ids = Vec::new();
    let children = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"))?
        .split_whitespace()
        .map(str::parse::<i32>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(children.len() == 2, "unexpected child count");
    for ((name, exe), token) in [(PC, "qemu-system-x86_64"), (ARM, "qemu-system-aarch64")]
        .into_iter()
        .zip(&pair)
    {
        let event = records
            .iter()
            .map(|r| &r["event"])
            .find(|e| e["boot"] == name && e["instance"] == *token)
            .context("missing live boot")?;
        let id = i32::try_from(event["pid"].as_u64().context("missing PID")?)?;
        ensure!(
            id > 1
                && children.contains(&id)
                && !ids.contains(&id)
                && fs::read_link(format!("/proc/{id}/exe"))?.ends_with(exe)
                && records
                    .iter()
                    .any(|r| r["event"]["running"] == name && r["event"]["member"] == *token),
            "unverified live PID"
        );
        ids.push(id);
    }
    // Both launchers and boards are our own processes. Parent-death
    // signals stop the emulators. Never signal an event-supplied PID.
    child.0.kill()?;
    ensure!(
        child.0.wait()?.signal() == Some(libc::SIGKILL),
        "missed launcher kill"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    for &id in &ids {
        loop {
            let mut status = 0;
            let got = unsafe { libc::waitpid(id, &mut status, libc::WNOHANG) };
            if got == id {
                ensure!(
                    libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL,
                    "unexpected emulator exit"
                );
                break;
            }
            ensure!(
                got == 0 && Instant::now() < deadline,
                "missing adopted QEMU {id}"
            );
            sleep(Duration::from_millis(20));
        }
    }
    ensure!(
        get(store, OWNER)? == req.nonce && tokens(store)? == pair,
        "lost active state"
    );
    run.event(json!({"attempt":"active-loss","nonce":req.nonce,"reaped_launcher":pid,"adopted_qemu":ids,"signal":"SIGKILL","members":pair}))?;
    Ok(Fence {
        owner: req.nonce.clone(),
        pair,
    })
}

impl Fence {
    fn commit(&self, run: &Run, store: &mut Cluster, expected: bool) -> Result<()> {
        let owner = &self.owner;
        let [pc, arm] = &self.pair;
        let checks=format!("value(\"{OWNER}\") = \"{owner}\"\nvalue(\"nodes/{PC}/state\") = \"{pc}\"\nvalue(\"nodes/{ARM}/state\") = \"{arm}\"\nversion(\"nodes/fenced/{owner}\") = \"0\"");
        let writes=format!("put nodes/{PC}/state retired-{pc}\nput nodes/{ARM}/state retired-{arm}\ndel {OWNER}\nput nodes/fenced/{owner} reaped-pair");
        store.transition_as(
            run,
            ("root", store.ctl("root")),
            Some(owner),
            Some("reaped-pair"),
            expected,
            (&checks, &writes),
        )
    }
}

pub(super) fn recover(run: &Run, store: &mut Cluster, req: &mut Request) -> Result<()> {
    crate::cmd_test::qualification::cleanup::subreaper()?;
    req.retired = [prior(store, NEXT, PC)?, prior(store, NEXT, ARM)?];
    issue(store, req, NEXT, 180)?;
    let proof = launch_attempt(run, store, req, NEXT, "active-loss", "reserved", true)?
        .context("missing process fence")?;
    issue(store, req, NEXT, 180)?;
    attempt(run, store, req, NEXT, "active-unfenced", "refused")?;
    let mut stale = Fence {
        owner: proof.owner.clone(),
        pair: proof.pair.clone(),
    };
    stale.pair[1] = req.retired[1].clone().context("missing stale token")?;
    stale.commit(run, store, false)?;
    ensure!(
        tokens(store)? == proof.pair && get(store, OWNER)? == proof.owner,
        "stale fence changed state"
    );
    proof.commit(run, store, true)?;
    proof.commit(run, store, false)?;
    ensure!(
        get(store, OWNER)?.is_empty()
            && get(store, &format!("nodes/fenced/{}", proof.owner))? == "reaped-pair",
        "missing fence"
    );
    attempt(run, store, req, NEXT, "stale-pair", "refused")?;
    req.retired = [prior(store, NEXT, PC)?, prior(store, NEXT, ARM)?];
    ensure!(
        req.retired == proof.pair.clone().map(Some),
        "retirement mismatch"
    );
    issue(store, req, NEXT, 180)?;
    attempt(run, store, req, NEXT, "after-loss", "reserved")?;
    for (name, old) in [PC, ARM].into_iter().zip(proof.pair) {
        ensure!(
            prior(store, NEXT, name)?.context("no retirement")? != old,
            "reused incarnation"
        );
    }
    run.event(json!({"recovered":proof.owner,"old_pair_refused":true}))
}

// Fresh release-only process. The supervisor keeps the actual QEMU handles.
// An exit record has no launch semantics and is valid for one revision pair.
use super::*;
use capacity::{row, Retained, KEY};
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek};
use std::os::unix::process::ExitStatusExt;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Request {
    endpoint: String,
    credentials: PathBuf,
    instance: String,
    lose_reply: bool,
}

fn revisions(proof: &str) -> Result<(u64, u64)> {
    let (left, right) = proof
        .strip_prefix("gone-v1:")
        .and_then(|s| s.split_once(':'))
        .context("invalid exit record")?;
    let owner = left.parse::<u64>()?;
    let inventory = right.parse::<u64>()?;
    ensure!(
        owner > 0 && inventory > owner && proof == format!("gone-v1:{owner}:{inventory}"),
        "invalid exit revisions"
    );
    Ok((owner, inventory))
}

fn lock_revision(reply: &Value) -> Result<Option<u64>> {
    ensure!(
        reply["header"]["revision"].as_u64().is_some_and(|r| r > 0),
        "missing cooldown read revision"
    );
    if reply.get("count").is_none_or(|n| n == 0)
        && (reply.get("kvs").is_none() || reply["kvs"] == json!([]))
    {
        return Ok(None);
    }
    let lock = &reply["kvs"][0];
    ensure!(
        reply["count"] == 1
            && reply["kvs"].as_array().is_some_and(|v| v.len() == 1)
            && lock["value"] == openssl::base64::encode_block(b"target-2")
            && lock["lease"].as_u64().is_some_and(|l| l > 0),
        "invalid cooldown record"
    );
    Ok(Some(
        lock["mod_revision"]
            .as_u64()
            .filter(|r| *r > 0)
            .context("invalid cooldown revision")?,
    ))
}

pub(super) fn read_lock(mut cmd: Command, id: &str) -> Result<Option<u64>> {
    lock_revision(&serde_json::from_str(&output(cmd.args([
        "get",
        &format!("cooldown/{id}"),
        "--consistency=l",
        "-w",
        "json",
    ]))?)?)
}

impl Request {
    fn release(&self) -> Result<bool> {
        let address: std::net::SocketAddr = self
            .endpoint
            .strip_prefix("https://")
            .context("expected HTTPS")?
            .parse()?;
        let id = &self.instance;
        ensure!(
            transport::is_api(address.ip())
                && address.port() != 0
                && self.credentials.is_absolute()
                && id.len() == 16
                && id.bytes().all(|c| c.is_ascii_hexdigit()),
            "invalid pair request"
        );
        let ctl = || client(&self.endpoint, &self.credentials, "controller");
        let fence = format!("fence/{id}/boards-gone");
        let proof = output(ctl().args(["get", &fence, "--consistency=l", "--print-value-only"]))?;
        if proof.is_empty() {
            return Ok(false);
        }
        let (owner, inventory) = revisions(&proof)?;
        let current = row(id, "target-2")?;
        let released = row(id, "released")?;
        // Expiry may race this read. Bind whichever state we observed
        // in the same transaction as the owner and exit checks.
        let lock = match read_lock(ctl(), id)? {
            None => format!(r#"version("cooldown/{id}") = "0""#),
            Some(rev) if rev == owner => format!(
                r#"mod("cooldown/{id}") = "{owner}"
value("cooldown/{id}") = "target-2""#
            ),
            Some(_) => return Ok(false),
        };
        let mut txn = tempfile::tempfile()?;
        writeln!(
            txn,
            r#"version("{fence}") = "1"
value("{fence}") = "{proof}"
mod("owner") = "{owner}"
value("owner") = "{id}-target-2"
mod("{KEY}") = "{inventory}"
value("{KEY}") = "{current}"
mod("audit/{id}/target-2") = "{owner}"
value("audit/{id}/target-2") = "reserved-1"
{lock}
version("audit/{id}/released") = "0"

del owner
put {KEY} {released}
put audit/{id}/released target-2

get owner
"#
        )?;
        txn.rewind()?;
        let result = output(ctl().arg("txn").stdin(txn))?;
        match result.lines().next() {
            Some("SUCCESS") => Ok(true),
            Some("FAILURE") => Ok(false),
            _ => bail!("invalid release decision"),
        }
    }
}

pub fn reconcile() -> Result<()> {
    let mut bytes = Vec::new();
    std::io::stdin().take(4097).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 4096, "oversized pair request");
    let request: Request = serde_json::from_slice(&bytes)?;
    let released = request.release()?;
    if released && request.lose_reply {
        // Only the disposable child dies. etcdctl has already exited.
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("survived lost reply")
    }
    println!(
        "{}",
        json!({"instance":request.instance,"released":released})
    );
    Ok(())
}

impl Cluster {
    fn recovery_client(&self, run: &Run, name: &str, lose_reply: bool) -> Result<()> {
        let mut input = tempfile::tempfile()?;
        serde_json::to_writer(
            &input,
            &Request {
                endpoint: self.endpoints[self.index].clone(),
                credentials: self.private.path().into(),
                instance: self.instance.clone(),
                lose_reply,
            },
        )?;
        input.rewind()?;
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap_or_default())
            .arg("qualification-reconcile");
        let mut child = run.launch_input(&mut cmd, name, input.into(), true)?;
        let result = child.finish(18);
        let text = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
        if lose_reply {
            ensure!(
                result.is_err()
                    && child.0.try_wait()?.and_then(|s| s.signal()) == Some(libc::SIGKILL)
                    && text.is_empty(),
                "missing release reply fault"
            );
        } else {
            result?;
            ensure!(
                serde_json::from_str::<Value>(&text)?
                    == json!({"instance":self.instance,"released":false}),
                "unexpected release"
            );
        }
        run.event(json!({"phase":name,"pid":child.0.id(),"lost_reply":lose_reply}))
    }

    pub(in super::super) fn probe_live_release(&self, run: &Run) -> Result<()> {
        self.recovery_client(run, "live-denied", false)?;
        self.confirm(run, "target-2")
    }

    pub(in super::super) fn probe_expired_release(&self, run: &Run) -> Result<()> {
        self.recovery_client(run, "expired-denied", false)?;
        self.confirm(run, "target-2")?;
        self.checked_key(KEY, Some(&row(&self.instance, "target-2")?))?;
        self.checked_key(&format!("audit/{}/released", self.instance), None)?;
        Ok(())
    }

    pub(in super::super) fn retire_pair(
        &mut self,
        run: &Run,
        pids: [u32; 3],
        mode: PairRecovery,
    ) -> Result<()> {
        let id = self.instance.clone();
        ensure!(
            pids.iter().all(|p| *p > 0)
                && pids[0] != pids[1]
                && pids[0] != pids[2]
                && pids[1] != pids[2],
            "invalid board identities"
        );
        let error = self.release(run).err().context("expected stale release")?;
        let Retained { owner, inventory } = error.downcast::<Retained>()?;
        let fence = format!("fence/{id}/boards-gone");
        let proof = format!("gone-v1:{owner}:{inventory}");
        let current = row(&id, "target-2")?;
        let compare = format!(
            r#"mod("owner") = "{owner}"
value("owner") = "{id}-target-2"
mod("{KEY}") = "{inventory}"
value("{KEY}") = "{current}"
version("audit/{id}/released") = "0"
version("{fence}") = "0""#
        );
        self.transition(
            run,
            Some("target-2"),
            Some("boards-gone"),
            true,
            &compare,
            &format!("put {fence} {proof}"),
        )?;
        let certified = self.checked_key(&fence, Some(&proof))?;
        ensure!(certified > inventory, "invalid fence order");
        run.event(json!({"phase":"boards-gone","pids":pids,"owner":owner,"inventory":inventory,"fence":certified}))?;
        let before = self.crash_store(run)?;
        self.restart_store(run, before)?;
        if mode == PairRecovery::ExpireRestored {
            self.cooldown(run)?;
        }
        self.capacity = None;
        let audit = format!("audit/{id}/released");
        let expired = matches!(
            mode,
            PairRecovery::ExpireLive | PairRecovery::ExpireRestored
        );
        let lock = read_lock(self.ctl("controller"), &id)?;
        ensure!(
            lock == (!expired).then_some(owner),
            "unexpected cooldown before recovery"
        );
        if mode == PairRecovery::ReplaceCooldown {
            ensure!(
                output(self.ctl("controller").args([
                    "put",
                    &format!("cooldown/{id}"),
                    "target-2",
                    "--ignore-lease"
                ]))? == "OK",
                "cooldown rewrite failed"
            );
            self.recovery_client(run, "replacement-denied", false)?;
            let changed = read_lock(self.ctl("controller"), &id)?.context("missing replacement")?;
            ensure!(
                changed > certified
                    && self.checked_key(KEY, Some(&current))? == inventory
                    && self.checked_key("owner", Some(&format!("{id}-target-2")))? == owner,
                "replacement changed ownership"
            );
            self.checked_key(&audit, None)?;
            run.event(json!({"phase":"retained-after-replacement","cooldown_revision":changed,"owner":owner,"inventory":inventory}))?;
            bail!("cooldown replaced after certified exit")
        }
        if mode == PairRecovery::InventoryRace {
            ensure!(
                output(self.ctl("controller").args(["put", KEY, &current]))? == "OK",
                "inventory race failed"
            );
            self.recovery_client(run, "changed-denied", false)?;
            let changed = self.checked_key(KEY, Some(&current))?;
            ensure!(
                changed > certified
                    && self.checked_key("owner", Some(&format!("{id}-target-2")))? == owner,
                "charge lost"
            );
            self.checked_key(&audit, None)?;
            run.event(json!({"phase":"retained-after-race","inventory":changed,"owner":owner}))?;
            bail!("inventory changed after certified exit");
        }
        self.recovery_client(run, "release-lost", true)?;
        let revision = self.checked_key(&audit, Some("target-2"))?;
        self.recovery_client(run, "replay-denied", false)?;
        self.checked_key("owner", None)?;
        ensure!(
            revision > certified
                && self.checked_key(KEY, Some(&row(&id, "released")?))? == revision
                && self.checked_key(&audit, Some("target-2"))? == revision
                && self.checked_key(&fence, Some(&proof))? == certified,
            "release replay changed store"
        );
        ensure!(
            read_lock(self.ctl("controller"), &id)? == lock,
            "cooldown changed"
        );
        run.event(json!({"phase":"reconciled","release":revision,"owner":null,"charge_mib":[0,0],"cooldown_revision":lock}))
    }
}

#[test]
fn require_valid_lock_or_confirmed_absence() {
    let mut read = json!({"header":{"revision":10}});
    assert_eq!(lock_revision(&read).unwrap(), None);
    read["count"] = json!(1);
    assert!(lock_revision(&read).is_err());
    read["kvs"] = json!([{"mod_revision":7,"lease":99,"value":"dGFyZ2V0LTI="}]);
    assert_eq!(lock_revision(&read).unwrap(), Some(7));
    for k in ["mod_revision", "lease", "value"] {
        let mut bad = read.clone();
        bad["kvs"][0][k] = json!(0);
        assert!(lock_revision(&bad).is_err());
    }
    assert!(lock_revision(&json!({})).is_err());
}

#[test]
fn strict_exit_revisions() {
    assert_eq!(revisions("gone-v1:7:8").unwrap(), (7, 8));
    for bad in [
        "gone-v1:0:8",
        "gone-v1:8:8",
        "gone-v1:9:8",
        "gone-v1:7:08",
        "gone-v1:7:8\n",
        "gone-v2:7:8",
        "gone-v1:7:8:9",
    ] {
        assert!(revisions(bad).is_err());
    }
}

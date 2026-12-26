//! The observer must infer the outcome from the reopened quorum. All
//! cuts leave the same kind of intent and no transaction response.
use super::*;
mod pending;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Intent {
    pub(super) digest: String,
    issued: u64,
    claimed: u64,
}

impl Fault {
    pub(in super::super) fn publication_cut(
        &mut self,
        run: &Run,
        store: &Cluster,
        (issued, claimed): (u64, u64),
        digest: &str,
        (guard, commit): (&str, &str),
    ) -> Result<()> {
        ensure!(
            matches!(
                self.stage.as_str(),
                "before-release" | "after-release" | "pending-release"
            ),
            "invalid publication cut"
        );
        let pending = self.stage == "pending-release";
        let submit = self.stage == "after-release";
        self.stage = "publication".into();
        self.seq = store.seq;
        // The ARM gateway and emulator were already reaped by Managed::fence.
        self.children.drain(3..5);
        self.intent = Some(Intent {
            issued,
            claimed,
            digest: digest.into(),
        });
        if pending {
            return pending::interrupt(self, run, store, guard, commit);
        }
        self.persist()?;
        if submit {
            let path = run.dir.join("attempt-release.in");
            fs::write(&path, format!("{guard}\n\n{commit}\n\nget owner\n\n"))?;
            let mut cmd = store.ctl("controller");
            cmd.arg("txn")
                .stdin(File::open(path)?)
                .stdout(Stdio::null())
                .stderr(File::create_new(run.dir.join("attempt-release.stderr"))?)
                .process_group(0);
            crate::cmd_test::bind_to_launcher(&mut cmd);
            let mut child = Process(cmd.spawn()?);
            child.finish(9)?;
        }
        Self::kill()
    }
}

#[derive(Default)]
pub(super) struct Decision {
    pub(super) revisions: String,
    pub(super) committed: Option<String>,
    pub(super) revision: Option<u64>,
}

pub(super) fn observe(run: &Run, store: &mut Cluster, f: &Fault, stage: &str) -> Result<Decision> {
    let Some(intent) = &f.intent else {
        return Ok(Decision::default());
    };
    ensure!(
        hex(&intent.digest, 64) && intent.issued > 0 && intent.claimed > intent.issued,
        "invalid publication intent"
    );
    let id = &f.id;
    let token = &f.token;
    let value = format!("{token}-{id}");
    let digest = &intent.digest;
    let revisions = format!(
        r#"
mod("nodes/issued/{id}") = "{}"
mod("nodes/consumed/{id}") = "{}""#,
        intent.issued, intent.claimed
    );
    if stage == "release-claim" {
        let key = format!("nodes/consumed/{id}");
        store.transition(
            run,
            Some(id),
            Some("remove-claim"),
            true,
            &format!("value(\"{key}\") = \"{value}\"{revisions}"),
            &format!("del {key}"),
        )?;
        store.transition(
            run,
            Some(id),
            Some("restore-claim"),
            true,
            &format!("version(\"{key}\") = \"0\""),
            &format!("put {key} {value}"),
        )?;
    }
    if stage == "release-pin" {
        store.transition(
            run,
            Some(id),
            Some("change-pin"),
            true,
            &format!("value(\"nodes/disk/{id}\") = \"{digest}\""),
            &format!("put nodes/disk/{id} {}", "0".repeat(64)),
        )?;
    }
    // The read selects a candidate. Only the subsequent compare-and-swap
    // may retire the peer. A missing release alone never authorizes retry.
    let key = format!("nodes/released/{id}");
    let row: Value = serde_json::from_str(&output(store.ctl("controller").args([
        "get",
        &key,
        "--consistency=l",
        "-w",
        "json",
    ]))?)?;
    ensure!(
        row["header"]["revision"].as_u64().is_some(),
        "missing quorum response"
    );
    let revision = if row.get("kvs").is_none() && row.get("count").is_none_or(|n| n == 0) {
        None
    } else {
        Some(lineage::revision(store, &key)?)
    };
    let committed = revision.map(|rev| {
        format!(
            r#"value("nodes/issued/{id}") = "{token}"
value("nodes/released/{id}") = "{token}"
mod("nodes/released/{id}") = "{rev}"
value("nodes/disk/{id}") = "{digest}"
mod("nodes/disk/{id}") = "{rev}"
version("nodes/disk/{id}") = "1"
version("nodes/cancelled/{id}") = "0"
version("{SLOT}") = "0"{revisions}"#
        )
    });
    run.event(json!({"publication_candidate":id,"release_revision":revision,"issued":intent.issued,"claimed":intent.claimed}))?;
    Ok(Decision {
        revisions,
        committed,
        revision,
    })
}

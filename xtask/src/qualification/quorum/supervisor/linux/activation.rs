// Retain activation evidence across the death of the board supervisor.
// The surviving custodian gets the record from etcd, not a worker reply.
use super::*;

fn valid(phase: Phase, suffix: &str) -> bool {
    match phase {
        Phase::Retired => suffix == "retired",
        Phase::Claimed => suffix
            .parse::<u32>()
            .is_ok_and(|pid| pid > 1 && pid.to_string() == suffix),
        _ => false,
    }
}

pub(super) fn read(store: &Cluster, phase: Phase) -> Result<(u64, String)> {
    let key = format!("activation/{}/target-2", store.instance);
    let val = output(
        store
            .ctl("controller")
            .args(["get", &key, "--print-value-only"]),
    )?;
    let (_, suffix) = val.split_once('-').context("malformed activation")?;
    let reply: Value = serde_json::from_str(&output(
        store.ctl("controller").args(["get", &key, "-w", "json"]),
    )?)?;
    let kv = &reply["kvs"][0];
    let revision = kv["create_revision"]
        .as_u64()
        .context("missing activation")?;
    ensure!(
        valid(phase, suffix)
            && revision > 0
            && kv["mod_revision"] == revision
            && kv["version"] == 1
            && kv["value"] == openssl::base64::encode_block(val.as_bytes())
            && kv.get("lease").is_none_or(|n| n == 0),
        "invalid activation record"
    );
    Ok((revision, suffix.to_owned()))
}

pub(super) fn guard(
    req: &Request,
    proof: &Fence,
    cut: &str,
    compare: &mut String,
    action: &mut String,
) -> Result<()> {
    let (revision, suffix) = proof
        .activation
        .as_ref()
        .context("missing activation proof")?;
    ensure!(valid(req.phase, suffix), "wrong activation disposition");
    let id = &req.instance;
    let key = format!("activation/{id}/target-2");
    let audit = format!("audit/{id}/activation-fenced");
    compare.push_str(&format!(
        r#"
value("{key}") = "{cut}-{suffix}"
mod("{key}") = "{revision}"
version("{key}") = "1"
value("audit/{id}/target-2") = "staged-1"
mod("audit/{id}/target-2") = "{}"
version("{audit}") = "0""#,
        proof.revision
    ));
    action.push_str(&format!("\nput {audit} {cut}-{suffix}-{revision}"));
    Ok(())
}

pub(super) fn verify(
    store: &Cluster,
    phase: Phase,
    proof: &Fence,
    run: &Run,
    epoch: u64,
) -> Result<()> {
    let (revision, suffix) = read(store, phase)?;
    ensure!(
        proof.activation.as_ref() == Some(&(revision, suffix.clone()))
            && revision > proof.revision
            && epoch > revision,
        "activation changed"
    );
    let key = format!("audit/{}/activation-fenced", store.instance);
    let fence: Value = serde_json::from_reader(File::open(run.dir.join("worker/fence.json"))?)?;
    let cut = fence["cut"].as_str().context("missing cut")?;
    let expected = format!("{cut}-{suffix}-{revision}");
    let reply: Value = serde_json::from_str(&output(
        store.ctl("controller").args(["get", &key, "-w", "json"]),
    )?)?;
    let kv = &reply["kvs"][0];
    ensure!(
        kv["value"] == openssl::base64::encode_block(expected.as_bytes())
            && kv["mod_revision"] == epoch
            && kv["create_revision"] == epoch
            && kv["version"] == 1
            && kv.get("lease").is_none_or(|n| n == 0),
        "wrong activation audit"
    );
    run.event(json!({"activation_retained":suffix,"cut":cut,"activation_revision":revision,"owner_revision":proof.revision,"release_revision":epoch}))
}

#[test]
fn only_canonical_dispositions() {
    assert!(valid(Phase::Claimed, "203"));
    assert!(valid(Phase::Retired, "retired"));
    for s in ["", "0", "1", "02", "+2", "retired", "2\n", "4294967296"] {
        assert!(!valid(Phase::Claimed, s));
    }
    assert!(!valid(Phase::Retired, "203"));
    assert!(!valid(Phase::Committed, "retired"));
}

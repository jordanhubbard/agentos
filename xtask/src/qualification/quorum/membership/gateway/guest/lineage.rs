//! Bind records created by one transaction even across delete and recreate.
use super::*;

pub(super) fn revision(store: &Cluster, key: &str) -> Result<u64> {
    let raw = output(
        store
            .ctl("controller")
            .args(["get", key, "--consistency=l", "-w", "json"]),
    )?;
    let response: Value = serde_json::from_str(&raw)?;
    let record = &response["kvs"][0];
    let rev = record["mod_revision"]
        .as_u64()
        .context("missing job revision")?;
    ensure!(
        response["count"] == 1
            && record["version"] == 1
            && rev > 0
            && record["create_revision"] == rev,
        "expected immutable {key}"
    );
    Ok(rev)
}

pub(super) fn parent(store: &Cluster, parent: &Recovery) -> Result<String> {
    let id = &parent.id;
    let token = &parent.token;
    let rev = revision(store, &format!("nodes/released/{id}"))?;
    Ok(format!(
        r#"
value("nodes/released/{id}") = "{token}"
mod("nodes/released/{id}") = "{rev}"
mod("nodes/disk/{id}") = "{rev}"
version("nodes/disk/{id}") = "1"
value("nodes/issued/{id}") = "{token}"
value("nodes/consumed/{id}") = "{token}-{id}"
version("nodes/cancelled/{id}") = "0"
version("nodes/quarantine/{id}") = "0""#
    ))
}

// Only the trusted lab controller can perform these writes. Check that
// the real publication fails and read the held slot in another transaction.
pub(super) fn inject(
    run: &Run,
    store: &mut Cluster,
    parent: &Recovery,
    value: &str,
    release: &str,
    guarded: &str,
    commit: &str,
) -> Result<()> {
    let id = &parent.id;
    let Ok(mode) = std::env::var("AOS_CLUSTER_GUEST_DAMAGE") else {
        return Ok(());
    };
    let observation = match mode.as_str() {
        "parent-digest" => {
            let bad = "0".repeat(64);
            store.transition(
                run,
                Some(id),
                Some("replace-digest"),
                true,
                guarded,
                &format!("put nodes/disk/{id} {bad}"),
            )?;
            format!("value(\"nodes/disk/{id}\") = \"{bad}\"")
        }
        "parent-attachment" => {
            let key = format!("nodes/attached/{id}");
            store.transition(
                run,
                Some(id),
                Some("drop-link"),
                true,
                guarded,
                &format!("del {key}"),
            )?;
            store.transition(
                run,
                Some(id),
                Some("reinsert-link"),
                true,
                &format!("{release}\nversion(\"{key}\") = \"0\""),
                &format!("put {key} {value}"),
            )?;
            format!("value(\"{key}\") = \"{value}\"\nversion(\"{key}\") = \"1\"")
        }
        _ => return Ok(()),
    };
    store.transition(
        run,
        Some(id),
        Some("reject-release"),
        false,
        guarded,
        commit,
    )?;
    store.transition(
        run,
        Some(id),
        Some("retain-claim"),
        true,
        &format!("{release}\n{observation}"),
        &format!("get {SLOT}"),
    )?;
    run.event(json!({"parent_damage":mode,"parent":id,"retained":value,"published":false}))?;
    bail!("changed recovery lineage, slot retained")
}

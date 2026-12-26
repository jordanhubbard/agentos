//! Only a surviving custodian can certify that it never issued the
//! first boot permit. A timeout or a missing receipt alone cannot.
use super::*;

pub(super) fn guard(id: &str, head: &str, recorded: bool) -> String {
    let k = format!("move/{id}");
    let evidence = if recorded {
        format!(r#"value("{k}/unused") = "{head}""#)
    } else {
        format!(r#"version("{k}/unused") = "0""#)
    };
    format!(
        r#"value("{k}/initial") = "{head}"
version("{k}/initial") = "1"
version("{k}/prefix") = "0"
version("{k}/reaped") = "0"
version("{k}/ack") = "0"
version("{k}/done") = "0"
{evidence}"#
    )
}

pub(super) fn record(run: &Run, cluster: &mut quorum::Cluster, job: &Job) -> Result<()> {
    let head = pin(&job.source)?;
    let n = job.source["volume"]["generation"]
        .as_u64()
        .context("generation missing")?;
    let store = pending(&job.target)?;
    if std::env::var("AOS_UNUSED_FAULT").as_deref() == Ok("generation") {
        fs::create_dir(store.path().join(format!("gen-{}", n + 1)))?;
        run.event(json!({"injected_generation":n+1}))?;
    }
    ensure!(
        store.latest()? == n,
        "unexpected generation after unused dispatch"
    );
    ensure!(
        fs::read_dir(store.path())?.count() as u64 == n + 1,
        "unexplained pending state"
    );
    verify_chain(&store, n, head)?;
    Access::Initial.denied(run, cluster)?;
    let id = cluster.instance.clone();
    let (guarded, replacement, _) = admission(&id, job, head)?;
    cluster.transition(
        run,
        Some("target-2"),
        Some("missing-refusal"),
        false,
        &guarded,
        &replacement,
    )?;
    let check = format!(
        r#"value("owner") = "{id}-target-2"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "{head}"
version("move/{id}/replacement") = "0"
{}"#,
        guard(&id, head, false)
    );
    let op = format!("put move/{id}/unused {head}");
    for accepted in [true, false] {
        cluster.transition(
            run,
            Some("target-2"),
            Some("unused-recorded"),
            accepted,
            &check,
            &op,
        )?;
    }
    run.event(json!({"unused_dispatch":head,"generation":n,"duplicate_refused":true}))
}

#[test]
fn unused_requires_same_head_and_absent_writer() {
    let check = guard("test", "one", true);
    assert!(check.contains(r#"value("move/test/unused") = "one""#));
    assert!(!check.contains(r#"version("move/test/unused") = "0""#));
    for key in ["prefix", "reaped", "ack", "done"] {
        assert!(check.contains(&format!(r#"version("move/test/{key}") = "0""#)));
    }
}

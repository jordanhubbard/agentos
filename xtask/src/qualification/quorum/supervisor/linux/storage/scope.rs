// Exact-key permissions for the two killed processes. The observer owns
// provisioning authority and survives the experiment.
use super::*;

pub(in super::super) fn enabled() -> bool {
    std::env::var("AOS_FP_RECOVER").is_ok_and(|mode| dual::enabled(&mode))
}

fn principal(recovery: bool) -> &'static str {
    if recovery {
        "fp-custodian"
    } else {
        "fp-initial"
    }
}

fn keys(_id: &str, _recovery: bool) -> Vec<(String, &'static str)> {
    vec![("owner".to_owned(), "read"), ("slots/3".to_owned(), "read")]
}

pub(in super::super) fn start(run: &Run, id: &str, spare: bool) -> Result<Cluster> {
    let mut store = Cluster::bootstrap(
        run,
        id,
        spare,
        &["root", "controller", principal(false), principal(true)],
    )?;
    store.admission(run)?;
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    for user in ["root", "controller", principal(false), principal(true)] {
        root(&["user", "add", user, "--no-password"])?;
    }
    root(&["user", "grant-role", "root", "root"])?;
    for recovery in [false, true] {
        let name = principal(recovery);
        root(&["role", "add", name])?;
        for (key, access) in keys(id, recovery) {
            root(&["role", "grant-permission", name, access, &key])?;
        }
    }
    root(&["role", "add", "observer"])?;
    for key in ["owner", "slots/3"] {
        root(&["role", "grant-permission", "observer", "readwrite", key])?;
    }
    root(&[
        "role",
        "grant-permission",
        "observer",
        "readwrite",
        &format!("cooldown/{id}"),
    ])?;
    for kind in ["audit", "activation", "fence"] {
        root(&[
            "role",
            "grant-permission",
            "observer",
            "--prefix",
            "readwrite",
            &format!("{kind}/{id}/"),
        ])?;
    }
    root(&["user", "grant-role", "controller", "observer"])?;
    root(&["auth", "enable"])?;
    roles::deny(
        run,
        &store,
        "controller",
        &["put", "audit/other/target-2", "foreign"],
    )?;
    Ok(store)
}

pub(super) fn activate(
    run: &Run,
    store: &Cluster,
    req: &mut Request,
    recovery: bool,
) -> Result<tempfile::TempDir> {
    let user = principal(recovery);
    let id = &store.instance;
    roles::deny(run, store, user, &["get", "owner"])?;
    output(store.ctl("root").args(["user", "grant-role", user, user]))?;
    let state = if recovery { "target-2" } else { "admitted-1" };
    let files = roles::client_files(store, user)?;
    let owner = output(client(&req.endpoint, files.path(), "controller").args([
        "get",
        "owner",
        "--print-value-only",
    ]))?;
    ensure!(
        owner == format!("{id}-{state}"),
        "unexpected delegated owner"
    );
    for key in [
        "slots/4",
        "audit/other/target-2",
        &format!("audit/{id}/admitted-1"),
        &format!("fence/{id}/retired-3"),
        &format!("activation/{id}/target-2"),
    ] {
        roles::deny(run, store, user, &["put", key, "unauthorized"])?;
    }
    if recovery {
        roles::deny(run, store, user, &["put", "owner", "bypass"])?;
        roles::deny(
            run,
            store,
            user,
            &["put", &format!("audit/{id}/recovered-3"), "bypass"],
        )?;
        roles::deny(run, store, user, &["del", "slots/3"])?;
        roles::deny(run, store, user, &["del", &format!("fence/{id}/source-1")])?;
    }
    req.credentials = files.path().to_owned();
    req.hidden = Some(store.private.path().to_owned());
    run.event(
        json!({"delegated":user,"owner":owner,"instance":id,"permissions":keys(id,recovery)}),
    )?;
    Ok(files)
}

pub(super) fn revoke(run: &Run, store: &Cluster, recovery: bool) -> Result<()> {
    let user = principal(recovery);
    output(store.ctl("root").args(["user", "revoke-role", user, user]))?;
    roles::deny(run, store, user, &["get", "owner"])?;
    roles::deny(run, store, user, &["put", "owner", "replay"])?;
    let file = if recovery {
        "custodian/custodian-isolation.json"
    } else {
        "worker/controller-isolation.json"
    };
    let isolation: Value = serde_json::from_reader(File::open(run.dir.join(file))?)?;
    let id = &store.instance;
    let denied = json!([
        format!("activation/{id}/recovered-3"),
        format!("activation/{id}/target-2"),
        format!("audit/{id}/staged-1"),
        format!("audit/{id}/target-2"),
        format!("cooldown/{id}"),
        format!("fence/{id}/destination-2"),
        format!("fence/{id}/destination-3"),
        format!("fence/{id}/retired-2"),
        format!("fence/{id}/source-1"),
        format!("fence/{id}/storage-1"),
        "owner",
        "slots/3",
        "slots/4"
    ]);
    ensure!(
        isolation
            == json!({"instance":store.instance,"direct_denials":5,"proc_denials":5,"inherited_secret_files":0,"unauthorized_slot_denied":true,"signal_and_namespace_probes":true,"protected_inputs":4,"denied_keys":denied}),
        "incomplete isolation evidence"
    );
    run.event(json!({"revoked":user,"instance":store.instance,"isolation":isolation}))
}

#[test]
fn both_workers_have_only_read_grants() {
    for recovery in [false, true] {
        assert_eq!(
            keys("sample", recovery),
            vec![("owner".into(), "read"), ("slots/3".into(), "read")]
        );
    }
}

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

fn keys(id: &str, recovery: bool) -> Vec<(String, &'static str)> {
    let mut grants = vec![
        (
            "owner".to_owned(),
            if recovery { "read" } else { "readwrite" },
        ),
        (
            "slots/3".to_owned(),
            if recovery { "read" } else { "readwrite" },
        ),
    ];
    let names: &[(&str, &str)] = if recovery {
        &[
            ("audit/target-2", "read"),
            ("audit/recovered-3", "read"),
            ("fence/source-1", "read"),
            ("fence/storage-1", "read"),
            ("fence/destination-2", "read"),
            ("fence/retired-2", "readwrite"),
            ("fence/destination-3", "readwrite"),
            ("fence/retired-3", "read"),
            ("activation/target-2", "read"),
            ("activation/recovered-3", "readwrite"),
        ]
    } else {
        grants.push((format!("cooldown/{id}"), "readwrite"));
        &[
            ("audit/reserved-1", "readwrite"),
            ("audit/staged-1", "readwrite"),
            ("audit/target-2", "readwrite"),
            ("audit/reverse-3", "readwrite"),
            ("fence/source-1", "readwrite"),
            ("fence/storage-1", "readwrite"),
            ("fence/destination-2", "readwrite"),
            ("fence/retired-2", "read"),
        ]
    };
    for &(path, access) in names {
        let (prefix, suffix) = path.split_once('/').unwrap();
        grants.push((format!("{prefix}/{id}/{suffix}"), access));
    }
    grants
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
        "custodian-isolation.json"
    } else {
        "controller-isolation.json"
    };
    let isolation: Value = serde_json::from_reader(File::open(run.dir.join(file))?)?;
    ensure!(
        isolation
            == json!({"instance":store.instance,"direct_denials":5,"proc_denials":5,"inherited_secret_files":0,"unauthorized_slot_denied":true}),
        "incomplete isolation evidence"
    );
    run.event(json!({"revoked":user,"instance":store.instance,"isolation":isolation}))
}

#[test]
fn activation_is_generation_specific() {
    for recovery in [false, true] {
        let grants = keys("sample", recovery);
        assert!(grants
            .iter()
            .all(|(k, _)| !k.ends_with('/') && !k.contains('*')));
        assert_eq!(
            grants
                .iter()
                .filter(|(k, a)| k.starts_with("activation/") && *a == "readwrite")
                .map(|(k, _)| k.as_str())
                .collect::<Vec<_>>(),
            if recovery {
                vec!["activation/sample/recovered-3"]
            } else {
                vec![]
            }
        );
        assert_eq!(
            grants.iter().find(|(k, _)| k == "slots/3").unwrap().1,
            if recovery { "read" } else { "readwrite" }
        );
    }
}

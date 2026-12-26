//! Standalone authorization experiment. The older single-workload QEMU
//! controller remains privileged. No production keys or listeners.
use super::*;
#[cfg(target_os = "linux")]
pub(in super::super) mod volume;
use std::io::{Seek, Write};
const USERS: [&str; 7] = [
    "root",
    "controller",
    "alpha",
    "beta",
    "prior-writer",
    "next-writer",
    "next-reader",
];
const OLD: &str = "jobs/alpha/1/inventory";
const NEW: &str = "jobs/alpha/2/inventory";

pub(super) fn trust_bundle(run: &Run, path: &Path, principals: &[&str]) -> Result<PathBuf> {
    let bundle = path.join("clients.pem");
    let mut out = File::create_new(&bundle)?;
    for &role in principals {
        if role != "controller" {
            credentials(run, path, role)?;
        }
        out.write_all(&fs::read(path.join(format!("{role}.crt")))?)?;
    }
    Ok(bundle)
}

fn get(store: &Cluster, user: &str, key: &str) -> Result<String> {
    output(store.ctl(user).args(["get", key, "--print-value-only"]))
}

fn put(store: &Cluster, user: &str, key: &str, value: &str) -> Result<()> {
    ensure!(
        output(store.ctl(user).args(["put", key, value]))? == "OK",
        "put not confirmed"
    );
    Ok(())
}

pub(super) fn deny(run: &Run, store: &Cluster, user: &str, args: &[&str]) -> Result<()> {
    let result = store.ctl(user).args(args).output()?;
    let err = String::from_utf8(result.stderr)?;
    ensure!(
        !result.status.success()
            && result.stdout.is_empty()
            && err.lines().last() == Some("Error: etcdserver: permission denied"),
        "unexpected {user} {args:?} response: {err}"
    );
    run.event(json!({"denied":args,"principal":user}))
}

fn decision(run: &Run, store: &Cluster, user: &str, expected: &str) -> Result<()> {
    let mut txn = tempfile::tempfile()?;
    write!(txn,"value(\"jobs/alpha/1/owner\") = \"fenced-2\"\nvalue(\"jobs/alpha/1/proposal\") = \"epoch-3\"\nversion(\"jobs/alpha/1/takeover\") = \"0\"\n\nput jobs/alpha/1/takeover epoch-3\n\nget jobs/alpha/1/owner\n\n")?;
    txn.rewind()?;
    let result = store.ctl(user).arg("txn").stdin(txn).output()?;
    let body = String::from_utf8(result.stdout)?;
    let error = String::from_utf8(result.stderr)?;
    if expected == "denied" {
        ensure!(
            !result.status.success()
                && body.is_empty()
                && error.lines().last() == Some("Error: etcdserver: permission denied"),
            "unexpected txn: {body} {error}"
        );
    } else {
        ensure!(
            result.status.success() && body.lines().next() == Some(expected),
            "unexpected txn: {body} {error}"
        );
    }
    run.event(json!({"principal":user,"decision":expected}))
}

fn permissions(store: &Cluster) -> Result<()> {
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    for user in USERS {
        root(&["user", "add", user, "--no-password"])?;
        if user != "root" {
            root(&["role", "add", user])?;
            if matches!(user, "prior-writer" | "next-writer" | "next-reader") {
                let key = if user == "prior-writer" { OLD } else { NEW };
                let permission = if user == "next-reader" {
                    "read"
                } else {
                    "write"
                };
                root(&["role", "grant-permission", user, permission, key])?;
            } else if user == "controller" {
                root(&[
                    "role",
                    "grant-permission",
                    user,
                    "--prefix",
                    "read",
                    "jobs/alpha/1/",
                ])?;
                root(&[
                    "role",
                    "grant-permission",
                    user,
                    "readwrite",
                    "jobs/alpha/1/takeover",
                ])?;
            } else {
                let area = format!("jobs/{user}/1/");
                root(&["role", "grant-permission", user, "--prefix", "read", &area])?;
                root(&[
                    "role",
                    "grant-permission",
                    user,
                    "readwrite",
                    &format!("{area}proposal"),
                ])?;
            }
        }
        root(&["user", "grant-role", user, user])?;
    }
    root(&["auth", "enable"])?;
    Ok(())
}

fn check_rotation(run: &Run, store: &Cluster) -> Result<()> {
    for key in [OLD, NEW] {
        deny(run, store, "prior-writer", &["put", key, "stale"])?;
        deny(run, store, "alpha", &["get", key])?;
    }
    deny(run, store, "next-writer", &["put", OLD, "stale"])?;
    deny(run, store, "next-reader", &["get", OLD])?;
    deny(run, store, "beta", &["get", NEW])?;
    ensure!(
        get(store, "next-reader", NEW)? == "fresh-epoch",
        "rotation lost"
    );
    Ok(())
}

fn watch_revoke(run: &Run, store: &Cluster) -> Result<String> {
    let key = OLD;
    put(store, "prior-writer", key, "inventory-alpha")?;
    let rev: Value =
        serde_json::from_str(&output(store.ctl("root").args(["get", key, "-w", "json"]))?)?;
    let first = rev["kvs"][0]["mod_revision"]
        .as_u64()
        .context("missing watch revision")?;
    let mut watch = run.launch_query(
        store.ctl("alpha").args([
            "watch",
            "jobs/alpha/1/",
            "--prefix",
            "--rev",
            &first.to_string(),
        ]),
        "active-watch",
    )?;
    let log = run.dir.join("active-watch.log");
    let start = Instant::now();
    while !fs::read_to_string(&log)?
        .lines()
        .any(|s| s == "inventory-alpha")
    {
        ensure!(
            watch.0.try_wait()?.is_none() && start.elapsed() < Duration::from_secs(8),
            "no authorized watch"
        );
        sleep(Duration::from_millis(50));
    }
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "prior-writer", "prior-writer"]),
    )?;
    deny(run, store, "prior-writer", &["put", OLD, "late"])?;
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "alpha", "alpha"]),
    )?;
    deny(run, store, "alpha", &["get", key])?;
    deny(
        run,
        store,
        "alpha",
        &["put", "jobs/alpha/1/proposal", "late"],
    )?;
    // The retired namespace gets only a synthetic canary.
    put(store, "next-writer", NEW, "fresh-epoch")?;
    check_rotation(run, store)?;
    put(store, "root", key, "retired-canary")?;
    let start = Instant::now();
    let outcome = loop {
        let text = fs::read_to_string(&log)?;
        ensure!(!text.contains("fresh-epoch"), "cross-epoch watch leak");
        if text.lines().any(|s| s == "retired-canary") {
            break "retired prefix still visible";
        }
        if watch.0.try_wait()?.is_some() {
            break "watch exited";
        }
        if start.elapsed() > Duration::from_secs(3) {
            break "no event in 3s";
        }
        sleep(Duration::from_millis(40));
    };
    drop(watch);
    ensure!(
        !fs::read_to_string(&log)?.contains("fresh-epoch"),
        "leaked after close"
    );
    run.event(json!({"revoked_watch":outcome,"revision":first}))?;
    Ok(outcome.to_owned())
}

pub(in super::super) fn test(run: &Run) -> Result<Value> {
    let mut store = Cluster::bootstrap(run, "role-test", false, &USERS)?;
    permissions(&store)?;
    for (user, other) in [("alpha", "beta"), ("beta", "alpha")] {
        for key in ["inventory", "volume", "owner", "takeover"] {
            let path = format!("jobs/{user}/1/{key}");
            let token = if key == "owner" {
                "fenced-2".to_owned()
            } else {
                format!("{key}-{user}")
            };
            if key != "takeover" {
                put(&store, "root", &path, &token)?;
                ensure!(get(&store, user, &path)? == token, "own read failed");
            }
            deny(run, &store, other, &["get", &path])?;
            deny(run, &store, other, &["put", &path, "forged"])?;
            deny(run, &store, user, &["del", &path])?;
        }
        deny(run, &store, user, &["get", "jobs/", "--prefix"])?;
        deny(run, &store, user, &["role", "add", "intruder"])?;
        deny(
            run,
            &store,
            user,
            &["put", &format!("jobs/{user}/1/takeover"), "forged"],
        )?;
        put(&store, user, &format!("jobs/{user}/1/proposal"), "old")?;
    }
    deny(run, &store, "controller", &["get", "jobs/beta/1/inventory"])?;
    // Both branches are permitted reads. The comparison alone crosses tenants.
    let mut txn = tempfile::tempfile()?;
    write!(txn,"value(\"jobs/beta/1/inventory\") = \"inventory-beta\"\n\nget jobs/alpha/1/owner\n\nget jobs/alpha/1/volume\n\n")?;
    txn.rewind()?;
    let cmp = store.ctl("alpha").arg("txn").stdin(txn).output()?;
    ensure!(
        !cmp.status.success()
            && cmp.stdout.is_empty()
            && String::from_utf8_lossy(&cmp.stderr).lines().last()
                == Some("Error: etcdserver: permission denied"),
        "cross-workload comparison allowed"
    );
    run.event(json!({"cross_tenant_comparison_denied":true}))?;
    decision(run, &store, "controller", "FAILURE")?;
    put(&store, "alpha", "jobs/alpha/1/proposal", "epoch-3")?;
    decision(run, &store, "beta", "denied")?;
    decision(run, &store, "alpha", "denied")?;
    decision(run, &store, "controller", "SUCCESS")?;
    decision(run, &store, "controller", "FAILURE")?;
    let watch = watch_revoke(run, &store)?;
    for member in &mut store.members {
        member.0.kill()?;
        member.0.wait()?;
    }
    #[cfg(target_os = "linux")]
    transport::rotate(run, store.private.path())?;
    for i in 0..3 {
        store.members[i] = run.launch(&mut store.commands[i], &format!("restart-{i}"))?;
    }
    let start = Instant::now();
    while get(&store, "root", "jobs/alpha/1/takeover").as_deref().ok() != Some("epoch-3") {
        ensure!(
            start.elapsed() < Duration::from_secs(25),
            "lost decision on restart"
        );
        sleep(Duration::from_millis(200));
    }
    #[cfg(target_os = "linux")]
    transport::observe(run, &store, transport::Phase::Rotated)?;
    for i in 0..3 {
        store.index = i;
        check_rotation(run, &store)?;
        deny(run, &store, "alpha", &["get", "jobs/alpha/1/owner"])?;
        ensure!(
            get(&store, "beta", "jobs/beta/1/inventory")? == "inventory-beta",
            "lost peer access"
        );
        decision(run, &store, "controller", "FAILURE")?;
    }
    Ok(
        json!({"members_restarted":3,"workloads":2,"fresh_revocation":true,"existing_watch":watch,
        "publisher_fenced":true,"watch_revocation_proven":false,"peer_rejected":true,
        "broker_trusted":true,"scope":"isolated etcd authorization lab"}),
    )
}

// A dedicated store has a single owner and one optional spare. Restrict
// every other key to this instance. Enable roles before launching QEMU.
pub(super) fn start_custody(run: &Run, id: &str, spare: bool, consumed: bool) -> Result<Cluster> {
    let name = format!("restore-{id}");
    let mut users = vec!["root", "controller", name.as_str()];
    if consumed {
        users.push("witness");
        if std::env::var_os("AOS_CUSTODY_COLD").is_some() {
            users.push("cold");
        }
    }
    let mut store = Cluster::bootstrap(run, id, spare, &users)?;
    store.admission(run)?;
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    for user in users {
        root(&["user", "add", user, "--no-password"])?;
    }
    root(&["user", "grant-role", "root", "root"])?;
    for role in ["monitor", "initial", "recovery"] {
        root(&["role", "add", role])?;
        for key in ["owner", "slots/3"] {
            let mode = if role == "monitor" || (!spare && key == "slots/3") {
                "read"
            } else {
                "readwrite"
            };
            root(&["role", "grant-permission", role, mode, key])?;
        }
    }
    let audit = format!("audit/{id}/");
    root(&[
        "role",
        "grant-permission",
        "monitor",
        "--prefix",
        "read",
        &audit,
    ])?;
    for prefix in [&audit, &format!("fence/{id}/")] {
        root(&[
            "role",
            "grant-permission",
            "initial",
            "--prefix",
            "readwrite",
            prefix,
        ])?;
    }
    root(&[
        "role",
        "grant-permission",
        "initial",
        "readwrite",
        &format!("cooldown/{id}"),
    ])?;
    if consumed {
        let activation = format!("activation/{id}/target-2");
        let witness = format!("witness/{id}");
        root(&["role", "add", "observer"])?;
        root(&[
            "role",
            "grant-permission",
            "observer",
            "readwrite",
            &witness,
        ])?;
        for key in [
            "owner",
            "slots/3",
            &activation,
            &format!("audit/{id}/inventory"),
            &format!("audit/{id}/target-2"),
            &format!("audit/{id}/supervisor-fenced"),
            &format!("audit/{id}/activation-fenced"),
            &format!("fence/{id}/source-1"),
        ] {
            root(&["role", "grant-permission", "observer", "read", key])?;
        }
        for (role, mode) in [
            ("initial", "readwrite"),
            ("monitor", "read"),
            ("recovery", "read"),
        ] {
            root(&["role", "grant-permission", role, mode, &activation])?;
            root(&["role", "grant-permission", role, "read", &witness])?;
        }
        for key in [
            "inventory",
            "target-2",
            "takeover",
            "supervisor-fenced",
            "activation-fenced",
        ] {
            let mode = if matches!(key, "inventory" | "target-2") {
                "read"
            } else {
                "readwrite"
            };
            root(&[
                "role",
                "grant-permission",
                "recovery",
                mode,
                &format!("{audit}{key}"),
            ])?;
        }
        root(&[
            "role",
            "grant-permission",
            "recovery",
            "read",
            &format!("fence/{id}/source-1"),
        ])?;
    } else {
        for key in [
            "inventory",
            "supervisor-fenced",
            "takeover",
            "recovered-3",
            "released",
        ] {
            let mode = if matches!(key, "inventory" | "supervisor-fenced") {
                "read"
            } else {
                "readwrite"
            };
            root(&[
                "role",
                "grant-permission",
                "recovery",
                mode,
                &format!("{audit}{key}"),
            ])?;
        }
        root(&[
            "role",
            "grant-permission",
            "recovery",
            "read",
            &format!("fence/{id}/target-2"),
        ])?;
    }
    root(&["user", "grant-role", "controller", "initial"])?;
    root(&["auth", "enable"])?;
    deny(run, &store, &name, &["get", "owner"])?;
    deny(run, &store, "controller", &["get", "audit/other/inventory"])?;
    run.event(json!({"activation":"initial","instance":id,"replacement":name}))?;
    Ok(store)
}

// Existing clients use fixed filenames. Copy a single client identity,
// never the root key or member key, into the child credential directory.
pub(super) fn client_files(store: &Cluster, principal: &str) -> Result<tempfile::TempDir> {
    let dir = private_dir().tempdir()?;
    let path = store.private.path();
    fs::copy(path.join("member.crt"), dir.path().join("member.crt"))?;
    for ext in ["crt", "key"] {
        fs::copy(
            path.join(format!("{principal}.{ext}")),
            dir.path().join(format!("controller.{ext}")),
        )?;
    }
    Ok(dir)
}

pub(super) fn rotate(run: &Run, store: &Cluster) -> Result<tempfile::TempDir> {
    let id = &store.instance;
    let name = format!("restore-{id}");
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    root(&["user", "grant-role", "controller", "monitor"])?;
    root(&["user", "revoke-role", "controller", "initial"])?;
    deny(run, store, "controller", &["put", "owner", "stale"])?;
    deny(run, store, &name, &["get", "owner"])?;
    root(&["user", "grant-role", &name, "recovery"])?;
    deny(
        run,
        store,
        &name,
        &["put", &format!("audit/{id}/inventory"), "bad"],
    )?;
    deny(run, store, &name, &["del", &format!("fence/{id}/target-2")])?;
    deny(run, store, &name, &["get", "audit/other/inventory"])?;
    deny(run, store, &name, &["role", "add", "intruder"])?;
    ensure!(
        get(store, &name, "owner")? == get(store, "controller", "owner")?,
        "owner disagreement"
    );
    run.event(json!({"activation":"recovery","principal":name,"previous_write_denied":true}))?;
    client_files(store, &name)
}

pub(super) fn revoke(run: &Run, store: &Cluster) -> Result<()> {
    let name = format!("restore-{}", store.instance);
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", &name, "recovery"]),
    )?;
    deny(run, store, &name, &["get", "owner"])?;
    deny(run, store, &name, &["put", "owner", "replay"])?;
    run.event(json!({"revoked":name,"fresh_request_denied":true}))
}

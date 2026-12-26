// Confirm related records in one read-only transaction. A later lease
// TTL check is independent of the revision at which ownership changed.
use super::*;

fn records(id: &str, from: &str) -> [(String, String); 3] {
    [
        ("owner".into(), format!("{id}-target-2")),
        (format!("cooldown/{id}"), "target-2".into()),
        (format!("audit/{id}/target-2"), from.into()),
    ]
}

fn check(reply: &Value, expected: &[(String, String); 3]) -> Result<(u64, u64, u64)> {
    let snapshot = reply["header"]["revision"]
        .as_u64()
        .context("missing commit snapshot")?;
    let rows = reply["responses"]
        .as_array()
        .context("missing commit records")?;
    ensure!(
        reply["succeeded"] == true && rows.len() == 3,
        "unconfirmed commit"
    );
    let mut revision = 0;
    let mut lease = 0;
    for (i, (key, value)) in expected.iter().enumerate() {
        let range = &rows[i]["Response"]["response_range"];
        ensure!(
            range["header"]["revision"] == snapshot
                && range["count"] == 1
                && range["kvs"].as_array().is_some_and(|kvs| kvs.len() == 1),
            "invalid commit range"
        );
        let kv = &range["kvs"][0];
        ensure!(
            kv["key"] == openssl::base64::encode_block(key.as_bytes())
                && kv["value"] == openssl::base64::encode_block(value.as_bytes()),
            "unexpected commit record"
        );
        if i == 0 {
            revision = kv["mod_revision"]
                .as_u64()
                .context("missing commit revision")?;
        }
        ensure!(
            revision > 0 && revision <= snapshot && kv["mod_revision"] == revision,
            "inconsistent commit revision"
        );
        if i == 1 {
            lease = kv["lease"]
                .as_u64()
                .filter(|n| *n > 0)
                .context("missing cooldown lease")?;
        } else {
            ensure!(
                kv.get("lease").is_none_or(|v| v == 0),
                "leased ownership or audit"
            );
        }
    }
    Ok((snapshot, revision, lease))
}

pub(super) fn read(cluster: &Cluster, run: &Run, from: &str) -> Result<(u64, u64, u64)> {
    let id = &cluster.instance;
    ensure!(
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b)),
        "invalid workload identity"
    );
    let expected = records(id, from);
    let mut txn = format!("value(\"owner\") = \"{id}-target-2\"\n\n");
    for (key, _) in &expected {
        txn.push_str(&format!("get {key}\n"));
    }
    txn.push_str("\nget owner\n\n");
    let path = run.dir.join(format!("commit-check-{}.in", cluster.seq));
    fs::write(&path, txn)?;
    for attempt in 0..3 {
        let name = format!("commit-check-{}-{attempt}", cluster.seq);
        let mut child = run.launch_input(
            cluster.ctl("controller").args(["txn", "-w", "json"]),
            &name,
            File::open(&path)?.into(),
            true,
        )?;
        if child.finish(9).is_ok() {
            let reply = fs::read(run.dir.join(format!("{name}.log")))?;
            return check(&serde_json::from_slice(&reply)?, &expected);
        }
    }
    bail!("commit snapshot unavailable")
}

#[test]
fn snapshot_requires_exact_records_and_lease_scope() {
    let expected = records("guest", "staged-1");
    let rows: Vec<_> = expected
        .iter()
        .enumerate()
        .map(|(i, (key, value))| {
            json!({"Response":{"response_range":{"header":{"revision":19},"count":1,"kvs":[{
            "key":openssl::base64::encode_block(key.as_bytes()),
            "value":openssl::base64::encode_block(value.as_bytes()),
            "mod_revision":17,"lease":if i==1 {42} else {0}}]}}})
        })
        .collect();
    let ok = json!({"succeeded":true,"header":{"revision":19},"responses":rows});
    assert_eq!(check(&ok, &expected).unwrap(), (19, 17, 42));
    assert!(check(&ok, &records("guest", "reserved-1")).is_err());
    for (pointer, value) in [
        ("/succeeded", json!(false)),
        ("/header/revision", json!(18)),
        (
            "/responses/0/Response/response_range/kvs/0/lease",
            json!(42),
        ),
        ("/responses/1/Response/response_range/kvs/0/lease", json!(0)),
        (
            "/responses/2/Response/response_range/kvs/0/lease",
            json!(42),
        ),
        (
            "/responses/2/Response/response_range/kvs/0/mod_revision",
            json!(16),
        ),
        (
            "/responses/1/Response/response_range/header/revision",
            json!(18),
        ),
        ("/responses/0/Response/response_range/kvs/0/key", json!("")),
        ("/responses/1/Response/response_range/kvs", json!([])),
    ] {
        let mut bad = ok.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(check(&bad, &expected).is_err(), "{pointer}");
    }
}

// Private store with no guest or dispatch path. The controller deliberately
// damages these test records. No endpoint or credential is caller supplied.
pub(in super::super) fn test(run: &Run) -> Result<Value> {
    let id = "snapshot-probe";
    let mut cluster = Cluster::start(run, id, false)?;
    cluster.reserve(run)?;
    cluster.commit(run)?;
    let (_, revision, lease) = read(&cluster, &run.child("baseline")?, "reserved-1")?;
    output(
        cluster
            .ctl("controller")
            .args(["put", "unrelated", "later"]),
    )?;
    let (snapshot, unchanged, retained) = read(&cluster, &run.child("newer")?, "reserved-1")?;
    ensure!(
        snapshot > revision && unchanged == revision && lease == retained,
        "unrelated update affected commit"
    );

    let mut rejected = Vec::new();
    let owner = format!("put owner {id}-target-2");
    let cooldown = format!("put cooldown/{id} target-2 --lease={lease:x}");
    let audit = format!("put audit/{id}/target-2 reserved-1");
    for (name, ops, reason) in [
        ("split", audit.clone(), "inconsistent commit revision"),
        (
            "leased-audit",
            format!("{owner}\n{cooldown}\n{audit} --lease={lease:x}"),
            "leased ownership or audit",
        ),
        (
            "prior",
            format!("{owner}\n{cooldown}\nput audit/{id}/target-2 staged-1"),
            "unexpected commit record",
        ),
        (
            "no-lease",
            format!("{owner}\nput cooldown/{id} target-2\n{audit}"),
            "missing cooldown lease",
        ),
        (
            "foreign",
            format!("put owner foreign-target-2\n{cooldown}\n{audit}"),
            "unconfirmed commit",
        ),
    ] {
        let sub = run.child(name)?;
        let path = sub.dir.join("fault.in");
        fs::write(
            &path,
            format!("value(\"owner\") = \"{id}-target-2\"\n\n{ops}\n\nget owner\n\n"),
        )?;
        let mut child = sub.launch_input(
            cluster.ctl("controller").arg("txn"),
            "fault",
            File::open(path)?.into(),
            true,
        )?;
        child.finish(9)?;
        ensure!(
            fs::read_to_string(sub.dir.join("fault.log"))?
                .lines()
                .next()
                == Some("SUCCESS"),
            "fault not applied"
        );
        let error = read(&cluster, &sub, "reserved-1")
            .err()
            .context("corrupt commit accepted")?;
        ensure!(
            error.to_string() == reason,
            "unexpected {name} result: {error}"
        );
        run.event(json!({"rejected":name,"reason":reason}))?;
        rejected.push(name);
    }
    Ok(json!({"commit_revision":revision,"later_snapshot":snapshot,"rejected":rejected}))
}

//! Compare the live supervisor's ordered decisions with the recorded workload.
//! The instance is a public timestamp identifier. The service authenticates
//! the caller separately using the management certificate.
use super::*;

const STALE: &str = "0000000000000000";

pub(super) fn check(rows: &[Value], id: &str, port: u64) -> Result<()> {
    ensure!(
        id.len() == 16
            && id != STALE
            && id
                .bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()),
        "invalid live instance"
    );
    ensure!((1024..=65535).contains(&port), "bad live service port");
    let reserved = one(rows, "independent-resources", None)?;
    ensure!(reserved["port_reserved"] == port, "changed service port");
    let mut transactions = rows.iter().filter(|r| r.get("transaction").is_some());
    let mut schema = None;
    for (name, role, applied) in [
        ("propose", "controller", true),
        ("place", "arbiter", true),
        ("stale-1", "alpha", false),
        ("permit-1", "alpha", true),
        ("duplicate-1", "alpha", false),
        ("request", "successor", true),
        ("premature", "arbiter", false),
        ("replay", "arbiter", false),
        ("stale-2", "beta", false),
        ("wrong-port-2", "beta", false),
        ("duplicate-2", "beta", false),
    ] {
        let row = transactions
            .next()
            .with_context(|| format!("missing {name}"))?;
        ensure!(
            row["transaction"] == name && row["role"] == role && row["applied"] == applied,
            "invalid live transaction {name}"
        );
        if !matches!(role, "alpha" | "beta") {
            continue;
        }
        // Legacy transcripts called this public workload ID a token.
        let (legacy, attempted) = match (row.get("attempted_instance"), row.get("token")) {
            (Some(value), None) => (false, value),
            (None, Some(value)) => (true, value),
            _ => bail!("ambiguous or missing instance in {name}"),
        };
        ensure!(
            *schema.get_or_insert(legacy) == legacy,
            "mixed start schemas"
        );
        let expected = if name.starts_with("stale-") {
            STALE
        } else {
            id
        };
        let service = if name == "wrong-port-2" {
            port ^ 1
        } else {
            port
        };
        ensure!(
            attempted == expected && row["service"] == service,
            "wrong {name} challenge"
        );
    }
    ensure!(transactions.next().is_none(), "extra live transaction");
    Ok(())
}

#[test]
fn check_both_start_epochs() -> Result<()> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/live-fence/sd4971");
    let mut rows = events(&dir)?;
    let cut = one(&rows, "remote-cut", None)?;
    let id = cut["instance"].as_str().unwrap().to_owned();
    let port = number(&one(&rows, "both-running", None)?["port_reserved"])?;
    check(&rows, &id, port)?;
    for row in &mut rows {
        if let Some(value) = row.as_object_mut().unwrap().remove("token") {
            row["attempted_instance"] = value;
        }
    }
    check(&rows, &id, port)?;
    let index = |name: &str| rows.iter().position(|r| r["transaction"] == name).unwrap();
    for name in [
        "stale-1",
        "permit-1",
        "duplicate-1",
        "stale-2",
        "wrong-port-2",
        "duplicate-2",
    ] {
        for field in ["attempted_instance", "service", "role", "applied"] {
            let mut bad = rows.clone();
            bad[index(name)][field] = Value::Null;
            assert!(check(&bad, &id, port).is_err(), "{name} {field}");
        }
    }
    let mut bad = rows.clone();
    bad[index("wrong-port-2")]["service"] = json!(port ^ 2);
    assert!(check(&bad, &id, port).is_err());
    let mut bad = rows.clone();
    bad[index("permit-1")]["token"] = json!(id);
    assert!(check(&bad, &id, port).is_err());
    bad[index("permit-1")]
        .as_object_mut()
        .unwrap()
        .remove("attempted_instance");
    assert!(check(&bad, &id, port).is_err());
    let mut bad = rows.clone();
    bad.swap(index("permit-1"), index("duplicate-1"));
    assert!(check(&bad, &id, port).is_err());
    let mut bad = rows.clone();
    bad.push(rows[index("permit-1")].clone());
    assert!(check(&bad, &id, port).is_err());
    let mut bad = rows.clone();
    bad.remove(index("stale-1"));
    assert!(check(&bad, &id, port).is_err());
    Ok(())
}

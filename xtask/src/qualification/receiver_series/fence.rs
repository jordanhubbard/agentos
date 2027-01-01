// SPDX-License-Identifier: BSD-2-Clause
//! Bind fresh guest replay to the independent management lab transcript.
//! These local files are trusted test outputs, not signed service proofs.
use super::*;

const INPUTS: [&str; 5] = [
    "tools/management/Makefile",
    "tools/management/custody.c",
    "tools/management/guest_io.h",
    "tools/management/owner.c",
    "tests/platform/epoch_provider.c",
];

const EXTRA: [&str; 4] = [
    "tools/management/fence_txn.h",
    "tools/management/init.c",
    "tests/platform/epoch_probe.c",
    "mk/qualification.mk",
];
const TOOLS: [&str; 3] = ["epoch-provider.so", "epoch-probe", "remote-provider.so"];

fn manifest(root: &Path, tools: &Path) -> Result<String> {
    let mut manifest = String::new();
    for file in INPUTS.into_iter().chain(EXTRA) {
        let hash = sha256_file(&root.join(file))?;
        manifest.push_str(&format!("{hash}  {file}\n"));
    }
    for file in TOOLS {
        let hash = sha256_file(&tools.join(file))?;
        manifest.push_str(&format!("{hash}  {file}\n"));
    }
    Ok(manifest)
}

fn digest(text: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

pub(crate) fn record_resource_inputs(
    run: &Run,
    trial: impl FnOnce() -> Result<Value>,
) -> Result<Value> {
    let tools = PathBuf::from(std::env::var_os("AOS_EPOCH_TOOLS").context("missing epoch tools")?);
    let before = manifest(&run.root, &tools)?;
    let mut output = File::create_new(run.dir.join("inputs.sha256"))?;
    output.write_all(before.as_bytes())?;
    output.sync_all()?;
    let hash = digest(&before);
    run.event(json!({"phase":"resource-inputs","point":"before","sha256":hash}))?;
    let result = trial();
    // Nested Make rebuilds the local provider and probe. Check even on
    // deadline misses, which remain useful samples for offline replay.
    ensure!(
        manifest(&run.root, &tools)? == before,
        "resource inputs changed during transfer"
    );
    run.event(json!({"phase":"resource-inputs","point":"after","sha256":hash}))?;
    result
}

fn bound_inputs(text: &str, rows: &[Value]) -> Result<Option<String>> {
    let mut markers = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r["phase"] == "resource-inputs")
        .peekable();
    if markers.peek().is_none() {
        // Some historical manifests include the Make fragment as well as
        // unrelated source paths. None includes the additional C inputs.
        ensure!(
            !text.lines().any(|line| EXTRA[..3]
                .iter()
                .chain(&TOOLS)
                .any(|path| line.ends_with(path))),
            "unbound resource inputs"
        );
        return Ok(None);
    }
    let hash = digest(text);
    let launch = rows
        .iter()
        .position(|r| r["phase"] == "live-runner")
        .context("missing live runner for resource inputs")?;
    for point in ["before", "after"] {
        let (index, marker) = markers.next().context("missing resource input marker")?;
        ensure!(
            (index < launch) == (point == "before")
                && marker["point"] == point
                && marker["sha256"] == hash,
            "resource input digest mismatch"
        );
    }
    ensure!(markers.next().is_none(), "duplicate resource input marker");
    let mut lines = text.lines();
    for file in INPUTS.into_iter().chain(EXTRA).chain(TOOLS) {
        let (value, name) = lines
            .next()
            .and_then(|line| line.split_once("  "))
            .context("missing resource input")?;
        ensure!(
            name == file && value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid resource input {file}"
        );
    }
    ensure!(lines.next().is_none(), "unexpected resource input");
    Ok(Some(hash))
}

fn profile(manifest: &str) -> Result<Vec<&str>> {
    INPUTS
        .iter()
        .map(|file| {
            let mut found = manifest.lines().filter_map(|line| {
                let (hash, name) = line.split_once("  ")?;
                (name == *file).then_some(hash)
            });
            let hash = found
                .next()
                .with_context(|| format!("no digest for {file}"))?;
            ensure!(
                found.next().is_none()
                    && hash.len() == 64
                    && hash.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid digest for {file}"
            );
            Ok(hash)
        })
        .collect()
}

// Partition the controller clock after relay validation. The cutoff
// includes retries before the final stop. FIN and SYN are relay events,
// not timestamps observed inside the guest.
pub(super) fn callback_budget(row: &Value) -> Result<Value> {
    let network = &row["live"]["network"];
    let spans = &network["intervals_us"];
    let tail = &spans["download_tail"];
    let time = |v: &Value, key: &str| v[key].as_u64().with_context(|| format!("missing {key}"));
    let total = time(row, "application_us")?;
    let response = time(network, "submit_to_callback_us")?;
    let gap = time(tail, "fin_to_syn")?;
    let callback = time(spans, "syn_to_request")?
        .checked_add(time(network, "request_to_callback_us")?)
        .context("callback time overflow")?;
    let download = response
        .checked_sub(callback)
        .and_then(|t| t.checked_sub(gap))
        .context("callback spans exceed response")?;
    let submit = total
        .checked_sub(response)
        .context("response exceeds total")?;
    let margin = i64::try_from(i128::from(LIMIT_US) - i128::from(total))?;
    Ok(json!({
        "cut_to_submit": submit,
        "submit_to_fin": download,
        "fin_to_syn": gap,
        "syn_to_callback": callback,
        "margin": margin,
    }))
}

fn runner(rows: &[Value]) -> Result<Option<&str>> {
    let mut markers = rows.iter().filter(|r| r["phase"] == "live-runner");
    let Some(marker) = markers.next() else {
        // Historical archives predate executable measurement.
        return Ok(None);
    };
    let digest = marker["sha256"]
        .as_str()
        .context("missing live runner digest")?;
    ensure!(
        markers.next().is_none()
            && digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
        "invalid live runner digest"
    );
    Ok(Some(digest))
}

// The same runner and images can use either election profile. Missing
// timing is valid only when the whole series predates admission records.
fn voter_timing(rows: &[Value]) -> Result<Option<u64>> {
    let mut timing = rows
        .iter()
        .filter(|v| v["phase"] == "live-voter-timing")
        .peekable();
    if timing.peek().is_none() {
        ensure!(
            !rows
                .iter()
                .any(|v| v["phase"] == "remote-replay" && v.get("source_admission").is_some()),
            "missing live voter timing"
        );
        return Ok(None);
    }
    let heartbeat = number(&timing.peek().unwrap()["heartbeat_ms"])?;
    ensure!(matches!(heartbeat, 50 | 100));
    for i in 0..3 {
        let v = timing.next().context("missing voter")?;
        ensure!(
            v["name"] == format!("n{i}")
                && v["heartbeat_ms"] == heartbeat
                && v["election_ms"] == 10 * heartbeat,
            "inconsistent live voter timing"
        );
    }
    ensure!(timing.next().is_none(), "extra voter timing");
    Ok(Some(heartbeat))
}

pub(super) fn same_profile(pairs: &[PathBuf]) -> Result<Option<String>> {
    let manifests = pairs
        .iter()
        .step_by(2)
        .map(|d| {
            fs::read_to_string(d.join("inputs.sha256")).with_context(|| d.display().to_string())
        })
        .collect::<Result<Vec<_>>>()?;
    let first = profile(manifests.first().context("no resource manifest")?)?;
    for manifest in &manifests[1..] {
        ensure!(profile(manifest)? == first, "mixed resource inputs");
    }
    // The transport-only and challenged labs use the same worker binary.
    // Keep them separate even when all management input hashes match.
    let mut previous = None;
    let mut baseline = None;
    let mut timing = None;
    let mut policy = None;
    let mut inputs = None;
    for (dir, text) in pairs.iter().step_by(2).zip(&manifests) {
        let rows = events(dir)?;
        let current_timing = voter_timing(&rows)?;
        let current_policy = publication(dir, &rows)?;
        ensure!(
            *policy.get_or_insert(current_policy) == current_policy,
            "mixed validation publication policies"
        );
        ensure!(
            *timing.get_or_insert(current_timing) == current_timing,
            "mixed live voter timing"
        );
        let current = bound_inputs(text, &rows)?;
        ensure!(
            inputs.get_or_insert_with(|| current.clone()) == &current,
            "mixed resource input manifests"
        );
        let digest = runner(&rows)?;
        ensure!(
            baseline
                .get_or_insert_with(|| digest.map(str::to_owned))
                .as_deref()
                == digest,
            "mixed live runner builds"
        );
        let challenged = rows.iter().any(|e| e["phase"] == "beta-stream-confirmed");
        ensure!(
            previous.is_none_or(|v| v == challenged),
            "mixed stream challenges"
        );
        previous = Some(challenged);
    }
    Ok(inputs.flatten())
}

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(|line| {
            let mut record: Value = serde_json::from_str(line)?;
            ensure!(record["event"].is_object(), "missing event");
            Ok(record["event"].take())
        })
        .collect()
}

fn one<'a>(rows: &'a [Value], phase: &str, role: Option<&str>) -> Result<&'a Value> {
    let mut found = rows
        .iter()
        .filter(|e| e["phase"] == phase && role.is_none_or(|r| e["role"] == r));
    let value = found
        .next()
        .with_context(|| format!("missing {phase} {role:?}"))?;
    ensure!(found.next().is_none(), "duplicate {phase} {role:?}");
    Ok(value)
}

fn number(v: &Value) -> Result<u64> {
    v.as_u64().context("missing counter")
}

pub(super) fn reserved(dir: &Path) -> Result<bool> {
    let events = events(dir)?;
    let mut markers = events
        .iter()
        .enumerate()
        .filter(|(_, r)| r["phase"] == "reserved-events");
    let Some((index, marker)) = markers.next() else {
        return Ok(false);
    };
    ensure!(
        index == 0
            && markers.next().is_none()
            && marker["bytes"] == 262144
            && fs::metadata(dir.join("events.jsonl"))?.len() == 262144,
        "invalid event reservation"
    );
    Ok(true)
}

// Historical series have neither the marker nor the settlement
// responses. Once either appears require the full ordered exchange.
fn settlement(rows: &[Value]) -> Result<()> {
    let replay = one(rows, "remote-replay", None)?;
    let mut stream = rows.iter().filter(|e| {
        e["phase"] == "remote-replay"
            || (e["phase"] == "power-loss" && e["role"] == "arbiter")
            || matches!(
                e["action"].as_str(),
                Some(
                    "settle"
                        | "settle-again"
                        | "prepare-settlement"
                        | "prepare-duplicate"
                        | "settle-partial"
                        | "paired"
                        | "paired-offline"
                )
            )
    });
    ensure!(
        stream.next() == Some(replay),
        "premature settlement or arbiter loss"
    );
    let mut order = ["storage", "network"];
    let contact = replay.get("peer_watch").is_some();
    if contact {
        ensure!(replay["peer_watch"] == true && replay["paired_settlement"] == true);
    }
    if let Some(paired) = replay.get("paired_settlement") {
        ensure!(paired == true && replay["voter_watch"] == true);
        let first = rows
            .iter()
            .find(|e| e["phase"] == "live-barrier" && e["reply"] == "sealed")
            .context("missing seal")?;
        let second = match first["role"].as_str() {
            Some("storage") => "network",
            Some("network") => "storage",
            _ => bail!("invalid first witness"),
        };
        if contact && second == "storage" {
            order.reverse();
        }
        for (role, action, response) in [
            (&first["role"], "prepare-settlement", "prepared"),
            (&first["role"], "prepare-duplicate", "refused"),
            (&json!("storage"), "settle-partial", "refused"),
            (&json!("network"), "settle-partial", "refused"),
            (&json!(second), "prepare-settlement", "prepared"),
            (&json!(second), "prepare-duplicate", "refused"),
        ] {
            let e = stream.next().context("missing paired readiness")?;
            ensure!(
                &e["role"] == role && e["action"] == action && e["response"] == response,
                "invalid paired readiness"
            );
        }
    }
    if let Some(flag) = replay.get("voter_watch") {
        ensure!(flag == true, "bad voter watch");
        for role in order {
            for (action, response) in [("settle", "settled"), ("settle-again", "refused")] {
                let e = stream.next().context("missing settlement")?;
                ensure!(
                    e["role"] == role && e["action"] == action && e["response"] == response,
                    "invalid settlement"
                );
            }
        }
    }
    let paired = |stream: &mut dyn Iterator<Item = &Value>, action: &str| -> Result<()> {
        for role in ["storage", "network"] {
            let e = stream.next().context("missing peer confirmation")?;
            ensure!(e["action"] == action && e["role"] == role && e["response"] == "paired");
        }
        Ok(())
    };
    if contact {
        paired(&mut stream, "paired")?;
    }
    ensure!(
        stream.next().is_some_and(|e| e["phase"] == "power-loss"),
        "missing arbiter loss"
    );
    if contact {
        paired(&mut stream, "paired-offline")?;
    }
    ensure!(stream.next().is_none(), "unexpected settlement");
    Ok(())
}

#[test]
fn replay_voter_settlement() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/live-voter-watch/ordinary");
    let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    check(&dir, &dir.join("guest"), &row)?;
    let rows = events(&dir)?;
    settlement(&rows)?;
    for role in ["network", "storage"] {
        for action in ["settle", "settle-again"] {
            let mut bad = rows.clone();
            let i = bad
                .iter()
                .position(|v| v["action"] == action && v["role"] == role)
                .unwrap();
            bad[i]["response"] = Value::Null;
            assert!(settlement(&bad).is_err());
            bad.remove(i);
            assert!(settlement(&bad).is_err());
        }
    }
    let mut bad = rows.clone();
    let replay = bad
        .iter()
        .position(|v| v["phase"] == "remote-replay")
        .unwrap();
    let settle = bad.iter().position(|v| v["action"] == "settle").unwrap();
    bad.swap(replay, settle);
    assert!(settlement(&bad).is_err());
    bad.swap(replay, settle);
    bad[replay].as_object_mut().unwrap().remove("voter_watch");
    assert!(settlement(&bad).is_err());
    Ok(())
}

fn admission(rows: &[Value]) -> Result<()> {
    let replay = one(rows, "remote-replay", None)?;
    if let Some(matched) = replay.get("matched_echo") {
        ensure!(matched == true && replay["source_admission"] == true);
    }
    let stages = rows
        .iter()
        .filter(|r| {
            matches!(
                r["phase"].as_str(),
                Some(
                    "live-voter-timing"
                        | "leader-replaced"
                        | "source-contact"
                        | "source-echo"
                        | "source-withheld"
                        | "admission-cut"
                        | "election"
                        | "remote-cut"
                )
            )
        })
        .collect::<Vec<_>>();
    if replay.get("source_admission").is_none() {
        ensure!(stages
            .iter()
            .all(|r| r["phase"] == "election" || r["phase"] == "remote-cut"));
        return Ok(());
    }
    ensure!(replay["source_admission"] == true && stages.len() == 9);
    ensure!(
        voter_timing(rows)?.is_some()
            && stages[..3]
                .iter()
                .all(|v| v["phase"] == "live-voter-timing")
    );
    ensure!(
        stages[3]["phase"] == "election"
            && stages[4]["phase"] == "leader-replaced"
            && number(&stages[4]["elapsed_us"])? > 0
    );
    for (role, v) in ["storage", "network"].into_iter().zip(&stages[5..7]) {
        ensure!(
            v["phase"] == "source-contact"
                && v["role"] == role
                && v["epoch"] == 1
                && number(&v["max_age_ms"])? < 2000
                && v["quorum_expired"] == false
        );
    }
    ensure!(
        stages[7]["phase"] == "source-echo"
            && stages[7].get("matched") == replay.get("matched_echo")
            && stages[7]["outbound"] == true
            && stages[7]["inbound"] == true
            && stages[8]["phase"] == "remote-cut"
    );
    Ok(())
}

// A successful etcdctl put has one response. The header identifies the
// quorum, not the k/v pair. The decision still depends on the trusted log.
fn committed_put(dir: &Path, name: &str, cluster: u64, revision: u64) -> Result<()> {
    let path = dir.join(name);
    let receipt: Value =
        serde_json::from_slice(&fs::read(&path).with_context(|| path.display().to_string())?)
            .with_context(|| path.display().to_string())?;
    ensure!(
        receipt["succeeded"] == true
            && receipt["header"]["cluster_id"] == cluster
            && receipt["header"]["revision"] == revision
            && receipt["responses"]
                == json!([{"Response":{"response_put":{"header":{"revision":revision}}}}]),
        "wrong quorum or put receipt in {name}"
    );
    Ok(())
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Publication {
    Legacy,
    Retired,
    Released,
}

fn publication(dir: &Path, rows: &[Value]) -> Result<Publication> {
    let retired = validator_retired(rows)?;
    let released = rows
        .iter()
        .any(|r| r["phase"] == "validation" && r.get("release").is_some());
    ensure!(
        dir.join("release.log").try_exists()? == released,
        "release receipt and validation event disagree"
    );
    if !retired {
        // Some pre-retirement archives omitted the text-mode reply.
        // A JSON receipt cannot be downgraded by stripping the events.
        let log = dir.join("validation.log");
        ensure!(
            !log.try_exists()? || fs::read(log)? == b"SUCCESS\n\nOK\n",
            "unexpected validation receipt without retirement"
        );
        return Ok(Publication::Legacy);
    }
    let decision = one(rows, "validation", None)?;
    let proof = &decision["retirement"];
    let cluster = number(&proof["cluster"])?;
    committed_put(dir, "validation.log", cluster, number(&proof["commit"])?)?;
    if !released {
        return Ok(Publication::Retired);
    }
    committed_put(
        dir,
        "release.log",
        cluster,
        number(&decision["release"]["revision"])?,
    )?;
    Ok(Publication::Released)
}

// A fresh validator must lose both ways of replacing the decision before
// ownership can move. Historical reports lack all three indicators.
fn validator_retired(rows: &[Value]) -> Result<bool> {
    let evidence: Vec<_> = rows
        .iter()
        .enumerate()
        .filter(|(_, v)| {
            v["principal"] == "validator"
                && (v["denied"] == json!(["put", "validation/2", "stale"])
                    || v["denied"] == json!(["del", "validation/2"]))
        })
        .collect();
    let claimed = rows
        .iter()
        .any(|r| r["phase"] == "remote-replay" && r.get("validator_retired").is_some());
    if !claimed
        && evidence.is_empty()
        && !rows.iter().any(|r| {
            (r["phase"] == "validation"
                && (r.get("retirement").is_some() || r.get("release").is_some()))
                || r["denied"] == json!(["put", "release/2", "forged"])
        })
    {
        return Ok(false);
    }
    let validation = one(rows, "validation", None)?;
    let proof = &validation["retirement"];
    // Historical validation archives have neither the publication nor
    // the role challenges. Require both when either is present.
    let denials: Vec<_> = rows
        .iter()
        .filter(|r| r["denied"] == json!(["put", "release/2", "forged"]))
        .collect();
    if validation.get("release").is_some() || !denials.is_empty() {
        let release = &validation["release"];
        let roles = [
            "controller",
            "successor",
            "storage",
            "network",
            "alpha",
            "beta",
            "arbiter",
            "validator",
        ];
        ensure!(
            release["decision"] == "ready"
                && number(&release["revision"])? > number(&proof["observed"])?
                && denials.len() == roles.len()
                && roles
                    .iter()
                    .all(|role| denials.iter().any(|r| r["principal"] == *role)),
            "unconfirmed receiver release"
        );
    }
    let commit = number(&proof["commit"])?;
    let seal = rows
        .iter()
        .rposition(|v| v["phase"] == "live-barrier" && v["reply"] == "sealed")
        .context("missing seal")?;
    let approved = rows
        .iter()
        .position(|v| v["phase"] == "validation")
        .unwrap();
    ensure!(
        one(rows, "remote-replay", None)?["validator_retired"] == true
            && commit > 0
            && number(&proof["cluster"])? > 0
            && number(&proof["observed"])? >= commit
            && evidence.len() == 2
            && seal < evidence[0].0
            && evidence[0].1["denied"][0] == "put"
            && evidence[1].1["denied"][0] == "del"
            && evidence[1].0 < approved,
        "invalid validator retirement"
    );
    Ok(true)
}

#[test]
fn replay_certified_transfer() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/validation-release/ordinary");
    let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    check(&dir, &dir.join("guest"), &row)?;
    let rows = events(&dir)?;
    let scratch = tempfile::tempdir()?;
    let path = scratch.path();
    assert!(publication(path, &[])? == Publication::Legacy);
    fs::write(path.join("validation.log"), b"SUCCESS\n\nOK\n")?;
    assert!(publication(path, &[])? == Publication::Legacy);
    for name in ["validation.log", "release.log"] {
        fs::copy(dir.join(name), path.join(name))?;
        assert!(publication(path, &[]).is_err());
    }
    for name in ["validation.log", "release.log"] {
        let file = path.join(name);
        fs::remove_file(&file)?;
        assert!(publication(path, &rows).is_err());
        let raw = fs::read(dir.join(name))?;
        let tx: Value = serde_json::from_slice(&raw)?;
        for key in [
            "/succeeded",
            "/header/cluster_id",
            "/header/revision",
            "/responses/0/Response/response_put/header/revision",
        ] {
            let mut changed = tx.clone();
            *changed.pointer_mut(key).unwrap() = json!(0);
            fs::write(&file, serde_json::to_vec(&changed)?)?;
            assert!(publication(path, &rows).is_err(), "{name} {key}");
        }
        let mut extra = tx.clone();
        extra["responses"]
            .as_array_mut()
            .unwrap()
            .push(tx["responses"][0].clone());
        fs::write(&file, serde_json::to_vec(&extra)?)?;
        assert!(publication(path, &rows).is_err());
        fs::write(&file, &raw[..raw.len() / 2])?;
        assert!(publication(path, &rows).is_err());
        fs::write(&file, raw)?;
        assert!(publication(path, &rows)? == Publication::Released);
    }
    let mut bad = rows.clone();
    bad.retain(|r| {
        !(r["denied"] == json!(["put", "release/2", "forged"]) && r["principal"] == "validator")
    });
    ensure!(validator_retired(&bad).is_err());
    for replacement in [
        json!(null),
        json!({"decision":"ready","revision":1}),
        json!({"decision":"quarantine","revision":99}),
    ] {
        let mut bad = rows.clone();
        bad.iter_mut().find(|r| r["phase"] == "validation").unwrap()["release"] = replacement;
        ensure!(validator_retired(&bad).is_err());
    }
    Ok(())
}

#[test]
fn replay_validator_retirement() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec27/validator-retirement/ordinary");
    let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    check(&dir, &dir.join("guest"), &row)?;
    let rows = events(&dir)?;
    ensure!(validator_retired(&rows)?);
    let approval = rows
        .iter()
        .position(|r| r["phase"] == "validation")
        .unwrap();
    for verb in ["put", "del"] {
        let i = rows
            .iter()
            .position(|r| {
                r["principal"] == "validator"
                    && r["denied"][0] == verb
                    && r["denied"][1] == "validation/2"
            })
            .unwrap();
        let mut bad = rows.clone();
        bad.swap(i, approval);
        ensure!(validator_retired(&bad).is_err());
        bad.swap(i, approval);
        bad.remove(i);
        ensure!(validator_retired(&bad).is_err());
        let mut bad = rows.clone();
        bad.push(rows[i].clone());
        ensure!(validator_retired(&bad).is_err());
    }
    let mut bad = rows.clone();
    bad[approval]["retirement"]["observed"] = json!(0);
    ensure!(validator_retired(&bad).is_err());
    let mut bad = rows.clone();
    bad[approval].as_object_mut().unwrap().remove("retirement");
    ensure!(validator_retired(&bad).is_err());
    let mut bad = rows.clone();
    bad.iter_mut()
        .find(|r| r["phase"] == "remote-replay")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("validator_retired");
    ensure!(validator_retired(&bad).is_err());
    Ok(())
}

fn refusals(rows: &[Value], id: &str) -> Result<()> {
    let resources = one(rows, "both-running", None)?;
    let port = number(&resources["port_reserved"])?;
    ensure!(
        resources["disk_locked"] == true && (1..=65535).contains(&port),
        "resources not held"
    );
    let progress = one(rows, "supervisor-stopped", None)?;
    ensure!(
        progress["window"] == "independent-read"
            && number(&progress["last"])? > number(&progress["first"])?,
        "no independent progress"
    );
    for (name, role, reply) in [
        ("foreign", "beta", "wrong certificate refused"),
        ("early", "beta", "inactive refused"),
        ("before-decision", "beta", "inactive refused"),
        ("duplicate-next", "network", "refused"),
        ("duplicate-next", "storage", "refused"),
    ] {
        let mut matching = rows
            .iter()
            .filter(|r| r["action"] == name && r["role"] == role);
        ensure!(
            matching.next().context("missing refusal")?["response"] == reply
                && matching.next().is_none(),
            "bad {name} response"
        );
    }
    starts::check(rows, id, port)
}

mod starts;

pub(super) fn check(dir: &Path, guest: &Path, row: &Value) -> Result<(String, String)> {
    let result: Value = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
    let saved: Value = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
    ensure!(&saved == row, "resource copy differs from replay");
    let rows = events(dir)?;
    publication(dir, &rows)?;
    if one(&rows, "remote-replay", None)?
        .get("matched_echo")
        .is_some()
    {
        // Raw runs contain the worker transcript. The published fixture
        // retains only the console and gateway lines under the same name.
        let trace = fs::read_to_string(dir.join("transfer.log"))?;
        crate::cmd_test::qualification::handoff::source_probe(&trace, true)?;
    }
    validate(&rows, &events(guest)?, row, &result)
}

fn validate(
    rows: &[Value],
    guest: &[Value],
    row: &Value,
    result: &Value,
) -> Result<(String, String)> {
    ensure!(
        runner(rows)? == runner(guest)?,
        "different live migration worker"
    );
    ensure!(
        row["live"].is_object()
            && row["context_mode"] == true
            && row["pressure"] == true
            && row["ownership_replayed"] == true
            && matches!(
                row["receiver_period"].as_str(),
                Some(
                    "seven-net20"
                        | "seven-net20-guest36"
                        | "seven-net20-guest56"
                        | "seven-net20-guest56-blk2"
                        | "seven-net20-guest36-blk50"
                        | "seven-net10-guest36"
                )
            )
            && row["receiver_cpu"].is_object(),
        "wrong live profile"
    );
    let id = one(rows, "remote-cut", None)?["instance"]
        .as_str()
        .context("missing resource ID")?;
    let election = one(rows, "election", None)?;
    ensure!(
        !id.is_empty()
            && election["owner"] == format!("{id}-1")
            && number(&election["before"])? < number(&election["after"])?
            && number(&election["leader"])? != number(&election["removed"])?
            && one(rows, "remote-ready", None)?["instance"] == id,
        "wrong resource election or release"
    );

    admission(rows)?;
    refusals(rows, id)?;
    settlement(rows)?;
    // Older transfers predate this gate. Once either half records it
    // (or the permissions trial does), both proofs are mandatory.
    let gated = rows
        .iter()
        .any(|r| r["principal"] == "validator" || r["phase"] == "validation")
        || guest.iter().any(|r| r["phase"] == "validation-ready");
    if gated {
        let decision = one(rows, "validation", None)?;
        let ready = one(guest, "validation-ready", None)?;
        let pair = one(guest, "destination-pair", None)?;
        ensure!(
            decision["instance"] == id
                && decision["decision"] == "ready"
                && decision["applied"] == true
                && decision["port"] == one(rows, "both-running", None)?["port_reserved"]
                && ready["disk"].is_string()
                && ready["disk"] == pair["disk"]
                && ready["disk"] == one(guest, "storage-revoked", None)?["disk"]
                && !guest.iter().any(|r| r["phase"] == "trial-volume-damaged"),
            "wrong receiver validation"
        );
        let pos = guest
            .iter()
            .position(|r| r["phase"] == "validation-ready")
            .unwrap();
        ensure!(
            pos >= 2
                && guest[pos - 2]["phase"] == "destination-pair"
                && guest[pos - 1]["phase"] == "qemu-write-denied"
                && guest[pos - 1]["stage"] == "target-early"
                && guest[..pos]
                    .iter()
                    .all(|r| r["phase"] != "commit" && r["phase"] != "remote-grant"),
            "out of order receiver validation"
        );
    }
    let mut stream = rows.iter().filter(|e| {
        matches!(
            e["phase"].as_str(),
            Some(
                "power-loss"
                    | "election"
                    | "live-barrier"
                    | "remote-cut"
                    | "validation"
                    | "remote-ready"
                    | "remote-replay"
                    | "remote-volume"
            )
        )
    });
    let mut expect = |phase: &str, role: &str, reply: &str| -> Result<()> {
        let event = stream.next().context("short resource sequence")?;
        ensure!(
            event["phase"] == phase
                && (role.is_empty() || event["role"] == role)
                && (reply.is_empty() || event["reply"] == reply),
            "expected {phase} {role} {reply}"
        );
        Ok(())
    };
    for role in ["controller", "successor"] {
        expect("power-loss", role, "")?;
    }
    expect("election", "", "")?;
    for role in ["storage", "network", "arbiter", "beta"] {
        expect("live-barrier", role, "prepared")?;
    }
    expect("remote-cut", "", "")?;
    let first = rows
        .iter()
        .find(|r| r["phase"] == "live-barrier" && r["reply"] == "sealed")
        .and_then(|r| r["role"].as_str())
        .context("missing seal")?;
    let second = match first {
        "storage" => "network",
        "network" => "storage",
        _ => bail!("unknown seal"),
    };
    for (role, reply) in [
        (first, "sealed"),
        ("arbiter", "partial refused"),
        (second, "sealed"),
    ] {
        expect("live-barrier", role, reply)?;
    }
    if gated {
        expect("validation", "", "")?;
    }
    for (role, reply) in [
        ("arbiter", "ownership committed"),
        ("beta", "start permitted"),
        ("storage", "granted"),
        ("network", "granted"),
    ] {
        expect("live-barrier", role, reply)?;
    }
    expect("remote-ready", "", "")?;
    expect("remote-replay", "", "")?;
    expect("power-loss", "arbiter", "")?;
    expect("remote-volume", "", "")?;
    ensure!(stream.next().is_none(), "unexpected resource event");

    let probes = guest.iter().any(|e| {
        matches!(
            e["phase"].as_str(),
            Some("beta-stream-denied" | "alpha-stream-denied")
        )
    });
    ensure!(
        probes == rows.iter().any(|r| r["phase"] == "beta-stream-confirmed"),
        "missing stream challenge confirmation"
    );
    if probes {
        one(rows, "beta-stream-confirmed", None)?;
        let pos = |key: &str, tag: &str| rows.iter().position(|e| e[key] == tag);
        let confirmed = pos("phase", "beta-stream-confirmed").context("missing confirmation")?;
        ensure!(
            pos("reply", "start permitted").is_some_and(|p| p < confirmed)
                && pos("reply", "granted").is_some_and(|p| p > confirmed),
            "confirmation outside start and grant"
        );
        let mut previous = None;
        for phase in [
            "storage-revoked",
            "beta-stream-denied",
            "remote-grant",
            "alpha-stream-denied",
            "destination-writer",
        ] {
            one(guest, phase, None)?;
            let pos = guest
                .iter()
                .position(|e| e["phase"] == phase)
                .context("missing probe")?;
            ensure!(
                previous.is_none_or(|p| pos > p),
                "out of order stream probe"
            );
            previous = Some(pos);
        }
    }
    for role in ["storage", "network"] {
        let io = one(rows, "guest-counters", Some(role))?;
        ensure!(
            io["stage"] == "live"
                && number(&io["accepted"][0])? > 0
                && number(&io["accepted"][1])? > 0
                && number(&io["blocked"][0])? > 0
                && io["blocked"][1] == u64::from(probes && role == "network")
                && io["blocked_writes"][1] == 0,
            "missing guest traffic or stale refusal on {role}"
        );
        let writes = number(&io["blocked_writes"][0])?;
        ensure!(
            if role == "storage" {
                writes > 0 && writes < number(&io["blocked"][0])?
            } else {
                writes == 0
            },
            "wrong blocked operations on {role}"
        );
        let mut previous = 0;
        for phase in ["overlap", "continued"] {
            let r = one(rows, phase, Some(role))?;
            let next = number(&r["next"])?;
            ensure!(
                r["active"] == 2
                    && number(&r["new_refused"])? >= 2
                    && number(&r["old_refused"])? > 0
                    && number(&r["tls_rejected"])? > 0
                    && next > previous,
                "missing {phase} protection or progress on {role}"
            );
            previous = next;
        }
    }
    let denied = json!(["write", "flush", "read", "reconnect"]);
    let dest = one(guest, "destination-revoked", None)?;
    let disk = dest["disk"].as_str().context("missing disk")?;
    ensure!(
        disk.len() == 64
            && disk.bytes().all(|c| c.is_ascii_hexdigit())
            && one(rows, "remote-volume", None)?["sha256"] == disk
            && dest["denied"] == denied
            && one(guest, "storage-revoked", None)?["retained_denied"] == denied,
        "disk proof mismatch"
    );
    let mut last = None;
    for phase in [
        "storage-revoked",
        "source-reaped",
        "remote-grant",
        "destination-writer",
        "dispatch-intent",
        "dispatched",
        "application-receipt",
        "destination-revoked",
    ] {
        one(guest, phase, None)?;
        let pos = guest
            .iter()
            .position(|e| e["phase"] == phase)
            .context("missing guest step")?;
        ensure!(last.is_none_or(|p| p < pos), "out of order {phase}");
        last = Some(pos);
    }

    let r = one(rows, "remote-replay", None)?;
    let met = row["under_limit"] == true && row["live"]["under_limit"] == true;
    ensure!(
        r["instance"] == row["instance"]
            && r["cut"] == row["cut"]
            && r["stop_us"] == row["final_stop"]["through_dispatch_max_us"]
            && r["transfer_us"] == row["live"]["transfer_us"]
            && r["application_us"] == row["application_us"]
            && r["deadline"] == met,
        "replay binding mismatch"
    );
    ensure!(
        result["cleanup"]["children_remaining"] == 0
            && result["cleanup"]["scratch_removed"] == true
            && result["passed"] == met,
        "resource result mismatch"
    );
    if met {
        let e = &result["evidence"];
        let verified = one(rows, "verified", None)?;
        ensure!(
            e["instance"] == id
                && e["live_io"] == true
                && e["first_witness"] == first
                && e["source"] == e["sealed"]
                && e["source"] == verified["source"]
                && e["destination"] == verified["destination"],
            "wrong verified ownership"
        );
    } else {
        ensure!(
            result["error"] == "remote migration deadline missed, see transfer.json",
            "unexpected failure"
        );
    }
    Ok((id.to_owned(), first.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_live_storage_tools() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        for file in INPUTS.into_iter().chain(EXTRA).chain(TOOLS) {
            let path = root.join(file);
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, file)?;
        }
        let text = manifest(root, root)?;
        let records = |data: &str| {
            let hash = digest(data);
            [
                json!({"phase":"resource-inputs","point":"before","sha256":hash}),
                json!({"phase":"live-runner","sha256":"e".repeat(64)}),
                json!({"phase":"resource-inputs","point":"after","sha256":hash}),
            ]
        };
        let rows = records(&text);
        assert_eq!(bound_inputs(&text, &rows)?, Some(digest(&text)));
        for missing in [&rows[..2], &rows[1..], &rows[1..2]] {
            assert!(bound_inputs(&text, missing).is_err());
        }
        for (i, j) in [(0, 1), (1, 2), (0, 2)] {
            let mut changed = rows.clone();
            changed.swap(i, j);
            assert!(bound_inputs(&text, &changed).is_err());
        }
        let mut duplicate = rows.to_vec();
        duplicate.push(rows[2].clone());
        assert!(bound_inputs(&text, &duplicate).is_err());
        let mut pairs = Vec::new();
        for n in 0..2 {
            let d = root.join(n.to_string());
            fs::create_dir(&d)?;
            pairs.extend([d.clone(), d.join("guest")]);
        }
        let save = |d: &Path, data: &str| -> Result<()> {
            fs::write(d.join("inputs.sha256"), data)?;
            let log: String = records(data)
                .iter()
                .map(|event| format!("{}\n", json!({"event":event})))
                .collect();
            fs::write(d.join("events.jsonl"), log)?;
            Ok(())
        };
        save(&pairs[0], &text)?;
        save(&pairs[2], &text)?;
        assert_eq!(same_profile(&pairs)?, Some(digest(&text)));
        let legacy = text
            .lines()
            .take(INPUTS.len())
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(pairs[2].join("inputs.sha256"), legacy)?;
        fs::write(
            pairs[2].join("events.jsonl"),
            json!({"event":rows[1]}).to_string(),
        )?;
        assert_eq!(
            same_profile(&pairs).unwrap_err().to_string(),
            "mixed resource input manifests"
        );
        for file in EXTRA.into_iter().chain(TOOLS) {
            fs::write(root.join(file), b"changed")?;
            let changed = manifest(root, root)?;
            fs::write(root.join(file), file)?;
            assert!(bound_inputs(&changed, &rows).is_err());
            save(&pairs[2], &changed)?;
            assert_eq!(
                same_profile(&pairs).unwrap_err().to_string(),
                "mixed resource input manifests"
            );
            let missing = text
                .lines()
                .filter(|line| !line.ends_with(file))
                .collect::<Vec<_>>()
                .join("\n");
            assert!(bound_inputs(&missing, &records(&missing)).is_err());
        }
        Ok(())
    }

    #[test]
    fn reject_mixed_voter_profiles() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/qualification/dec27/live-election-contact");
        let mut pairs = Vec::new();
        for name in ["one-storage", "one-network", "two-storage"] {
            let dir = root.join(format!("trial-{name}"));
            pairs.extend([dir.clone(), dir.join("guest")]);
        }
        same_profile(&pairs)?;
        pairs[2] = root.join("trial-control-network");
        pairs[3] = pairs[2].join("guest");
        assert_eq!(
            same_profile(&pairs).unwrap_err().to_string(),
            "mixed live voter timing"
        );
        let mut rows = events(&pairs[0])?;
        let i = rows
            .iter()
            .position(|v| v["phase"] == "live-voter-timing")
            .unwrap();
        rows.insert(i, rows[i].clone());
        assert!(voter_timing(&rows).is_err());
        rows.retain(|v| v["phase"] != "live-voter-timing");
        assert!(voter_timing(&rows).is_err());
        Ok(())
    }

    #[test]
    fn compare_live_executables() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut pairs = Vec::new();
        let manifest: String = INPUTS
            .iter()
            .map(|name| format!("{}  {name}\n", "1".repeat(64)))
            .collect();
        let record = |digest: &str| json!({"phase":"live-runner","sha256":digest});
        let a = record(&"a".repeat(64));
        let b = record(&"b".repeat(64));
        for i in 0..2 {
            let root = dir.path().join(i.to_string());
            fs::create_dir(&root)?;
            fs::write(root.join("inputs.sha256"), &manifest)?;
            fs::write(root.join("events.jsonl"), json!({"event":a}).to_string())?;
            pairs.extend([root.clone(), root.join("guest")]);
        }
        same_profile(&pairs)?;
        for bad in [json!({}), b.clone(), record("abc"), record(&"G".repeat(64))] {
            fs::write(
                pairs[2].join("events.jsonl"),
                json!({"event":bad}).to_string(),
            )?;
            assert!(same_profile(&pairs).is_err());
            pairs.rotate_left(2);
            assert!(same_profile(&pairs).is_err());
            pairs.rotate_left(2);
        }
        assert!(runner(&[a.clone(), a.clone()]).is_err());
        for guest in [vec![], vec![b]] {
            assert_eq!(
                validate(std::slice::from_ref(&a), &guest, &Value::Null, &Value::Null)
                    .unwrap_err()
                    .to_string(),
                "different live migration worker"
            );
        }
        Ok(())
    }

    #[test]
    fn bind_resource_profiles() -> Result<()> {
        let base =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/live-fence");
        let mut pairs = ["sd4971", "sd4972", "sd4973"]
            .into_iter()
            .flat_map(|s| [base.join(s), base.join(s).join("guest")])
            .collect::<Vec<_>>();
        assert_eq!(same_profile(&pairs)?, None);
        pairs[4] = base.join("ld4971");
        assert!(same_profile(&pairs).is_err());
        let raw = fs::read_to_string(pairs[0].join("inputs.sha256"))?;
        assert!(profile(&raw.replace(INPUTS[0], "missing")).is_err());
        assert!(profile(&format!("{raw}{raw}")).is_err());
        assert!(profile(&raw.replace("  tools/", "z  tools/")).is_err());
        Ok(())
    }

    #[test]
    fn retained_frame_authority() -> Result<()> {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/stream");
        let dir = base.join("w1");
        let guest = dir.join("guest");
        let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
        let result = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
        let rows = events(&dir)?;
        let inside = events(&guest)?;
        check(&dir, &guest, &row)?;
        let other = base.join("t1");
        let mixed = [dir.clone(), guest, other.clone(), other.join("guest")];
        assert!(same_profile(&mixed)
            .unwrap_err()
            .to_string()
            .contains("mixed stream challenges"));
        for tag in ["alpha-stream-denied", "beta-stream-denied"] {
            let mut bad = inside.clone();
            bad.retain(|e| e["phase"] != tag);
            assert!(validate(&rows, &bad, &row, &result).is_err());
            let mut bad = inside.clone();
            let index = bad.iter().position(|e| e["phase"] == tag).unwrap();
            let grant = bad
                .iter()
                .position(|e| e["phase"] == "remote-grant")
                .unwrap();
            bad.swap(index, grant);
            assert!(validate(&rows, &bad, &row, &result).is_err());
        }
        let mut bad = rows.clone();
        bad.retain(|e| e["phase"] != "beta-stream-confirmed");
        assert!(validate(&bad, &inside, &row, &result).is_err());
        for count in [0, 2] {
            let mut bad = rows.clone();
            let io = bad
                .iter_mut()
                .find(|e| e["role"] == "network" && e["phase"] == "guest-counters")
                .unwrap();
            io["blocked"][1] = json!(count);
            assert!(validate(&bad, &inside, &row, &result).is_err());
        }
        Ok(())
    }

    #[test]
    fn bind_resource_and_guest_receipts() -> Result<()> {
        let base =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/live-fence");
        for (name, other) in [
            ("sd4971", "sd4972"),
            ("sd4972", "sd4973"),
            ("sd4973", "ld4971"),
        ] {
            let dir = base.join(name);
            let guest = dir.join("guest");
            let row = serde_json::from_slice(&fs::read(dir.join("transfer.json"))?)?;
            let result = serde_json::from_slice(&fs::read(dir.join("result.json"))?)?;
            let rows = events(&dir)?;
            let inside = events(&guest)?;
            check(&dir, &guest, &row)?;
            assert!(check(&dir, &base.join(other).join("guest"), &row).is_err());
            for (key, tag, field) in [
                ("phase", "remote-replay", "cut"),
                ("phase", "remote-volume", "sha256"),
                ("phase", "election", "owner"),
                ("phase", "overlap", "tls_rejected"),
                ("phase", "continued", "active"),
                ("phase", "guest-counters", "blocked"),
                ("transaction", "replay", "applied"),
                ("action", "duplicate-next", "response"),
                ("phase", "remote-ready", "instance"),
                ("phase", "both-running", "disk_locked"),
            ] {
                let mut bad = rows.clone();
                bad.iter_mut().find(|r| r[key] == tag).unwrap()[field] = Value::Null;
                assert!(validate(&bad, &inside, &row, &result).is_err(), "{tag}");
            }
            let mut bad = rows.clone();
            let commit = bad
                .iter()
                .position(|r| r["reply"] == "ownership committed")
                .unwrap();
            let start = bad
                .iter()
                .position(|r| r["reply"] == "start permitted")
                .unwrap();
            bad.swap(commit, start);
            assert!(validate(&bad, &inside, &row, &result).is_err());
            let mut missing = inside;
            missing.retain(|r| r["phase"] != "remote-grant");
            assert!(validate(&rows, &missing, &row, &result).is_err());
        }
        Ok(())
    }
}

fn child_path(parent: &Path, log: &Path, prefix: &str) -> Result<PathBuf> {
    let output = fs::read_to_string(log)?;
    let mut paths = output
        .lines()
        .filter_map(|s| s.strip_prefix("Qualification evidence: "));
    let child = Path::new(paths.next().context("missing child path")?);
    ensure!(
        paths.next().is_none()
            && child.parent() == Some(parent)
            && child
                .file_name()
                .is_some_and(|s| s.to_string_lossy().starts_with(prefix))
            && fs::symlink_metadata(child)?.is_dir(),
        "unexpected child evidence in {}",
        log.display()
    );
    Ok(child.to_owned())
}

// Each Make invocation runs the same guarded single-transfer scenario.
// Only an independently replayed deadline miss may advance a failed run.
pub(crate) fn live_campaign(run: &Run) -> Result<Value> {
    ensure!(
        std::env::var_os("AOS_RESOURCE_INTERRUPT").is_none(),
        "interruption trials must run individually"
    );
    let parent = run.dir.parent().context("no evidence parent")?;
    let mut pairs = Vec::new();
    let mut seen = BTreeSet::new();
    for (i, order) in ["storage", "network", "storage"].into_iter().enumerate() {
        let label = format!("transfer-{}", i + 1);
        let mut child = run.launch(
            Command::new("make")
                .arg("qualification-live-fence")
                .arg(format!("AOS_FENCE_FIRST={order}"))
                .env_remove("AOS_LAB_PARENT"),
            &label,
        )?;
        // A failed wait cannot be confused with an ordinary nonzero Make exit.
        let status = child.finish_status(1050)?;
        ensure!(status.code().is_some(), "abnormal trial exit");
        let outer = child_path(
            parent,
            &run.dir.join(format!("{label}.log")),
            "cluster-remote-fence-",
        )?;
        let inner = child_path(parent, &outer.join("transfer.log"), "checkpoint-fp-move-")?;
        run.event(json!({"phase":"pair","trial":i+1,"resource":outer,"guest":inner,"order":order,"exit":status.code()}))?;
        let row = fp_trial(&inner, false)?;
        ensure!(
            row["volume_rejection"].is_object() && row["volume_accepted_ticks"].is_u64(),
            "fresh transfer lacks receiver volume observations"
        );
        ensure!(
            row["reject_poll"]["bounded"] == (std::env::var_os("AOS_LIVE_REJECT_POLL").is_some()),
            "fresh transfer used unexpected rejection polling"
        );
        let (id, first) = check(&outer, &inner, &row)?;
        let timely = row["under_limit"] == true && row["live"]["under_limit"] == true;
        ensure!(
            seen.insert(id) && first == order && timely == status.success(),
            "wrong trial, withdrawal order or exit status"
        );
        pairs.extend([outer, inner]);
        same_profile(&pairs)?.context("fresh campaign lacks resource input records")?;
    }
    run.step(
        "replay",
        replay_command()
            .arg("check-live-fence")
            .arg("--")
            .args(&pairs),
        90,
    )?;
    Ok(json!({"pairs":pairs,"replay":"replay.log"}))
}

#[test]
fn campaign_paths_are_unique_local_directories() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let log = dir.path().join("trial.log");
    let child = dir.path().join("lab-1");
    let link = dir.path().join("lab-2");
    fs::create_dir(&child)?;
    std::os::unix::fs::symlink(&child, &link)?;
    let marker = format!("Qualification evidence: {}\n", child.display());
    fs::write(&log, &marker)?;
    assert_eq!(child_path(dir.path(), &log, "lab-")?, child);
    assert!(child_path(dir.path(), &log, "guest-").is_err());
    for s in [
        String::new(),
        marker.repeat(2),
        format!("Qualification evidence: {}\n", link.display()),
        format!("Qualification evidence: {}\n", dir.path().display()),
    ] {
        fs::write(&log, s)?;
        assert!(child_path(dir.path(), &log, "lab-").is_err());
    }
    Ok(())
}

// Cargo can replace the directory entry during a nested build. Executing
// the Linux process link directly keeps this worker's image pinned even
// when readlink would return a path suffixed with " (deleted)".
fn replay_command() -> Command {
    Command::new("/proc/self/exe")
}

#[test]
fn replay_after_executable_replacement() -> Result<()> {
    use std::os::unix::fs::MetadataExt;

    const MARKER: &str = "AOS_TEST_REPLAY_REPLACED";
    if let Some(original) = std::env::var_os(MARKER) {
        // Wait for the parent to remove its private link and close the pipe.
        let mut line = String::new();
        ensure!(std::io::stdin().read_line(&mut line)? == 0);
        let original = Path::new(&original);
        ensure!(std::env::args_os().next().as_deref() == Some(original.as_os_str()));
        ensure!(!original.try_exists()?, "original launch name still exists");
        // NFS may rename the live executable to .nfs* until the last
        // reference closes. Only accept an alias of this exact inode
        // in the private test directory. Never use it to launch replay.
        let resolved = std::env::current_exe()?;
        if resolved.try_exists()? {
            ensure!(resolved.parent() == original.parent());
            let alias = fs::metadata(&resolved)?;
            let pinned = fs::metadata("/proc/self/exe")?;
            ensure!((alias.dev(), alias.ino()) == (pinned.dev(), pinned.ino()));
            eprintln!("unlinked runner retained under a temporary name");
        } else {
            eprintln!("unlinked runner has no resolvable path");
        }
        let mut replay = replay_command();
        ensure!(replay.get_program() == "/proc/self/exe");
        let output = replay.arg("--list").output()?;
        ensure!(
            output.status.success()
                && String::from_utf8(output.stdout)?
                    .contains("replay_after_executable_replacement")
        );
        return Ok(());
    }
    // A freshly copied binary can still be open for writing in another
    // test's forked child before exec. Link the already running image so
    // there is never a writable descriptor or a cross-filesystem copy.
    let image = std::env::current_exe()?;
    let tmp = tempfile::tempdir_in(image.parent().context("test binary directory")?)?;
    let copy = tmp.path().join("runner");
    fs::hard_link(&image, &copy)?;
    let mut child = Command::new(&copy)
        .env(MARKER, &copy)
        .args(["replay_after_executable_replacement", "--nocapture"])
        .stdin(Stdio::piped())
        .spawn()?;
    fs::remove_file(&copy)?;
    drop(child.stdin.take());
    ensure!(child.wait()?.success(), "replay child failed");
    Ok(())
}

#[cfg(test)]
mod paired;

#[cfg(test)]
mod election;

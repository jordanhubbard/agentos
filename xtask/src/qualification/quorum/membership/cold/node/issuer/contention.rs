//! Force two fresh processes past validation before either claims.
//! Files order the experiment. The quorum alone selects the winner.
use super::*;

pub(super) fn barrier(run: &Run, mark: &str, release: &str) -> Result<()> {
    if std::env::var_os("AOS_TEST_ISSUER_RACE").is_some() {
        File::create_new(run.dir.join(mark))?;
        let deadline = Instant::now() + Duration::from_secs(45);
        while !run.dir.join(release).try_exists()? {
            ensure!(Instant::now() < deadline, "missed issuer barrier");
            sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}

fn events(dir: &Path) -> Result<Vec<Value>> {
    fs::read_to_string(dir.join("events.jsonl"))?
        .lines()
        .map(|s| Ok(serde_json::from_str::<Value>(s)?["event"].clone()))
        .collect()
}

pub(super) fn verify_hold(
    run: &Run,
    store: &Cluster,
    init: &Init,
    dir: &Path,
    phase: &str,
) -> Result<String> {
    let name = &init.node;
    let held = get(store, &format!("rotation-claims/{name}"))?;
    let rev = revision(store, &format!("rotation/{name}"))?;
    let records = events(dir)?;
    let mut cuts = records.iter().filter(|e| e.get("issuer_cut").is_some());
    let last = cuts.next().context("missing cut")?;
    ensure!(cuts.next().is_none(), "duplicate cut");
    let cut = if name == ARM && inflight::enabled() {
        "grant-ready"
    } else if name == ARM {
        "before-grant"
    } else {
        "after-grant"
    };
    ensure!(
        held.strip_prefix(&format!("{rev}-"))
            .is_some_and(valid_nonce)
            && last["issuer_cut"] == cut
            && last["claim"] == held,
        "not the paused issuer's claim"
    );
    let refusal = reconcile(run, store, init, phase)?;
    ensure!(
        refusal["refused"] == "claim" && get(store, &format!("rotation-claims/{name}"))? == held,
        "claim bypass"
    );
    Ok(held)
}

// Requires a reaped issuer and no outstanding grant. In the RPC loss
// test the caller must also reconcile all voters before release.
fn release(run: &Run, store: &mut Cluster, name: &str, held: &str, expected: bool) -> Result<()> {
    let lock = format!("rotation-claims/{name}");
    let rev = held.split_once('-').context("claim")?.0.parse::<u64>()?;
    let guards = format!(
        "{}\nmod(\"rotation/{name}\") = \"{rev}\"\nmod(\"enrollment/{name}\") = \"{rev}\"",
        equal(&lock, held)
    );
    store.transition_as(
        run,
        ("root", store.ctl("root")),
        Some(held),
        Some("released"),
        expected,
        (&guards, &format!("del {lock}")),
    )
}

pub(super) fn recover(
    run: &Run,
    store: &mut Cluster,
    init: &Init,
    held: &str,
    granted: bool,
) -> Result<()> {
    let name = &init.node;
    let lock = format!("rotation-claims/{name}");
    release(run, store, name, held, true)?;
    let mut clients = Vec::new();
    for phase in ["race-a", "race-b"] {
        let tmp = private_dir().tempdir()?;
        let (child, dir) = spawn(run, store, init, phase, None, tmp.path())?;
        clients.push((child, dir, tmp));
    }
    let deadline = Instant::now() + Duration::from_secs(35);
    for (child, dir, _) in &mut clients {
        while !dir.join("ready").try_exists()? {
            ensure!(
                child.0.try_wait()?.is_none() && Instant::now() < deadline,
                "issuer not ready"
            );
            sleep(Duration::from_millis(25));
        }
    }
    for (_, dir, _) in &clients {
        File::create_new(dir.join("begin"))?;
    }
    let mut winner = None;
    let mut loser = None;
    for (child, dir, _) in &mut clients {
        loop {
            ensure!(Instant::now() < deadline, "no claim decision");
            if dir.join("held").try_exists()? {
                ensure!(
                    winner.replace(child.0.id()).is_none(),
                    "multiple claimed issuers"
                );
                break;
            }
            if let Some(exit) = child.0.try_wait()? {
                let records = events(dir)?;
                ensure!(exit.success() && records.last().is_some_and(|e|e["refused"]=="claim")
                    && !records.iter().any(|e|e.get("grant_attempt").is_some() || e.get("claimed").is_some()),"wrong competing outcome");
                loser = Some(child.0.id());
                break;
            }
            sleep(Duration::from_millis(20));
        }
    }
    let winner = winner.context("no winner")?;
    let loser = loser.context("no loser")?;
    let (child, dir, _) = clients
        .iter_mut()
        .find(|(c, _, _)| c.0.id() == winner)
        .context("winner lost")?;
    let claim = get(store, &lock)?;
    ensure!(
        !claim.is_empty()
            && claim != held
            && events(dir)?.last().is_some_and(|e| e["claimed"] == claim),
        "wrong winner"
    );
    release(run, store, name, held, false)?;
    ensure!(get(store, &lock)? == claim, "stale cleanup changed owner");
    File::create_new(dir.join("finish"))?;
    child.finish(50)?;
    let records = events(dir)?;
    let result = records.last().context("no completion")?;
    let attempts = records
        .iter()
        .filter(|e| e.get("grant_attempt").is_some())
        .count();
    ensure!(
        result["reconciled"] == *name
            && result["grant_already_present"] == granted
            && attempts == usize::from(!granted)
            && get(store, &lock)?.is_empty(),
        "incorrect recovery"
    );
    run.event(
        json!({"node":name,"claim_winner":winner,"claim_refused":loser,
        "decision":result,"grant_attempts":attempts,"stale_release_denied":true}),
    )
}

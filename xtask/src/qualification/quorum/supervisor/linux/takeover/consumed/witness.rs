// A surviving subreaper independently inventories a stopped parent tree.
// Do not accept a file supplied by the original custodian.
use super::*;

pub(super) fn observe(
    run: &Run,
    store: &Cluster,
    req: &Request,
    tmp: &Path,
    pid: u32,
    path: &Path,
) -> Result<String> {
    let ids = children(pid)?;
    let [supervisor] = ids.as_slice() else {
        bail!("ambiguous supervisor tree")
    };
    let supervisor = *supervisor as u32;
    let stopped = || -> Result<()> {
        let status = fs::read_to_string(format!("/proc/{supervisor}/status"))?;
        ensure!(
            status
                .lines()
                .any(|s| s.split_whitespace().take(2).eq(["State:", "T"]))
                && status.lines().any(|s| s
                    .strip_prefix("PPid:")
                    .is_some_and(|p| p.trim() == pid.to_string()))
                && fs::read_link(format!("/proc/{supervisor}/exe"))? == std::env::current_exe()?,
            "unverified supervisor"
        );
        Ok(())
    };
    stopped()?;
    let proof = inspect(req, store, supervisor, tmp)?;
    let source = disk(&proof.directory.join("source.raw"))?;
    ensure!(exclusive(&source)?, "source not fenced");
    let target = disk(&proof.directory.join("standby.raw"))?;
    let (name, device, inode) = proof.disks.first().context("missing target")?;
    ensure!(
        proof.disks.len() == 1
            && name == "standby.raw"
            && identity(&target)? == (*device, *inode)
            && !exclusive(&target)?,
        "missing live target lock"
    );
    let bytes = hashes(&source, &[target])?;
    stopped()?;
    ensure!(
        children(pid)? == ids && children(supervisor)? == proof.children,
        "tree changed"
    );
    let inv = Journal {
        id: req.instance.clone(),
        phase: req.phase,
        spare: req.spare,
        publisher: pid,
        source: identity(&source)?,
        hashes: bytes,
        proof,
    };
    let bytes = serde_json::to_vec(&inv)?;
    let digest = format!("{:x}", Sha256::digest(&bytes));
    let mut file = File::create_new(path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    File::open(tmp)?.sync_all()?;
    run.event(
        json!({"observed_supervisor":supervisor,"custodian":pid,"children":inv.proof.children,
        "owner_revision":inv.proof.revision,"target_locked":true,"source_exclusive":true,"observed_inventory":digest}),
    )?;
    Ok(digest)
}

pub(super) fn publish(
    run: &Run,
    store: &Cluster,
    req: &Request,
    inv: &Journal,
    hash: &str,
) -> Result<()> {
    let key = format!("witness/{}", req.instance);
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    roles::deny(run, store, "witness", &["get", &key])?;
    admin(&["user", "grant-role", "witness", "observer"])?;
    let result = (|| -> Result<()> {
        roles::deny(run, store, "witness", &["put", "owner", "forged"])?;
        roles::deny(
            run,
            store,
            "witness",
            &["del", &format!("activation/{}/target-2", req.instance)],
        )?;
        anchor(run, store, req, inv, hash, true)
    })();
    admin(&["user", "revoke-role", "witness", "observer"])?;
    result?;
    roles::deny(run, store, "witness", &["put", &key, "forged"])?;
    run.event(json!({"witnessed":hash,"original_inventory_absent":true,"observer_revoked":true}))
}

pub(super) fn reap_tree(run: &Run, inv: &Journal) -> Result<()> {
    reap(inv.proof.supervisor as i32)?;
    for &child in &inv.proof.children {
        reap(child)?;
    }
    run.event(json!({"supervisor_reaped":inv.proof.supervisor,"adopted_reaped":inv.proof.children,"signal":libc::SIGKILL}))
}

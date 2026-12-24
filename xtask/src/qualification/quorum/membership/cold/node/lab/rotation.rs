//! The issuer is trusted. Transfer a node role only after the old
//! principal loses its rights and the exact old incarnation is fenced.
use super::*;

pub(super) fn replace(run: &Run, store: &mut Cluster, lost: &Agent, init: &mut Init) -> Result<()> {
    let name = &init.node;
    let token = &lost.token;
    let successor = format!("{name}-next");
    let key = format!("enrollment/{name}");
    let old = certificate(&init.secret, name)?;
    let new = certificate(&init.secret, &successor)?;
    ensure!(
        !init.rotated
            && lost.init.nonce == init.nonce
            && token.starts_with(&format!("{old}-1-"))
            && old != new,
        "wrong lost identity"
    );
    let digest = enrollment::media(&init.media, name)?;
    let before = format!("v1-{name}-{old}-{digest}");
    let after = format!("v1-{name}-{new}-{digest}");
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    admin(&["user", "add", &successor, "--no-password"])?;
    roles::deny(run, store, &successor, &["put", &reply(name), "premature"])?;
    admin(&["user", "revoke-role", name, name])?;
    roles::deny(run, store, name, &["get", &control(name)])?;
    roles::deny(run, store, name, &["put", &reply(name), "forged"])?;
    run.event(json!({"revoked":name,"incarnation":token}))?;

    let rotate = |s: &mut Cluster, revision: u64, expected: bool| -> Result<()> {
        let checks = [
            equal(&key, &before),
            format!("mod(\"{key}\") = \"{revision}\""),
            equal(&state(name), &format!("retired-{token}")),
            equal(&format!("nodes/fenced/{token}"), "reaped"),
            format!("version(\"{}\") = \"0\"", reply(name)),
        ];
        s.transition_as(
            run,
            ("root", s.ctl("root")),
            Some(&old),
            Some(&new),
            expected,
            (&checks.join("\n"), &format!("put {key} {after}")),
        )
    };
    rotate(store, init.revision, false)?;
    lost.retire(run, store, "reaped")?;
    rotate(store, init.revision - 1, false)?;
    rotate(store, init.revision, true)?;
    rotate(store, init.revision, false)?;
    let revision = revisions(store)?[usize::from(name == ARM)];
    ensure!(
        revision > init.revision && get(store, &key)? == after,
        "rotation readback failed"
    );
    // Role reassignment is a separate administrative RPC. A crash
    // before this point leaves no worker with the role.
    output(
        store
            .ctl("root")
            .args(["user", "grant-role", &successor, name]),
    )?;
    run.event(
        json!({"assigned":successor,"node":name,"old_certificate":old,"certificate":new,
        "prior_revision":init.revision,"revision":revision,"retired":token}),
    )?;
    init.rotated = true;
    init.revision = revision;
    Ok(())
}

pub(super) fn check(run: &Run, store: &Cluster, pc: &Agent, arm: &Agent) -> Result<()> {
    for (worker, peer) in [(pc, arm), (arm, pc)] {
        let name = &worker.init.node;
        let current = worker.init.principal();
        let forged = format!("done-{}", request(&worker.token, worker.seq + 1, false));
        let expected = format!("done-{}", request(&worker.token, worker.seq, false));
        roles::deny(run, store, name, &["put", &reply(name), &forged])?;
        roles::deny(run, store, name, &["get", &control(name)])?;
        roles::deny(
            run,
            store,
            &current,
            &["put", &reply(&peer.init.node), "forced"],
        )?;
        roles::deny(run, store, &current, &["put", &state(name), "forced"])?;
        ensure!(
            get(store, &reply(name))? == expected && get(store, &state(name))? == worker.token,
            "changed live receipt"
        );
        run.event(json!({"rejected_forgery":name,"sequence":worker.seq+1,"member":worker.token}))?;
    }
    Ok(())
}

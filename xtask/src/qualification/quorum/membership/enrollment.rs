//! The trusted operator pins staged bytes before boot. Re-read the media
//! for each launch. The board receives no authority to change enrollment.
use super::*;

fn key(name: &str) -> String {
    format!("enrollment/{name}")
}

pub(super) fn media(input: &Path, name: &str) -> Result<String> {
    let digest = |file: &str| -> Result<String> {
        let path = input.join(file);
        ensure!(
            path.symlink_metadata()?.is_file(),
            "expected staged regular file"
        );
        let text = output(command("sha256sum").arg(path))?;
        let pin = text
            .split_whitespace()
            .next()
            .context("missing media digest")?;
        ensure!(
            pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()),
            "invalid media digest"
        );
        Ok(pin.to_owned())
    };
    match name {
        PC => digest("pc99.raw"),
        ARM => Ok(format!(
            "{}-{}",
            digest("armvirt.raw")?,
            digest("armvirt.bin")?
        )),
        _ => bail!("unexpected enrollment principal"),
    }
}

pub(super) fn provision(run: &Run, store: &Cluster, input: &Path) -> Result<()> {
    for name in [PC, ARM] {
        let cert = sha256_file(&store.private.path().join(format!("{name}.crt")))?;
        let pin = media(input, name)?;
        let record = format!("v1-{name}-{cert}-{pin}");
        let path = key(name);
        for role in [name, "controller"] {
            roles::deny(run, store, role, &["put", &path, "override"])?;
            roles::deny(run, store, role, &["del", &path])?;
        }
        ensure!(
            output(store.ctl("root").args(["put", &path, &record]))? == "OK",
            "enrollment failed"
        );
        run.event(json!({"enrolled":name,"certificate":cert,"media":pin}))?;
    }
    Ok(())
}

pub(super) fn compare(board: &Board) -> String {
    match &board.media {
        Some(pin) => format!(
            "\nvalue(\"{}\") = \"v1-{}-{}-{}\"",
            key(board.name),
            board.name,
            board.identity,
            pin
        ),
        None => String::new(),
    }
}

// The first proposal has an empty state and unused token. Only the
// enrollment comparison can reject it. Reuse it after policy repair.
pub(super) fn refusals(run: &Run, store: &mut Cluster, pc: &Board) -> Result<()> {
    let path = key(PC);
    let record = output(store.ctl("root").args(["get", &path, "--print-value-only"]))?;
    let pin = pc.media.as_ref().context("missing PC media")?;
    ensure!(
        record == format!("v1-{PC}-{}-{pin}", pc.identity),
        "unexpected enrollment"
    );
    for (reason, value) in [
        ("wrong-media", Some(record.replace(pin, &"0".repeat(64)))),
        (
            "wrong-certificate",
            Some(record.replace(&pc.identity, &"0".repeat(64))),
        ),
        ("withdrawn", None),
    ] {
        if let Some(v) = value {
            ensure!(
                output(store.ctl("root").args(["put", &path, &v]))? == "OK",
                "bad policy write"
            );
        } else {
            ensure!(
                output(store.ctl("root").args(["del", &path]))? == "1",
                "withdrawal failed"
            );
        }
        pc.propose(run, store, None, false)?;
        ensure!(
            output(
                store
                    .ctl("root")
                    .args(["get", &pc.state(), "--print-value-only"])
            )?
            .is_empty(),
            "unauthorized membership"
        );
        run.event(json!({"enrollment_denied":reason,"node":PC}))?;
    }
    ensure!(
        output(store.ctl("root").args(["put", &path, &record]))? == "OK",
        "re-enrollment failed"
    );
    Ok(())
}

// Crash only the isolated voters started by this suite. Preserve the
// durable revisions, including the consumed boot tokens, across restart.
pub(super) fn restart(run: &Run, store: &mut Cluster) -> Result<()> {
    restart_as(run, store, "enrollment", "controller")
}

pub(super) fn restart_as(run: &Run, store: &mut Cluster, phase: &str, role: &str) -> Result<()> {
    let snapshot = |s: &Cluster| -> Result<Value> {
        let data: Value = serde_json::from_str(&output(s.ctl("root").args([
            "get",
            "",
            "--from-key",
            "-w",
            "json",
        ]))?)?;
        ensure!(
            data["kvs"].as_array().is_some_and(|v| v.len() >= 6),
            "missing membership inventory"
        );
        Ok(data["kvs"].clone())
    };
    let before = snapshot(store)?;
    ensure!(store.members.len() == 3, "need all voters");
    for member in &mut store.members {
        member.0.kill()?;
        member.0.wait()?;
    }
    run.event(json!({"phase":phase,"enrollment_voters_running":0}))?;
    for (i, cmd) in store.commands.iter_mut().enumerate() {
        store.members[i] = run.launch(cmd, &format!("{phase}-restart-{i}"))?;
    }
    let status = store.status(run, phase)?;
    leader_index(&status, &store.endpoints)?;
    ensure!(
        snapshot(store)? == before,
        "membership inventory changed across restart"
    );
    for name in [PC, ARM] {
        for user in [name, role] {
            roles::deny(run, store, user, &["del", &key(name)])?;
        }
    }
    run.event(json!({"phase":phase,"enrollment_voters_running":3,"retained_records":before}))
}

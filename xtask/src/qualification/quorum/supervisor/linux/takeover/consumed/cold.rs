// SPDX-License-Identifier: BSD-2-Clause
//! A new cold incarnation after terminal cleanup. Never dispatch target-2.
use super::*;

fn grant(store: &Cluster) -> Result<()> {
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    let id = &store.instance;
    root(&["role", "add", "cold"])?;
    for key in [
        "owner".into(),
        format!("audit/{id}/cold-start"),
        format!("audit/{id}/cold-stop"),
    ] {
        root(&["role", "grant-permission", "cold", "readwrite", &key])?;
    }
    for key in [
        "slots/3".into(),
        format!("witness/{id}"),
        format!("activation/{id}/target-2"),
        format!("audit/{id}/supervisor-fenced"),
        format!("audit/{id}/takeover"),
        format!("audit/{id}/activation-fenced"),
        format!("fence/{id}/source-1"),
    ] {
        root(&["role", "grant-permission", "cold", "read", &key])?;
    }
    root(&["user", "grant-role", "cold", "cold"])?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn recover(
    run: &Run,
    store: &mut Cluster,
    req: &Request,
    inv: &Journal,
    digest: &str,
    boot: &str,
    epoch: u64,
    start: Instant,
) -> Result<Value> {
    let id = &inv.id;
    let dir = &inv.proof.directory;
    let manifest = run.dir.join("worker/boot.json");
    let source = dir.join("source.raw");
    let mode = std::env::var("AOS_CUSTODY_COLD")?;
    let locks = custody(req, &inv.proof)?;
    let pin = Pin {
        witnessed: true,
        digest: digest.into(),
        source: inv.source,
        hashes: inv.hashes.clone(),
    };
    let _locked_source = pin.verify(&inv.proof, &locks)?;
    if mode == "damage" {
        let mut byte = [0];
        locks[0].read_exact_at(&mut byte, 10 << 20)?;
        byte[0] ^= 1;
        locks[0].write_all_at(&byte, 10 << 20)?;
        locks[0].sync_all()?;
    }
    if mode == "boot" {
        fs::write(&manifest, b"{}")?;
    }
    let count = handoff::frozen_records(&source, id)?;
    ensure!(
        count >= 3 && inv.hashes[0] == inv.hashes[1],
        "inconsistent frozen volumes"
    );
    let boot_digest = Sha256::digest(fs::read(&manifest)?);
    ensure!(
        format!("{boot_digest:x}") == boot,
        "cold boot manifest changed"
    );
    let volume = std::env::var_os("AOS_VOLUME_ROOT")
        .map(|_| handoff::volume::ColdVolume::reserve())
        .transpose()?;
    let kind = handoff::Restart::Witnessed(boot_digest.into(), volume.as_ref().map(|v| v.file()));
    let disk = handoff::verify_replacement(dir, id, count, kind)?;
    ensure!(disk == inv.hashes[0], "unwitnessed disk");
    let fence: Value = serde_json::from_reader(File::open(run.dir.join("worker/fence.json"))?)?;
    let cut = fence["cut"].as_str().context("missing cut")?;
    ensure!(
        cut.len() == 64 && cut.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid cut"
    );
    let (rev, suffix) = inv
        .proof
        .activation
        .as_ref()
        .context("missing activation")?;
    let begin = format!("audit/{id}/cold-start");
    let end = format!("audit/{id}/cold-stop");
    let compare = |release: u64| {
        format!(
            r#"version("owner") = "0"
version("slots/3") = "0"
version("{begin}") = "0"
version("{end}") = "0"
value("witness/{id}") = "{digest}"
version("witness/{id}") = "1"
mod("audit/{id}/takeover") = "{release}"
mod("audit/{id}/supervisor-fenced") = "{release}"
mod("audit/{id}/activation-fenced") = "{release}"
value("activation/{id}/target-2") = "{cut}-{suffix}"
mod("activation/{id}/target-2") = "{rev}"
value("fence/{id}/source-1") = "{cut}""#
        )
    };
    let start_record = format!("{disk}-{boot}-{epoch}");
    let admit = format!("put owner {id}-recovered-3\nput {begin} {start_record}");
    roles::deny(run, store, "cold", &["get", "owner"])?;
    grant(store)?;
    let outcome = (|| -> Result<Value> {
        roles::deny(
            run,
            store,
            "cold",
            &["del", &format!("activation/{id}/target-2")],
        )?;
        roles::deny(run, store, "cold", &["put", "slots/3", "replay"])?;
        for (r, expected) in [(epoch - 1, false), (epoch, true), (epoch, false)] {
            store.transition_as(
                run,
                ("cold", store.ctl("cold")),
                None,
                Some("recovered-3"),
                expected,
                (&compare(r), &admit),
            )?;
        }
        let admission = revision(store, &begin)?;
        ensure!(
            admission > epoch
                && read(store, &begin)? == start_record
                && revision(store, "owner")? == admission
                && read(store, "owner")? == format!("{id}-recovered-3"),
            "cold grant changed"
        );
        run.event(json!({"cold_admitted":admission,"previous_release":epoch,"boot":boot,"disk":disk,"records":count}))?;
        if mode == "late" {
            fs::write(&manifest, b"{}")?;
        }
        let result = handoff::restart_fenced(run, store, dir, id, count, start, kind)?;
        ensure!(
            result["running_writers"] == 0
                && result["durable_disk"] == disk
                && result["network"] == "fresh",
            "cold service incomplete"
        );
        let check = |r: u64| {
            format!(
                r#"value("owner") = "{id}-recovered-3"
mod("owner") = "{r}"
mod("{begin}") = "{r}"
version("{end}") = "0""#
            )
        };
        let mut receipt = admission.to_string();
        if volume.is_some() {
            let pin = result["volume"]["manifest_sha256"]
                .as_str()
                .context("missing cold pin")?;
            ensure!(
                result["volume"]["disk_sha256"] == result["recovered_disk"],
                "cold publication changed"
            );
            receipt.push_str(&format!("-{pin}"));
            ensure!(mode != "pending", "interrupted before cold stop");
        }
        let release = format!("del owner\nput {end} {receipt}");
        for (r, expected) in [(epoch, false), (admission, true), (admission, false)] {
            store.transition_as(
                run,
                ("cold", store.ctl("cold")),
                Some("recovered-3"),
                None,
                expected,
                (&check(r), &release),
            )?;
        }
        store.transition_as(
            run,
            ("cold", store.ctl("cold")),
            None,
            Some("recovered-3"),
            false,
            (&compare(epoch), &admit),
        )?;
        let stopped = revision(store, &end)?;
        ensure!(
            stopped > admission
                && read(store, "owner")?.is_empty()
                && read(store, &end)? == receipt,
            "cold release missing"
        );
        activation::verify(store, inv.phase, &inv.proof, run, epoch)?;
        Ok(
            json!({"instance":id,"phase":inv.phase,"spare":inv.spare,"witnessed":true,"release_revision":epoch,"cold_revision":admission,"stop_revision":stopped,"records":count,"running_writers":0,"restarted":true,"connection_preserved":false,"volatile_state_preserved":false,"recovery":result}),
        )
    })();
    output(
        store
            .ctl("root")
            .args(["user", "revoke-role", "cold", "cold"]),
    )?;
    roles::deny(run, store, "cold", &["put", "owner", "replay"])?;
    if mode == "late" {
        ensure!(
            outcome
                .as_ref()
                .is_err_and(|e| e.to_string() == "admitted boot manifest changed")
                && read(store, "owner")? == format!("{id}-recovered-3")
                && read(store, &end)?.is_empty()
                && !run.dir.join("cold").try_exists()?,
            "ambiguous boot failure"
        );
        run.event(json!({"owner_held_after_boot_change":true,"temporary_grant_revoked":true}))?;
    }
    if let Some(volume) = volume {
        if mode == "pending" {
            ensure!(
                outcome
                    .as_ref()
                    .is_err_and(|e| e.to_string() == "interrupted before cold stop")
                    && read(store, "owner")? == format!("{id}-recovered-3")
                    && read(store, &end)?.is_empty(),
                "cold owner lost"
            );
            run.event(json!({"cold_stop_pending":true,"temporary_grant_revoked":true}))?;
        }
        let result = outcome?;
        let pin = result["recovery"]["volume"]["manifest_sha256"]
            .as_str()
            .context("missing volume pin")?;
        volume.record_stop(
            id,
            result["cold_revision"]
                .as_u64()
                .context("missing start revision")?,
            result["stop_revision"]
                .as_u64()
                .context("missing stop revision")?,
            pin,
        )?;
        if mode == "crash" {
            run.event(json!({"cold_stop_committed":result["stop_revision"],"temporary_grant_revoked":true,"pending_pin":pin}))?;
            unsafe {
                libc::raise(libc::SIGKILL);
            }
            anyhow::bail!("cold controller kill failed");
        }
        volume.admit(pin)?;
        run.event(json!({"cold_volume_admitted":pin,"stop_revision":result["stop_revision"]}))?;
        return Ok(result);
    }
    outcome
}

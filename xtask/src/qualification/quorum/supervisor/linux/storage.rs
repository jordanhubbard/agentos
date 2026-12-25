// Linux-only controller loss with independent QEMU and NBD process custody.
// The parent owns the voters, and is the only recovery authority.
use super::*;
pub(in super::super) mod admission;
mod confinement;
mod decisions;
pub(in super::super) mod dual;
pub(in super::super) mod isolate;
mod placement;
mod race;
pub(super) mod scope;

// A second put of the same PID and cut is still a second decision.
// The private quorum retains these keys throughout the experiment.
fn published_once(key: &str, value: &str) -> String {
    format!("value(\"{key}\") = \"{value}\"\nversion(\"{key}\") = \"1\"")
}

fn one<'a>(events: &'a [Value], phase: &str) -> Result<&'a Value> {
    let mut rows = events.iter().filter(|v| v["phase"] == phase);
    let first = rows.next().with_context(|| format!("missing {phase}"))?;
    ensure!(rows.next().is_none(), "ambiguous {phase}");
    Ok(first)
}

// Corroborate the selected transfer path. These receipts never replace
// the supervisor's independent process, volume and quorum checks.
fn direct_receipt(events: &[Value], cut: &str, ram: &str, committed: bool) -> Result<Value> {
    let expected = [
        "ram-pass",
        "ram-pass",
        "ram-online-progress",
        "storage-revoked",
        "ram-pass",
        "source-reaped",
        "storage-ack",
        "staged",
        "fp-fence-verified",
        "fp-sealed",
        "direct-ram-verified",
        "commit",
    ];
    let phases = events
        .iter()
        .filter_map(|e| e["phase"].as_str())
        .filter(|p| expected.contains(p));
    ensure!(
        phases.eq(expected
            .iter()
            .copied()
            .take(expected.len() - usize::from(!committed))),
        "incomplete or reordered direct transfer"
    );
    let mut pages = Vec::new();
    for row in events.iter().filter(|e| e["phase"] == "ram-pass") {
        let i = pages.len();
        let count = row["pages_written"]
            .as_u64()
            .context("missing RAM page count")?;
        ensure!(
            row["round"] == i + 1
                && row["direct"] == true
                && row["frozen"] == (i == 2)
                && row["spans"] == 256
                && row["source_bytes"] == 536870912
                && if i == 0 {
                    count == 131072
                } else {
                    (1..131072).contains(&count)
                },
            "invalid direct pass"
        );
        ensure!(i != 2 || row["sha256"] == ram, "frozen digest mismatch");
        pages.push(count);
    }
    let seal = one(events, "fp-sealed")?;
    let progress = one(events, "ram-online-progress")?;
    ensure!(
        seal["direct_precopy"] == true
            && seal["seal_us"].is_u64()
            && one(events, "fp-fence-verified")?["cut"] == cut
            && one(events, "staged")?["cut"] == cut
            && one(events, "direct-ram-verified")?["sha256"] == ram
            && progress["after"]
                .as_u64()
                .context("missing journal progress")?
                > progress["before"]
                    .as_u64()
                    .context("missing journal start")?,
        "direct receipt mismatch"
    );
    Ok(
        json!({"phase":"supervised-precopy","cut":cut,"ram_sha256":ram,
        "pages":pages,"seal_us":seal["seal_us"]}),
    )
}

fn validate(
    events: &[Value],
    cut: &str,
    pin: &str,
    hash: &str,
    pid: i32,
    provider: i32,
    granted: bool,
    interrupted: bool,
) -> Result<()> {
    let seal = one(events, "fp-sealed")?;
    let commit = one(events, "commit")?;
    let revoked = one(events, "storage-revoked")?;
    ensure!(
        seal["cut"] == cut
            && seal["manifest_sha256"] == pin
            && commit["cut"] == cut
            && commit["epoch"] == 2
            && one(events, "storage-ack")?["cut"] == cut
            && revoked["disk"] == hash
            && revoked["retained_denied"] == json!(["write", "flush", "read", "reconnect"])
            && one(events, "source-reaped")?["board_stream"] == false,
        "invalid sealed source"
    );
    let reads: Vec<_> = events
        .iter()
        .filter(|v| v["phase"] == "destination-readback")
        .collect();
    let expected = &["early", "committed", "granted"][..if interrupted {
        ensure!(
            reads.len() == 2 || (granted && reads.len() == 3),
            "missing provider receipt"
        );
        reads.len()
    } else if granted {
        3
    } else {
        1
    }];
    ensure!(
        reads.len() == expected.len()
            && reads
                .iter()
                .zip(expected)
                .all(|(row, point)| row["point"] == *point
                    && row["provider"] == provider
                    && row["disk"] == hash
                    && row["probe_write_denied"] == true),
        "missing provider receipt"
    );
    if granted
        && (!interrupted
            || reads.len() == 3
            || events.iter().any(|v| v["phase"] == "destination-writer"))
    {
        let grant = one(events, "destination-writer")?;
        ensure!(
            grant["pid"] == pid && grant["cut"] == cut,
            "invalid destination writer"
        );
    } else {
        ensure!(
            events.iter().all(|v| v["phase"] != "destination-writer"),
            "early writer"
        );
    }
    Ok(())
}

pub(in super::super) fn check_precopy() -> Result<()> {
    let mode = std::env::var("AOS_FP_RECOVER")?;
    ensure!(
        (dual::enabled(&mode)
            || race::enabled(&mode)
            || matches!(
                mode.as_str(),
                "committed" | "granted" | "intent" | "dispatched" | "damage" | "missing"
            ))
            && std::env::var("AOS_FP_STORAGE").as_deref() == Ok("transfer")
            && std::env::var("AOS_FP_PRECOPY")? == "copy"
            && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
            && [
                "AOS_KEEP_CHECKPOINT",
                "AOS_FP_MAX_REFRESH_PAGES",
                "AOS_FP_CONVERGE_PAGES",
                "AOS_FP_DIRTY",
                "AOS_FP_WORKLOAD",
                "AOS_FP_STAGE",
                "AOS_FP_RELOAD",
                "AOS_CUSTODY_LOSS"
            ]
            .iter()
            .all(|key| std::env::var_os(key).is_none()),
        "supervised pre-copy requires a private direct transfer"
    );
    Ok(())
}

pub(super) fn trial(run: &Run, mut store: Cluster, mut req: Request, tmp: &Path) -> Result<Value> {
    let mode = std::env::var("AOS_FP_RECOVER")?;
    let dual = dual::enabled(&mode);
    let racing = dual || race::enabled(&mode);
    let precopy = std::env::var_os("AOS_FP_PRECOPY").is_some();
    ensure!(
        req.spare
            && (racing
                || matches!(
                    mode.as_str(),
                    "committed" | "granted" | "intent" | "dispatched" | "damage" | "missing"
                ))
            && std::env::var("AOS_FP_STORAGE")? == "transfer",
        "invalid recovery profile"
    );
    let granted = !racing && mode != "committed";
    let worker = run.dir.join("worker");
    let _client = if dual {
        run.make(
            "source-build",
            &[
                "build",
                "TARGET_ARCH=aarch64",
                "GUEST_OS=buildroot",
                "GUEST_EXPORT_TEST=1",
                "GUEST_FP_TEST=7",
            ],
        )?;
        Some(scope::activate(run, &store, &mut req, false)?)
    } else {
        None
    };
    let id = &req.instance;
    let mut gateway = std::env::var_os("AOS_FP_GATEWAY")
        .map(|_| handoff::gateway::Gateway::start(run, tmp))
        .transpose()?;
    let placement = dual.then(|| placement::Server::bind(tmp)).transpose()?;
    let mut controller = req.spawn(run, "supervisor", tmp)?;
    if let Some(net) = &mut gateway {
        net.begin(run, &mut controller, id, admission::peer)?;
    }
    if let Some(server) = &placement {
        server.reserve(run, &mut store, &mut controller)?;
    }
    let mut spare = if std::env::var_os("AOS_FP_PREBOOT").is_some() {
        let image_log = if dual { &run.dir } else { &worker };
        let image = race::wait_for(
            &mut controller,
            || {
                let rows = race::complete(&fs::read(image_log.join("events.jsonl"))?)?;
                Ok(rows
                    .iter()
                    .find_map(|e| e["receiver_image"].as_str().map(str::to_owned)))
            },
            300,
        )?;
        let slot = revision(&store, "slots/3")?;
        let guard = format!(
            r#"value("owner") = "{id}-reserved-1"
value("slots/3") = "{id}"
mod("slots/3") = "{slot}"
value("audit/{id}/reserved-1") = "admitted-1"
version("audit/{id}/staged-1") = "0"
version("fence/{id}/destination-2") = "0"
version("fence/{id}/destination-3") = "0""#
        );
        store.transition(
            run,
            Some("reserved-1"),
            Some("preboot"),
            true,
            &guard,
            "get owner",
        )?;
        let board = handoff::RecoverySpare::prepare(run, image, slot)?;
        let rows = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
        ensure!(
            !rows
                .iter()
                .any(|e| e["phase"] == "fp-cut" || e["phase"] == "source-reaped"),
            "spare missed running source"
        );
        store.transition(
            run,
            Some("reserved-1"),
            Some("preboot-ready"),
            true,
            &guard,
            "get owner",
        )?;
        Some(board)
    } else {
        None
    };
    let staged = if let Some(server) = &placement {
        match server.prepare(run, &mut store, &mut controller, &worker)? {
            Some(cut) => {
                ensure!(mode != "dual-cancel", "cancel test reached staging");
                Some(cut)
            }
            None => {
                let exit = controller.finish(15);
                scope::revoke(run, &store, false)?;
                exit?;
                ensure!(
                    mode == "dual-cancel",
                    "source cancelled before requested crash"
                );
                let result: Value =
                    serde_json::from_reader(File::open(worker.join("cancelled.json"))?)?;
                let rows = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
                if precopy {
                    let passes: Vec<_> = rows.iter().filter(|v| v["phase"] == "ram-pass").collect();
                    ensure!(
                        passes.len() == 2
                            && passes.iter().enumerate().all(|(i, v)| v["round"] == i + 1
                                && v["direct"] == true
                                && v["frozen"] == false)
                            && one(&rows, "replica-cancelled")?["sealed"] == false
                            && !rows.iter().any(|v| matches!(
                                v["phase"].as_str(),
                                Some("staged" | "fp-sealed" | "commit")
                            )),
                        "unexpected pre-copy cancellation state"
                    );
                }
                ensure!(
                    result["source_survived"] == true
                        && result["fp_cancelled"] == true
                        && result["attempts"] == 12
                        && result["source_records"].as_u64().is_some_and(|n| n >= 3)
                        && rows
                            .iter()
                            .filter(|v| v["phase"] == "busy-source-resumed")
                            .count()
                            == 12
                        && one(&rows, "held-write-verified")?["pid"].is_number()
                        && !run.dir.join("custodian").try_exists()?,
                    "incomplete cancellation"
                );
                return Ok(
                    json!({"mode":mode,"instance":id,"cancellation":result,"released":true,"activated":false}),
                );
            }
        }
    } else {
        None
    };
    let dir = if racing {
        race::sealed(&mut controller, tmp)?
    } else {
        wait_stop(&mut controller)?;
        let (phase, dir): (Phase, PathBuf) =
            serde_json::from_reader(File::open(worker.join("paused.json"))?)?;
        ensure!(
            phase == Phase::Storage && dir.canonicalize()?.parent() == Some(tmp),
            "wrong storage barrier"
        );
        dir
    };
    let destination = dir.join("destination");
    let sealed = dir.join("sealed");
    let manifest = sealed.join("manifest.json");
    let pin = sha256_file(&manifest)?;
    let m: Value = serde_json::from_reader(File::open(&manifest)?)?;
    let cut = m["cut"].as_str().context("missing cut")?;
    let hash = m["disk_sha256"].as_str().context("missing disk digest")?;
    ensure!(
        m["instance"] == *id
            && [hash, cut]
                .iter()
                .all(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        "wrong manifest"
    );
    let children = children(controller.0.id())?;
    let mut roles = std::collections::BTreeMap::new();
    for &pid in &children {
        let exe = fs::read_link(format!("/proc/{pid}/exe"))?;
        let role = exe
            .file_name()
            .and_then(|n| n.to_str())
            .context("bad child")?
            .to_owned();
        ensure!(roles.insert(role, pid).is_none(), "duplicate process");
    }
    run.event(
        json!({"custody":roles,"mode":mode,"controller":controller.0.id(),"cut":cut,"pin":pin}),
    )?;
    let pid = *roles
        .get("qemu-system-aarch64")
        .context("missing receiver")?;
    let provider = *roles.get("nbdkit").context("missing provider")?;
    ensure!(
        roles.contains_key("qemu-system-x86_64") == gateway.is_none()
            && roles.contains_key("epoch-probe") == granted
            && roles.len() == 2 + usize::from(gateway.is_none()) + usize::from(granted),
        "unexpected child set"
    );
    let volume = disk(&destination.join("work.raw"))?;
    let meta = volume.metadata()?;
    ensure!(
        fs::read_dir(format!("/proc/{provider}/fd"))?
            .flatten()
            .any(|e| fs::metadata(e.path())
                .is_ok_and(|s| s.dev() == meta.dev() && s.ino() == meta.ino())),
        "provider not holding volume"
    );
    let writer = destination.join("writer");
    if granted {
        ensure!(
            fs::read(&writer)? == i64::from(pid).to_ne_bytes(),
            "wrong writer"
        );
    } else {
        ensure!(!writer.try_exists()?, "unexpected writer");
    }
    let slot = revision(&store, "slots/3")?;
    let observers = race::Observers {
        gateway: gateway.as_ref().map(handoff::gateway::Gateway::pid),
        spare: spare.as_ref().map(|s| s.children),
    };
    let pins = if racing {
        Some(race::Pins::register(
            run,
            &controller,
            &roles,
            &mut store,
            cut,
            slot,
            observers,
        )?)
    } else {
        None
    };
    if let Some(server) = placement {
        ensure!(staged.as_deref() == Some(cut), "different sealed cut");
        server.promote(
            run,
            &mut store,
            &mut controller,
            cut,
            pid,
            provider,
            &sealed,
            &pin,
            hash,
        )?;
    }
    let start = if let Some(pins) = &pins {
        pins.inject(
            run,
            &mut controller,
            &worker,
            &dir,
            if dual { "race-publish" } else { &mode },
            id,
        )?
    } else {
        let start = Instant::now();
        controller.0.kill()?;
        start
    };
    ensure!(
        controller.0.wait()?.signal() == Some(libc::SIGKILL),
        "controller survived"
    );
    for (role, child) in &roles {
        let status = std::process::ExitStatus::from_raw(wait_adopted(*child)?);
        run.event(
            json!({"adopted":role,"pid":child,"status":status.code(),"signal":status.signal()}),
        )?;
        // nbdkit --exit-with-parent installs its own parent death
        // handler. The probe can see EOF when its controller exits.
        ensure!(
            status.signal() == Some(libc::SIGKILL)
                || match role.as_str() {
                    "nbdkit" => status.success() || status.signal() == Some(libc::SIGTERM),
                    "epoch-probe" => status.code() == Some(1),
                    _ => false,
                },
            "unexpected {role} exit {status}"
        );
    }
    if let Some(pins) = pins {
        pins.check(run)?;
    }
    ensure!(
        exclusive(&volume)?
            && children
                .iter()
                .all(|p| matches!(Path::new(&format!("/proc/{p}")).try_exists(), Ok(false))),
        "receiver still live"
    );
    if dual {
        scope::revoke(run, &store, false)?;
    }
    let epoch = revision(&store, "owner")?;
    let published = writer.try_exists()?;
    if published {
        ensure!(
            fs::read(&writer)? == i64::from(pid).to_ne_bytes(),
            "foreign writer"
        );
    }
    let stat = fs::symlink_metadata(destination.join("work.raw"))?;
    ensure!(
        (stat.dev(), stat.ino()) == (meta.dev(), meta.ino()),
        "replaced volume"
    );
    let retire = || -> Result<String> {
        let retired = handoff::volume::epoch::retire(run, &destination, id)?;
        ensure!(
            sha256_file(&destination.join("work.raw"))? == retired
                && sha256_file(&dir.join("source.raw"))? == hash,
            "storage changed"
        );
        Ok(retired)
    };
    let preboot = std::env::var("AOS_FP_PREBOOT").ok();
    let retired = if mode == "granted"
        && precopy
        && gateway.is_some()
        && std::env::var_os("AOS_RECOVERY_SCAN").is_some()
        && matches!(preboot.as_deref(), Some("1" | "direct"))
    {
        spare
            .as_mut()
            .context("missing file staging spare")?
            .stage_during_retirement(
                run,
                &sealed,
                &pin,
                id,
                cut,
                slot,
                preboot.as_deref() == Some("direct"),
                retire,
            )?
    } else {
        retire()?
    };
    run.event(json!({"phase":"storage-custody","loss_at_us":start.duration_since(run.start).as_micros(),"reaped":children,"owner_revision":epoch,"slot_revision":slot,"elapsed_ms":start.elapsed().as_millis()}))?;
    let mut events = race::complete(&fs::read(worker.join("events.jsonl"))?)?;
    if mode == "missing" {
        events.retain(|v| v["phase"] != "destination-readback");
    }
    let writer_decided = race::recorded(&store, &format!("fence/{id}/destination-2"), pid, cut)?;
    let ambiguous = race::recorded(&store, &format!("activation/{id}/target-2"), pid, cut)?;
    ensure!(
        (!published || writer_decided) && (!ambiguous || published),
        "inconsistent writer decision"
    );
    validate(
        &events,
        cut,
        &pin,
        hash,
        pid,
        provider,
        published,
        racing && !ambiguous,
    )?;
    if precopy {
        ensure!(
            !dir.join("ram.bin").try_exists()?
                && !worker.join("sensitive-checkpoint").try_exists()?,
            "unexpected secondary guest archive"
        );
        run.event(direct_receipt(
            &events,
            cut,
            m["guest"]["ram_sha256"]
                .as_str()
                .context("missing RAM digest")?,
            true,
        )?)?;
    }
    let logged = |name: &str| {
        events
            .iter()
            .any(|v| v["to"] == name && v["result"] == "SUCCESS")
    };
    let dispatched = events.iter().any(|v| v["phase"] == "dispatched");
    if mode == "race-retire" {
        let stop = one(&events, "writer-stopped")?;
        let before = handoff::frozen_records(&dir.join("source.raw"), id)?;
        let after = handoff::frozen_records(&destination.join("work.raw"), id)?;
        ensure!(
            dispatched
                && ambiguous
                && stop["total"] == after
                && after >= before + 2
                && retired != hash,
            "no verified active journal at retirement"
        );
        run.event(
            json!({"phase":"retirement-journal","before":before,"after":after,"disk":retired}),
        )?;
    }
    run.event(json!({"phase":"quorum-readback","writer_decided":writer_decided,"published":published,"activation":ambiguous,
        "writer_reply":logged("destination-writer"),"activation_reply":logged("dispatch"),"dispatched":dispatched}))?;
    ensure!(
        (!logged("destination-writer") || writer_decided)
            && (!(dispatched || logged("dispatch")) || ambiguous),
        "log contradicts quorum"
    );
    if mode == "writer-reply" {
        ensure!(
            writer_decided && !logged("destination-writer") && !published,
            "missed writer reply window"
        );
    }
    if mode == "dispatch-reply" {
        ensure!(
            ambiguous && !logged("dispatch") && !dispatched,
            "missed dispatch reply window"
        );
    }
    if racing {
        ensure!(
            events
                .iter()
                .all(|v| v.get("supervisor_stop").is_none() && v.get("storage_loss").is_none()),
            "cooperative stop"
        );
    } else {
        ensure!(
            writer_decided == granted
                && ambiguous == matches!(mode.as_str(), "intent" | "dispatched"),
            "unexpected authority"
        );
        let point = match mode.as_str() {
            "missing" | "damage" => "granted",
            other => other,
        };
        ensure!(
            events
                .iter()
                .filter_map(|row| row["storage_loss"].as_str())
                .eq([point])
                && events
                    .iter()
                    .filter(|row| row["phase"] == "dispatched")
                    .count()
                    == usize::from(point == "dispatched"),
            "wrong controller loss point"
        );
    }
    let writer_guard = if writer_decided {
        published_once(
            &format!("fence/{id}/destination-2"),
            &format!("{pid}-{cut}"),
        )
    } else {
        format!("version(\"fence/{id}/destination-2\") = \"0\"")
    };
    let base = format!(
        r#"value("owner") = "{id}-target-2"
mod("owner") = "{epoch}"
value("slots/3") = "{id}"
mod("slots/3") = "{slot}"
value("audit/{id}/target-2") = "staged-1"
value("fence/{id}/source-1") = "nbd-v1-{cut}"
value("fence/{id}/storage-1") = "{cut}"
version("fence/{id}/retired-2") = "0"
{writer_guard}"#
    );
    let guard = format!("{base}\nversion(\"activation/{id}/target-2\") = \"0\"");
    let op = format!("put fence/{id}/retired-2 {cut}");
    ensure!(
        !dual || (published && !ambiguous),
        "missed dual controller window"
    );
    if ambiguous {
        store.transition(run, Some("target-2"), Some("retired-2"), false, &guard, &op)?;
        store.transition(
            run,
            Some("target-2"),
            None,
            true,
            &format!(
                "{base}\n{}",
                published_once(
                    &format!("activation/{id}/target-2"),
                    &format!("{pid}-{cut}")
                )
            ),
            "get owner",
        )?;
        return Ok(
            json!({"instance":id,"cut":cut,"mode":mode,"ambiguous_dispatch_denied":true,"activated":false,"owner_retained":"target-2"}),
        );
    }
    ensure!(
        hash == retired && sha256_file(&sealed.join("disk.raw"))? == hash,
        "unexecuted volume changed"
    );
    let direct = matches!(
        std::env::var("AOS_FP_PREBOOT").as_deref(),
        Ok("direct" | "ram-damage" | "commit-damage" | "commit-map" | "commit-timer")
    );
    let direct_spare = if direct {
        Some(spare.as_mut().context("no direct recovery spare")?)
    } else {
        None
    };
    if dual {
        let job = dual::Job {
            sealed: sealed.clone(),
            pin: pin.clone(),
            cut: cut.into(),
            epoch,
            slot,
            pid,
        };
        if let Some(result) = dual::trial(
            run,
            &mut store,
            req,
            tmp,
            job,
            &mode,
            observers,
            direct_spare,
        )? {
            return Ok(result);
        }
    } else {
        for expected in [true, false] {
            store.transition(
                run,
                Some("target-2"),
                Some("retired-2"),
                expected,
                &guard,
                &op,
            )?;
        }
        if let Some(board) = direct_spare {
            board.load_frames(run, &sealed, &pin, id, cut, slot)?;
        }
    }
    if mode == "damage" {
        File::options()
            .write(true)
            .open(sealed.join("ram.bin"))?
            .set_len(1)?;
    }
    let mut result = handoff::restore_sealed(
        run,
        &worker,
        &sealed,
        &pin,
        &mut store,
        cut,
        (epoch, slot),
        if let Some(net) = &mut gateway {
            Some(handoff::RecoveryLink {
                gateway: net.recover(run)?,
                spare,
            })
        } else {
            None
        },
        start,
    )?;
    ensure!(
        sha256_file(&destination.join("work.raw"))? == hash
            && result["export"] == result["readback"],
        "retired disk changed or state lost"
    );
    store.verify_spare_release(run)?;
    result["mode"] = json!(mode);
    result["recovery_ms"] = json!(start.elapsed().as_millis());
    Ok(result)
}

#[test]
fn receipts_bind_board_provider_disk_and_unique_cut() -> Result<()> {
    let mut events = vec![
        json!({"phase":"storage-revoked","disk":"disk","retained_denied":["write","flush","read","reconnect"]}),
        json!({"phase":"source-reaped","board_stream":false}),
        json!({"phase":"storage-ack","cut":"cut"}),
        json!({"phase":"fp-sealed","cut":"cut","manifest_sha256":"pin"}),
        json!({"phase":"destination-readback","point":"early","disk":"disk","provider":8,"probe_write_denied":true}),
        json!({"phase":"commit","epoch":2,"cut":"cut"}),
    ];
    let check = |v: &[Value], granted| validate(v, "cut", "pin", "disk", 7, 8, granted, false);
    check(&events, false)?;
    assert!(check(&events, true).is_err());
    let mut committed = events[4].clone();
    committed["point"] = json!("committed");
    events.push(committed.clone());
    events.push(json!({"phase":"destination-writer","pid":7,"cut":"cut"}));
    committed["point"] = json!("granted");
    events.push(committed);
    check(&events, true)?;
    assert!(check(&events, false).is_err());
    for i in 0..events.len() {
        let mut copy = events.clone();
        copy.remove(i);
        assert!(check(&copy, true).is_err());
        let mut copy = events.clone();
        copy.push(events[i].clone());
        assert!(check(&copy, true).is_err());
    }
    for (i, k) in [
        (3, "manifest_sha256"),
        (4, "provider"),
        (5, "epoch"),
        (7, "pid"),
        (8, "disk"),
        (8, "probe_write_denied"),
    ] {
        let mut copy = events.clone();
        copy[i][k] = Value::Null;
        assert!(check(&copy, true).is_err());
    }
    events.swap(6, 8);
    assert!(check(&events, true).is_err());
    Ok(())
}

#[test]
fn direct_recovery_requires_ordered_frozen_cut() -> Result<()> {
    let pass = |n, count| {
        json!({"phase":"ram-pass","round":n,"direct":true,"frozen":n==3,
        "spans":256,"source_bytes":536870912,"pages_written":count,"sha256":"ram"})
    };
    let rows = vec![
        pass(1, 131072),
        pass(2, 203),
        json!({"phase":"ram-online-progress","before":4,"after":5}),
        json!({"phase":"storage-revoked"}),
        pass(3, 45),
        json!({"phase":"source-reaped"}),
        json!({"phase":"storage-ack"}),
        json!({"phase":"staged","cut":"cut"}),
        json!({"phase":"fp-fence-verified","cut":"cut"}),
        json!({"phase":"fp-sealed","direct_precopy":true,"seal_us":3}),
        json!({"phase":"direct-ram-verified","sha256":"ram"}),
        json!({"phase":"commit"}),
    ];
    let check = |events: &[Value]| direct_receipt(events, "cut", "ram", true);
    let pending = &rows[..rows.len() - 1];
    assert!(direct_receipt(pending, "cut", "ram", false).is_ok());
    assert!(direct_receipt(pending, "cut", "wrong", false).is_err());
    assert!(direct_receipt(&rows, "cut", "ram", false).is_err());
    assert_eq!(check(&rows)?["pages"], json!([131072, 203, 45]));
    for i in 0..rows.len() {
        let mut copy = rows.clone();
        copy.remove(i);
        assert!(check(&copy).is_err());
        let mut copy = rows.clone();
        copy.push(rows[i].clone());
        assert!(check(&copy).is_err());
        let mut copy = rows.clone();
        copy.swap(i, (i + 1) % rows.len());
        assert!(check(&copy).is_err());
    }
    for (i, key, bad) in [
        (0, "pages_written", json!(1)),
        (1, "direct", json!(false)),
        (2, "after", json!(4)),
        (4, "sha256", json!("other")),
        (4, "frozen", json!(false)),
        (4, "pages_written", json!(131072)),
        (8, "cut", json!("other")),
        (9, "direct_precopy", json!(false)),
        (10, "sha256", json!("other")),
    ] {
        let mut copy = rows.clone();
        copy[i][key] = bad;
        assert!(check(&copy).is_err());
    }
    Ok(())
}

//! Reconcile a killed managed supervisor under the outer lab guardian.
//! Only restore a verified copy after retiring both board generations.
use super::*;
mod authority;
mod publication;
use std::collections::BTreeSet;

#[derive(serde::Serialize, serde::Deserialize)]
pub(super) struct Fault {
    stage: String,
    intent: Option<publication::Intent>,
    supervisor: u32,
    children: Vec<i32>,
    private: String,
    media: PathBuf,
    pins: [String; 2],
    seq: u32,
    clients: Vec<String>,
    peers: Vec<String>,
    before: Value,
    id: String,
    token: String,
    pc: String,
}

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn valid_token(s: &str) -> bool {
    s.split_once("-1-")
        .is_some_and(|(hash, nonce)| hex(hash, 64) && hex(nonce, 32))
}

impl Fault {
    pub(super) fn prepare(
        node: &Managed,
        peer: &Managed,
        store: &Cluster,
        id: &str,
    ) -> Result<Option<Self>> {
        let Some(stage) = std::env::var_os("AOS_GUEST_CUT") else {
            return Ok(None);
        };
        ensure!(
            node.io
                && node.user == "arm-1"
                && peer.user == "pc-1"
                && store.private.path().parent() == Some(std::env::temp_dir().as_path()),
            "wrong crash topology"
        );
        let children = store
            .members
            .iter()
            .chain([&node.qemu, &node.gateway, &peer.qemu, &peer.gateway])
            .map(|p| p.0.id() as i32)
            .collect();
        Ok(Some(Self {
            intent: None,
            stage: stage
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid stage"))?,
            supervisor: std::process::id(),
            children,
            media: node._sockets.path().to_owned(),
            pins: node.images.clone().context("missing managed image pins")?,
            seq: store.seq,
            private: store
                .private
                .path()
                .file_name()
                .and_then(|s| s.to_str())
                .context("private name")?
                .into(),
            clients: store.endpoints.clone(),
            peers: store.peer_endpoints.clone(),
            before: store.initial_status.clone(),
            id: id.into(),
            token: node.token.clone(),
            pc: peer.token.clone(),
        }))
    }
    pub(super) fn cut(&self, stage: &str) -> Result<()> {
        if self.stage != stage {
            return Ok(());
        }
        self.persist()?;
        Self::kill()
    }
    fn persist(&self) -> Result<()> {
        let mut out = File::create_new(std::env::temp_dir().join("guest-cut.json"))?;
        serde_json::to_writer(&mut out, self)?;
        out.sync_all()?;
        File::open(std::env::temp_dir())?.sync_all()?;
        Ok(())
    }
    fn kill() -> Result<()> {
        // SAFETY: only the disposable nested supervisor dies.
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("survived supervisor loss")
    }
}

fn identities(status: &Value, urls: &[String]) -> Result<Vec<(u64, u64)>> {
    leader_index(status, urls)?;
    urls.iter()
        .map(|url| {
            let row = status
                .as_array()
                .context("status")?
                .iter()
                .find(|r| r["Endpoint"] == *url)
                .context("endpoint")?;
            let header = &row["Status"]["header"];
            Ok((
                header["cluster_id"].as_u64().context("cluster")?,
                header["member_id"].as_u64().context("member")?,
            ))
        })
        .collect()
}

pub(super) fn recover(run: &Run, stage: &str) -> Result<Value> {
    ensure!(
        matches!(
            stage,
            "claimed"
                | "written"
                | "changed"
                | "restore"
                | "damage"
                | "firmware"
                | "boot-disk"
                | "desktop"
                | "pending-release"
                | "before-release"
                | "after-release"
                | "before-release-damage"
                | "after-release-damage"
                | "release-claim"
                | "release-pin"
        ),
        "unknown loss stage"
    );
    let cut = match stage {
        "claimed" | "pending-release" => stage,
        "before-release" | "release-claim" | "before-release-damage" => "before-release",
        "after-release" | "release-pin" | "after-release-damage" => "after-release",
        _ => "written",
    };
    let publication = cut.ends_with("-release");
    let child_count = if cut == "pending-release" {
        6
    } else if publication {
        5
    } else {
        7
    };
    let installed = std::env::var_os("PC99_INSTALLED").is_some();
    ensure!(
        installed || std::env::var_os("PC99_INSTALLED_SHA256").is_none(),
        "desktop pin without disk"
    );
    let corrupt = match stage {
        "firmware" => Some("armvirt.bin"),
        "boot-disk" => Some("armvirt.raw"),
        "desktop" => Some("pc99.raw"),
        _ => None,
    };
    ensure!(
        installed || corrupt.is_none(),
        "boot damage requires installed media"
    );
    // The observer outlives the killed supervisor. Never recover boot
    // paths or expected digests from its crash report.
    let media = if installed {
        let pins = build(run)?;
        let (_, disks) = inputs(run, Some(&pins))?;
        Some((pins, disks.context("missing installed disks")?))
    } else {
        None
    };
    let path = media.as_ref().map(|(_, d)| d.stage.path());
    let (pid, reaped) = cleanup::guest_crash(run, cut, path)?;
    let tmp = std::env::temp_dir();
    let f: Fault = serde_json::from_reader(File::open(tmp.join("guest-cut.json"))?)?;
    let expected: BTreeSet<_> = f.children.iter().copied().collect();
    ensure!(
        f.stage == (if publication { "publication" } else { cut })
            && f.intent.is_some() == publication
            && f.supervisor == pid
            && expected.len() == child_count
            && f.children.len() == child_count
            && expected == reaped.iter().copied().collect()
            && reaped.len() == child_count,
        "incomplete local fence"
    );
    ensure!(
        valid_token(&f.token)
            && valid_token(&f.pc)
            && hex(&f.id, 32)
            && f.clients.len() == 3
            && f.peers.len() == 3,
        "invalid crash identity"
    );
    let receipt = run.dir.join("job-arm-1.jsonl");
    if cut != "claimed" {
        let row: Value = serde_json::from_reader(File::open(receipt)?)?;
        ensure!(
            row["created"] == f.id && row["sha256"] == expected_hash(&f.id),
            "wrong guest witness"
        );
    } else {
        ensure!(!receipt.try_exists()?, "unexpected create receipt");
    }
    for (i, url) in f.clients.iter().chain(&f.peers).enumerate() {
        let addr: std::net::SocketAddrV4 =
            url.strip_prefix("https://").context("transport")?.parse()?;
        ensure!(
            *addr.ip() == transport::address(i)
                && addr.port() > 0
                && *url == format!("https://{addr}"),
            "foreign endpoint"
        );
    }
    let p = tmp.join(&f.private);
    ensure!(
        p.parent() == Some(tmp.as_path()) && p.canonicalize()? == p && p.is_dir(),
        "foreign voter path"
    );
    let ids = identities(&f.before, &f.clients)?;
    run.event(json!({"fenced":pid,"children":f.children,"cut":cut,"job":f.id,"before":ids}))?;
    // Reclaim only the killed child's private directory inside this
    // run's guardian scratch. The destination is freshly allocated and empty.
    let private = private_dir().tempdir()?;
    fs::rename(&p, private.path())?;
    let p = private.path();
    authority::rotate(run, p)?;
    let mut commands = Vec::new();
    let mut members = Vec::new();
    for i in 0..3 {
        ensure!(
            p.join(format!("n{i}/member/snap/db")).is_file(),
            "missing voter data"
        );
        let mut cmd = member_command(
            i,
            "node-test",
            &f.clients,
            &f.peers,
            p,
            p,
            &p.join("clients.pem"),
        );
        cmd.arg("--initial-cluster-state=existing");
        members.push(run.launch(&mut cmd, &format!("restart-{i}"))?);
        commands.push(cmd);
    }
    let mut store = Cluster {
        members,
        commands,
        initial_status: f.before.clone(),
        endpoints: f.clients.clone(),
        peer_endpoints: f.peers.clone(),
        index: 0,
        seq: f.seq,
        storage_required: false,
        discard_volume_commit: false,
        capacity: None,
        instance: "node-test".into(),
        spare: false,
        barrier: None,
        admission_socket: None,
        private,
    };
    let now = store.status(run, "post-crash")?;
    let after = identities(&now, &f.clients)?;
    let old_term = leader_index(&f.before, &f.clients)?.2;
    let term = leader_index(&now, &f.clients)?.2;
    ensure!(
        after == ids && term > old_term,
        "voter identities changed or missing new election"
    );
    run.event(json!({"reopened":after,"term":term,"prior_term":old_term}))?;
    authority::verify(run, &store)?;
    let token = &f.token;
    let id = &f.id;
    let value = format!("{token}-{id}");
    let model = model(true);
    let permit = format!("create-{model}-{value}");
    for (user, node) in [("arm-1", ARM), ("pc-1", PC)] {
        if !publication || node == PC {
            output(store.ctl("root").args(["user", "revoke-role", user, user]))?;
        }
        roles::deny(
            run,
            &store,
            user,
            &["get", &format!("nodes/{node}/gateway/permit")],
        )?;
        roles::deny(
            run,
            &store,
            user,
            &["put", &format!("nodes/{node}/gateway/request"), "escape"],
        )?;
    }
    let txn =
        |store: &mut Cluster, name: &str, compare: &str, op: &str, expected: bool| -> Result<()> {
            store.transition(run, Some(id), Some(name), expected, compare, op)
        };
    let decision = publication::observe(run, &mut store, &f, stage)?;
    let committed = decision.committed.is_some();
    let damage_record = matches!(stage, "before-release-damage" | "after-release-damage");
    if damage_record {
        ensure!(committed == (cut == "after-release"), "wrong damage cut");
    }
    let held = if let Some(ref guard) = decision.committed {
        guard.clone()
    } else {
        format!(
            r#"value("{SLOT}") = "{value}"
value("nodes/issued/{id}") = "{token}"
version("nodes/released/{id}") = "0"
version("nodes/disk/{id}") = "0"
version("nodes/cancelled/{id}") = "0"{}"#,
            decision.revisions
        )
    };
    let board = if publication {
        format!(
            "value(\"nodes/armvirt/state\") = \"retired-{token}\"\nversion(\"{PERMIT}\") = \"0\""
        )
    } else {
        format!("value(\"nodes/armvirt/state\") = \"{token}\"\nvalue(\"{PERMIT}\") = \"{permit}\"")
    };
    let guard = format!(
        r#"{held}
value("nodes/pc99/state") = "{}"
{board}
value("nodes/armvirt/model") = "{model}"
version("nodes/quarantine/{id}") = "0""#,
        f.pc
    );
    if !committed {
        txn(
            &mut store,
            "overlap",
            &format!(r#"version("{SLOT}") = "0""#),
            &format!("put {SLOT} overlap"),
            false,
        )?;
    }
    txn(
        &mut store,
        "reconsume",
        &format!("{guard}\nversion(\"nodes/consumed/{id}\") = \"0\""),
        &format!("put nodes/consumed/{id} duplicate"),
        false,
    )?;
    if stage == "changed" {
        ensure!(
            output(store.ctl("controller").args([
                "put",
                &format!("nodes/consumed/{id}"),
                "foreign"
            ]))? == "OK",
            "fault failed"
        );
    }
    let consumed = format!("value(\"nodes/consumed/{id}\") = \"{value}\"");
    let compare = format!("{guard}\n{consumed}");
    let retire = if committed {
        format!("put nodes/pc99/state retired-{}", f.pc)
    } else {
        format!("put nodes/armvirt/state retired-{token}\nput nodes/pc99/state retired-{}\ndel {PERMIT}\nput nodes/quarantine/{id} {value}",f.pc)
    };
    let conflict = matches!(stage, "release-claim" | "release-pin");
    authority::Step::Retire.apply(
        run,
        &mut store,
        id,
        &compare,
        &retire,
        stage != "changed" && !conflict,
    )?;
    if conflict {
        let state = if committed {
            format!(
                r#"value("nodes/released/{id}") = "{token}"
value("nodes/disk/{id}") = "{}"
version("{SLOT}") = "0""#,
                "0".repeat(64)
            )
        } else {
            format!(
                r#"version("nodes/released/{id}") = "0"
version("nodes/disk/{id}") = "0"
value("{SLOT}") = "{value}"
version("nodes/consumed/{id}") = "1""#
            )
        };
        let unchanged = format!(
            r#"{state}
{consumed}
{board}
value("nodes/pc99/state") = "{}"
version("nodes/attached/{id}") = "0"
version("nodes/quarantine/{id}") = "0""#,
            f.pc
        );
        txn(
            &mut store,
            "conflict-held",
            &unchanged,
            &format!("get {SLOT}"),
            true,
        )?;
        bail!("conflicting release evidence, replacement refused");
    }
    if stage == "changed" {
        txn(
            &mut store,
            "unchanged",
            &format!("{guard}\nvalue(\"nodes/consumed/{id}\") = \"foreign\""),
            &format!("get {SLOT}"),
            true,
        )?;
        bail!("changed claim rejected before retirement");
    }

    let quarantine = if committed {
        format!("version(\"nodes/quarantine/{id}\") = \"0\"")
    } else {
        format!("value(\"nodes/quarantine/{id}\") = \"{value}\"")
    };
    let quarantined = format!(
        r#"{held}
{consumed}
value("nodes/armvirt/state") = "retired-{token}"
value("nodes/pc99/state") = "retired-{}"
version("{PERMIT}") = "0"
{quarantine}"#,
        f.pc
    );
    txn(
        &mut store,
        if committed {
            "confirm-retirement"
        } else {
            "confirm-quarantine"
        },
        &quarantined,
        &format!("get {SLOT}"),
        true,
    )?;
    if let Some((pins, d)) = &media {
        if let Some(file) = corrupt {
            use std::os::unix::fs::{FileExt, OpenOptionsExt};
            let handle = File::options()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(d.stage.path().join(file))?;
            let mut byte = [0u8];
            handle.read_exact_at(&mut byte, 0)?;
            handle.write_all_at(&[byte[0] ^ 1], 0)?;
            handle.sync_all()?;
            run.event(json!({"boot_damage":file,"offset":0}))?;
        }
        let verify = || -> Result<()> {
            ensure!(
                pins == &f.pins,
                "crashed supervisor reported different images"
            );
            d.verify(run, "after-fence")?;
            ensure!(corrupt.is_none(), "boot damage undetected");
            Ok(())
        };
        if let Err(error) = verify() {
            txn(
                &mut store,
                "held-after-boot-error",
                &quarantined,
                &format!("get {SLOT}"),
                true,
            )?;
            return Err(error);
        }
    }
    if publication || matches!(stage, "restore" | "damage") {
        ensure!(
            f.media.parent() == Some(tmp.as_path()) && f.media.canonicalize()? == f.media,
            "foreign disk path"
        );
        let disk = f.media.join("guest.raw");
        if stage == "damage" || damage_record {
            use std::os::unix::fs::{FileExt, OpenOptionsExt};
            let file = File::options()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&disk)?;
            ensure!(file.metadata()?.len() == 64 << 20, "unexpected disk size");
            let offset = if damage_record {
                io::RECORD_OFFSET
            } else {
                (64 << 20) - 1
            };
            let mut byte = [0];
            file.read_exact_at(&mut byte, offset)?;
            ensure!(
                byte[0] == if damage_record { id.as_bytes()[0] } else { 0 },
                "unexpected disk before fault"
            );
            file.write_all_at(&[byte[0] ^ 1], offset)?;
            file.sync_all()?;
            run.event(json!({"damaged":id,"offset":offset,"cut":cut,"committed":committed}))?;
        }
        let digest = match io::verify_disk(run, &disk, None, id, true) {
            Ok(digest) => {
                ensure!(!damage_record && stage != "damage", "disk fault undetected");
                digest
            }
            Err(err) => {
                txn(
                    &mut store,
                    "held-after-verification-error",
                    &format!("{quarantined}\nversion(\"nodes/attached/{id}\") = \"0\""),
                    &format!("get {SLOT}"),
                    true,
                )?;
                run.event(json!({"verification_refused":id,"release_revision":decision.revision,"quarantined":!committed}))?;
                return Err(err);
            }
        };
        let publish=format!("del {SLOT}\nput nodes/released/{id} {token}\nput nodes/disk/{id} {digest}\ndel nodes/quarantine/{id}");
        if let Some(intent) = &f.intent {
            ensure!(
                digest == intent.digest,
                "reopened disk differs from release intent"
            );
        }
        if !committed {
            authority::Step::Publish.apply(run, &mut store, id, &quarantined, &publish, true)?;
        }
        let rev = lineage::revision(&store, &format!("nodes/released/{id}"))?;
        if let Some(original) = decision.revision {
            ensure!(original == rev, "publication changed during recovery");
        }
        // A confined client's stdout cannot authorize a replacement boot.
        // Read the exact publication through a separate controller connection.
        let published = format!(
            r#"value("nodes/armvirt/state") = "retired-{token}"
value("nodes/pc99/state") = "retired-{}"
value("nodes/issued/{id}") = "{token}"
{consumed}
value("nodes/disk/{id}") = "{digest}"
value("nodes/released/{id}") = "{token}"
version("nodes/attached/{id}") = "0"
version("nodes/cancelled/{id}") = "0"
version("nodes/quarantine/{id}") = "0"
version("{PERMIT}") = "0"
version("{SLOT}") = "0"
mod("nodes/disk/{id}") = "{rev}"
mod("nodes/released/{id}") = "{rev}"{}"#,
            f.pc, decision.revisions
        );
        txn(
            &mut store,
            "confirm-publication",
            &published,
            &format!("get nodes/disk/{id}"),
            true,
        )?;
        if publication {
            txn(
                &mut store,
                "deny-republication",
                &format!("version(\"nodes/released/{id}\") = \"0\""),
                &format!("put nodes/released/{id} duplicate"),
                false,
            )?;
            run.event(json!({"publication_reconciled":id,"already_committed":committed,"revision":rev,"digest":digest}))?;
            ensure!(
                cut == "pending-release" || committed == (cut == "after-release"),
                "wrong publication outcome"
            );
        }
        let (input, dir) = if let Some(p) = path {
            (p.to_owned(), p.to_owned())
        } else {
            (
                PathBuf::from(std::env::var_os("PAIR_INPUT").context("set PAIR_INPUT")?),
                run.root.join("_build/qemu_virt_aarch64"),
            )
        };
        if installed {
            rekey(run, &mut store, &input, &f)?;
        }
        let mut pc = Managed::start(
            run,
            &mut store,
            &input,
            PC,
            "pc-2",
            Some(Predecessor {
                node: PC,
                user: "pc-1",
                token: &f.pc,
            }),
            if installed {
                GatewayBoot::Installed
            } else {
                GatewayBoot::Pair
            },
        )?;
        let seed = Recovery {
            id: id.clone(),
            token: token.clone(),
            digest: digest.clone(),
            path: disk.clone(),
        };
        let mut arm = Managed::start(
            run,
            &mut store,
            &dir,
            ARM,
            "arm-2",
            Some(Predecessor {
                node: ARM,
                user: "arm-1",
                token,
            }),
            if let Some((pins, _)) = &media {
                GatewayBoot::InstalledGuest(pins, Some(seed))
            } else {
                GatewayBoot::Guest(&f.pins, true, Some(seed))
            },
        )?;
        let completed = place(run, &mut store, &mut arm, &mut pc, false)?;
        ensure!(sha256_file(&disk)? == digest, "source disk modified");
        pc.pause(run, &mut store, false)?;
        pc.retire(run, &mut store)?;
        if let Some((_, d)) = &media {
            d.check(run)?;
        }
        return Ok(
            json!({"installed_disks":installed,"stage":stage,"job":id,"supervisor":pid,"reaped":reaped,"voters":after,"source_unchanged":digest,"completed":completed,"cold":true,"migration":false}),
        );
    }
    Ok(
        json!({"installed_disks":installed,"stage":stage,"job":id,"supervisor":pid,"reaped":reaped,"voters":after,"gateway_denials":4,"quarantined":true,"slot_released":false,"guest_restart":false}),
    )
}

#[test]
fn retired_or_injected_token_is_not_a_first_boot() {
    let t = format!("{}-1-{}", "a".repeat(64), "b".repeat(32));
    assert!(valid_token(&t));
    for invalid in [
        format!("retired-{t}"),
        format!("{t}\n"),
        t.replace("-1-", "-2-"),
    ] {
        assert!(!valid_token(&invalid));
    }
}

// The guardian has authenticated the fault record and fenced both boots.
// Rotate only the certificate fields, never grant missing enrollment.
fn rekey(run: &Run, store: &mut Cluster, input: &Path, fault: &Fault) -> Result<()> {
    let mut guards = Vec::new();
    let mut writes = Vec::new();
    for (name, token) in [(PC, &fault.pc), (ARM, &fault.token)] {
        ensure!(valid_token(token), "invalid retired incarnation");
        let old = &token[..64];
        let new = sha256_file(&store.private.path().join(format!("{name}.crt")))?;
        ensure!(new != old, "certificate unchanged");
        let pin = enrollment::media(input, name)?;
        guards.push(format!(
            r#"value("nodes/{name}/state") = "retired-{token}""#
        ));
        guards.push(format!(r#"value("nodes/seen/{token}") = "{name}""#));
        guards.push(format!(
            r#"value("enrollment/{name}") = "v1-{name}-{old}-{pin}""#
        ));
        writes.push(format!("put enrollment/{name} v1-{name}-{new}-{pin}"));
    }
    let compare = guards.join("\n");
    let bad = format!("{}-invalid\"", compare.trim_end_matches('"'));
    let operations = writes.join("\n");
    for (label, condition, expected) in [
        ("wrong-media", &bad, false),
        ("rotate", &compare, true),
        ("replay", &compare, false),
    ] {
        store.transition_as(
            run,
            ("root", store.ctl("root")),
            None,
            Some(label),
            expected,
            (condition, &operations),
        )?;
        run.event(json!({"enrollment_rotation":label,"accepted":expected}))?;
    }
    Ok(())
}

//! One statically provisioned 512 MiB Buildroot slot. Membership alone
//! does not authorize its execution. Reserve first, then issue once.
use super::*;
mod io;
mod lineage;
mod loss;
use crate::cmd_test::{
    cc_log_stream_reply, cc_send_console_line, cmd_guest_profile, destroy_guest_via_cc, rd32,
    resume_guest_via_cc, suspend_guest_via_cc, try_create_guest_via_cc, HostProfilePlan,
    CC_ERR_BAD_HANDLE, MSG_CC_GUEST_STATUS, MSG_CC_RESUME_GUEST, MSG_CC_SUSPEND_GUEST,
    VIBEOS_ARCH_AARCH64,
};
use sha2::{Digest, Sha256};

const SLOT: &str = "nodes/armvirt/slot";
fn model(io: bool) -> &'static str {
    if io {
        "aarch64-buildroot-512-http-disk-v1"
    } else {
        "aarch64-buildroot-512"
    }
}
const PERMIT: &str = "nodes/armvirt/gateway/permit";

pub(in super::super::super) fn profile() -> Result<HostProfilePlan> {
    let p = cmd_guest_profile::host_profile_plan(
        Path::new("guest-profiles"),
        Path::new("buildroot.toml"),
    )?;
    ensure!(
        p.id == "buildroot-proof-aarch64" && p.architecture == "aarch64" && p.control_type == 1,
        "unexpected image profile"
    );
    Ok(p)
}

pub(super) fn scope(token: &str, parent: Option<&str>) -> String {
    parent.map_or_else(|| token.to_owned(), |id| format!("{token}-restore-{id}"))
}
pub(super) fn authorized<'a>(permit: &'a str, token: &str, io: bool) -> Option<&'a str> {
    permit
        .strip_prefix(&format!("create-{}-{token}-", model(io)))
        .filter(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
}

pub(in super::super::super) fn expect(
    cc: &mut CcClient,
    plan: &HostProfilePlan,
    h: u32,
    marker: &str,
) -> Result<String> {
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut text = String::new();
    loop {
        let reply = cc_log_stream_reply(cc, h, Some(plan))?;
        let n = reply.mr[1] as usize;
        ensure!(
            reply.mr[0] == 0 && n <= reply.shmem.len(),
            "invalid guest stream {:?}",
            reply.mr
        );
        text.push_str(&String::from_utf8_lossy(&reply.shmem[..n]));
        ensure!(
            text.len() <= 256 * 1024 && !text.contains("Kernel panic"),
            "guest console rejected"
        );
        if text.contains(marker) {
            return Ok(text);
        }
        ensure!(
            Instant::now() < deadline,
            "missing console marker {marker:?} after {} bytes",
            text.len()
        );
        sleep(Duration::from_millis(60));
    }
}

fn state(cc: &mut CcClient, h: u32, want: u32) -> Result<()> {
    let reply = cc.call(MSG_CC_GUEST_STATUS, h, 0, 0, &[])?;
    ensure!(
        reply.mr[0] == 0
            && rd32(&reply.shmem, 0) == h
            && rd32(&reply.shmem, 4) == want
            && rd32(&reply.shmem, 8) == 1
            && rd32(&reply.shmem, 12) == u32::from(VIBEOS_ARCH_AARCH64),
        "guest state mismatch"
    );
    Ok(())
}

struct Proof {
    pid: u32,
    uptime: f64,
    kib: u32,
    hash: String,
}

fn expected_hash(id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(id.as_bytes());
    for _ in 0..256 {
        hash.update([0; 4096]);
    }
    format!("{:x}", hash.finalize())
}

fn witness(cc: &mut CcClient, p: &HostProfilePlan, h: u32, id: &str, first: bool) -> Result<Proof> {
    let action = if first {
        format!("test ! -e /tmp/owner && printf %s {id} >/tmp/owner && dd if=/dev/zero bs=4096 count=256 >>/tmp/owner 2>/dev/null")
    } else {
        "test -f /tmp/owner".to_string()
    };
    let phase = if first { "before" } else { "after" };
    let cmd=format!("{action} && hash=$(sha256sum /tmp/owner) && read k m x </proc/meminfo && read t x </proc/uptime && printf 'proof-%s-%s %s %s %s %s end\\n' {phase} {id} $$ \"$t\" \"$m\" \"${{hash%% *}}\"");
    let marker = format!("proof-{phase}-{id} ");
    ensure!(!cmd.contains(&marker), "echoable proof");
    cc_send_console_line(cc, h, cmd.as_bytes())?;
    let text = expect(cc, p, h, " end\r\n")?;
    let line = text.split_once(&marker).context("guest witness missing")?.1;
    let mut fields = line.split_whitespace();
    let pid: u32 = fields.next().context("missing PID")?.parse()?;
    let uptime: f64 = fields.next().context("missing uptime")?.parse()?;
    let kib: u32 = fields.next().context("missing MemTotal")?.parse()?;
    let hash = fields.next().context("missing digest")?.to_string();
    ensure!(hash == expected_hash(id), "guest file mismatch");
    ensure!(
        fields.next() == Some("end")
            && pid > 0
            && uptime.is_finite()
            && uptime > 0.0
            && (256 * 1024..=512 * 1024).contains(&kib),
        "invalid witness"
    );
    Ok(Proof {
        pid,
        uptime,
        kib,
        hash,
    })
}

fn create(
    cc: &mut CcClient,
    p: &HostProfilePlan,
    run: &Run,
    stream: Option<&mut UnixStream>,
    id: &str,
    parent: Option<&str>,
    log: &mut File,
) -> Result<(u32, Proof)> {
    ensure!(
        cc.call(MSG_CC_GUEST_STATUS, 0, 0, 0, &[])?.mr[0] == CC_ERR_BAD_HANDLE,
        "automatic guest"
    );
    let h = try_create_guest_via_cc(cc, 1, VIBEOS_ARCH_AARCH64, 512)?
        .map_err(|s| anyhow::anyhow!("create refused: {s:?}"))?;
    ensure!(h != 0, "unexpected boot handle");
    state(cc, h, 4)?;
    let login = expect(cc, p, h, "login:")?;
    ensure!(login.contains("Welcome to Buildroot"), "wrong guest");
    cc_send_console_line(cc, h, b"root")?;
    expect(cc, p, h, "# ")?;
    let inherited = parent
        .map(|old| io::read_parent(cc, p, h, old))
        .transpose()?;
    if let Some(s) = stream {
        io::launch(cc, h, id)?;
        io::send_prefix(run, s, id)?;
        io::transfer(cc, p, h, id, false, parent.is_some())?;
    }
    let first = witness(cc, p, h, id, true)?;
    writeln!(
        log,
        "{}",
        json!({"created":id,"parent":parent,"inherited_sector":inherited,"handle":h,"pid":first.pid,"uptime":first.uptime,"kib":first.kib,"sha256":first.hash})
    )?;
    log.flush()?;
    Ok((h, first))
}

fn finish(
    cc: &mut CcClient,
    p: &HostProfilePlan,
    h: u32,
    id: &str,
    first: Proof,
    parent: Option<&str>,
    io: bool,
    log: &mut File,
) -> Result<()> {
    ensure!(resume_guest_via_cc(cc, h)? == 4, "resume refused");
    state(cc, h, 4)?;
    sleep(Duration::from_millis(300));
    if io {
        io::transfer(cc, p, h, id, true, parent.is_some())?;
    }
    let second = witness(cc, p, h, id, false)?;
    ensure!(
        first.pid == second.pid && second.uptime > first.uptime && first.kib == second.kib,
        "no in-guest progress"
    );
    destroy_guest_via_cc(cc, h, Some(p))?;
    for op in [
        MSG_CC_GUEST_STATUS,
        MSG_CC_RESUME_GUEST,
        MSG_CC_SUSPEND_GUEST,
    ] {
        ensure!(
            cc.call(op, h, 0, 0, &[])?.mr[0] == CC_ERR_BAD_HANDLE,
            "retired guest still authorized"
        );
    }
    ensure!(
        cc.call(MSG_CC_LIST_GUESTS, 64, 0, 0, &[])?.mr[0] == 0,
        "residual guest"
    );
    writeln!(
        log,
        "{}",
        json!({"destroyed":id,"handle":h,"pid":second.pid,"uptime":second.uptime,"kib":second.kib,"sha256":second.hash,"stale_denials":3})
    )?;
    log.flush()?;
    Ok(())
}

fn reservation(node: &Managed, io: bool) -> String {
    let required = model(io);
    format!("value(\"nodes/{}/state\") = \"{}\"\nvalue(\"nodes/{}/model\") = \"{required}\"\nversion(\"{SLOT}\") = \"0\"",node.node,node.token,node.node)
}

fn nonce() -> Result<String> {
    let id = output(command("openssl").args(["rand", "-hex", "16"]))?;
    ensure!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid id"
    );
    Ok(id)
}

fn race(run: &Run, store: &Cluster, node: &Managed) -> Result<String> {
    let mut pairs = vec![];
    for i in 0..2 {
        let id = nonce()?;
        let label = format!("{}-race-{i}", node.user);
        let path = run.dir.join(format!("{label}.in"));
        fs::write(
            &path,
            format!(
                "{}\n\nput {SLOT} {}-{id}\n\nget {SLOT}\n\n",
                reservation(node, node.io),
                node.token
            ),
        )?;
        let txn = run.launch_input(
            store.ctl("controller").arg("txn"),
            &label,
            File::open(path)?.into(),
            true,
        )?;
        pairs.push((id, label, txn));
    }
    let mut winners = vec![];
    for (id, label, mut txn) in pairs {
        txn.finish(9)?;
        let reply = fs::read_to_string(run.dir.join(format!("{label}.log")))?;
        match reply.lines().next() {
            Some("SUCCESS") => winners.push(id),
            Some("FAILURE") => (),
            _ => bail!("unknown reservation result"),
        }
    }
    ensure!(winners.len() == 1, "split admission");
    Ok(winners.remove(0))
}

fn cancel(run: &Run, store: &mut Cluster, token: &str, id: &str, expected: bool) -> Result<()> {
    let guard = format!(
        r#"value("nodes/armvirt/state") = "{token}"
value("{SLOT}") = "{token}-{id}"
version("{PERMIT}") = "0"
version("nodes/issued/{id}") = "0""#
    );
    store.transition(
        run,
        Some(id),
        Some("cancelled"),
        expected,
        &guard,
        &format!("del {SLOT}\nput nodes/cancelled/{id} yes"),
    )
}

fn place(
    run: &Run,
    store: &mut Cluster,
    node: &mut Managed,
    peer: &mut Managed,
    lose: bool,
) -> Result<Value> {
    let token = node.token.clone();
    let guard = reservation(node, node.io);
    let required = model(node.io);
    let model = format!("nodes/{}/model", node.node);
    store.transition(
        run,
        None,
        Some("inventory"),
        true,
        &format!("value(\"nodes/armvirt/state\") = \"{token}\""),
        &format!("put {model} {required}"),
    )?;
    store.transition(
        run,
        None,
        Some("wrong-arch"),
        false,
        &reservation(peer, node.io),
        &format!("put {SLOT} wrong"),
    )?;
    let withdrawn = nonce()?;
    store.transition(
        run,
        None,
        Some("reserved"),
        true,
        &guard,
        &format!("put {SLOT} {token}-{withdrawn}"),
    )?;
    node.check(b'B', b'N')?;
    cancel(run, store, &token, &withdrawn, true)?;
    let id = race(run, store, node)?;
    let value = format!("{token}-{id}");
    let owner = scope(&token, node.recovery.as_ref().map(|r| r.id.as_str()));
    let permit = format!("create-{required}-{owner}-{id}");
    node.check(b'P', b'P')?;
    let mut issue = format!(
        r#"value("nodes/armvirt/state") = "{token}"
value("nodes/armvirt/model") = "{required}"
value("{SLOT}") = "{value}"
value("nodes/armvirt/gateway/request") = "{token}"
version("{PERMIT}") = "0"
version("nodes/cancelled/{id}") = "0"
version("nodes/issued/{id}") = "0""#
    );
    let mut op = format!(
        "put {PERMIT} {permit}\nput nodes/issued/{id} {token}\ndel nodes/armvirt/gateway/request"
    );
    let mut lineage = String::new();
    if let Some(parent) = &node.recovery {
        let prior = &parent.id;
        ensure!(prior != &id, "attempt reused");
        lineage = lineage::parent(store, parent)?;
        issue.push_str(&lineage);
        issue.push_str(&format!("\nversion(\"nodes/attached/{prior}\") = \"0\""));
        op.push_str(&format!("\nput nodes/attached/{prior} {value}"));
        let pin = |digest: &str| format!("\nvalue(\"nodes/disk/{prior}\") = \"{digest}\"");
        store.transition(
            run,
            Some(prior),
            Some("bad-parent"),
            false,
            &format!("{issue}{}", pin(&"0".repeat(64))),
            &op,
        )?;
        lineage.push_str(&pin(&parent.digest));
        issue.push_str(&pin(&parent.digest));
    }
    for expected in [true, false] {
        store.transition(run, Some(&id), Some("create"), expected, &issue, &op)?;
    }
    let issued = lineage::revision(store, &format!("nodes/issued/{id}"))?;
    lineage.push_str(&format!("\nmod(\"nodes/issued/{id}\") = \"{issued}\""));
    if let Some(parent) = &node.recovery {
        let prior = &parent.id;
        lineage.push_str(&format!("\nvalue(\"nodes/attached/{prior}\") = \"{value}\"\nmod(\"nodes/attached/{prior}\") = \"{issued}\""));
        store.transition(
            run,
            Some(prior),
            Some("attach-replay"),
            false,
            &format!("version(\"nodes/attached/{prior}\") = \"0\""),
            &format!("put nodes/attached/{prior} duplicate"),
        )?;
        run.event(json!({"parent":prior,"digest":parent.digest,"attempt":id}))?;
    }
    run.event(json!({"issued":id,"board":token,"mib":512,"candidates":2,"wrong_arch_denied":true,"cancelled":withdrawn}))?;
    let mut stream = if node.io {
        Some(io::connect(node)?)
    } else {
        None
    };
    node.link.write_all(if lose { b"F" } else { b"B" })?;
    ensure!(byte(&mut node.link)? == b'A', "missing create approval");
    let mut consume = format!(
        r#"value("nodes/armvirt/state") = "{token}"
value("nodes/armvirt/model") = "{required}"
value("{SLOT}") = "{value}"
value("{PERMIT}") = "{permit}"
value("nodes/issued/{id}") = "{token}"
version("nodes/cancelled/{id}") = "0"
version("nodes/consumed/{id}") = "0""#
    );
    consume.push_str(&lineage);
    let claim = format!("put nodes/consumed/{id} {value}");
    for permitted in [true, false] {
        store.transition(
            run,
            Some(&id),
            Some("consume-create"),
            permitted,
            &consume,
            &claim,
        )?;
    }
    let claimed = lineage::revision(store, &format!("nodes/consumed/{id}"))?;
    run.event(json!({"supervised_create":id,"replay_denied":true,"issued_revision":issued,"claim_revision":claimed}))?;
    let mut fault = loss::Fault::prepare(node, peer, store, &id)?;
    if let Some(f) = &fault {
        f.cut("claimed")?;
    }
    let path = run.dir.join(format!("job-{}.jsonl", node.user));
    let mut log = File::options().write(true).create_new(true).open(&path)?;
    let p = profile()?;
    let parent = node.recovery.as_ref().map(|r| r.id.as_str());
    let cc = node.cc.as_mut().context("missing supervisor CC")?;
    let (h, first) = create(cc, &p, run, stream.as_mut(), &id, parent, &mut log)?;
    if let Some(f) = &fault {
        log.sync_all()?;
        f.cut("written")?;
    }
    if !lose {
        ensure!(suspend_guest_via_cc(cc, h)? == 5, "suspend refused");
        state(cc, h, 5)?;
    }
    node.link.write_all(b"H")?;
    if lose {
        ensure!(
            node.link.read(&mut [0])? == 0
                && node.gateway.0.wait()?.signal() == Some(libc::SIGKILL)
                && node.qemu.0.try_wait()?.is_none(),
            "missing uncertain dispatch"
        );
    } else {
        ensure!(byte(&mut node.link)? == b'H', "suspend receipt missing");
        run.event(json!({"guest_suspended":id}))?;
    }
    peer.check(b'?', b'R')?;
    cancel(run, store, &token, &id, false)?;
    store.transition(
        run,
        None,
        Some("busy"),
        false,
        &guard,
        &format!("put {SLOT} overlap"),
    )?;
    if !lose {
        if let Some(s) = stream.as_mut() {
            io::send_tail(run, s, &id)?;
        }
        finish(cc, &p, h, &id, first, parent, node.io, &mut log)?;
        node.check(b'C', b'D')?;
        run.event(json!({"guest_destroyed":id}))?;
        node.check(b'B', b'N')?;
    }
    let log = fs::read_to_string(path)?;
    let rows = log
        .lines()
        .map(serde_json::from_str::<Value>)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        rows.len() == if lose { 1 } else { 2 }
            && rows[0]["created"] == id
            && (lose || rows[1]["destroyed"] == id),
        "missing guest receipts"
    );
    node.fence(run, store, Some(&permit))?;
    let release = format!(
        r#"value("nodes/armvirt/state") = "retired-{token}"
value("{SLOT}") = "{value}"
value("nodes/issued/{id}") = "{token}"
value("nodes/consumed/{id}") = "{value}"
mod("nodes/consumed/{id}") = "{claimed}"
version("nodes/cancelled/{id}") = "0"
version("nodes/quarantine/{id}") = "0"
version("nodes/released/{id}") = "0"
version("nodes/disk/{id}") = "0"
version("{PERMIT}") = "0""#
    );
    let mut disk = None;
    let mut commit = format!("del {SLOT}\nput nodes/released/{id} {token}");
    if let Some(s) = stream.as_mut() {
        match io::verify(run, s, node, &id, lose) {
            Ok(digest) => {
                commit.push_str(&format!("\nput nodes/disk/{id} {digest}"));
                disk = Some(digest);
            }
            Err(err) => {
                store.transition(
                    run,
                    Some(&id),
                    Some("retained"),
                    true,
                    &release,
                    &format!("get {SLOT}"),
                )?;
                return Err(err);
            }
        }
    }
    let guarded = format!("{release}{lineage}");
    if let Some(parent) = &node.recovery {
        lineage::inject(run, store, parent, &value, &release, &guarded, &commit)?;
    }
    if let Some(f) = &mut fault {
        f.publication_cut(
            run,
            store,
            (issued, claimed),
            disk.as_deref().context("missing verified disk")?,
            (&guarded, &commit),
        )?;
        bail!("missed publication cut");
    }
    for expected in [true, false] {
        store.transition(
            run,
            Some(&id),
            Some("released"),
            expected,
            &guarded,
            &commit,
        )?;
    }
    Ok(
        json!({"workload":id,"disk":disk,"guest":rows,"lost_create_reply":lose,"slot_released":true,"busy_denied":true}),
    )
}

fn image_pins(dir: &Path) -> Result<[String; 2]> {
    Ok([
        sha256_file(&dir.join("loader.elf"))?,
        sha256_file(&dir.join("agentos.img"))?,
    ])
}

fn build(run: &Run) -> Result<[String; 2]> {
    let capacity = output(Command::new(std::env::current_exe()?).args([
        "guest-profile",
        "--profile",
        "buildroot.toml",
        "--placement",
        "default",
        "--print-ram-size",
    ]))?;
    ensure!(capacity == "536870912", "unqualified Buildroot capacity");
    if provision::installed::archive()?.is_some() {
        let pins = provision::installed::managed_pins();
        run.event(json!({"expected_managed_images":pins}))?;
        return Ok(pins);
    }
    run.make(
        "managed",
        &[
            "build",
            "TARGET_ARCH=aarch64",
            "GUEST_OS=buildroot",
            "GUEST_MANAGED_BOOT=1",
        ],
    )?;
    let dir = run.root.join("_build/qemu_virt_aarch64");
    let pins = image_pins(&dir)?;
    run.event(json!({"managed_images":pins}))?;
    Ok(pins)
}

pub(in super::super::super::super) fn test(run: &Run, io: bool, recover: bool) -> Result<Value> {
    provision::installed::archive()?;
    if std::env::var_os("PC99_INSTALLED").is_some()
        || std::env::var_os("PC99_INSTALLED_SHA256").is_some()
    {
        ensure!(io, "installed guest requires guest I/O");
    }
    if let Some(stage) = std::env::var_os("AOS_CLUSTER_GUEST_LOSS") {
        ensure!(
            io && !recover && std::env::var_os("AOS_CLUSTER_GUEST_DAMAGE").is_none(),
            "use guest-io without disk damage"
        );
        return loss::recover(run, stage.to_str().context("invalid loss stage")?);
    }
    if let Some(mode) = std::env::var_os("AOS_CLUSTER_GUEST_DAMAGE") {
        ensure!(
            (io && mode == "disk")
                || (recover
                    && (mode == "source"
                        || mode == "parent-digest"
                        || mode == "parent-attachment")),
            "use disk with I/O or source, parent-digest or parent-attachment with recovery"
        );
    }
    // A nested supervisor borrows the observer's verified private media.
    // The guardian clears both internal variables at the outer boundary.
    let borrowed = std::env::var_os("AOS_OBSERVER_BOOT").map(PathBuf::from);
    let (input, disks, pins) = if let Some(path) = borrowed.as_ref() {
        let tmp = std::env::temp_dir();
        ensure!(
            io && !recover
                && std::env::var_os("AOS_GUEST_CUT").is_some()
                && path.parent() == Some(tmp.as_path())
                && path.canonicalize()? == *path
                && path.is_dir(),
            "invalid observer boot path"
        );
        (path.clone(), None, image_pins(path)?)
    } else {
        let pins = build(run)?;
        let (input, disks) = inputs(run, Some(&pins))?;
        (input, disks, pins)
    };
    let installed = disks.is_some() || borrowed.is_some();
    let dir = if installed {
        input.clone()
    } else {
        run.root.join("_build/qemu_virt_aarch64")
    };
    let guest = |seed| {
        if installed {
            GatewayBoot::InstalledGuest(&pins, seed)
        } else {
            GatewayBoot::Guest(&pins, io, seed)
        }
    };
    let mut store = bootstrap(run, &CLIENTS)?;
    if installed {
        enrollment::provision(run, &store, &input)?;
    }
    let mut pc = Managed::start(
        run,
        &mut store,
        &input,
        PC,
        "pc-1",
        None,
        if installed {
            GatewayBoot::Installed
        } else {
            GatewayBoot::Pair
        },
    )?;
    store.transition(
        run,
        None,
        Some("pc-profile"),
        true,
        "version(\"nodes/pc99/model\") = \"0\"",
        "put nodes/pc99/model x86_64-ipc",
    )?;
    let mut arm = Managed::start(run, &mut store, &dir, ARM, "arm-1", None, guest(None))?;
    let interrupted = place(run, &mut store, &mut arm, &mut pc, true)?;
    ensure!(borrowed.is_none(), "missed observer crash point");
    let seed = if recover {
        let path = arm._sockets.path().join("guest.raw");
        let digest = interrupted["disk"]
            .as_str()
            .context("missing digest")?
            .to_owned();
        let id = interrupted["workload"]
            .as_str()
            .context("missing parent")?
            .to_owned();
        if std::env::var("AOS_CLUSTER_GUEST_DAMAGE").as_deref() == Ok("source") {
            use std::os::unix::fs::{FileExt, OpenOptionsExt};
            let f = File::options()
                .write(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(&path)?;
            f.write_all_at(&[1], 0)?;
            f.sync_all()?;
            run.event(json!({"source_damage":id}))?;
        }
        Some(Recovery {
            id,
            token: arm.token.clone(),
            digest,
            path,
        })
    } else {
        None
    };
    let mut replacement = Managed::start(
        run,
        &mut store,
        &dir,
        ARM,
        "arm-2",
        Some(arm.predecessor()),
        guest(seed),
    )?;
    let old = interrupted["workload"]
        .as_str()
        .context("missing old job")?;
    let stale = format!("create-{}-{}-{old}", model(io), arm.token);
    store.transition(
        run,
        None,
        Some("stale-injection"),
        true,
        &format!("version(\"{PERMIT}\") = \"0\"\nversion(\"{SLOT}\") = \"0\""),
        &format!("put {PERMIT} {stale}"),
    )?;
    replacement.check(b'B', b'N')?;
    replacement.check(b'?', b'R')?;
    store.transition(
        run,
        Some("stale-injection"),
        Some("stale-denied"),
        true,
        &format!("value(\"{PERMIT}\") = \"{stale}\""),
        &format!("del {PERMIT}"),
    )?;
    let completed = place(run, &mut store, &mut replacement, &mut pc, false)?;
    if let Some(parent) = &replacement.recovery {
        ensure!(
            sha256_file(&parent.path)? == parent.digest,
            "prior disk changed"
        );
        run.event(json!({"source_unchanged":parent.digest}))?;
    }
    pc.pause(run, &mut store, false)?;
    pc.retire(run, &mut store)?;
    if let Some(d) = disks.as_ref() {
        d.check(run)?;
    }
    Ok(
        json!({"installed_disks":disks.is_some(),"interrupted":interrupted,"completed":completed,"physical":false,"migration":false}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn create_requires_exact_generation_and_one_hex_id() {
        let id = "00112233445566778899aabbccddeeff";
        let pin = format!("create-aarch64-buildroot-512-arm-1-{id}");
        assert_eq!(authorized(&pin, "arm-1", false), Some(id));
        for proposal in [
            format!("create-aarch64-buildroot-512-arm-11-{id}"),
            format!("create-aarch64-buildroot-512-arm-1-{id}0"),
            format!("create-aarch64-buildroot-512-arm-1-{};", &id[..31]),
            format!("create-aarch64-buildroot-512-arm-1-{id}\n"),
            format!("pause-arm-1-{id}"),
        ] {
            assert_eq!(authorized(&proposal, "arm-1", false), None);
        }
        let restore = scope("arm-1", Some(id));
        assert_eq!(authorized(&pin, &restore, false), None);
        let scoped = format!("create-{}-{restore}-{id}", model(true));
        assert_eq!(authorized(&scoped, &restore, true), Some(id));
        assert_eq!(authorized(&scoped, "arm-1", true), None);
        assert_eq!(authorized(&pin, "arm-2", false), None);
        assert_eq!(authorized(&pin, "arm-1", true), None);
    }
}

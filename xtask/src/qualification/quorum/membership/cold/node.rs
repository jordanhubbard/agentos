//! Local Linux custody of one installed emulator per confined worker.
//! The remote protocol consists only of exact, incarnation-bound commands.
use super::*;
use crate::cmd_test::{CcClient, MSG_CC_LIST_GUESTS};
pub(in super::super::super::super) mod issuer;
mod lab;
pub(in super::super::super::super) use lab::test;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Init {
    node: String,
    // The parent chooses which credential to stage. The child only
    // sees its own node alias, never a selectable credential path.
    #[serde(skip)]
    rotated: bool,
    endpoint: String,
    nonce: String,
    revision: u64,
    secret: PathBuf,
    media: PathBuf,
    peer_disk: PathBuf,
    evidence: PathBuf,
}

fn state(name: &str) -> String {
    format!("nodes/{name}/state")
}
fn reply(name: &str) -> String {
    format!("nodes/{name}/proposal")
}
fn control(name: &str) -> String {
    format!("nodes/{name}/control")
}
fn equal(key: &str, value: &str) -> String {
    format!("value(\"{key}\") = \"{value}\"")
}
fn valid_nonce(s: &str) -> bool {
    s.len() == 32 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn request(token: &str, seq: u32, stop: bool) -> String {
    format!("{}-{seq}-{token}", if stop { "drain" } else { "probe" })
}

pub fn serve() -> Result<()> {
    let init: Init = serde_json::from_reader(std::io::stdin().take(16384))?;
    let (name, other) = match init.node.as_str() {
        PC => (PC, ARM),
        ARM => (ARM, PC),
        _ => bail!("unknown installed node"),
    };
    ensure!(
        valid_nonce(&init.nonce) && init.revision > 0,
        "invalid start"
    );
    let scratch = std::env::temp_dir();
    supervisor::launcher_jail(&init.secret, &init.media, &init.evidence, &scratch)?;
    for path in [
        init.secret.join(format!("{other}.key")),
        init.secret.join(format!("{other}-next.key")),
        init.peer_disk,
    ] {
        ensure!(
            File::open(path).is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "peer file accessible"
        );
    }
    let run = Run {
        root: std::env::current_dir()?,
        dir: init.evidence,
        start: Instant::now(),
    };
    run.event(json!({"worker":std::process::id(),"node":name,"peer_files_denied":true}))?;
    let private = private_dir().tempdir_in(&scratch)?;
    for file in [
        "member.crt".to_owned(),
        format!("{name}.key"),
        format!("{name}.crt"),
    ] {
        fs::copy(scratch.join(&file), private.path().join(file))?;
    }
    let store = client_at(&init.endpoint, &init.nonce, private);
    let cert = certificate(store.private.path(), name)?;
    let media = enrollment::media(&init.media, name)?;
    let enrollment = format!("enrollment/{name}");
    let proposal = reply(name);
    let state = state(name);
    let control = control(name);
    let claim = format!("starting-{}", init.nonce);
    let status = txn_as(
        &run,
        &store,
        name,
        &state,
        &[
            equal(&enrollment, &format!("v1-{name}-{cert}-{media}")),
            format!("mod(\"{enrollment}\") = \"{}\"", init.revision),
            equal(&state, &claim),
            format!("version(\"{proposal}\") = \"0\""),
        ],
        &format!("put {proposal} {claim}"),
    )?;
    run.event(json!({"admission":status,"nonce":init.nonce}))?;
    if status == "refused" {
        return Ok(());
    }
    ensure!(status == "reserved", "unconfirmed admission");
    let mut board = Board::start(
        &run,
        &store,
        &init.media,
        name,
        name,
        1,
        ArmBoot::Installed(name == ARM),
    )?;
    let sockets = board.live.2.path();
    fs::remove_file(sockets.join("qmp"))?;
    let mut cc = if name == ARM {
        let path = sockets.join("cc");
        let client = CcClient::connect_until(&path, Instant::now() + Duration::from_secs(15))?;
        fs::remove_file(path)?;
        Some(client)
    } else {
        None
    };
    let token = board.incarnation.clone();
    ensure!(
        output(board.ctl(&store).args(["put", &proposal, &token]))? == "OK",
        "boot proposal failed"
    );
    let deadline = Instant::now() + Duration::from_secs(300);
    for seq in 1..=128 {
        let probe = request(&token, seq, false);
        let drain = request(&token, seq, true);
        let stop = loop {
            ensure!(
                Instant::now() < deadline && (board.live.0).0.try_wait()?.is_none(),
                "node stopped or timed out"
            );
            sleep(Duration::from_millis(200));
            let Ok(cmd) = output(
                board
                    .ctl(&store)
                    .args(["get", &control, "--print-value-only"]),
            ) else {
                continue;
            };
            if cmd == probe || cmd == drain {
                break cmd == drain;
            }
        };
        board.probe(&run, &store)?;
        if let Some(client) = &mut cc {
            let response = client.call(MSG_CC_LIST_GUESTS, 64, 0, 0, &[])?;
            ensure!(response.mr[0] == 0, "unexpected ARM guest registry");
            run.event(json!({"arm_registry":response.mr[0],"check":seq,"instance":token}))?;
        }
        if stop {
            let prepare = Run {
                root: run.root.clone(),
                dir: run.dir.join("prepare-drain"),
                start: Instant::now(),
            };
            fs::create_dir(&prepare.dir)?;
            let decision = txn_as(
                &prepare,
                &store,
                name,
                &state,
                &[equal(&control, &drain), equal(&state, &token)],
                &format!("put {proposal} accepted-{drain}"),
            )?;
            ensure!(decision == "reserved", "drain not authorized");
            board.quit()?;
        }
        let action = Run {
            root: run.root.clone(),
            dir: run.dir.join(format!("action-{seq}")),
            start: Instant::now(),
        };
        fs::create_dir(&action.dir)?;
        let command = if stop { drain } else { probe };
        let result = txn_as(
            &action,
            &store,
            name,
            &state,
            &[equal(&control, &command), equal(&state, &token)],
            &format!("put {proposal} done-{command}"),
        )?;
        ensure!(result == "reserved", "unconfirmed action");
        run.event(json!({"sequence":seq,"drain":stop,"instance":token}))?;
        if stop {
            return Ok(());
        }
    }
    bail!("command limit without drain")
}

#[test]
fn commands_bind_incarnation_sequence_and_action() {
    assert!(valid_nonce(&"a".repeat(32)));
    assert!(!valid_nonce(&format!("{}\n", "a".repeat(31))));
    assert!(!valid_nonce(&"a".repeat(33)));
    let check = request("member", 1, false);
    assert_ne!(check, request("other", 1, false));
    assert_ne!(check, request("member", 2, false));
    assert_ne!(check, request("member", 1, true));
}

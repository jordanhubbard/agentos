// SPDX-License-Identifier: BSD-2-Clause
//! Slow an actual worker during the manager's unchanged measurement.
use super::*;
use anyhow::Context;
const ID: &str = "0123456789abcdef0123456789abcdef";
const OTHER: &str = "0123456789abcdef0123456789abcdee";

pub(super) fn counts(wire: &[u8]) -> Result<[u64; 6]> {
    ensure!(wire.len() == 6 * 39);
    let mut values = [0; 6];
    let mut denied = 0;
    for (i, r) in wire.chunks_exact(39).enumerate() {
        let done = u8::from(i >= 4);
        ensure!(
            r[..6]
                == [
                    1,
                    i as u8 + 1,
                    4,
                    u8::from((1..=3).contains(&i)),
                    1 + done,
                    done
                ]
                && r.iter().fold(0, |a, b| a ^ b) == 0
        );
        let words: Vec<u64> = r[6..38]
            .chunks_exact(8)
            .map(|w| u64::from_le_bytes(w.try_into().unwrap()))
            .collect();
        ensure!(
            words[1] == 0
                && words[3] == 0
                && words[2] >= denied
                && (i > 0 || words[2] == 0)
                && (i < 5 || words[2] == denied)
        );
        values[i] = words[0];
        denied = words[2];
    }
    ensure!(
        values[0] == 0
            && values.windows(2).all(|w| w[0] <= w[1])
            && values[2] < values[3]
            && values[3] < 4096
            && values[4] == values[5],
        "expected a short interval: {values:?}"
    );
    Ok(values)
}

// Both placement probes stop at the same frame boundary and preserve the manager clock.
pub(super) fn pause_after_third(dir: &Path, tx: &Path) -> Result<u128> {
    let mut qmp = qmp_reader(dir, true)?;
    qmp(Some(json!({"execute":"stop"})))?;
    ensure!(qmp(Some(json!({"execute":"query-status"})))?["status"] == "paused");
    let paused = Instant::now();
    ensure!(fs::metadata(tx)?.len() == 117);
    sleep(Duration::from_millis(480));
    qmp(Some(json!({"execute":"cont"})))?;
    let elapsed = paused.elapsed().as_micros();
    ensure!(qmp(Some(json!({"execute":"query-status"})))?["status"] == "running");
    Ok(elapsed)
}

fn failed(out: &Path, label: &str, reply: Output) -> Result<String> {
    fs::write(out.join(label), &reply.stderr)?;
    ensure!(
        reply.status.code() == Some(1) && reply.stdout.is_empty(),
        "unexpected {label}: {reply:?}"
    );
    Ok(String::from_utf8(reply.stderr)?)
}

#[test]
#[ignore = "requires private KVM manager, pinned Arm virt target and QMP"]
fn refusal() -> Result<()> {
    report("MGMT_RESULT", |out| {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path();
        prepare_inputs(dir)?;
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let (mut admin, c, _, _) = start_manager(repo, out, dir, "arm-runtime", "arm-installer")?;
        let boot = management_boot(&c)?;
        let mut target=vm(Command::new("qemu-system-aarch64").current_dir(dir).args(
            "-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none -qmp unix:late.qmp,server=on,wait=off -serial unix:arm-runtime/channel -chardev socket,id=ctrl,path=arm-runtime/control,logfile=control.tx -serial chardev:ctrl -bios port-boot.bin -drive if=none,id=media,format=raw,readonly=on,file=port.raw -device virtio-blk-pci,drive=media".split_whitespace()),&out.join("target.qemu"))?;
        let start = Instant::now();
        loop {
            let text = c.command("cat /run/target")?;
            if text.contains("AOS node management UART ready") {
                ensure!(text.contains("AOS payload matched"));
                break;
            }
            ensure!(target.0.try_wait()?.is_none() && start.elapsed().as_secs() < 30);
            sleep(Duration::from_millis(100));
        }
        use std::os::unix::fs::DirBuilderExt;
        let journal = dir.join("journal");
        fs::DirBuilder::new().mode(0o700).create(&journal)?;
        let discard = env::var_os("AOS_DROP_SHORT").is_some();
        let call = |job: &str, id: &str| {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_agentos-place"));
            cmd.env_remove("MGMT_JOURNAL");
            if id == ID {
                cmd.env("MGMT_JOURNAL", &journal);
            }
            if discard && job == "arm-progress" && id == ID {
                cmd.stdout(Stdio::null()).stderr(Stdio::null());
            }
            cmd.arg(job)
                .env("MGMT_MANAGER", &boot)
                .env("MGMT_REQUEST", id)
                .env(
                    "MGMT_POOL",
                    json!([addressed::member(None, &c, &boot)]).to_string(),
                )
                .output()
        };
        let tx = dir.join("control.tx");
        ensure!(fs::metadata(&tx)?.len() == 0);
        let (reply, elapsed) = std::thread::scope(|s| -> Result<_> {
            let client = s.spawn(|| {
                installed_pair::submit_arm(
                    out,
                    &boot,
                    target.0.id(),
                    || Ok(call("arm-progress", ID)?),
                    |id| {
                        ensure!(id == ID);
                        Ok(call("arm-reconcile", id)?)
                    },
                )
            });
            let start = Instant::now();
            while fs::metadata(&tx)?.len() < 117 {
                ensure!(!client.is_finished() && start.elapsed().as_secs() < 8);
                sleep(Duration::from_millis(2));
            }
            let elapsed = pause_after_third(dir, &tx)?;
            Ok((client.join().unwrap()?, elapsed))
        })?;
        let wire = fs::read(&tx)?;
        fs::write(out.join("control.tx"), &wire)?;
        let error = failed(out, "submit", reply)?;
        let v = counts(&wire)?;
        let reason = format!("(short before={} after={}) interval_ns=", v[2], v[3]);
        let recovery = failed(out, "recovery", call("arm-reconcile", ID)?)?;
        let record = |name: &str| -> Result<serde_json::Value> {
            Ok(serde_json::from_slice(&fs::read(out.join(name))?)?)
        };
        let submission = record("arm-submission.json")?;
        ensure!(
            submission["boot"] == boot
                && submission["arm_pid"] == target.0.id()
                && submission["status"] == 1
                && submission["stdout_bytes"] == 0
                && submission["diagnostic"] == error
        );
        if discard {
            ensure!(!out.join("arm-refusal.json").try_exists()?);
        } else {
            ensure!(
                record("arm-refusal.json")?
                    == json!({
                        "boot":boot, "request":ID, "status":1,
                        "stdout_bytes":0, "diagnostic":recovery
                    })
            );
        }
        ensure!(recovery.contains("previous exchange uncertain") && (!discard || error.is_empty()));
        let interval = (if discard { &recovery } else { &error })
            .split_once(&reason)
            .context("short diagnostic absent")?
            .1
            .lines()
            .next()
            .unwrap_or("")
            .parse::<u64>()?;
        ensure!(
            (500000000..10000000000).contains(&interval)
                && recovery.contains(&format!("{reason}{interval}\n"))
        );
        let guard = || c.command("stat -c '%i %s' /run/node.lock /run/progress.claim");
        let initial = guard()?;
        ensure!(
            initial
                .lines()
                .map(|l| l.split_whitespace().last())
                .collect::<Vec<_>>()
                == [Some("1"), Some("0")]
        );
        for (label, op, id) in [
            ("wrong", "arm-reconcile", OTHER),
            ("inspect", "arm-reconcile", ID),
            ("retry", "arm-progress", OTHER),
            ("again", "arm-reconcile", ID),
        ] {
            let text = failed(out, label, call(op, id)?)?;
            ensure!(text.contains("previous exchange uncertain"));
            let matched = op == "arm-reconcile" && id == ID;
            ensure!(
                text.contains("interval_ns=") == matched
                    && text.contains("(short before=") == matched
            );
            ensure!(
                text.contains(&format!("{reason}{interval}\n")) == matched,
                "diagnostic mismatch {label}"
            );
        }
        let listing = ok(call("journal-list", ID)?)?;
        fs::write(out.join("inventory.json"), &listing)?;
        ensure!(
            serde_json::from_str::<serde_json::Value>(&listing)?
                == json!([{"intent":{"version":1,"manager":boot,"job":"arm-progress","request":ID},"unconfirmed":true}])
        );
        ensure!(guard()? == initial && fs::read(&tx)? == wire && boot == management_boot(&c)?);
        ensure!(admin.0.try_wait()?.is_none() && target.0.try_wait()?.is_none());
        drop(target);
        drop(admin);
        tmp.close()?;
        fs::write(
            out.join("result.json"),
            serde_json::to_vec_pretty(
                &json!({"passed":true,"discarded":discard,"boot":boot,"paused_us":elapsed,"interval_ns":interval,"guard_claim":initial,"counts":v,"physical":false}),
            )?,
        )?;
        Ok(())
    })
}

#[test]
fn replay() -> Result<()> {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/jan01/arm-short");
    let mut boots = std::collections::BTreeSet::new();
    for name in ["final", "drop"] {
        let dir = base.join(name);
        let read = |file: &str| fs::read_to_string(dir.join(file));
        let result: serde_json::Value = serde_json::from_str(&read("result.json")?)?;
        let boot = result["boot"].as_str().context("boot")?;
        ensure!(
            boots.insert(boot.to_owned())
                && result["passed"] == true
                && result["discarded"] == (name == "drop")
        );
        let mut raw = fs::read(dir.join("control.tx"))?;
        let values = counts(&raw)?;
        let ns = result["interval_ns"].as_u64().context("interval")?;
        ensure!(result["counts"] == json!(values) && (500000000..10000000000).contains(&ns));
        let detail = format!(
            "(short before={} after={}) interval_ns={ns}\n",
            values[2], values[3]
        );
        for file in ["recovery", "inspect", "again"] {
            ensure!(read(file)?.contains(&format!(
                "previous exchange uncertain, fence target before recovery {detail}"
            )));
        }
        for file in ["wrong", "retry"] {
            let message = read(file)?;
            ensure!(
                message.contains("previous exchange uncertain")
                    && !message.contains("interval_ns=")
                    && !message.contains("before=")
            );
        }
        if name == "drop" {
            ensure!(read("submit")?.is_empty())
        } else {
            ensure!(read("submit")?.contains(&detail))
        }
        ensure!(
            serde_json::from_str::<serde_json::Value>(&read("inventory.json")?)?
                == json!([{"intent":{"version":1,"request":ID,"job":"arm-progress","manager":boot},"unconfirmed":true}])
        );
        ensure!(counts(&raw[..233]).is_err());
        for i in 0..6 {
            raw[i * 39 + 1] ^= 1;
            raw[i * 39 + 38] ^= 1;
            ensure!(counts(&raw).is_err());
            raw[i * 39 + 1] ^= 1;
            raw[i * 39 + 38] ^= 1;
        }
    }
    Ok(())
}

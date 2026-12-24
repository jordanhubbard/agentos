//! Read-only replay of retained local mixed Ubuntu and Buildroot handoff logs.
//! An unfinished history can provide measurements but never passes.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

const DAY_MS: u64 = 86_400_000;
const MIXED: &str = r#"PASS [board=qemu_virt_aarch64]: found marker "native NIC exchanges interleaved with three live guest network responses; profile VirtIO ["net", "block", "console"] scope=host-backed satisfied""#;

fn text(dir: &Path, file: &str) -> Result<String> {
    let path = dir.join(file);
    let meta = path
        .symlink_metadata()
        .with_context(|| format!("missing {file}"))?;
    ensure!(
        meta.is_file() && meta.len() <= 16 * 1024 * 1024,
        "invalid {file}"
    );
    Ok(fs::read_to_string(path)?)
}
fn read(dir: &Path, file: &str) -> Result<Value> {
    Ok(serde_json::from_str(&text(dir, file)?)?)
}
fn number(v: &Value, field: &str) -> Result<u64> {
    v[field]
        .as_u64()
        .with_context(|| format!("missing {field}"))
}
fn history(dir: &Path) -> Result<Vec<Value>> {
    let data = text(dir, "events.jsonl")?;
    ensure!(data.ends_with('\n'), "partial event");
    let mut prev = 0;
    let mut rows = vec![];
    for line in data.lines() {
        let row: Value = serde_json::from_str(line)?;
        let us = number(&row, "us")?;
        ensure!(
            us >= prev && row["event"].is_object(),
            "invalid event order"
        );
        prev = us;
        rows.push(row);
    }
    Ok(rows)
}

fn single<'a>(log: &'a str, prefix: &str) -> Result<&'a str> {
    let mut found = log.lines().filter_map(|l| l.strip_prefix(prefix));
    let line = found.next().with_context(|| format!("missing {prefix}"))?;
    ensure!(found.next().is_none(), "repeated {prefix}");
    Ok(line)
}

fn transfer(parent: &Path, log: &str, source: &Value, move_ms: u64) -> Result<Value> {
    // Resolve only the local sibling, never open an arbitrary recorded path.
    let path = Path::new(single(log, "Qualification evidence: ")?);
    let name = path
        .file_name()
        .and_then(|v| v.to_str())
        .context("handoff directory")?;
    ensure!(name.starts_with("handoff-"), "wrong handoff name");
    let dir = parent.join(name);
    ensure!(
        dir.symlink_metadata()?.is_dir(),
        "handoff directory required"
    );
    let result = read(&dir, "result.json")?;
    let printed: Value = serde_json::from_str(&format!("{{{}", single(log, "{")?))?;
    let cleanup = read(&dir, "cleanup.json")?;
    let mut scenario = read(&dir, "scenario.json")?;
    ensure!(
        scenario.is_object() && scenario.get("cleanup").is_none(),
        "invalid scenario"
    );
    scenario["cleanup"] = cleanup.clone();
    ensure!(
        printed == result
            && scenario == result
            && result["schema"] == 1
            && result["suite"] == "handoff"
            && result["passed"] == true
            && result.get("error") == Some(&Value::Null)
            && number(&result, "elapsed_ms")? <= move_ms
            && cleanup["owner_lost"] == false
            && cleanup["children_remaining"] == 0
            && cleanup["worker_status"] == "exit status: 0"
            && cleanup["scratch_removed"] == true
            && cleanup["reaped"] == json!([]),
        "handoff or cleanup failed"
    );
    let proof = &result["evidence"];
    let id = proof["id"].as_str().context("handoff id")?;
    ensure!(
        id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid id"
    );
    let events = history(&dir)?;
    ensure!(
        events.len() == 15
            && events[0]["event"] == *source
            && number(&events[14], "us")? / 1000 <= number(&result, "elapsed_ms")?,
        "handoff source or history changed"
    );
    let e = |i: usize| &events[i]["event"];
    let image = e(3)["image"].as_str().context("missing handoff image")?;
    ensure!(
        image.len() == 64
            && image.bytes().all(|b| b.is_ascii_hexdigit())
            && proof["scope"]
                == "one local emulated board, volatile Buildroot, no persistent volumes"
            && e(6)["login"]
                == r##"CC console API saw buildroot handle 0 prompt "# " and guest completed console probe "agentos-net-roundtrip""##,
        "invalid handoff configuration or login"
    );
    let stop = number(e(11), "stop_to_running_ms")?;
    let payload = number(e(12), "request_to_payload_ms")?;
    ensure!(
        stop <= payload
            && payload <= number(&result, "elapsed_ms")?
            && e(9)["migration"]["ram"]["transferred"] == e(11)["bytes"],
        "inconsistent handoff timing or byte count"
    );
    ensure!(
        e(3)["instance"] == id
            && e(1)["launch"] == "build"
            && e(2)["passed"] == "build"
            && e(4)["launch"] == "network"
            && e(5)["launch"] == "source"
            && e(7)["launch"] == "target"
            && e(3)["qemu"]
                .as_str()
                .is_some_and(|s| s.starts_with("QEMU emulator version 10.2.1 "))
            && e(6)["owner"] == "source"
            && e(6)["epoch"] == 1
            && e(8) == &json!({"epoch":1,"owner":"source","phase":"frozen"})
            && e(9)["phase"] == "source-reaped"
            && e(9).get("owner") == Some(&Value::Null)
            && e(9)["migration"]["status"] == "completed"
            && read(&dir, "fence.json")? == json!({"source_reaped":true})
            && e(10) == &json!({"epoch":2,"owner":"target","phase":"commit"})
            && *e(11) == proof["transfer"]
            && number(e(11), "bytes")? > 0,
        "handoff ordering or transfer mismatch"
    );
    let before = handoff::witness(&text(&dir, "before.console")?, &format!("before-{id}"))?;
    let after = handoff::witness(&text(&dir, "after.console")?, &format!("after-{id}"))?;
    ensure!(
        before.0 == after.0
            && before.1 <= after.1
            && proof["shell"] == before.0
            && proof["time"] == json!([before.1, after.1]),
        "shell or clock changed"
    );
    let writes = text(&dir, "writes.console")?;
    let count = number(e(13), "volatile_writes")?;
    ensure!(
        (2..120).contains(&count)
            && writes
                .lines()
                .filter_map(|l| l.trim().parse::<u64>().ok())
                .eq(0..count),
        "writer sequence"
    );
    let hash = format!("{:x}", Sha256::digest(id.repeat(1024).as_bytes()));
    ordered(
        &text(&dir, "payload.console")?,
        &[&format!("{hash}  /tmp/data"), "transfer-done"],
    )?;
    ensure!(
        text(&dir, "request.http")? == format!("GET /{id} HTTP/1.1\r\nHost: 10.0.2.100\r\nUser-Agent: Wget\r\nConnection: close\r\n\r\n")
            && e(14)["sha256"] == hash
            && e(14)["http_bytes"] == 16384,
        "payload mismatch"
    );
    Ok(
        json!({"id":id,"image_sha256":image,"bytes":e(11)["bytes"],"writes":count,
        "stop_to_running_ms":stop,"request_to_payload_ms":payload}),
    )
}

fn step(rows: &[Value], name: &str, command: &str) -> Result<u64> {
    let ms = number(&rows[1]["event"], "elapsed_ms")?;
    ensure!(
        rows[0]["event"] == json!({"launch":name,"command":command})
            && rows[1]["event"] == json!({"passed":name,"elapsed_ms":ms}),
        "expected {name}"
    );
    let delta = (number(&rows[1], "us")? - number(&rows[0], "us")?) / 1000;
    ensure!(
        ms > 0 && ms <= 1_800_000 && delta.abs_diff(ms) <= 1000,
        "inconsistent {name} timing"
    );
    Ok(ms)
}

fn complete(result: &Value, cycles: usize, start_last: u64, end: u64) -> Result<bool> {
    let ms = number(result, "elapsed_ms")?;
    Ok(result["schema"] == 1
        && result["suite"] == "soak"
        && result["passed"] == true
        && result.get("error") == Some(&Value::Null)
        && result["evidence"]["scope"] == "24h repeated boots and transfers"
        && result["evidence"]["cycles"] == cycles
        && cycles > 0
        && start_last < DAY_MS * 1000
        && end >= DAY_MS * 1000
        && ms >= end / 1000
        && ms - end / 1000 <= 1000)
}

// Mixed and transfer logs come from different guests. Bind the former
// to its own boot record, serial bytes and authenticated checks.
#[derive(Default)]
struct Boots {
    stems: HashSet<String>,
    sessions: HashSet<String>,
    profile: Option<Value>,
}

fn ordered(log: &str, markers: &[&str]) -> Result<()> {
    let mut next = markers.iter();
    for line in log.lines().filter(|line| markers.contains(line)) {
        let expected = next.next().context("extra assertion")?;
        ensure!(line == *expected, "expected {expected}, saw {line}");
    }
    if let Some(missing) = next.next() {
        bail!("missing {missing}");
    }
    Ok(())
}

impl Boots {
    fn session(&mut self, dir: &Path, head: &str, port: u16) -> Result<Value> {
        let label = single(
            head,
            "[xtask:test] ubuntu-live-aarch64 functional SSH evidence: ",
        )?;
        let id = Path::new(label)
            .file_name()
            .and_then(|s| s.to_str())
            .context("SSH session id")?;
        ensure!(
            id.strip_prefix("guest-session-")
                .is_some_and(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
                && self.sessions.insert(id.to_owned()),
            "invalid or repeated SSH session"
        );
        let session = dir.parent().context("missing evidence directory")?.join(id);
        ensure!(
            session.symlink_metadata()?.is_dir(),
            "redirected SSH session"
        );
        ensure!(
            text(&session, "profile.txt")?
                == format!("profile=ubuntu-live-aarch64\nport={port}\naccount=ubuntu\n")
                && text(&session, "result.txt")? == "PASS\n",
            "SSH profile or result mismatch"
        );
        let transcript = text(&session, "terminal.log")?;
        let prefix = format!("agentos-{id}-");
        ensure!(
            transcript
                .lines()
                .filter_map(|l| l.strip_prefix(&prefix))
                .eq([
                    "ready",
                    "terminal",
                    "identity",
                    "files-processes",
                    "network",
                    "packages"
                ]),
            "SSH terminal sequence mismatch"
        );
        Ok(json!({"id":id,"terminal_sha256":format!("{:x}",Sha256::digest(transcript.as_bytes()))}))
    }

    fn check(
        &mut self,
        dir: &Path,
        log: &str,
        first: &Value,
        mixed_ms: u64,
        port: u16,
    ) -> Result<Value> {
        let (head, body) = log
            .split_once("\n=== Serial output ===\n")
            .context("missing serial capture")?;
        let pid = single(head, "[xtask:test] QEMU pid=")?.parse::<u32>()?;
        ensure!(
            !log.lines().any(|l| l.starts_with("FAIL [board=")
                || (l.starts_with("[xtask:test] ") && l.contains("FAIL"))),
            "mixed failure recorded"
        );
        let session = self.session(dir, head, port)?;
        ensure!(pid > 1, "invalid QEMU pid");
        let record = single(head, "[xtask:test] Authenticated boot timing: ")?;
        let (time, path) = record
            .strip_suffix(')')
            .and_then(|s| s.split_once(" ms ("))
            .context("bad boot timing")?;
        let ms = time.parse::<u64>()?;
        ensure!(ms > 0 && ms <= mixed_ms, "boot timing outside mixed run");
        ordered(
            head,
            &[
                &format!("[xtask:test] profile SSH forward: ubuntu@127.0.0.1:{port} -> :22"),
                &format!("[xtask:test] QEMU pid={pid}"),
                r#"[xtask:test] ubuntu-live-aarch64 SSH remote exec uname -s: status=exit status: 0 stdout="Linux\n" stderr="""#,
                "[xtask:test] ubuntu-live-aarch64 SSH terminal: PASS",
                "[xtask:test] ubuntu-live-aarch64 SSH identity: PASS",
                "[xtask:test] ubuntu-live-aarch64 SSH files-processes: PASS",
                "[xtask:test] ubuntu-live-aarch64 SSH network: PASS",
                "[xtask:test] ubuntu-live-aarch64 SSH packages: PASS",
                "[xtask:test] native NIC exchange 2 and live guest ping round 1 verified",
                "[xtask:test] native NIC exchange 3 and live guest ping round 2 verified",
                "[xtask:test] native NIC exchange 4 and live guest ping round 3 verified",
                &format!("[xtask:test] Authenticated boot timing: {record}"),
            ],
        )?;
        // Recorded absolute paths are labels only. Resolve a single
        // basename in the retained build's tmp directory.
        let suffix = ".boot-timing.json";
        let base = path.strip_suffix(suffix).context("bad timing extension")?;
        let stem = Path::new(base)
            .file_name()
            .and_then(|x| x.to_str())
            .context("missing boot id")?;
        ensure!(
            stem.strip_prefix("agentos-qemu-")
                .is_some_and(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
                && self.stems.insert(stem.to_owned()),
            "invalid or repeated boot id"
        );
        let tmp = dir
            .parent()
            .and_then(Path::parent)
            .context("missing build directory")?
            .join("tmp");
        ensure!(
            tmp.symlink_metadata()?.is_dir(),
            "redirected boot directory"
        );
        let timing = read(&tmp, &format!("{stem}{suffix}"))?;
        ensure!(
            timing["schema"] == "agentos.guest_boot_timing.v2"
                && timing["agentos_revision"] == first["revision"]
                && timing["source_tree_clean"] == (first["changes"] == "")
                && timing["board"] == "qemu_virt_aarch64"
                && timing["profile"] == "ubuntu-live-aarch64"
                && timing["status"] == "ssh_authenticated"
                && timing["qualification_status"] == "passed"
                && timing["persistent_second_boot"] == false
                && timing["elapsed_ms"] == ms
                && timing["serial_log"] == format!("{base}.log"),
            "inconsistent authenticated boot"
        );
        let mut profile = json!({"ssh_port":port});
        for key in [
            "agentos_image_sha256",
            "guest_bundle_sha256",
            "qemu_config_sha256",
        ] {
            let pin = timing[key].as_str().context("missing boot hash")?;
            ensure!(
                pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()),
                "invalid boot hash"
            );
            profile[key] = json!(pin);
        }
        ensure!(
            self.profile.get_or_insert(profile.clone()) == &profile,
            "mixed boot artifacts or port"
        );
        let serial = text(&tmp, &format!("{stem}.log"))?;
        ensure!(
            body.strip_prefix(&serial).is_some_and(
                |tail| tail.starts_with(&format!("=====================\n\n{MIXED}\n"))
            ) && !serial.contains("[native-rust] FAIL"),
            "inconsistent native serial capture"
        );
        // Root and the native workload print independently.
        ensure!(
            serial
                .lines()
                .filter(|s| *s == "agentOS boot complete")
                .count()
                == 1,
            "missing or duplicate root completion"
        );
        ordered(
            &serial,
            &[
                "[native-rust] PASS: isolated network queues, NIC ARP replies, persistent wakeups",
                "[native-rust] PASS: async tasks, poll budgets, capacity, cancellation",
                "[native-rust] PASS: alloc Vec, alignment, exhaustion, heap reuse",
                "[native-rust] PASS: IPC version, all 120 MRs, invalid requests, recovery",
            ],
        )?;
        Ok(
            json!({"boot_id":stem,"session":session,"qemu_pid":pid,"authenticated_ms":ms,
            "serial_sha256":format!("{:x}",Sha256::digest(serial.as_bytes()))}),
        )
    }
}

fn replay(dir: &Path, revision: &str) -> Result<Value> {
    ensure!(
        revision.len() == 40 && revision.bytes().all(|b| b.is_ascii_hexdigit()),
        "expected full revision"
    );
    let rows = history(dir)?;
    let first = &rows.first().context("missing source")?["event"];
    let source_ok = first["revision"] == revision && first["changes"] == "";
    let steps = &rows[1..];
    let mut pairs = vec![];
    let mut ids = HashSet::new();
    let mut logs = HashSet::new();
    let mut boots = Boots::default();
    let mut image = None;
    let mut last = 0;
    let mut end = 0;
    for (i, chunk) in steps.chunks_exact(4).enumerate() {
        let context = || format!("cycle {i}");
        let mixed = format!("mixed-{i}");
        let moved = format!("move-{i}");
        let mixed_ms = step(
            chunk,
            &mixed,
            r#""make" "test-native-with-guest" "QEMU_TEST_TIMEOUT=1200""#,
        )?;
        let move_ms = step(&chunk[2..], &moved, r#""make" "qualification-handoff""#)?;
        last = number(&chunk[0], "us")?;
        ensure!(
            last - end <= 1_000_000
                && number(&chunk[2], "us")? - number(&chunk[1], "us")? <= 1_000_000,
            "unaccounted gap at cycle {i}"
        );
        end = number(&chunk[3], "us")?;
        let log = text(dir, &format!("{mixed}.log"))?;
        let port=single(&log,"cargo xtask qemu-test --board qemu_virt_aarch64 --guest-os ubuntu-live --assert-live --assert-native-guest --timeout-secs 1200 --ssh-port ")?;
        ensure!(
            port.parse::<u16>()? > 0
                && single(&log, "PASS [board=")? == &MIXED["PASS [board=".len()..]
                && logs.insert(Sha256::digest(log.as_bytes())),
            "missing or duplicate mixed proof in {mixed}"
        );
        let boot = boots
            .check(dir, &log, first, mixed_ms, port.parse()?)
            .with_context(context)?;
        let mut sample = transfer(
            dir.parent().context("missing parent")?,
            &text(dir, &format!("{moved}.log"))?,
            first,
            move_ms,
        )
        .with_context(context)?;
        ensure!(ids.insert(sample["id"].clone()), "repeated workload at {i}");
        ensure!(
            image.get_or_insert(sample["image_sha256"].clone()) == &sample["image_sha256"],
            "handoff image changed at {i}"
        );
        sample["boot"] = boot;
        sample["mixed_ms"] = json!(mixed_ms);
        sample["move_ms"] = json!(move_ms);
        pairs.push(sample);
    }
    let result = if dir.join("result.json").try_exists()? {
        Some(read(dir, "result.json")?)
    } else {
        None
    };
    let passed = match &result {
        Some(r) => source_ok && steps.len() % 4 == 0 && complete(r, pairs.len(), last, end)?,
        None => false,
    };
    Ok(
        json!({"passed":passed,"revision":first["revision"],"clean_source_match":source_ok,
       "terminal":result.is_some(),"result":result,"complete_cycles":pairs.len(),"partial_events":steps.len()%4,
       "last_complete_us":end,"boot_profile":boots.profile,"samples":pairs}),
    )
}

pub fn check_soak(dir: &Path, revision: &str) -> Result<()> {
    match replay(dir, revision) {
        Ok(report) => {
            println!("{report}");
            ensure!(report["passed"] == true, "soak incomplete or failed");
            Ok(())
        }
        Err(err) => {
            println!("{}", json!({"passed":false,"error":format!("{err:#}")}));
            Err(err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_alone_does_not_pass() -> Result<()> {
        let end = DAY_MS * 1000;
        let mut result = json!({"schema":1,"suite":"soak","passed":true,"error":null,"elapsed_ms":DAY_MS,
            "evidence":{"cycles":83,"scope":"24h repeated boots and transfers"}});
        assert!(complete(&result, 83, end - 1, end)?);
        assert!(!complete(&result, 83, end - 1, end - 1)?);
        assert!(!complete(&result, 83, end, end + 1)?);
        assert!(!complete(&result, 82, end - 1, end)?);
        result["passed"] = json!(false);
        assert!(!complete(&result, 83, end - 1, end)?);
        Ok(())
    }

    #[test]
    fn require_each_mixed_assertion_once_in_order() {
        let markers = ["identity", "network", "packages"];
        assert!(ordered("noise\nidentity\nnoise\nnetwork\npackages\n", &markers).is_ok());
        for log in [
            "identity\npackages",
            "identity\npackages\nnetwork",
            "identity\nnetwork\nnetwork\npackages",
            "identity\nnetwork\npackages\nidentity",
        ] {
            assert!(ordered(log, &markers).is_err());
        }
    }

    #[test]
    fn bind_terminal_to_unique_local_session() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let dir = tmp.path().join("soak-test");
        let session = tmp.path().join("guest-session-123abc");
        fs::create_dir(&session)?;
        let label =
            "[xtask:test] ubuntu-live-aarch64 functional SSH evidence: /old/guest-session-123abc";
        fs::write(
            session.join("profile.txt"),
            "profile=ubuntu-live-aarch64\nport=2000\naccount=ubuntu\n",
        )?;
        fs::write(session.join("result.txt"), "PASS\n")?;
        let terminal = session.join("terminal.log");
        let transcript = [
            "ready",
            "terminal",
            "identity",
            "files-processes",
            "network",
            "packages",
        ]
        .map(|s| format!("agentos-guest-session-123abc-{s}\r\n"))
        .concat();
        fs::write(&terminal, &transcript)?;
        let mut boots = Boots::default();
        assert_eq!(
            boots.session(&dir, label, 2000)?["id"],
            "guest-session-123abc"
        );
        assert!(boots.session(&dir, label, 2000).is_err());
        assert!(Boots::default().session(&dir, label, 2222).is_err());
        for altered in [
            transcript.replace("network", "identity"),
            transcript.replace("123abc", "abcdef"),
        ] {
            fs::write(&terminal, altered)?;
            assert!(Boots::default().session(&dir, label, 2000).is_err());
        }
        Ok(())
    }

    #[test]
    fn ordered_step_and_matching_clock_required() -> Result<()> {
        let mut rows = [
            json!({"event":{"launch":"mixed-3","command":"run"},"us":1}),
            json!({"event":{"passed":"mixed-3","elapsed_ms":6500},"us":6500001}),
        ];
        assert_eq!(step(&rows, "mixed-3", "run")?, 6500);
        assert!(step(&rows, "mixed-2", "run").is_err());
        assert!(step(&rows, "mixed-3", "other").is_err());
        rows[1]["event"]["failed"] = json!(true);
        assert!(step(&rows, "mixed-3", "run").is_err());
        rows[1]["event"].as_object_mut().unwrap().remove("failed");
        rows[1]["us"] = json!(10000000);
        assert!(step(&rows, "mixed-3", "run").is_err());
        Ok(())
    }

    #[test]
    fn incomplete_or_torn_log_cannot_pass() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("events.jsonl");
        let rev = "a".repeat(40);
        let first = json!({"us":5,"event":{"revision":rev,"changes":""}});
        fs::write(&path, format!("{first}\n"))?;
        let report = replay(tmp.path(), &rev)?;
        assert_eq!(report["passed"], false);
        assert_eq!(report["terminal"], false);
        fs::write(&path, format!("{first}\n{{"))?;
        assert!(replay(tmp.path(), &rev).is_err());
        fs::write(&path, format!("{first}\n{}\n", json!({"us":4,"event":{}})))?;
        assert!(replay(tmp.path(), &rev).is_err());
        Ok(())
    }
}

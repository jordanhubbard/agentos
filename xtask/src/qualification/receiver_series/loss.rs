// The run is expected to fail. Accept only the staged double-loss trace.
use super::ownership::{digest, pid};
use super::*;
use std::io::Read;

fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    File::open(path)?.take(limit + 1).read_to_end(&mut data)?;
    ensure!(data.len() as u64 <= limit, "oversize failure record");
    Ok(data)
}

pub fn check_fp_loss(dir: &Path) -> Result<()> {
    let result: Value = serde_json::from_slice(&bounded(&dir.join("result.json"), 65536)?)?;
    let cleanup = &result["cleanup"];
    ensure!(
        result["schema"] == 1
            && result["suite"] == "checkpoint-fp-move"
            && result["passed"] == false
            && result["error"] == "both receivers reaped, staged owner retained"
            && result.get("evidence") == Some(&Value::Null)
            && cleanup["worker_status"] == "exit status: 1"
            && cleanup["children_remaining"] == 0
            && cleanup["owner_lost"] == false
            && cleanup["scratch_removed"] == true
            && cleanup["reaped"] == json!([]),
        "wrong failure or incomplete cleanup"
    );
    let bytes = bounded(&dir.join("events.jsonl"), 8 << 20)?;
    let entries = std::str::from_utf8(&bytes)?
        .lines()
        .map(|line| Ok(serde_json::from_str::<Value>(line)?))
        .collect::<Result<Vec<_>>>()?;
    let log = String::from_utf8(bounded(&dir.join("primary/target.log"), 4096)?)?;
    let report = verify(&entries, &log)?;
    println!("{report}");
    Ok(())
}

fn verify(entries: &[Value], log: &str) -> Result<Value> {
    ensure!(
        log.lines().eq([
            "write failed: Operation not permitted",
            "read failed: Input/output error"
        ]),
        "missing primary write denial or read failure"
    );
    let mut steps = entries.iter().map(|e| &e["event"]).filter(|v| {
        v.get("storage_provider_reaped").is_some()
            || matches!(
                v["phase"].as_str(),
                Some(
                    "reserved-pair"
                        | "storage-revoked"
                        | "qemu-write-denied"
                        | "source-reaped"
                        | "staged"
                        | "fp-verified"
                        | "receiver-storage-lost"
                        | "receiver-lost"
                        | "fp-fence-verified"
                        | "reserved-receiver-lost"
                        | "receiver-replaced"
                        | "commit"
                        | "destination-writer"
                        | "dispatch-intent"
                        | "standby-linked"
                        | "dispatched"
                        | "application-receipt"
                        | "destination-revoked"
                )
            )
    });
    let mut next = |name: &str| -> Result<&Value> {
        let v = steps.next().context("incomplete failure sequence")?;
        ensure!(
            if name == "exit" {
                v.get("storage_provider_reaped").is_some() && v.get("phase").is_none()
            } else {
                v["phase"] == name && v.get("storage_provider_reaped").is_none()
            },
            "expected {name}"
        );
        Ok(v)
    };
    let pair = next("reserved-pair")?;
    let instance = &pair["instance"];
    let providers = pair["providers"].as_array().context("no providers")?;
    ensure!(
        providers.len() == 2
            && pair["slot"] == 3
            && instance
                .as_str()
                .is_some_and(|v| v.len() == 16 && v.bytes().all(|b| b.is_ascii_hexdigit())),
        "invalid reservation"
    );
    let storage = next("storage-revoked")?;
    let disk = digest(&storage["disk"])?;
    let source = next("qemu-write-denied")?;
    ensure!(
        source["stage"] == "source-revoked"
            && source["disk"] == disk
            && source["pid"] == storage["source_pid"],
        "wrong source"
    );
    let source_provider = next("exit")?;
    let mut ids = BTreeSet::new();
    for id in [
        &pair["primary"],
        &pair["spare"],
        &providers[0],
        &providers[1],
        &source["pid"],
        &source_provider["storage_provider_reaped"],
    ] {
        ensure!(ids.insert(pid(id)?), "reused process identity");
    }
    next("source-reaped")?;
    let cut = digest(&next("staged")?["cut"])?;
    ensure!(next("fp-verified")?["accepted"] == true, "missing import");
    let denied = next("qemu-write-denied")?;
    ensure!(
        denied["stage"] == "target-lost"
            && denied["disk"] == disk
            && denied["pid"] == pair["primary"]
            && next("exit")?["storage_provider_reaped"] == providers[0],
        "wrong lost provider"
    );
    let read = next("receiver-storage-lost")?;
    ensure!(
        read["paused"] == true
            && read["read_errno"] == "EIO"
            && read["offset"] == 1048576
            && read["bytes"] == 4096
            && read["disk"] == disk
            && read["cut"] == cut
            && read["pid"] == pair["primary"]
            && read["provider"] == providers[0],
        "unconfirmed disk failure"
    );
    let primary = next("receiver-lost")?;
    ensure!(
        primary["pid"] == pair["primary"]
            && primary["provider"] == providers[0]
            && primary["cut"] == cut
            && primary["reaped"] == true
            && primary["mode"] == "replace-storage-lost",
        "unconfirmed primary exit"
    );
    for i in 0..2 {
        if i == 1 {
            ensure!(
                next("exit")?["storage_provider_reaped"] == providers[1],
                "wrong spare provider"
            );
        }
        let fence = next("fp-fence-verified")?;
        ensure!(
            fence["cut"] == cut && fence["spare_reserved"] == true,
            "changed fence"
        );
    }
    let spare = next("reserved-receiver-lost")?;
    ensure!(
        spare["pid"] == pair["spare"]
            && spare["provider"] == providers[1]
            && spare["cut"] == cut
            && spare["reaped"] == true
            && spare["owner"] == "staged-1"
            && spare["slot"] == 3
            && steps.next().is_none(),
        "unsafe terminal state"
    );

    let mut window = transactions::Window::new(true);
    let mut reservation = transactions::Reservation::default();
    let identity = json!({"instance":instance, "replacement":{"old_pid":pair["primary"],
        "pid":pair["spare"],"old_provider":providers[0],"provider":providers[1]}});
    let mut reserved = false;
    let mut count = 0;
    let startup = [
        (Value::Null, "source-1", "SUCCESS"),
        (Value::Null, "duplicate", "FAILURE"),
        (json!("source-1"), "running-1", "SUCCESS"),
        (json!("running-1"), "admitted-1", "SUCCESS"),
    ];
    let mut last = 0;
    let mut ended = false;
    for entry in entries {
        let v = &entry["event"];
        let us = entry["us"].as_u64().context("missing timestamp")?;
        ensure!(us >= last && !ended, "out of order failure history");
        last = us;
        if v.get("transaction").is_some() {
            if let Some((from, to, result)) = startup.get(count) {
                ensure!(
                    v.get("from") == Some(from) && v["to"] == *to && v["result"] == *result,
                    "invalid initial claim"
                );
            }
            count += 1;
            ensure!(
                v["actor"] == "controller"
                    && v["instance"] == *instance
                    && v["transaction"] == format!("txn-{count}")
                    && v.get("phase").is_none(),
                "wrong quorum actor"
            );
        }
        if !reserved {
            reservation.observe(v, &identity)?;
            reserved = v["phase"] == "reserved-pair";
        }
        if v["phase"] == "storage-revoked" {
            ensure!(
                reserved && count == 7,
                "missing reservation before source revocation"
            );
        }
        window.observe(entry, instance)?;
        match v["phase"].as_str() {
            Some("receiver-lost") => window.begin_fence()?,
            Some("fp-fence-verified") => window.end_fence()?,
            Some("reserved-receiver-lost") => {
                ensure!(count == 16, "unexpected transaction count");
                ended = true;
            }
            _ if v.get("storage_provider_reaped") == Some(&providers[1]) => window.begin_fence()?,
            _ => {}
        }
    }
    Ok(
        json!({"instance":instance,"cut":cut,"storage_first":true,"owner":"staged-1","dispatched":false}),
    )
}

// Adjacent controller observations only. The application clock starts
// before storage revocation and remains the sole deadline authority.
const PHASES: [&str; 14] = [
    "storage-revoked",
    "rescue-ready",
    "source-reaped",
    "staged",
    "fp-verified",
    "receiver-storage-lost",
    "receiver-lost",
    "receiver-replaced",
    "fp-verified",
    "receiver-scan",
    "commit",
    "destination-writer",
    "dispatched",
    "application-receipt",
];

#[derive(Default)]
pub(super) struct Timeline(Vec<u64>);

impl Timeline {
    pub(super) fn observe(&mut self, phase: &str, entry: &Value) -> Result<()> {
        if !PHASES.contains(&phase) {
            return Ok(());
        }
        ensure!(
            PHASES.get(self.0.len()) == Some(&phase),
            "unexpected storage recovery phase {phase}"
        );
        let us = entry["us"].as_u64().context("missing recovery timestamp")?;
        ensure!(
            self.0.last().is_none_or(|t| us > *t),
            "nonmonotonic recovery timestamp"
        );
        self.0.push(us);
        Ok(())
    }

    pub(super) fn report(&self) -> Result<Value> {
        ensure!(self.0.len() == PHASES.len(), "incomplete recovery timeline");
        let mut intervals = Vec::new();
        let mut total = 0;
        for (i, t) in self.0.windows(2).enumerate() {
            let delta = t[1] - t[0];
            intervals.push(json!({"from":PHASES[i],"to":PHASES[i+1],"us":delta}));
            total += delta;
        }
        ensure!(
            total == self.0[PHASES.len() - 1] - self.0[0],
            "inconsistent recovery window"
        );
        Ok(json!({"marker_window_us":total,"intervals":intervals}))
    }
}

#[test]
fn timing_requires_both_imports_and_positive_intervals() -> Result<()> {
    let mut t = Timeline::default();
    assert!(t.observe(PHASES[0], &Value::Null).is_err());
    for (i, phase) in PHASES.iter().enumerate() {
        assert!(t.report().is_err());
        if i > 0 {
            assert!(t.observe(phase, &json!({"us":(i-1)*10})).is_err());
        }
        if *phase == "fp-verified" {
            assert!(t.observe(PHASES[i + 1], &json!({"us":i*10})).is_err());
        }
        t.observe(phase, &json!({"us":i*10}))?;
    }
    let report = t.report()?;
    assert_eq!(report["marker_window_us"], 130);
    assert_eq!(report["intervals"][12]["us"], 10);
    assert!(t
        .observe("application-receipt", &json!({"us":500}))
        .is_err());
    Ok(())
}

// The live relay validates the TCP sequence space before emitting
// download_tail. Replay only the aggregate host clock observations.
pub(super) fn relay(e: &Value, event: &Value) -> Result<Value> {
    let r = &e["relay"];
    let time = |v: &Value, k: &str| v[k].as_u64().with_context(|| format!("missing relay {k}"));
    let add = |a: u64, b: u64| a.checked_add(b).context("relay time overflow");
    let t = &r["intervals_us"];
    let tail = &t["download_tail"];
    let submit = time(r, "submit_us")?;
    let submitted = time(r, "submitted_us")?;
    let receipt = time(e, "application_us")?;
    ensure!(
        ["submit_us", "submitted_us", "intervals_us"]
            .iter()
            .all(|k| r[*k] == event[*k])
            && submit / 1000 >= time(&e["execution"], "dispatch_ms")?
            && submit <= submitted
            && submitted <= receipt,
        "inconsistent storage recovery relay"
    );
    let first = add(submit, time(t, "submit_to_data")?)?;
    let last = add(first, time(t, "data_span")?)?;
    let ack = add(last, time(tail, "last_to_ack")?)?;
    let fin = add(ack, time(tail, "ack_to_fin")?)?;
    let syn = add(fin, time(tail, "fin_to_syn")?)?;
    let request = add(syn, time(t, "syn_to_request")?)?;
    let reply = add(request, time(t, "request_to_reply")?)?;
    ensure!(
        syn - last == time(t, "last_data_to_syn")?
            && add(first, time(t, "first_data_to_ack")?)? <= ack
            && (request..=reply).contains(&receipt),
        "invalid storage recovery TCP timing"
    );
    Ok(
        json!({"submit_to_callback_us":receipt-submit,"request_to_callback_us":receipt-request,
        "intervals_us":t}),
    )
}

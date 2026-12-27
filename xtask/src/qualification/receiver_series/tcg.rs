// SPDX-License-Identifier: BSD-2-Clause
//! Match the recorded machine and workload before comparing receiver configurations.
use super::*;

// live_accelerator checks the unique board prefix through -smp. Match the
// entire remainder independently of the launcher. Only the two run-specific
// directories can vary. Never execute or shell-parse recorded commands.
pub(super) fn check_launches(entries: &[Value]) -> Result<()> {
    let mut roots = None;
    for (role, ram, link, disk) in [
        ("source", "source", "source", "drive"),
        ("target", "receiver", "standby", "standby"),
    ] {
        let command = entries
            .iter()
            .map(|r| &r["event"])
            .find(|e| e["launch"] == role)
            .and_then(|e| e["command"].as_str())
            .context("missing QEMU command")?;
        let (_, tail) = command
            .split_once(r#""-smp" "1" "#)
            .context("missing vCPU count")?;
        let root = |marker: &str, name: &str| -> Result<&str> {
            let (_, path) = tail.split_once(marker).context("missing launch path")?;
            let (file, _) = path.split_once('"').context("unterminated launch path")?;
            let dir = file
                .strip_suffix(name)
                .context("unexpected launch filename")?;
            ensure!(
                dir.starts_with('/')
                    && !dir.contains([',', '\\'])
                    && !dir.chars().any(char::is_control)
                    && !dir.split('/').any(|part| matches!(part, "." | "..")),
                "ambiguous launch directory"
            );
            Ok(dir)
        };
        let tmp = root("mem-path=", &format!("/{ram}.memory"))?;
        let log = root(r#""-serial" "file:"#, &format!("/{role}.serial"))?;
        ensure!(
            *roots.get_or_insert((tmp, log)) == (tmp, log),
            "different board directories"
        );
        let expected = format!(
            concat!(
                r#""-m" "2G" "-display" "none" "-monitor" "none" "-no-reboot" "#,
                r#""-object" "memory-backend-file,id={ram},size=2G,share=on,mem-path={tmp}/{ram}.memory" "#,
                r#""-machine" "memory-backend={ram}" "-serial" "file:{log}/{role}.serial" "#,
                r#""-qmp" "unix:{tmp}/{role}.qmp,server=on,wait=off" "-global" "virtio-mmio.force-legacy=off" "#,
                r#""-chardev" "socket,id=cc_pd_char,path={tmp}/{role}.cc,server=on,wait=off" "#,
                r#""-device" "virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0" "#,
                r#""-device" "virtserialport,bus=vser0.0,chardev=cc_pd_char,name=cc.0,nr=1" "#,
                r#""-device" "loader,file=_build/qemu_virt_aarch64/loader.elf,cpu-num=0" "#,
                r#""-device" "loader,file=_build/qemu_virt_aarch64/agentos.img,addr=0x48000000" "#,
                r#""-device" "virtio-net-device,netdev=net0,bus=virtio-mmio-bus.16,mac=02:00:00:00:00:01,ctrl_vq=off,mq=off" "#,
                r#""-netdev" "stream,id=net0,server=off,addr.type=unix,addr.path={tmp}/{link}" "#,
                r#""-readconfig" "{tmp}/{disk}.cfg" "-device" "virtio-blk-device,drive=hd0,write-cache=off,bus=virtio-mmio-bus.8""#
            ),
            ram = ram,
            tmp = tmp,
            log = log,
            role = role,
            link = link,
            disk = disk
        );
        ensure!(tail == expected, "different {role} QEMU configuration");
    }
    Ok(())
}

#[test]
fn match_both_device_layouts() -> Result<()> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec24/guest-period/b1/guest/events.jsonl");
    let mut entries = fs::read_to_string(path)?
        .lines()
        .map(serde_json::from_str)
        .collect::<serde_json::Result<Vec<Value>>>()?;
    check_launches(&entries)?;
    for role in ["source", "target"] {
        let i = entries
            .iter()
            .position(|r| r["event"]["launch"] == role)
            .unwrap();
        let original = entries[i]["event"]["command"].as_str().unwrap().to_owned();
        for changed in [
            original.replace("bus.16", "bus.15"),
            original.replace("share=on", "share=off"),
            original.replace("mem-path=/", "mem-path=/other/"),
            original.replace("write-cache=off", "write-cache=on"),
            original.replace(".cfg", ".alt"),
            format!(r#"{original} "-device" "virtio-rng-device""#),
            format!(r#"{original} "-machine" "secure=on""#),
        ] {
            entries[i]["event"]["command"] = json!(changed);
            assert!(
                check_launches(&entries).is_err(),
                "{role} accepted {changed}"
            );
        }
        entries[i]["event"]["command"] = json!(original);
    }
    Ok(())
}

pub(super) fn machine(entries: &[Value], row: &Value) -> Result<Value> {
    let one = |key: &str| -> Result<&Value> {
        let mut found = entries
            .iter()
            .map(|entry| &entry["event"])
            .filter(|v| v.get(key).is_some());
        let event = found
            .next()
            .with_context(|| format!("missing machine field {key}"))?;
        ensure!(found.next().is_none(), "duplicate machine field {key}");
        Ok(event)
    };
    let source = one("image")?;
    let target = one("receiver_image")?;
    // The package contains per-instance register data. Only the compiled
    // probe, before that data is added, should be identical across runs.
    let probe = one("elf")?;
    ensure!(
        source["instance"] == row["instance"]
            && target["execute"] == true
            && probe["phase"] == "fp-armed",
        "unattributed machine evidence"
    );
    let qemu = source["qemu"]
        .as_str()
        .filter(|s| s.starts_with("QEMU emulator version "))
        .context("missing QEMU version")?;
    Ok(json!({
        "source":ownership::digest(&source["image"])?,
        "receiver":ownership::digest(&target["receiver_image"])?,
        "probe":ownership::digest(&probe["elf"])?,
        "qemu":qemu
    }))
}

pub(super) fn comparison(
    control: &[Value],
    candidate: &[Value],
    mode: Comparison,
) -> Result<Value> {
    ensure!(
        control.len() == 3 && candidate.len() == 3,
        "incomplete receiver comparison"
    );
    let mut pairs = Vec::new();
    for ((a, b), order) in control
        .iter()
        .zip(candidate)
        .zip(["storage", "network", "storage"])
    {
        if mode == Comparison::Block50 {
            ensure!(
                a["receiver_period"] == "seven-net20-guest36"
                    && b["receiver_period"] == "seven-net20-guest36-blk50"
                    && a["source_period"] == "live-100"
                    && b["source_period"] == "live-100"
                    && a["live"]["receiver_accel"] == "tcg"
                    && b["live"]["receiver_accel"] == "tcg",
                "expected default TCG guest36 and block50 receivers"
            );
            ensure!(
                a["machine"]["receiver"] != b["machine"]["receiver"]
                    && ["source", "probe", "qemu"].iter().all(|&field| {
                        a["machine"][field].is_string()
                            && a["machine"][field] == b["machine"][field]
                    }),
                "block comparison must change only the receiver image"
            );
        } else {
            ensure!(
                a["live"]["receiver_accel"] == "tcg"
                    && b["live"]["receiver_accel"] == "tcg,thread=single",
                "expected default and single-thread receivers"
            );
        }
        ensure!(
            a["resources"]["first"] == order && b["resources"]["first"] == order,
            "unmatched withdrawal order"
        );
        let mut delta = json!({});
        for path in [
            "/application_us",
            "/live/transfer_us",
            "/callback_budget_us/cut_to_submit",
            "/live/network/submit_to_callback_us",
            "/dispatch_stages_us/wrong_volume_rejected",
            "/dispatch_stages_us/fp-verified",
            "/dispatch_stages_us/held_to_dispatch",
        ] {
            let time = |r: &Value| {
                r.pointer(path)
                    .and_then(Value::as_u64)
                    .with_context(|| format!("missing comparison time {path}"))
            };
            delta[path] = json!(i128::from(time(b)?) - i128::from(time(a)?));
        }
        pairs.push(
            json!({"first":order,"control":a["instance"],"candidate":b["instance"],
            "candidate_minus_control_us":delta}),
        );
    }
    Ok(match mode {
        Comparison::Tcg => json!({"receiver_tcg_comparison":pairs}),
        Comparison::Block50 => json!({"receiver_block50_comparison":pairs}),
    })
}

#[test]
fn bind_executables_but_allow_fresh_register_payloads() -> Result<()> {
    let digest = "1".repeat(64);
    let row = json!({"instance":"source"});
    let mut events = vec![
        json!({"event":{"image":digest,"instance":"source","qemu":"QEMU emulator version 10"}}),
        json!({"event":{"receiver_image":digest,"execute":true}}),
        json!({"event":{"phase":"fp-armed","elf":digest,"package_sha256":digest}}),
    ];
    let expected = machine(&events, &row)?;
    events[2]["event"]["package_sha256"] = json!("2".repeat(64));
    assert_eq!(machine(&events, &row)?, expected);
    for (index, key) in [(0, "image"), (1, "receiver_image"), (2, "elf")] {
        let mut changed = events.clone();
        changed[index]["event"][key] = json!("3".repeat(64));
        assert_ne!(machine(&changed, &row)?, expected);
        changed[index]["event"][key] = json!("invalid");
        assert!(machine(&changed, &row).is_err());
        changed.remove(index);
        assert!(machine(&changed, &row).is_err());
        changed.extend(events.clone());
        assert!(machine(&changed, &row).is_err());
    }
    events[0]["event"]["instance"] = json!("unrelated");
    assert!(machine(&events, &row).is_err());
    Ok(())
}

#[test]
fn compare_in_order_and_preserve_signed_differences() -> Result<()> {
    let series: Value = serde_json::from_str(include_str!(
        "../../../../docs/qualification/dec26/live-series-inputs/series.json"
    ))?;
    let control = series["trials"].as_array().unwrap();
    let mut single = control.clone();
    assert!(comparison(control, &single, Comparison::Tcg).is_err());
    for r in &mut single {
        r["live"]["receiver_accel"] = json!("tcg,thread=single");
    }
    single[0]["application_us"] = json!(control[0]["application_us"].as_u64().unwrap() - 1);
    let report = comparison(control, &single, Comparison::Tcg)?;
    assert_eq!(
        report["receiver_tcg_comparison"][0]["candidate_minus_control_us"]["/application_us"],
        -1
    );
    single.swap(0, 1);
    assert!(comparison(control, &single, Comparison::Tcg).is_err());
    assert!(comparison(control, &single[..2], Comparison::Tcg).is_err());
    Ok(())
}

#[test]
fn compare_block_period_requires_distinct_receiver_and_stable_source() -> Result<()> {
    let series: Value = serde_json::from_str(include_str!(
        "../../../../docs/qualification/dec26/live-series-inputs/series.json"
    ))?;
    let mut control = series["trials"].as_array().unwrap().clone();
    for r in &mut control {
        r["machine"] = json!({"source":"a","probe":"b","qemu":"c","receiver":"d"});
    }
    let mut candidate = control.clone();
    for r in &mut candidate {
        r["receiver_period"] = json!("seven-net20-guest36-blk50");
        r["machine"]["receiver"] = json!("e");
    }
    let report = comparison(&control, &candidate, Comparison::Block50)?;
    assert_eq!(
        report["receiver_block50_comparison"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    assert!(comparison(&control, &candidate, Comparison::Tcg).is_err());
    for path in [
        "/machine/source",
        "/machine/probe",
        "/machine/qemu",
        "/receiver_period",
        "/source_period",
        "/live/receiver_accel",
    ] {
        let mut changed = candidate.clone();
        *changed[1].pointer_mut(path).unwrap() = json!("other");
        assert!(
            comparison(&control, &changed, Comparison::Block50).is_err(),
            "{path}"
        );
    }
    candidate[1]["machine"]["receiver"] = json!("d");
    assert!(comparison(&control, &candidate, Comparison::Block50).is_err());
    Ok(())
}

// SPDX-License-Identifier: BSD-2-Clause
//! STATUS intervals and drain boundaries for the two instrumented builds.
use super::*;
use crate::cmd_test::{
    qualification::trace_series::{FRAME_PHASES, JOINT_PHASES},
    summarize_ticks,
};

const LAUNCHES: [&str; 7] = [
    "joint-1", "frame-1", "frame-2", "joint-2", "joint-3", "frame-3", "restored",
];
const SLICED: &str = "9556a3d46f7ad615d5642ca8d7f91f88ee0ed00228ec3509a4b728ce70681213";

fn check_build(dir: &Path, name: &str) -> Result<&'static str> {
    let (image, parent, drain, service) = match name.split('-').next() {
        Some("joint") => (JOINT_PHASES, SLICED, GROUP_DRAIN, FRAME_SERVICE),
        Some("frame") => (FRAME_PHASES, SLICED, STOCK_DRAIN, FRAME_SERVICE),
        Some("restored") => (SERIAL_STOCK, REQUESTER, STOCK_DRAIN, STOCK_SERVICE),
        _ => anyhow::bail!("unknown phase build {name}"),
    };
    ensure!(
        fs::read_to_string(dir.join(format!("{name}.sha256")))?
            == format!("{image}  _build/qemu_virt_aarch64/agentos.img\n"),
        "wrong image {name}"
    );
    let expected = format!(
        "{parent}  _build/qemu_virt_aarch64/child_spawn_parent.elf\n\
      {drain}  _build/qemu_virt_aarch64/log_drain.elf\n\
      {service}  _build/qemu_virt_aarch64/serial_pd.elf\n"
    );
    ensure!(
        fs::read_to_string(dir.join(format!("{name}.elf")))? == expected,
        "wrong component {name}"
    );
    Ok(image)
}

// The aggregate rows are already checked against all four 16-call groups
// by call_phases. Keep the actual generations when attributing ranks.
pub(super) fn report(serial: &str, key: &TimingKey, phases: &[[u32; 3]; 100]) -> Result<Value> {
    let (control, traced) = &key[1];
    ensure!(control.len() == 100 && traced.len() == 100);
    let mut calls = serial
        .lines()
        .filter_map(|l| l.strip_prefix("call-slices "));
    let mut parts = Vec::new();
    let mut only = Vec::new();
    let mut allowed_rest = Vec::new();
    let mut without_peak = Vec::new();
    let mut without_denials = Vec::new();
    for (i, (&total, &[append, signal, wait])) in traced.iter().zip(phases).enumerate() {
        let mut spans = [(0, 0, 0, 0); 2];
        for (mode, span) in spans.iter_mut().enumerate() {
            let [g, arm, a, ap, _, d, dp, _] =
                trace_slices::slice_fields(calls.next().context("missing call span")?)?;
            ensure!(g as usize == i + 1 && arm as usize == mode);
            *span = (a, d, ap, dp);
        }
        let (allowed, denied, ap, dp) = spans[1];
        let status = allowed.checked_add(denied).context("STATUS sum overflow")?;
        let other = [status, append, signal, wait]
            .into_iter()
            .try_fold(total, u32::checked_sub)
            .context("phase overlap")?;
        only.push(status);
        allowed_rest.push(allowed.checked_sub(ap).context("invalid permitted peak")?);
        without_peak.push(total - ap.max(dp));
        without_denials.push(total - denied);
        parts.push(json!({
            "generation":i+1,"traced_first":i%2==0,"ticks":total,
            "allowed":allowed,"denied":denied,"decision_other":other,"append":append,
            "peak_allowed":ap,"peak_denied":dp,
            "signal":signal,"after_signal":wait,"plain_ticks":control[i],
            "plain_allowed":spans[0].0,"plain_denied":spans[0].1
        }));
    }
    ensure!(calls.next().is_none());
    let mut order: Vec<_> = (0..100).collect();
    order.sort_unstable_by_key(|&i| (traced[i], i));
    let ranks = [49, 50, 98].map(|rank| &parts[order[rank]]);
    let bounds = wake_bounds(key, phases);
    Ok(json!({
        "ranks":ranks,"observed":bounds["observed"]["batch"],
        "without_signal_through_finish":bounds["signal_wait"]["batch"],
        "through_decisions":bounds["all"]["batch"],
        "status_only":summarize_ticks(control.clone(),only,64),
        "allowed_except_peak":summarize_ticks(control.clone(),allowed_rest,64),
        "without_denials":summarize_ticks(control.clone(),without_denials,64),
        "without_peak":summarize_ticks(control.clone(),without_peak,64)
    }))
}

fn inspect(raw: &str, pin: &str, seen: &mut BTreeSet<CaptureKey>) -> Result<Value> {
    ensure!(trace_image::parse(raw)
        .context("phase identity")?
        .matches_pilot(SERIAL_LOADER, pin));
    let serial = framed_serial(raw)?;
    check_pilot_schedule(serial, "stock")?;
    verify_idle_slot(serial, true)?;
    verify_status_receipt(serial)?;
    let (split, phases) = trace_slices::call_phases(serial)?;
    check_slice_report(raw, &split)?;
    let (_, key) = tests::replay_diagnostic(raw, serial)?;
    let result = report(serial, &key, &phases)?;
    remember_capture(seen, key, serial)?;
    Ok(result)
}

#[test]
#[ignore = "requires make qualification-trace-frame-phases-replay"]
fn rotation() -> Result<()> {
    let root = PathBuf::from(std::env::var("SCHED_WORK")?);
    unblock::check_launches(&fs::read_to_string(root.join("order"))?, &LAUNCHES)?;
    let dir = root.join("paired");
    let earlier = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-frame-group/paired");
    let mut seen = BTreeSet::new();
    check_restored_capture(&earlier, "restored", SERIAL_LOADER, SERIAL_STOCK, &mut seen)?;
    for name in LAUNCHES {
        let pin = check_build(&dir, name)?;
        if name == "restored" {
            check_restored_capture(&dir, name, SERIAL_LOADER, pin, &mut seen)?;
        } else {
            let raw = read_receipt(&dir, name, 0)?;
            let result = inspect(&raw, pin, &mut seen)?;
            println!("FRAME_PHASES {name} {result}");
        }
    }
    Ok(())
}

#[test]
fn refuse_changed_or_repeated_phase_rows() -> Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/dec31/trace-frame-phases/paired");
    let raw = read_receipt(&dir, "joint-1", 0)?;
    let mut seen = BTreeSet::new();
    let result = inspect(&raw, JOINT_PHASES, &mut seen)?;
    ensure!(inspect(&raw, JOINT_PHASES, &mut seen).is_err());
    ensure!(inspect(&raw, FRAME_PHASES, &mut BTreeSet::new()).is_err());
    for (from, to) in [
        ("call-slices 1 1 ", "call-slices 1 0 "),
        ("signal-slices 1 ", "signal-slices 2 "),
        ("diagnostic batch slices ", "missing "),
    ] {
        let changed = raw.replacen(from, to, 1);
        ensure!(raw != changed && inspect(&changed, JOINT_PHASES, &mut BTreeSet::new()).is_err());
    }
    let ranks = result["ranks"].as_array().unwrap();
    let ticks = |i: usize| ranks[i]["ticks"].as_u64().unwrap();
    ensure!(result["observed"]["traced_p99"] == ticks(2));
    ensure!(result["observed"]["traced_median"] == (ticks(0) + ticks(1)) as f64 / 2.0);
    Ok(())
}

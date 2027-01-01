// SPDX-License-Identifier: BSD-2-Clause
//! Private QEMU observations. A schedstat delta is a counter update,
//! not proof that every reported nanosecond fell inside this interval.
use super::*;

fn leader(row: &[u64; 28], previous: (u64, u64)) -> Result<u64> {
    let [pid, a, w0, b, c, w1, d]: [u64; 7] = row[21..].try_into()?;
    ensure!(pid == row[0] && previous.0 <= a && a <= b && b <= row[7] && row[12] <= c && c <= d);
    ensure!(previous.1 <= w0 && w0 <= w1);
    // The main thread can be runnable across either sample. Bound
    // cumulative accounting, without assuming synchronous updates.
    ensure!(w0 <= b && w1 <= d);
    Ok(w1 - w0)
}

#[test]
fn nested_samples() -> Result<()> {
    let mut r = [0; 28];
    r[0] = 42;
    r[7] = 101;
    r[12] = 120;
    r[21..].copy_from_slice(&[42, 98, 9, 100, 121, 49, 122]);
    // An update can include an earlier runnable interval.
    assert_eq!(leader(&r, (97, 8))?, 40);
    for (index, value) in [
        (21, 43),
        (22, 96),
        (22, 101),
        (23, 7),
        (24, 102),
        (25, 119),
        (26, 8),
        (26, 123),
        (27, 120),
    ] {
        let mut bad = r;
        bad[index] = value;
        ensure!(leader(&bad, (97, 8)).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "requires make qualification-trace-dual-wait-replay"]
fn replay() -> Result<()> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let mut seen = BTreeSet::new();
    let stock = "dcc9bbde24811781970ea071217900c43b4e16d253f48d025c632f8039f57adf";
    for id in ["run1", "run2", "run3", "restored"] {
        let raw = calls::read_boot_log(&dir, id, 0)?;
        ensure!(trace_image::parse(&raw)
            .context("missing images")?
            .matches_pilot(
                "45f6a3938286ca7ce0ecc119789acaf3aa05ce868faf5a344f5ba15d272f690e",
                stock
            ));
        ensure!(
            std::fs::read_to_string(dir.join(format!("{id}.sha256")))?
                == format!("{stock}  _build/qemu_virt_aarch64/agentos.img\n")
        );
        if id == "restored" {
            let (costs, key) = measurements(&raw, Profile::Paired)?;
            campaign::classify(&key, &costs)?;
            remember_capture(&mut seen, key, framed_serial(&raw)?)?;
            println!("RESTORED {costs}");
            continue;
        }
        let pid = launch_pid(&raw, "dualwait")?;
        let (serial, costs, key) = host_wait::verified_diagnostic(&raw)?;
        let rows = decode::<28>(&calls::read_transcript(&dir.join(format!("{id}.rows.gz")))?)?;
        let times: Rows = std::array::from_fn(|i| rows[i][..13].try_into().unwrap());
        let cpu: CpuRows = std::array::from_fn(|i| rows[i][..21].try_into().unwrap());
        let vcpu = correlate(pid, &times, &key, &timing_rows(serial, "peer-ipc ")?)?;
        cpu_report(&cpu, &key)?;
        let mut both = vcpu;
        let mut all = vcpu;
        let mut prev = (0, 0);
        let mut crossing = Vec::new();
        let mut ranks = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
        for (i, r) in rows.iter().enumerate() {
            let generation = i / 4;
            let arm = i % 4 / 2 * 2 + (generation + 1 + i) % 2;
            let main = leader(r, prev)?;
            prev = (r[27], r[26]);
            let span = r[27] - r[22];
            if main > span {
                crossing.push([i as u64 + 1, main, span]);
            }
            // A sample can never save more than its own duration. Cap
            // before summing so even malformed counters cannot wrap.
            let limit = (r[6] - r[4]) * 16;
            let wait = vcpu[arm][generation];
            both[arm][generation] = (wait.min(limit) + main.min(limit)).min(limit);
            all[arm][generation] = (both[arm][generation] + r[15].min(limit)).min(limit);
            ranks[arm].push([
                r[6] - r[4],
                generation as u64 + 1,
                r[5],
                wait,
                main,
                r[15],
                r[14] - r[13],
                r[16],
                r[17],
            ]);
        }
        let selected = ranks.map(|mut a| {
            a.sort_unstable();
            [a[49], a[50], a[98]]
        });
        let model = |waits| report(&key, waits)["optimistic"].clone();
        println!(
            "DUAL {id} {}",
            json!({"measured":costs,"ranks":selected,"crossing":crossing,
            "vcpu":model(&vcpu),"both":model(&both),"with_idle":model(&all)})
        );
        remember_capture(&mut seen, key, serial)?;
    }
    Ok(())
}

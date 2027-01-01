// SPDX-License-Identifier: BSD-2-Clause
//! Classify elapsed differences, never infer a scheduling event from them.
use super::*;

const MS: u32 = 62_500;
const PERIODS: [u32; 3] = [37, 40, 50];

// One bin per subset. For example 200 ms is both 5 * 40 and 4 * 50.
// A difference near zero is not evidence of even one period.
fn mask(periods: [u32; 3], delta: u32) -> usize {
    let mut bits = 0;
    for (i, ms) in periods.iter().enumerate() {
        let period = ms * MS;
        let rem = delta % period;
        if delta >= period - MS && rem.min(period - rem) <= MS {
            bits |= 1 << i;
        }
    }
    bits
}

fn differences(periods: [u32; 3], plain: &[u32], traced: &[u32]) -> Value {
    assert_eq!(plain.len(), traced.len());
    let mut slower = [0usize; 8];
    let mut faster = [0usize; 8];
    let mut ties = 0;
    for (&a, &b) in plain.iter().zip(traced) {
        match b.cmp(&a) {
            std::cmp::Ordering::Greater => slower[mask(periods, b - a)] += 1,
            std::cmp::Ordering::Less => faster[mask(periods, a - b)] += 1,
            std::cmp::Ordering::Equal => ties += 1,
        }
    }
    json!({"slower":slower,"faster":faster,"ties":ties})
}

pub(super) fn report(key: &TimingKey, ipc: &(Vec<u32>, Vec<u32>)) -> Value {
    with_periods(PERIODS, key, ipc)
}

pub(super) fn with_periods(
    periods: [u32; 3],
    key: &TimingKey,
    ipc: &(Vec<u32>, Vec<u32>),
) -> Value {
    json!({"periods_ms": periods, "radius_ticks":MS,
        "ipc":differences(periods,&ipc.0,&ipc.1),
        "direct":differences(periods,&key[0].0,&key[0].1),
        "batch":differences(periods,&key[1].0,&key[1].1)})
}

#[test]
fn separate_periods_overlap_and_sign() {
    let mask = |delta| mask(PERIODS, delta);
    assert_eq!(mask(0), 0);
    assert_eq!(mask(MS), 0);
    assert_eq!(mask(36 * MS - 1), 0);
    assert_eq!(mask(36 * MS), 1);
    assert_eq!(mask(38 * MS), 1);
    assert_eq!(mask(38 * MS + 1), 0);
    assert_eq!(mask(39 * MS), 2);
    assert_eq!(mask(199 * MS), 6);
    assert_eq!(mask(201 * MS), 6);
    assert_eq!(mask(201 * MS + 1), 0);
    let d = differences(
        PERIODS,
        &[1, 1, 1, 1, 200 * MS + 1, 4],
        &[1, 2, 37 * MS + 1, 100 * MS + 1, 1, 1],
    );
    assert_eq!(
        d,
        json!({"slower":[1,1,0,0,1,0,0,0],"faster":[1,0,0,0,0,0,1,0],"ties":1})
    );
}

fn compare() -> Result<usize> {
    let dir = PathBuf::from(std::env::var("SCHED_WORK")?);
    let loader = "3fa839c41ad70d118699033856fc48d722c683288e492c475e5459b0e8d7be0b";
    let stock = "83b1d2c50a6a416042ac59396f1e4e8547a647a801a286eb421238cb29267b1b";
    let cross = "5d466c75a85f5a9d3c67579bc3b9be0142e35ba4486e703a4eecaa3bdd199fe7";
    let candidate = "fee54ca117b900c1e8a1af2f63f8c929a044c7acf158064c04f8fce9de39032b";
    let rx = "0696dd90c8df9bf50bdf7f4fc0e748f8316174e5c63686018d0e0c2a8cc9e42a";
    let mut seen = BTreeSet::new();
    let [base, prior, passes] = screen_captures(
        &dir,
        [
            ("stock", Some((loader, stock))),
            ("cross", Some((loader, cross))),
            ("phase", Some((loader, candidate))),
        ],
        &mut seen,
        &mut BTreeSet::new(),
    )?;
    replay_rx_capture(&dir, "phase-rx", "phase", loader, rx)?;
    replay_restoration(&dir, loader, stock, &mut seen)?;
    let raw = read_receipt(&dir.join("paired"), "phase-1", 0)?;
    let serial = framed_serial(&raw)?;
    for other in ["stock", "req40", "cross", "refill8"] {
        ensure!(check_pilot_schedule(serial, other).is_err());
    }
    for bad in [
        serial.replace("8/56/56 flags", "56/8/56 flags"),
        serial.replace("1480/37000", "1481/37000"),
        serial.replace("1480/37000 2000/50000", "2000/50000 1480/37000"),
    ] {
        ensure!(check_pilot_schedule(&bad, "phase").is_err());
    }
    println!(
        "PHASE_SCREEN {}",
        json!({"stock":base,"cross":prior,"phase":passes,"eligible_for_30_boot_trial":passes==3})
    );
    Ok(passes)
}

#[test]
#[ignore = "requires 37 ms requester, two controls, sustained RX and restoration"]
fn replay() -> Result<()> {
    compare().map(|_| ())
}

#[test]
#[ignore = "requires three passing 37 ms requester boots before a fresh series"]
fn screen() -> Result<()> {
    let passes = compare()?;
    ensure!(passes == 3, "only {passes}/3 requester boots met all costs");
    Ok(())
}

#[test]
fn distinguish_request_and_serial_multiples() {
    let periods = [25, 97, 100];
    assert_eq!(mask(periods, 0), 0);
    assert_eq!(mask(periods, 24 * MS), 1);
    assert_eq!(mask(periods, 96 * MS - 1), 0);
    assert_eq!(mask(periods, 96 * MS), 2);
    assert_eq!(mask(periods, 98 * MS), 2);
    assert_eq!(mask(periods, 98 * MS + 1), 0);
    assert_eq!(mask(periods, 99 * MS), 5);
    assert_eq!(mask(periods, 776 * MS), 3);
    assert_eq!(mask(periods, 9700 * MS), 7);
    assert_eq!(
        differences(periods, &[1, 100 * MS + 1, 1], &[97 * MS + 1, 1, 1]),
        json!({"slower":[0,0,1,0,0,0,0,0],"faster":[0,0,0,0,0,1,0,0],"ties":1})
    );
}

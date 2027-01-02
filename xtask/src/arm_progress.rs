// SPDX-License-Identifier: BSD-2-Clause
//! Single-vCPU Arm admission workload in boards/rpi5/admission.c.
//! This relation does not apply to arbitrary workers or concurrent sampling.
pub fn service_matches(worker: u64, denials: u64) -> bool {
    // Three setup refusals precede the loop. The private service may
    // have counted one more reply than the worker has published.
    if worker == 0 {
        denials <= 4
    } else {
        matches!(denials.checked_sub(worker), Some(3 | 4))
    }
}

pub fn completed(before: u64, after: u64, stopped: [u64; 4]) -> bool {
    before < after
        && after >= 4096
        && after <= stopped[0]
        && stopped[1] == 0
        && stopped[3] == 0
        && service_matches(stopped[0], stopped[2])
}

#[test]
fn startup_and_inflight() {
    for d in 0..=5 {
        assert_eq!(service_matches(0, d), d <= 4);
        assert_eq!(service_matches(1, d), d == 4 || d == 5);
    }
    assert!(!service_matches(u64::MAX, 2));
    assert!(completed(4095, 4096, [4096, 0, 4099, 0]));
    assert!(completed(4095, 4096, [4096, 0, 4100, 0]));
    assert!(!completed(4095, 4096, [4096, 0, 4101, 0]));
}

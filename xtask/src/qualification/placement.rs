//! Local admission by configured RAM. Distinct budgets
//! describe logical slots, not detected physical capacity or RSS.
use super::*;

#[derive(Default)]
pub(super) struct Policy {
    last_sample: Option<Instant>,
    streak: u8,
    last_move: Option<Instant>,
    prior: Option<Load>,
}

impl Policy {
    pub(super) fn moved(&mut self, now: Instant) {
        self.last_move = Some(now);
        self.streak = 0;
    }

    pub(super) fn recommend(&mut self, at: Instant, mib: u64, from: u64, to: u64) -> bool {
        self.sample(
            at,
            None,
            mib != 0
                && mib <= from
                && mib <= to
                && to > from
                && u128::from(mib) * 4 >= u128::from(from),
        )
    }

    pub(super) fn balance(&mut self, at: Instant, load: Load) -> bool {
        self.sample(at, Some(load), load.improves())
    }

    fn sample(&mut self, at: Instant, load: Option<Load>, eligible: bool) -> bool {
        if !eligible || self.prior != load {
            self.streak = 0;
        }
        self.prior = load;
        if let Some(last) = self.last_sample {
            let Some(age) = at.checked_duration_since(last) else {
                return false;
            };
            if age < Duration::from_millis(200) {
                return false;
            }
            if age > Duration::from_secs(2) {
                self.streak = 0;
            }
        }
        self.last_sample = Some(at);
        // The destination slot must also be independently reserved by CAS.
        if self
            .last_move
            .is_some_and(|last| at.saturating_duration_since(last) < Duration::from_secs(300))
            || !eligible
        {
            self.streak = 0;
            return false;
        }
        self.streak = self.streak.saturating_add(1);
        self.streak >= 3
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_overload_ties_and_cooldown() {
        let mut p = Policy::default();
        let now = Instant::now();
        let sample = |n| now + Duration::from_secs(n);
        for n in 0..3 {
            assert!(!p.recommend(sample(n), 2048, 2048, 1024));
        }
        assert!(!p.recommend(sample(4), 2048, 2048, 2048));
        assert!(!p.recommend(sample(5), 200, 2048, 4096));
        for n in [6, 7, 7, 11, 12] {
            assert!(!p.recommend(sample(n), 2048, 2048, 4096));
        }
        assert!(p.recommend(sample(13), 2048, 2048, 4096));
        p.moved(sample(13));
        for n in 14..315 {
            assert!(!p.recommend(sample(n), 2048, 2048, 4096));
        }
        assert!(p.recommend(sample(315), 2048, 2048, 4096));
    }
}

/// Fixed logical hosts, each with its own 4 GiB reservation limit.
/// Other boards are counted separately from the migrating allocation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Load {
    pub moving: u64,
    pub other: [u64; 2],
}

impl Load {
    pub(super) fn peaks(self) -> Option<[u64; 2]> {
        let [a, b] = self.other;
        let before = a.checked_add(self.moving)?.max(b);
        let after = b.checked_add(self.moving)?.max(a);
        (self.moving != 0 && before <= 4096 && after <= 4096).then_some([before, after])
    }

    pub(super) fn improves(self) -> bool {
        self.peaks()
            .is_some_and(|[before, after]| before >= after + 1024)
    }
}

#[test]
fn equal_host_admission() {
    let load = |a, b| Load {
        moving: 2048,
        other: [a, b],
    };
    assert_eq!(load(2048, 0).peaks(), Some([4096, 2048]));
    assert!(load(2048, 0).improves());
    assert!(load(1024, 0).improves());
    assert!(!load(1023, 0).improves());
    assert!(!load(0, 2048).improves());
    assert!(!load(0, 0).improves());
    let mut policy = Policy::default();
    let now = Instant::now();
    let mut probe = |ms, a| policy.balance(now + Duration::from_millis(ms), load(a, 0));
    for (ms, a) in [
        (0, 1024),
        (200, 1024),
        (400, 2048),
        (600, 2048),
        (601, 0),
        (800, 2048),
        (1000, 2048),
    ] {
        assert!(!probe(ms, a));
    }
    assert!(probe(1200, 2048));
    policy.moved(now + Duration::from_secs(2));
    for s in 3..8 {
        assert!(!policy.balance(now + Duration::from_secs(s), load(2048, 0)));
    }
    for excess in [2049, u64::MAX] {
        assert_eq!(load(0, excess).peaks(), None);
        assert_eq!(load(excess, 0).peaks(), None);
    }
}

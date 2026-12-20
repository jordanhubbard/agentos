//! Local, single-workload admission by configured RAM. Distinct budgets
//! describe logical slots, not detected physical capacity or RSS.
use super::*;

#[derive(Default)]
pub(super) struct Policy {
    last_sample: Option<Instant>,
    streak: u8,
    last_move: Option<Instant>,
}

impl Policy {
    pub(super) fn moved(&mut self, now: Instant) {
        self.last_move = Some(now);
        self.streak = 0;
    }

    pub(super) fn recommend(&mut self, at: Instant, mib: u64, from: u64, to: u64) -> bool {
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
            || mib == 0
            || mib > from
            || mib > to
            || to <= from
            || u128::from(mib) * 4 < u128::from(from)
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

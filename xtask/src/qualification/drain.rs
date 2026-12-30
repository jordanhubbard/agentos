// Reconstruct host polling independently of the controller. A completed
// generation is an observation, never authority to run the receiver.
use super::*;

#[derive(Default)]
pub(super) struct Polls {
    count: u64,
    completed: u64,
    elapsed_us: u64,
    reads: u64,
}

impl Polls {
    pub(super) fn observe(&mut self, hint: &Value, resume: u64, held: bool) -> Result<u64> {
        self.observe_next(hint, resume, held, false)
    }

    pub(super) fn observe_next(
        &mut self,
        hint: &Value,
        resume: u64,
        held: bool,
        deferred: bool,
    ) -> Result<u64> {
        // Count the unpolled generation for validation, never as a wait.
        let index = self.count + 1 + u64::from(deferred);
        ensure!(index <= 11, "too many drain waits");
        let generation = index * 2;
        let limit = if index == 1 { 1500 } else { 200 };
        let field = |name: &str| hint[name].as_u64().context("missing drain sample");
        let initial = field("initial")?;
        let seen = field("seen")?;
        let begin = field("begin_us")?;
        let end = field("end_us")?;
        let polls = field("polls")?;
        ensure!(
            initial >= generation - 1 && seen >= initial && seen <= generation,
            "wrong drain generation"
        );
        let elapsed = end.checked_sub(begin).context("drain time reversed")?;
        ensure!(
            begin >= resume
                && (1..=800).contains(&polls)
                && field("budget_ms")? == limit
                && elapsed >= (polls - 1) * 2000
                && (initial != generation || polls == 1)
                && (if seen == generation {
                    !held
                } else {
                    elapsed >= limit * 1000
                }),
            "invalid drain interval or completion"
        );
        self.elapsed_us = self
            .elapsed_us
            .checked_add(elapsed)
            .context("drain time overflow")?;
        self.count += 1;
        self.completed += u64::from(seen == generation);
        self.reads += polls;
        Ok(end)
    }

    pub(super) fn report(&self) -> Value {
        json!({"waits":self.count,"completed":self.completed,"elapsed_us":self.elapsed_us,"reads":self.reads})
    }
}

#[test]
fn poll_sequence_requires_fresh_progress_or_timeout() -> Result<()> {
    let mut trace = Polls::default();
    let first =
        json!({"initial":1,"seen":2,"begin_us":10,"end_us":2010,"budget_ms":1500,"polls":2});
    assert!(trace.observe(&first, 11, false).is_err());
    assert!(trace.observe(&first, 10, true).is_err());
    assert_eq!(trace.observe(&first, 10, false)?, 2010);
    assert!(trace.observe(&first, 2010, false).is_err());
    let mut next =
        json!({"initial":3,"seen":3,"begin_us":2012,"end_us":202011,"budget_ms":200,"polls":10});
    assert!(trace.observe(&next, 2010, false).is_err());
    next["end_us"] = json!(202012);
    trace.observe(&next, 2010, true)?;
    assert_eq!(
        trace.report(),
        json!({"waits":2,"completed":1,"elapsed_us":202000,"reads":12})
    );
    Ok(())
}

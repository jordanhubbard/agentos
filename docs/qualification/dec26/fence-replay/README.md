# Compare transfer evidence before adding series metadata

[Issue 555](https://github.com/jordanhubbard/agentos/issues/555) ·
[Recorded guest-period trials](../../dec24/guest-period/)

The [writer](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
saves the JSON returned by fp_trial. The [series reader](../../../../xtask/src/qualification/receiver_series.rs)
also checks the event reservation. It added reserved_events to the
reconstructed row before [comparing it](../../../../xtask/src/qualification/receiver_series/fence.rs)
to the saved JSON. This caused [the original failure](replay.log.gz)
on b1 with 044a65b3 even though the three separate fixture tests passed.

The reader now compares the complete original values before attaching
series metadata. It still validates each reservation marker and file
size and rejects a change of reservation mode between trials.
A [regression test](check555.log.gz) replays the three archived pairs
and requires a one-microsecond change to fail the exact comparison.
The [Make replay](replay-final.log.gz) passed with reserved_events
true for all three rows. In withdrawal order storage, network, storage,
the recorded application times were 4,307,864, 4,589,403 and 4,328,070
microseconds. These historical values give no new performance result.

    make GUEST_OS=none qualification-check-live-net36
    cargo test --locked --offline -p xtask --lib replay_matches_saved_transfer_before_series_annotations

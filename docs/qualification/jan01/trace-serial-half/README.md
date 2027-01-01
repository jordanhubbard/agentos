# Shorter serial refills with unchanged requester and collector

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Lab patch](trial.patch.gz) · [Toolchain](versions) ·
[Reader](../../../../xtask/src/qualification/trace_serial_half.rs)

The [FIFO trial](../trace-fifo16/) missed every batch cost check.
The [7 ms trial](../trace-serial-seven/) then expired before Signal
while running both arms with the original per-byte polling.
This separate series asks whether a shorter replenishment interval
can reduce exposure to large elapsed times inside the 64 STATUS calls.
It cannot separate changes in replenishment timing from changes in
available burst. No hardware timing or formal assurance follows.

Each boot ran under pool pressure with 56 extra refills per role, zero
flags and priorities 150/225/235. Requester and collector stayed at
200/5000 and 2000/50000 µs. Serial alone changed from 200/5000 (five)
to 100/2500 (half). Each role retains its 4% reservation. Both arms use
register STATUS IPC and grouped collector output. The six timed builds
must share the same requester, serial and collector binaries. No
production target changes are part of this experiment.

## Reproduce

Use the [private lab procedure](../trace-trio/#reproduction) and
[base commit](base). Keep a separate clean launch clone with both pinned
vendor checkouts. The recorded clone path affects image hashes. Do not
substitute new hashes into historical qualification. Use a clean output
path for each live rotation. Commands below run from the reporting tree.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK HALF_SCREEN
    work=$(mktemp -d)
    make GUEST_OS=none test-trace-serial-periods
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-serial-half-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-serial-half-replay
    make GUEST_OS=none qualification-trace-serial-half-screen
    make GUEST_OS=none qualification-trace-fifo16-replay qualification-trace-trio-replay
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [patch check](delta.gz) compares both serial experiments with the
[5 ms source](../trace-frame-five/trial.patch.gz). Only the serial
configuration, its post-configuration checks and corresponding schedule
strings may differ. For these captures it ran separately. Future live
runs include that check as a prerequisite.

## Measurements

Values show median throughput loss / p99 elapsed growth as percentages.
Acceptance uses unrounded values from the plain arm of the same boot.
All three scopes must stay strictly below 5% / 10% and the complete
direct-to-drain window must stay below one second. Plain intervening
work counts against that deadline even though it is outside the traced
direct-plus-batch sum.

| Boot | Direct | Batch | Combined | Peak ms |
|---|---:|---:|---:|---:|
| half-1 | 6.35 / -24.71 | 13.16 / 16.21 | 13.55 / 16.21 | 711.24 |
| five-1 | 4.13 / 37.41 | 23.63 / -14.19 | 29.59 / -11.63 | 812.95 |
| five-2 | 4.89 / 53.01 | 16.62 / 2.41 | 11.93 / 0.02 | 828.75 |
| half-2 | 0.07 / -40.11 | 14.47 / 31.54 | 10.03 / 25.11 | 880.48 |
| half-3 | 5.3 / 1.09 | 15.84 / 65.81 | 15.82 / 66.54 | 836.94 |
| five-3 | 0.36 / -6.56 | 21.77 / -26.94 | 21.73 / -26.51 | 781.71 |

[Raw costs](costs.jsonl) · [Launch order](order) · [Live harness](interval.gz)

The shorter service interval missed both batch thresholds and both
combined thresholds in all three boots. All control batch medians
also missed, though all control batch p99 checks passed. The candidate
had lower batch median loss than every control and higher batch p99
growth than every control in these six observations. These are
comparisons of within-boot ratios. The baseline itself varies between
boots. The sample does not establish that shorter intervals caused
either change. Do not promote this variant or replace the original
[30-boot failure](../../dec29/trace-bounded/).

The [reader](../../../../xtask/src/qualification/trace_serial_half.rs)
reports the peak odd and even deadline windows separately. It retains
the traced direct, intervening plain interval, traced batch including
drain and remaining transition from a single generation. For odd
generations the plain interval is one direct call. For even generations
it is an entire plain batch. These are elapsed guest counter ticks,
including scheduling and host delays. They are not measurements of
service CPU time. The decomposition never credits time back to the
traced arm.

In the [largest window](peaks), half-2 generation 40, the traced
direct used 120326 ticks, the intervening plain batch 17318022,
the traced batch 37591206 and transitions 180. The peak was an even
generation in five of six boots. In half-1 it was odd. The observations
do not identify an individual service or caller as the source of stalls.

[Replay](replay.gz) passed the six timed boots, RX pressure and
[restored stock](restored) boot. [Duplicate injection](duplicate.gz)
returned Make status 2 after replacing half-3.log.gz with half-1.log.gz
in a private copy. The [screen](screen.gz) separately returned Make
status 2 for zero qualifying candidate boots. The [focused tests](focused.gz)
check accounting, identity substitution and the earlier cutoff. The
[previous replays](prior.gz) passed. The [host suite](host.gz) passed
737 xtask tests with 207 ignored. Host checks ran on CPUs 16–23 while
the live harness used 8,10,12,14. Other host activity was not controlled.

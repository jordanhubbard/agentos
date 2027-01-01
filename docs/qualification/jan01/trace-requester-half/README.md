# Shorter requester replenishment under paired serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](trial.patch.gz) · [Base](base) ·
[Reporting parent](reader) · [Host and SDK](versions)

The [serial-only change](../trace-serial-half/) missed all three
batch p99 checks. Here only the requesting parent's reservation changes
from 200 µs per 5 ms to 100 µs per 2.5 ms. A depleted requester could
resume sooner, but the smaller burst can run out earlier. Both effects
change together. The serial service retains 200 µs per 5 ms and the
collector retains 2000 µs per 50 ms. Each role has 4% nominal share,
56 extra refills and zero flags. Keep priorities, authority, protocol,
exhaustion, register STATUS and grouped writes unchanged.

## Reproduction

Use the [previous lab procedure](../trace-trio/#reproduction), including
the clean, separately locked launch checkout, pinned vendor revisions
and SDK. These commands run in the reporting checkout. The original
launch path affects image hashes. Compare identities from a new lab
independently. Do not edit the archived pins to admit a fresh build.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK RQHALF_SCREEN HALF_SCREEN
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-requester-half-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/series"

The [first launcher](live.gz) stopped before applying the patch because
its shell selector lacked the new profile name. The corrected target
checks the patch delta against five, binds the order of all launches and
restores the checkout between launches. Only the [reader](../../../../xtask/src/qualification/trace_serial_half.rs)
assesses archived costs. Replay and the threshold screen are separate.

The [concentration report](concentration) sums direct and batch ticks
within each generation before ranking. For each arm it gives the total
over 100 generations, the sum of the largest ten, and direct ticks from
those same ten. Ties sort by generation. Plain and traced sets may
differ. This describes elapsed intervals including descheduling. It
excludes setup, intervening control work and teardown. No elapsed time
is subtracted from qualification. The separate [peak windows](peaks)
include intervening work for the strict one second deadline.

## Outcome

[Live output](series.gz) · [Actual order](order) · [Costs](costs.jsonl) ·
[Cutoff](cutoff.json) · [Failed boot](paired/rqhalf-3.log.gz)

Each entry is median throughput loss / p99 elapsed growth in percent,
relative to that boot's plain arm. All six strict comparisons must pass
on unrounded values. No completed boot passed them all.

| Boot | Direct | Batch | Same-generation sum |
|---|---:|---:|---:|
| rqhalf-1 | 2.15 / -57.19 | 1.81 / 14.35 | -0.04 / 14.79 |
| five-1 | 3.54 / -15.91 | 0.64 / 65.32 | 1.56 / 65.32 |
| five-2 | 1.69 / -14.92 | 17.87 / 12.40 | 19.11 / 12.40 |
| rqhalf-2 | 5.86 / 195.16 | 18.02 / -9.77 | 17.37 / -9.33 |

The slowest ten combined observations accounted for 41.20%, 48.38%,
46.09% and 33.34% of measured traced time in table order. Direct
calls accounted for 0.42%, 0.45%, 2.43% and 0.46% within those sets.
This locates elapsed time without attributing it to the serial service,
requester, collector or host. It does not resolve direct p99.

At generation 16 in rqhalf-2 the full interval reached 62,304,634
ticks against 62,500,000. At generation 44 in rqhalf-3 the traced
direct cost 4,632 ticks, the intervening plain batch 40,922,930 and
transition 150,870. Another 22,854,885 ticks elapsed before Signal.
The window was already late at 63,933,317 ticks. Signal took 9,588
and final checks 1,459 more. The final overrun was 23.109824 ms,
with no yields. Faster collector wake alone could not have saved that
observed interval. No terminal schedule receipt exists for the cutoff.
The failed image matched both earlier candidate builds, with its loaded
digest and the three linked binaries checked before rebuilding stock.

The prescribed stop left five-3 and candidate RX unrun. The [separate
stock restoration](restored) used the clean launch checkout and the
same SDK and affinity with `make -j4 GUEST_OS=none test-trace-paired
QEMU_TEST_TIMEOUT=300`. Its protocol passed. No production target
changes, promotion, new thirty-boot campaign or hardware inference.

    make GUEST_OS=none qualification-trace-requester-half-replay
    make GUEST_OS=none qualification-trace-requester-half-screen  # expected exit 2
    cargo test --locked --offline -p xtask --lib -- requester_half::
    make GUEST_OS=none qualification-trace-serial-half-replay qualification-trace-fifo16-replay
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Replay](replay.gz) confirmed the four completed captures and exact
failure. The [screen](screen.gz) rejected the interrupted series.
Substituting rqhalf-1.log.gz for rqhalf-2.log.gz in a private archive
copy produced [duplicate timing rejection](duplicate.gz).
[Focused tests](focused.gz) reject the failed image as stock even
with a substituted zero return code. Both [earlier replays](regression.gz)
passed. The [host suite](host.gz) passed 740 xtask tests with 208
ignored. The earlier [30-boot failure](../../dec29/trace-bounded/) remains.

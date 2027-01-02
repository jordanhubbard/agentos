# A 32 ms serial service period under paired trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) · [Criteria](criteria.txt) · [Order](order) · [Toolchain](versions) · [Private patch](trial.patch.gz)

The [17 ms service](../trace-serial17/) missed all three batch median
limits. Test the other direction relative to the [25 ms control](../trace-frame-mid/).
A longer service period at constant bandwidth allows a larger burst
before exhaustion but can increase replenishment delay. The two effects
are coupled. Neither the stock schedule nor the qualification limits
change.

| Role | Control budget / period µs | Candidate | Priority |
|---|---:|---:|---:|
| Requester | 1000 / 25000 | 1000 / 25000 | 150 |
| Serial service | 1000 / 25000 | 1280 / 32000 | 225 |
| Collector | 2000 / 50000 | 2000 / 50000 | 235 |

All three remain active at 4% each with 56 extra refills and zero
flags. Check the six expected substitutions against the full control
patch, including the private root's checks and binding receipt.
Both profiles use full register STATUS frames and the grouped collector.
Compare the requester, service and collector digest reports separately
from the image hashes. A private build cannot become stock by changing
the schedule text. The RX pressure image has a different requester.

Each timed boot executes 100 paired generations on seL4 MCS, one
emulated Arm core under QEMU TCG. Hold the private object pool
exhausted. Each arm runs one direct call and a batch of 64 synchronous
STATUS decisions including four denials. Alternate order across
generations. The traced batch pays through drain of the pending
records. The one-second limit includes intervening plain work.
Measure direct, batch and same-generation sums separately in guest
ticks at 62.5 MHz. Host scheduling can affect those ticks. Every
candidate boot needs all six strict checks before proceeding to a
30-boot campaign. No substitution of absolute timings from other boots.

## Reproduce

From the reporting checkout with the [lab prerequisites](../trace-frame-five/),
set TRACE_FRAME_LAB to the absolute path of an isolated clean clone at
[base](base) with the recorded vendor submodules. Use the matching
MICROKIT_SDK. The runner locks that clone and reverses private changes
between boots. The commands require a trusted disposable lab.

    export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset SCHED_WORK SERIAL32_SCREEN
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-serial32-live \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-serial32-replay SCHED_WORK="$work/live"

To inspect the committed captures without launching QEMU, omit SCHED_WORK.

    make GUEST_OS=none test-trace-serial17 test-trace-serial32
    make GUEST_OS=none qualification-trace-serial32-replay
    make GUEST_OS=none qualification-trace-serial32-screen
    make GUEST_OS=none qualification-trace-serial17-replay
    make GUEST_OS=none qualification-trace-midfifo-replay
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The live run started with the profile-specific substitution guard.
After launch the two equivalent 17 and 32 ms guards were combined and
rerun. The shared rule derives the serial budget from period / 25.
The log prefix PILOT identifies all six cost rows. Replay validates
these outcomes including misses. Screen separately requires three
candidate passes.

## Decision

Reject the candidate. Neither profile meets all six limits in a
single boot here. The candidate's third boot passes direct and batch
separately but fails the combined median. The combined sample sums the
two timings for each generation before ranking. Its median is not the
sum of the separate medians.

[Costs](costs.jsonl) below are median rate loss / p99 growth in percent.
The reader applies strict limits of 5 / 10 before rounding.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| serial32-1 | 8.03 / −70.90 | 5.14 / −29.12 | 8.65 / −29.12 |
| mid-1 | 1.55 / −2.89 | 41.55 / −2.38 | 41.51 / 0.77 |
| mid-2 | 0.56 / −3.92 | 44.57 / 26.32 | 45.33 / 26.28 |
| serial32-2 | −1.49 / −31.31 | 16.03 / 14.90 | 16.08 / 14.86 |
| serial32-3 | −2.82 / −28.29 | 3.79 / −1.29 | 6.97 / −2.07 |
| mid-3 | 2.18 / −0.81 | 3.26 / 13.14 | 6.96 / 13.21 |

## Interpretation and checks

The additional BATCH_BANDS report is exploratory. It gives the two
central ranks and counts elapsed batches within ±1 ms inclusive of
25, 32, 50 and 64 ms, the periods and twice each period. At 32 ms
the candidate had 68/300 plain and 41/300 traced batches in the band,
versus 1/300 plain and 3/300 traced on the control. In contrast only
one candidate direct IPC interval per arm reached 32 ms, in different
pairs. The bands describe wall-time concentration in guest ticks.
They cannot identify a particular budget refill. The third trial's
combined miss also shows why reducing a single component is insufficient.

All [eight launches](live.gz) returned zero including RX pressure
(41608 bytes, 1300 rejections, four TX checkpoints) and restoration.
The lab was clean afterward. The first [earlier-profile test](previous.gz)
failed to compile because a test-local verifier was referenced in
another test. Restoring the original caller and using the verifier in
the intended mutation test fixed this. [Earlier replays](prior.gz)
passed. The new [replay](replay.gz) and [Git archive replay](archive.gz)
both passed. [Screen](screen.gz) exited 2 on 0/3. Replacing the second
candidate log with the first in the export [failed](duplicate.gz)
on duplicate guest timings. [Host checks](host.gz) passed, including
755 focused xtask tests with 215 ignored. Test builds and QEMU ran on
a shared host. This is a private experiment only. No production OS
change, physical measurement, or 30-boot qualification follows.

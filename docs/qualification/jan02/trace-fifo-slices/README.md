# STATUS inside the paired drain deadline (#492)

[Previous uninstrumented comparison](../trace-deadline/) ·
[Criteria](criteria.txt) · [Launch order](order) · [Replay](replay.gz)

The even-generation interval contains traced direct, plain batch,
traced batch and gaps. Only this order puts both batches under the
same deadline. For each boot choose the first maximum across all 50
even generations. Sum the elapsed counters around 60 permitted and
four denied STATUS calls separately for each arm at that generation.
Count calls lasting at least 25 ms across **all** generations in each
arm (6,400 calls per column per boot). Ticks run at 62.5 MHz.

| Boot | Generation | Pending | Plain STATUS | Traced STATUS | Signal | Long calls plain / traced |
|---|---:|---:|---:|---:|---:|---:|
| fifo25-1 | 12 | 14099636 | 1581983 | 12450943 | 15593 | 2 / 4 |
| fifo25-2 | 14 | 9335149 | 1742711 | 1607035 | 1467779 | 0 / 1 |
| fifo25-3 | 18 | 25078163 | 13193648 | 7980548 | 148352 | 6 / 9 |
| fifo32-1 | 14 | 21551963 | 16578775 | 3449530 | 517972 | 17 / 7 |
| fifo32-2 | 56 | 23868937 | 6270459 | 15976401 | 16789 | 8 / 26 |
| fifo32-3 | 26 | 29895632 | 8306249 | 14433484 | 5941222 | 15 / 10 |

Five of six peaks spent over 75% of pending time in the two sets of
STATUS calls combined (fifo32-3 was just over 76%). In fifo25-2,
4,508,398 ticks of the plain batch were outside these calls. In
fifo32-3 the Signal bracket alone took 95.06 ms. Both arms matter.
Across 38,400 calls per configuration FIFO32 had 83 long calls and
FIFO25 had 22. These elapsed times include rescheduling, host delay
and measurement overhead. They cannot identify service CPU or a
particular refill. Long calls alone cannot account for every peak.

**No interval in these 600 generations reached 500 ms.** This run
did not reproduce the previous deadline failure. Additional counter
reads and the different execution times limit comparisons. Keep the
failed stock-order campaign and all six cost criteria intact. Use
both requester and service timing when investigating the tail.
No production change or 30-boot qualification follows.

All six diagnostic boots and restored stock passed protocol checks.
A separate raw serial calculation matched the peak generations and
both sets of STATUS sums. Host checks passed (770 library tests, 220
ignored), as did all four replays. The original lab checkout was clean
after restoration.

## Reproduction

Use a clean private lab at the [launch commit](../trace-fifo32/base)
with [the same toolchain](../trace-fifo32/versions) and initialized
dependencies. Set TRACE_FRAME_LAB to its absolute path and MICROKIT_SDK
and SEL4_SDK to the matching SDK. The live target runs the archived
[FIFO32](../trace-fifo32/) and [FIFO25](../trace-fifo25/) patches with
test-trace-slices on Arm virt TCG. The requester uses 1000/25000 us and
collector 2000/50000 us. Serial uses 1280/32000 or 1000/25000 us. Both
use the same three linked PDs, 56 extra refills and original reservations.
Build hashes depend on the lab path. Replay uses the saved paths and
hashes and needs no lab. Run the commands separately.

    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo-slices-live SCHED_WORK="$(mktemp -d)/live"
    make GUEST_OS=none qualification-trace-fifo-slices-replay
    make GUEST_OS=none qualification-trace-frame-phases-replay
    make GUEST_OS=none qualification-trace-fifo32-replay
    make GUEST_OS=none qualification-trace-fifo25-replay
    taskset -c 0-7 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The replay binds the schedule, image and PDs to each launch, checks
unique captures, recomputes slice and timing summaries, and rejects
these images in ordinary qualification. The [slice validator](../../../../xtask/src/trace_slices.rs)
checks the class totals, maxima and counts against the four group
durations. Individual call times within a group cannot be recovered.

# Halve the serial period with the 25 ms FIFO configuration

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Launch revision](base) ·
[Toolchain](versions) · [Replay](replay.gz) · [Screen](screen.gz)

The [instrumented measurements](../trace-fifo-slices/) placed most
elapsed time in STATUS on five of six even-generation peaks. FIFO25
had fewer long calls than FIFO32 in that rotation. Test whether
refilling serial twice as often reduces exposure to delays enough to
pass the original uninstrumented checks. A smaller burst may instead
cause more frequent stalls. Guest elapsed time includes scheduling
and host delay. It cannot distinguish these effects.

The private [patch](trial.patch.gz) changes only the serial scheduling
arguments and their checks and receipts relative to [FIFO25](../trace-fifo25/).
The build check reconstructs the patch byte for byte. The candidate gets
500 µs per 12.5 ms for serial. The three other timed launches are fresh
FIFO25 controls, with 1000 µs per 25 ms for serial. Requester and collector
stay at 1000 µs per 25 ms throughout. All contexts retain 4%, 56 extra
refills, zero flags and priorities 150/225/235. The requester, collector
and serial ELF digests must match across all six timed launches.
No production scheduling change.

Each boot uses one Arm virt TCG vCPU with seL4 MCS and 100 generations
under pool exhaustion. Both arms perform a direct STATUS and 64 batch
calls (four denials). The traced batch includes the notification and
drain. Alternate order and retain all intervening work under the one
second deadline. Rank same-generation sums for the combined scope.
Use only each boot's plain arm as its cost reference.

## Decision

**Reject the shorter period.** Entries are median rate loss / p99
latency increase in percent. Lower is better. Both must be strictly
below 5 / 10 respectively for every scope and every trial. A separate
calculation on the raw serial timing rows matched the rounded values.

| Boot | Direct | Batch | Combined | Max pending ms |
|---|---:|---:|---:|---:|
| fifo25-1 | 3.03 / -10.54 | 1.29 / 28.93 | 1.45 / 28.92 | 299.80 |
| fifo25-2 | -1.40 / 1077.62 | 1.90 / 137.04 | 3.30 / 136.70 | 327.42 |
| fifo25-3 | -10.52 / 13.77 | 2.49 / 12.48 | 2.96 / 12.52 | 478.63 |
| fifohalf-1 | 0.75 / -1.50 | 32.04 / 44.60 | 31.99 / 44.59 | 452.19 |
| fifohalf-2 | 3.73 / 5.13 | 30.67 / 49.73 | 26.54 / 55.83 | 429.01 |
| fifohalf-3 | -1.90 / -4.52 | 28.86 / 32.32 | 29.04 / 32.26 | 528.05 |

The large direct percentage for fifo25-2 is real. Its plain p99 was
127,541 ticks and its traced p99 was 1,501,942. Each short-period
candidate met both direct limits, but missed both batch and combined
limits. Plain batch medians were 25.59 to 26.70 ms versus 37.53 to
37.65 ms traced. The gap is close to one serial period. Only the
elapsed times are observed. A refill count cannot be inferred.
Any follow-up should distinguish time to submit the grouped WRITE
from time until the requester resumes, keeping the same direct path.

All six timed boots, RX pressure and restored stock passed protocol
checks. Replay returned zero and the screen returned Make exit 2
with 0/3 fully passing candidate boots. No 30-boot run is justified
by these data. Prior FIFO32 timeout evidence remains in the history
check. No target performance, hardware or release claim follows.

## Reproduce

Run each command separately. For live testing use the dedicated clean
[frame lab](../../jan01/trace-frame-five/) at the launch revision and
set TRACE_FRAME_LAB to its absolute path. Build paths affect debug
hashes. Review identities independently for a different checkout.
The saved replay works without that lab or the SDK. The screen is
expected to exit 2 on the archived misses.

    export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset SCHED_WORK FIFOHALF_SCREEN
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifohalf-live SCHED_WORK="$(mktemp -d)/live"
    make GUEST_OS=none qualification-trace-fifohalf-replay
    make GUEST_OS=none qualification-trace-fifohalf-screen
    make GUEST_OS=none qualification-trace-fifo25-replay
    make GUEST_OS=none qualification-trace-fifo32-replay
    make GUEST_OS=none qualification-trace-fifo-slices-replay
    taskset -c 0-7 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

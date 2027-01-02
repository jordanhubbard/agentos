# Limit serial refill capacity with the 25 ms FIFO profile

**Reject FIFO3.** Its direct costs passed in all three boots, but
batch and combined median rate loss exceeded 47% in every one.
All three fresh FIFO25 controls missed batch and combined p99.
The three application ELF digest lists agree across all six boots.
These are guest elapsed times including rescheduling and host delay.
They do not identify actual kernel refill decisions. The strict
30-boot gate remains open. No production schedule change.

Each cost pair gives median rate loss / p99 latency increase in percent.
The last columns give plain and traced batch medians and peak time from
the traced direct request through drain in milliseconds.

| Boot | Direct | Batch | Combined | Plain ms | Traced ms | Pending ms |
|---|---:|---:|---:|---:|---:|---:|
| fifo3-1 | -3.51 / 1.52 | 47.05 / -13.45 | 47.3 / -13.47 | 25.66 | 48.46 | 325.79 |
| fifo25-1 | -0.56 / -98.72 | 1.37 / 27.22 | 1.31 / 27.15 | 25.23 | 25.58 | 199.53 |
| fifo25-2 | 7.01 / -97.05 | 1.93 / 97.85 | 1.82 / 71.5 | 25.16 | 25.66 | 377.72 |
| fifo3-2 | 0.34 / 0.58 | 48.52 / 53.74 | 48.19 / 33.9 | 25.31 | 49.16 | 229.19 |
| fifo3-3 | 4.25 / -3.51 | 48.41 / -0.53 | 48.26 / -12.89 | 25.31 | 49.06 | 353.63 |
| fifo25-3 | 0.89 / 0.08 | 1.37 / 59.24 | 1.65 / 59.37 | 25.24 | 25.59 | 303.07 |

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Versions](versions)

The [phase replay](../fifo-status-bounds/) located six persistent p99
misses within timed STATUS calls. The [budget probe](../../dec31/trace-budget-edges/)
had found short head refills on a different schedule. Here we test whether
limiting **only serial** to five refill entries reduces stalls at unchanged
periods. Earlier [short8](../../dec31/trace-short-refill/) changed both
endpoints and used a different collector.

## Configuration

One QEMU Arm virt TCG vCPU runs seL4 MCS. The [private delta](delta.patch.gz)
over [FIFO25](../trace-fifo25/) sets serial extra refills to three and
checks the actual configuration argument before reporting 56/3/56 in
requester, serial, collector order. The launch reader checks that marker.
In seL4 e60776ac, include/object/structures.h defines two minimum entries
and src/object/schedcontrol.c adds them to the requested extra count.
At 1000 µs per 25 ms, dividing budget by capacity gives 200 µs per
entry. Actual amounts vary. A full queue can delay and merge the tail
in src/kernel/sporadic.c. We did not instrument the kernel here.

Both configurations use 4% per role, zero flags, priorities 150/225/235
and the same pressure workload. Each generation alternates plain and
traced order, with a direct STATUS and 64 synchronous batch decisions
including four denials per arm. Tracing includes the shared wake and
drain. Cost is measured against the same boot's plain arm across all
100 generations. Combined ranks use per-generation sums. Require less
than 5% median rate loss and less than 10% p99 latency increase in
each scope, with the one-second pending limit intact.

## Reproduce

Use a dedicated clean [launch checkout](base) with the [lab setup](../../jan01/trace-frame-five/).
Set TRACE_FRAME_LAB, MICROKIT_SDK and SEL4_SDK to absolute paths.
The launch path affects image hashes. The [reader parent](parent)
is separate. Live requires an unused output directory. Replay requires
the archived logs and Rust dependencies. Generate the ignored lockfile
with cargo generate-lockfile --offline in a fresh archive.

    unset SCHED_WORK FIFO3_SCREEN
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo3-live SCHED_WORK="$(mktemp -d)/live"
    make GUEST_OS=none qualification-trace-fifo3-replay
    make GUEST_OS=none qualification-trace-fifo3-screen
    make GUEST_OS=none qualification-trace-fifohalf-replay
    make GUEST_OS=none qualification-trace-fifo25-replay
    make GUEST_OS=none qualification-trace-fifo-drain-replay
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

## Checks

All eight [launches](live.gz) exited zero. The receive pressure test
and final restored boot passed. The launch tree was clean afterward.
The additional guard that compares all seven patched files to FIFO25
plus the three-file delta ran separately after launch began and is now
a live and replay prerequisite. The [replay](fifo3-replay.gz) verifies
schedule, image, protocol, pressure, ordering and capture uniqueness.
The [cost screen](fifo3-screen.gz) requires all three candidates and
returned Make exit 2 as expected.

Of 300 traced batch intervals per profile, 70 candidate and 178 control
intervals fell within 1 ms of 25 ms. The corresponding counts around
50 ms were 103 and 33. A separate sort of the 100 raw batch-ticks
rows per boot produced the [absolute times](absolute.txt), with plain
median and p99 followed by traced median and p99 in ms. The unchanged
deadline and both plain and traced timings remain in the captures.

The [fresh archive](archive.gz) reproduced all six PILOT rows, the six
BATCH_BANDS rows and the screen counts. Substituting the first candidate's
log for the second in that archive [failed](duplicate.gz) on duplicate
guest timing. The [host suite](host.gz) passed with 774 passed and 223
ignored in the focused Rust tests. It covers wrong roles, refill counts,
control substitution and changed schedule in timed and receive captures.
All three earlier replay targets above passed.

# Seventeen serial refill entries under FIFO pressure

**Keep the production scheduler unchanged.** Only two of three FIFO15
boots met all six cost limits in the [initial rotation](order).
The first missed batch and combined median and p99 limits.
Even the two passing boots had slow untraced batches. Their plain
medians reached 73.75 and 74.31 ms, against 51–52 ms for the fresh
FIFO25 controls. Traced medians remained near 75 ms across both
profiles. Lower *relative* costs here do not establish faster execution.

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Initial criteria](criteria.txt) · [Replication criteria](replication.txt) ·
[Host CPU sets](topology) · [Tool versions](versions)

The [previous experiment](../trace-fifo3/) allowed five serial refill
entries. It preserved direct costs but lost over 47% median batch
throughput. The [delta](delta.patch.gz) from FIFO25 tests an intermediate
17 entries (two required plus 15 extra). The loader, CPU reservations,
priorities, capability distribution and workload remain fixed.
The three application ELF digest lists agree in all six timed boots.
Each boot pairs plain and traced execution over 100 generations.
Each pair of percentages below gives median rate loss / p99 latency
increase. The last two columns give batch medians in ms. Elapsed time
includes scheduling and host delays.

## Initial comparison on CPUs 16,18,20,22

| Boot | Direct | Batch | Combined | Plain ms | Traced ms |
|---|---:|---:|---:|---:|---:|
| fifo25-1 | 4.89 / 4.75 | 31.14 / -22.03 | 30.49 / -15.37 | 51.34 | 74.57 |
| fifo25-2 | 7.29 / 5.48 | 31.41 / 33.12 | 31.08 / 43.61 | 51.02 | 74.38 |
| fifo25-3 | -0.03 / -0.51 | 30.13 / -7.22 | 28.03 / -6.81 | 51.75 | 74.07 |
| fifo15-1 | 3.54 / 2.91 | 17.87 / 61.08 | 9.68 / 60.31 | 61.78 | 75.22 |
| fifo15-2 | 0.5 / -5.87 | 1.11 / 0.15 | 1.65 / -2.16 | 73.75 | 74.57 |
| fifo15-3 | 1.89 / -1.92 | 2.31 / 1.45 | 3.01 / 0.72 | 74.31 | 76.07 |

The [raw sort](absolute.txt) gives plain median and p99 followed by
traced median and p99 in ms. The [replay](fifo15-replay.gz) verifies
image identities, role-specific schedules, pressure, protocol, ordering
and prior capture exclusion. All [eight launches](live.gz) passed,
including serial receive pressure and the final restored stock boot.
The [screen](fifo15-screen.gz) correctly exited 2. All three FIFO25
controls missed at least one limit.

A [fresh archive](archive.gz) reproduced the six PILOT rows, six
BATCH_BANDS rows and the screen totals. Reusing the entire first
rotation as [its own predecessor](reused.gz) and substituting the
first candidate log for the [second candidate](duplicate.gz) each
failed on duplicate guest timing. The [host suite](host.gz) passed
with 774 focused tests and 225 ignored. FIFO3, FIFO28 and FIFO25
replays also passed.

## Repeat the comparison

Use the dedicated [launch checkout](base) and [lab setup](../../jan01/trace-frame-five/).
The launch path affects the image pins. Set TRACE_FRAME_LAB, MICROKIT_SDK
and SEL4_SDK to absolute paths. For archive replay generate the ignored
lockfile with cargo generate-lockfile --offline. Use a clean output
directory per live rotation and the [reader parent](parent) plus this change.

    unset SCHED_WORK FIFO15_SCREEN FIFO15_PRIOR
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    taskset -c 16,18,20,22 make GUEST_OS=none qualification-trace-fifo15-live SCHED_WORK="$(mktemp -d)/live"
    make GUEST_OS=none qualification-trace-fifo15-replay
    make GUEST_OS=none qualification-trace-fifo15-screen
    make GUEST_OS=none qualification-trace-fifo3-replay
    make GUEST_OS=none qualification-trace-fifo28-replay
    make GUEST_OS=none qualification-trace-fifo25-replay
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

## Repeat on CPUs 8,10,12,14

The [repeat](repeat/order) ran after the concurrent dual-guest rehearsal
ended. All eight [boots](repeat/live.gz) passed their protocol checks.
The image and ELF digest lists matched the corresponding initial boots.
The [replay](repeat/replay.gz) checked for duplicate timings across
rotations. Only **one of three** candidates and one control passed all
costs. The second and third candidates missed direct median loss.
The third also missed batch and combined p99. The [screen](repeat/screen.gz)
exited 2. Neither rotation qualifies for the 30-boot gate.

| Boot | Direct | Batch | Combined | Plain ms | Traced ms |
|---|---:|---:|---:|---:|---:|
| fifo25-1 | 10.08 / -6.01 | 6.94 / 57.1 | 14.94 / 57.08 | 25.27 | 27.15 |
| fifo25-2 | -6.25 / 1.6 | 2.09 / 1.37 | 2.22 / 1.37 | 25.18 | 25.72 |
| fifo25-3 | 5.34 / 368.43 | 1.18 / 0.96 | 2.13 / 0.93 | 25.24 | 25.54 |
| fifo15-1 | -1.62 / -0.99 | 2.75 / -9.88 | 4.9 / -11.13 | 25.35 | 26.06 |
| fifo15-2 | 10.33 / -3.45 | 1.68 / 0.48 | 1.62 / 0.42 | 25.31 | 25.74 |
| fifo15-3 | 5.22 / 1.27 | 1.52 / 55.97 | 1.56 / 38.38 | 25.27 | 25.67 |

Plain batch medians returned to 25–26 ms in all six boots. Host CPU
class and concurrent activity changed together. Neither factor alone
can be isolated by this comparison.

    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo15-live SCHED_WORK="$(mktemp -d)/live"
    export FIFO15_PRIOR="$PWD/docs/qualification/jan02/trace-fifo15"
    export SCHED_WORK="$FIFO15_PRIOR/repeat"
    make GUEST_OS=none qualification-trace-fifo15-replay
    make GUEST_OS=none qualification-trace-fifo15-screen

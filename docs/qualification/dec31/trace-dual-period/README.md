# Extending both ends of serial IPC · #492

[Criteria](criteria.txt) · [Launch order](order) · [Tools and host](versions) · [Images](images) · [Full captures](paired/)

In the [previous requester trial](../trace-request-depth/) all three
deep boots met direct p99, but two missed batch p99. Here the serial
service receives a longer burst and period alongside that requester.
Each service still has a nominal 4% share. Burst size and period
change together. There is no coordinated phase start.

| Profile | Requester budget / period | Serial | Collector |
|---|---|---|---|
| stock | 2 / 50 ms | 2 / 50 ms | 2 / 50 ms |
| deep | 4 / 100 ms | 2 / 50 ms | 2 / 50 ms |
| tandem | 4 / 100 ms | 4 / 100 ms | 2 / 50 ms |

Every row uses 56 extra refills for each context, flags zero and
priorities 150 / 225 / 235. The private root checks configured
arguments and identities before reporting the schedule. The replay
requires the exact schedule, rejects changed refill counts, budget,
period and swapped service reservations, then checks the existing
authority, pressure, delivery and cost evidence. Cross-boot comparisons
use separate QEMU processes on a shared host. Affinity limits placement
without reserving cores. Timing differences cannot establish causality.

## Decision

Keep the stock schedule. The tandem profile passed batch p99 twice
in three boots, versus zero of three for deep. It missed all three
p99 limits on its first boot, direct median rate on its second and
batch median rate on its third. Even stock passed all six limits only
once. No candidate earned a new 30-boot campaign. The earlier
[full campaign](../../dec29/trace-bounded/) remains failed.

Each cell reports median rate loss / p99 latency increase as percentages
relative to that boot's own plain arm. Negative values favor tracing.
The unrounded limits remain strictly below 5% and 10% respectively.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | -2.39 / -0.3 | -2.12 / 2.01 | -1.62 / 2 |
| stock-2 | 1.14 / 5918.94 | 4.98 / -24.74 | 5.38 / -24.72 |
| stock-3 | 2.59 / -91.12 | 76.19 / -30.95 | 75.78 / -30.95 |
| deep-1 | 7.05 / -90.06 | 12.09 / 73.7 | 9.85 / 77.79 |
| deep-2 | 5.66 / 368.81 | -8.73 / 28.6 | -8.29 / 10.1 |
| deep-3 | 8.5 / -99 | 12.66 / 34.14 | 11.39 / 34.44 |
| tandem-1 | -4.51 / 226.68 | -126.57 / 37.6 | -87.52 / 37.25 |
| tandem-2 | 14.27 / -61.38 | -3.59 / -10.99 | -5.27 / -5.49 |
| tandem-3 | 2.85 / -49.82 | 9.85 / -1.03 | 4.82 / -1.18 |

## How much tail delay would have to disappear?

The [joint tail reader](../../../../xtask/src/qualification/trace_joint_tail.rs)
holds the plain arm fixed. For each scope, the largest allowed integer
sample is floor((11 × plain p99 − 1) / 10). At most one of 100 traced
samples may exceed it. Direct, batch and same-generation sum each get
one such exception, possibly in different generations. The reader
recomputes all six p99 ranks and checks the original report.

For each row, try every unused subset of the three exceptions. Clip
direct and batch separately where required, then clip their sum. A
reduction to either component also reduces the sum. Subject to the
individual floors, any residual excess over the sum limit can be
removed from either component with the same total cost. Keep the
least cumulative cost for each of eight possible sets of consumed
exceptions. Later rows depend only on which exceptions remain. An
independent exhaustive test enumerates adjusted component values on
small inputs, including frozen direct intervals.

JOINT_TAIL reports the minimum total traced ticks removed across 100
generations, allowing each component to fall to one tick. The restricted
columns freeze direct (only_batch), freeze batch (only_direct), or
preserve at least the measured through-return interval on every direct
call (keep_direct_ipc). Null means impossible under those assumptions.
The latter still allows the entire batch to fall to one tick. This
optimistic calculation ignores median rate requirements and cannot
predict a scheduling change. No adjusted time enters acceptance.

## Reproduce

Use the [lab revision](base) in a private checkout with the recorded
SDK, submodules, Linux tools and offline Cargo cache. The [reader
parent](reader-base) matches that revision for kernel, platform,
services, tests/child-spawn, Makefile and xtask/src/cmd_test.rs.
This uses a separate lab build with its own loader and image hashes.
Never substitute these pins into an older series.

Set e to this archive's absolute path, MICROKIT_SDK and SEL4_SDK to
the recorded SDK. For each row in order apply exactly one patch to
clean sources, or none for stock and restored. Reverse each applied
patch after the row. Use tandem for RX and replace test-trace-paired
with test-serial-rx-pressure. Preserve combined output as
paired/NAME.log.gz, Make status as paired/NAME.rc and the sha256sum
line as paired/NAME.sha256.

For tandem only

    gzip -dc "$e/tandem.patch.gz" | git apply -

For deep only

    gzip -dc "$e/../trace-request-depth/deep.patch.gz" | git apply -

For each launch

    /usr/bin/timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

On the evidence branch run

    make GUEST_OS=none qualification-trace-dual-period-replay
    make GUEST_OS=none qualification-trace-dual-period-screen
    cargo test --locked --offline -p xtask --lib joint_tail
    taskset -c 20-23 make -k GUEST_OS=none $(cat "$e/regressions")
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Regression evidence

All 53 [listed targets](regressions) passed in the [regression run](regressions.gz).
The [additional run](prior.gz) includes the phase replay. Host
checks overlapped some boots. These are elapsed times on a shared
machine. Across the 297 JOINT_TAIL rows in the regression run,
89 already met the three tail limits. Freezing batch made the three
limits jointly impossible in 155 rows. Freezing direct did so in 88.
Both restrictions independently failed in 43. In 86 rows even
retaining just direct through-return time made the limits unreachable.
These are overlapping counts from diverse historical workloads,
without a statistical independence or representativeness claim.
This explains why optimizing only the publication copy has limited
scope at fixed timings. It cannot rule out secondary effects on IPC
or scheduling in a rebuilt image.

To check the counts from the regression log, select JOINT_TAIL rows
and count zero joint cost, null only_direct, null only_batch, both
null, and null keep_direct_ipc respectively. Each row uses the
measurements of a single boot. Historical gates remain unchanged.

## Validation and implications

[Replay](replay.gz) passed the nine comparisons, [RX recovery](paired/rx.log.gz)
and the [stock restoration](paired/restored.log.gz). The restored
image hash matched all three stock launches. Restoration checked
protocol and image identity. It also missed costs, including 84.76%
batch median rate loss. The [strict screen](screen.gz) exited 2.
[Duplicate injection](mutation.gz) exited 2 on a repeated guest timing
series. To repeat the negative test copy paired into a separate
directory, replace tandem-2.log.gz there with tandem-1.log.gz and
point SCHED_WORK at the parent of the copied paired directory.

Tandem-1 had two samples above each of its three ceilings. The least
total reduction satisfying the tail limits was 5,519,035 guest ticks
(88.305 ms summed across generations). Neither reducing just direct
nor reducing just batch could suffice. Even allowing both, keeping
the observed direct through-return intervals intact failed. Tandem-2
missed direct median rate already at return according to DIRECT_RATES.
Tandem-3 missed only batch median rate. This leaves a specific obstacle
to publication-only changes in the frozen measurements. Neither a
uniform clock adjustment nor dropping outliers is justified.

[Focused tests](units.gz) passed including strict equality and the
exhaustive comparison. [Host suite](host.gz) passed with 669 focused
tests and 154 ignored. Production schedules, thresholds and authority
remain unchanged. These are private QEMU experiments and host analysis.
No new OS gate, physical measurement or release qualification is claimed.

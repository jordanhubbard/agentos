# Host run queue delay and paired serial costs

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Tools and CPU siblings](versions) ·
[Base](base) · [Launch order](order) · [Private launcher](launcher.patch.gz)

## Decision

Keep the default launcher and leave #492 open. One of six boots met all
six limits. All median rate checks passed. Every miss was a p99 miss.
The [raw replay](replay.gz) binds the placement receipts to the launcher
PID, verifies both image hashes, checks pressure, authority, timing and
service receipts, and rejects malformed or duplicate thread rows.

| Boot | Mask | vCPU wait ms | Required at least ms | Failed p99 scopes |
| --- | --- | ---: | ---: | --- |
| [Group 1](paired/group-1.log.gz) | 8,10,12,14 | 95.876 | 29.537 | direct, combined |
| [Single 1](paired/single-1.log.gz) | 8 | 416.042 | 80.090 | direct, batch, combined |
| [Single 2](paired/single-2.log.gz) | 8 | 393.865 | 79.422 | batch, combined |
| [Group 2](paired/group-2.log.gz) | 8,10,12,14 | 83.091 | 39.629 | batch, combined |
| [Group 3](paired/group-3.log.gz) | 8,10,12,14 | 47.402 | 0 | none |
| [Single 3](paired/single-3.log.gz) | 8 | 331.793 | 127.008 | batch, combined |

Whole-boot wait exceeds the lower bound in all five misses. This leaves
the cause unresolved. The next discrimination requires observing waits
inside individual measured intervals. Restricting the process to one
logical CPU did not produce a single passing boot. These observations
give no reason to change the cost gate or run a new 30-boot acceptance
campaign on either mask.


## Question

The [service timing trial](../../dec28/trace-service-clock/) located
long waits around IPC handoff. The [split placement study](../../dec25/trace-split/)
sampled part of each boot. Here QEMU names its threads. After serial
validation and before shutdown the Linux test launcher reads the
cumulative runnable wait of the single CPU 0/TCG thread from schedstat.
The other two threads are recorded separately. The second column
of [schedstat](https://docs.kernel.org/scheduler/sched-stats.html) is time waiting on a run queue, in nanoseconds.
No guest callbacks are installed. This is a host-side diagnostic.
The original cost reader rejects the marked launcher.

All pilots use the [bounded wait](../trace-bounded/) release image
on Arm virt, seL4 MCS, one Cortex-A57 vCPU and a 62.5 MHz guest
counter. The affinity mask applies to the entire launcher and QEMU.
It grants no exclusive use of host cores. A single boot measures
100 generations with both plain and traced STATUS and 64-call
batches under pressure. The ordinary direct, batch and combined
thresholds remain strict at 5% median rate loss and 10% p99 growth.

## Interpretation

The [replay](../../../../xtask/src/qualification/trace_host_wait.rs)
asks how much traced time would have to disappear if the baseline,
guest work and scheduling remained fixed. Each reduction must be
nonnegative. One sample may exceed the p99 ceiling. The cheapest
choice is to leave the largest alone. Clip the rest to the greatest
integer strictly below 1.1 times the baseline p99. To satisfy the
rate limit also constrain the sum of ranks 50 and 51 to strictly
below 20/19 of the corresponding baseline sum. Lowering rank 50
can only help rank 51 by the same amount and may cost reductions
on earlier ranks. Therefore maximize the lower middle rank subject
to that sum and the sorted order, then maximize the upper one.
A host test checks this solution against enumeration of feasible caps.

The direct and batch observations are disjoint. Sum their two minimum
reductions and compare with the minimum for generation-wise combined
durations. Use the larger as a necessary lower bound. Never add the
combined requirement twice. Each guest tick represents 16 ns.

If that lower bound exceeds the whole vCPU thread's recorded wait,
even assigning all of that wait to the most advantageous traced
intervals would be insufficient under this model. Passing this
necessary condition cannot establish causation. A wait can fall
outside the measured windows, affect the baseline or change when
the guest runs across a scheduling boundary. Blocked time and waits
on other threads are separate. No time is removed from the verdict.

## Reproduction

Use the [four-board Microkit SDK setup](../trace-bounded/README.md)
in a clean checkout on a Linux host with these CPU numbers and
QEMU thread naming support. The launcher patch is diagnostic only.
Run from the repository root. Collect stdout and stderr separately
per boot in a fresh directory.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
w=docs/qualification/dec29/trace-host-wait
out=$(mktemp -d)
mkdir "$out/paired"
gzip -dc "$w/launcher.patch.gz" | git apply -
for id in group-1 single-1 single-2 group-2 group-3 single-3; do
    mask=8
    case "$id" in group*) mask=8,10,12,14;; esac
    rc=0
    timeout -k 10 550 taskset -c "$mask" make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$id" 2>&1 || rc=$?
    gzip -nc "$out/$id" >"$out/paired/$id.log.gz"
    echo "$rc" >"$out/paired/$id.rc"
done
gzip -dc "$w/launcher.patch.gz" | git apply -R -
make GUEST_OS=none qualification-trace-host-wait-replay SCHED_WORK="$out"
taskset -c 16-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-trace-host-wait-replay qualification-trace-turn-tag-replay qualification-trace-bounded-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [initial host run](host.gz) caught an incorrect expected value in
the new tied-rank test. Lowering the middle sum by one tick when all
100 values equal 20 requires lowering 50 observations by one tick
each. The calculation returned 50. After fixing the assertion the
[host suite](host-final.gz) passed 659 focused tests with 140 ignored.
[Three replay targets](checks.gz) passed, including the expected
rejection of an altered endowment count. The [restored launcher](restored.gz)
booted the same stock image without the diagnostic marker and passed
the protocol. It missed direct and combined costs. No production
launcher, guest, scheduler, budget or release gate change remains.

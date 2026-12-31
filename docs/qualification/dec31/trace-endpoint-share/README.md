# Sharing CPU time between the requester, serial service and collector

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Ordinary criteria](criteria.txt) · [Probe criteria](phase-criteria.txt) ·
[Host, SDK and kernel](versions) · [Order](order) · [Image identities](images)

The [previous deep requester runs](../trace-deep-sporadic/) met
direct p99 but required large batch reductions under the fixed-sample
model. The [earlier group measurements](../../dec25/trace-reservations/)
placed most long intervals before decision 64. We test whether moving
two CPU percentage points from the collector to one endpoint helps.
Each row specifies separate MCS scheduling contexts. Times are budget
and period in milliseconds.

| Profile | Requester | Serial | Collector | Nominal shares |
|---|---:|---:|---:|---|
| stock | 2 / 50 | 2 / 50 | 2 / 50 | 4%, 4%, 4% |
| deep | 4 / 100 | 2 / 50 | 2 / 50 | 4%, 4%, 4% |
| [sender](sender.patch.gz) | 6 / 100 | 2 / 50 | 1 / 50 | 6%, 4%, 2% |
| [server](server.patch.gz) | 4 / 100 | 3 / 50 | 1 / 50 | 4%, 6%, 2% |

The total remains 12%. The changed profiles give one endpoint a
larger burst and cut the collector's reservation in half. A busier
collector could lose more data or miss its deadline. Neither changed
profile preserves the stock per-role contract. Priorities 150/225/235,
active startup, flags zero, 56 extra refills per role and the child
pressure workload stay fixed. The root checks the configuration
arguments and bindings before emitting the schedule. The private
launcher checks that schedule. The ordinary gate retains its original
requirements.

## Ordinary observations

Retain stock. All 12 comparison boots completed 100 paired generations.
Only stock-1 and server-1 passed every cost. The requester increase
missed direct and batch p99 in all three. The serial increase missed
only batch p99 on its second boot, then missed direct p99 and both
batch and combined throughput on its third. Neither qualified for
a new 30-boot campaign. The [existing campaign](../../dec29/trace-bounded/)
remains failed.

Each cell gives median throughput loss / p99 increase in percent,
relative to that boot's plain arm. Negative values favor tracing.
The limits are strictly below 5% and 10% using unrounded guest ticks.
The same deep schedule passed direct p99 three times in the previous
experiment and only once here. Placement limits do not reserve the
shared host, and these comparisons cannot establish causation.

| Run | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 3.52 / -95.79 | 0.73 / -17.51 | 0.84 / -18.88 |
| stock-2 | -0.44 / -92.64 | -1.6 / 22.05 | -1.8 / 1.01 |
| stock-3 | 7.65 / -9.53 | -40.69 / 7.65 | -5.09 / -1.13 |
| deep-1 | 10.13 / 27.47 | 7.22 / 60.99 | 5.74 / 60.97 |
| deep-2 | 0.23 / -56.04 | 0.54 / 26.81 | 0.64 / 26.62 |
| deep-3 | 6.03 / 211.93 | 14.42 / 2.82 | 15.05 / 2.85 |
| sender-1 | 14.95 / 826.06 | 70.47 / 28.64 | 70.23 / 29.51 |
| sender-2 | 4.21 / 389.97 | 18.47 / 67.64 | 18.43 / 67.5 |
| sender-3 | 10.82 / 1260.56 | -78.99 / 30.81 | -6.21 / 30.79 |
| server-1 | -2.64 / -96.46 | 1.94 / 0.47 | 1.92 / 0.31 |
| server-2 | 2.92 / -19.16 | -63.93 / 46.86 | -3.29 / 4.42 |
| server-3 | 4.63 / 2701.64 | 79.43 / -2.76 | 79.98 / -2.83 |

Both receive-pressure tests passed, including the private serial
page, overflow, recovery and IRQ input checks. The first restoration
matched the three stock images. [Ordinary replay](replay.gz) accepted
all 15 protocol runs. The [sender](sender.gz) and [server](server.gz)
cost checks returned 2 as required for failed screens. Negative replay
on separate copies of paired returned 2 after replacing sender-2.log.gz
with sender-1.log.gz ([duplicate timings](duplicate.gz)) or removing
server-1.rc ([missing receipt](missing.gz)). The latter initially
reported only the operating system error. The final reader names
the [missing file](missing-final.gz). Set SCHED_WORK to the copy's
parent for either negative test.

## Instrumented transfers

The [pinned observer](../../dec25/trace-batch-budget/probe.c)
has privileged VM register access. Use it only in this private lab.
[Markers](markers.patch.gz) surround the two scheduling context
bindings and expose the batch timestamps to the observer. The host
and parent each mark diagnostic runs. The reader tests exclusion from
ordinary measurement even after removing either marker separately.
These extra instructions and register callbacks affect timing.

Each batch has 64 matched requester Calls and serial ReplyRecv
transfers. Within a [call row](../../dec25/trace-batch-budget/#what-the-observer-measures)
the kernel compares the available refill with consumption. The
reader checks whether the first attempt required a retry against
the 1,250-tick minimum on each side. It sums the five disjoint spans
below to the guest's batch duration. The timestamps are guest counter
readings. They include scheduling and observer delay.

1. Batch start or previous accepted reply comparison through the
   first Call comparison.
2. First through accepted Call comparison.
3. Accepted Call comparison through the first ReplyRecv comparison.
4. First through accepted ReplyRecv comparison.
5. Last accepted ReplyRecv comparison through batch end. This also
   covers return, final validation and any trace publication and drain.

The [reader](../../../../xtask/src/qualification/trace_endpoint.rs)
subtracts each phase in turn from all traced batches, and separately
subtracts both retry spans together. It retains at least one tick per
batch and pairs the remainder with the original direct sample from
that generation before sorting. Plain timings stay fixed. The
subtractions bound what removing those recorded intervals alone
could accomplish. They cannot predict a new schedule.

[Replay](phases-final.gz) matched 38,400 calls across 600 batches.
Each row below covers the traced half of one boot (6,400 calls).
Long counts include full intervals of at least 25 ms. Both vectors
follow the five phases above. The last column breaks down the traced
batch at rank 99, in ticks of the 62.5 MHz counter.

| Profile | Retried Call / ReplyRecv | Long counts | Generation | Rank 99 spans |
|---|---:|---|---:|---|
| deep | 360 / 52 | 6,49,4,10,14 | 95 | 236674,0,3339147,5806418,3274608 |
| sender | 122 / 165 | 3,23,12,26,32 | 14 | 277994,0,3171666,5956183,6281702 |
| server | 684 / 0 | 3,54,1,0,4 | 51 | 3100565,6680476,320349,0,2444798 |

The server boot had no traced ReplyRecv retries and the most traced
Call retries. One boot per profile cannot establish causation. The
table below gives batch p99 ticks after independently reranking each
hypothetical change over all 100 generations.

| Profile | Plain | Traced | Drop Call retry | Drop ReplyRecv retry | Drop trailer | Drop both retries |
|---|---:|---:|---:|---:|---:|---:|
| deep | 9448740 | 12656847 | 12251194 | 9552574 | 9878266 | 6850429 |
| sender | 9392005 | 15687545 | 15687545 | 12211395 | 9405843 | 9731362 |
| server | 12399728 | 12546188 | 5816017 | 12546188 | 10101390 | 5816017 |

Removing Call retries alone leaves deep and sender over budget.
Removing ReplyRecv retries alone brings deep inside both batch and
combined limits while sender still misses. Removing the trailer alone
suffices for sender and only the batch limits on deep. Server already
met both scopes in this instrumented run. Removing both retry spans
brings all three inside those two scopes in the model. Direct costs
remain unchanged and unqualified. The next experiment should address
refill delays at both endpoints together.

## Validation

All 19 QEMU boots completed their protocol checks. Both stock
restorations matched the stock image digest. The [first probe replay](phases.gz)
checked all CSVs then looked for probe/paired/restored.rc. Correcting
the reader to use probe/restored.rc allowed replay of the same boots.
Substituting sender.csv.gz for server.csv.gz under a copy of probe
[failed at window 1](cross.gz) with a tick mismatch. For this test set
SCHED_WORK to the directory containing the modified probe directory.

The [rank test](unit.gz), [comparison replay](comparison-final.gz)
and [host suite](host-final.gz) passed (672 focused tests, 157 ignored).
The [first archive run](regressions.gz) omitted the explicit SCHED_WORK
needed by the [batch reader](batch-archive.gz). All [58 replay targets](regressions)
passed with the commands below on the [final reader](regressions-exact.gz).
The final [sender](sender-final.gz) and [server](server-final.gz)
screens still failed. No scheduling change advances to the 30-pair gate.

## Reproduce

Use the [lab commit](base) and the recorded release SDK in a private
checkout with the pinned submodules, Clang, Linux tools and offline
Cargo cache. Set e to this directory's absolute path. Set SEL4_SDK and
MICROKIT_SDK to the recorded SDK path. The [reader parent](reader-base)
and lab revision match for kernel, platform, services, tests/child-spawn,
Makefile and xtask/src/cmd_test.rs. The lab build path affects image
identity. Never replace pins to accept other binaries.

Follow [order](order), using one patch at a time for deep, sender or
server and clean sources for stock and restored. Use the indicated
schedule for each rx launch. Reverse the patches after every boot.

    gzip -dc "$e/../trace-request-depth/deep.patch.gz" | git apply -
    gzip -dc "$e/sender.patch.gz" | git apply -
    gzip -dc "$e/server.patch.gz" | git apply -

For each entry save combined output as paired/NAME.log.gz, the Make
exit code in NAME.rc and the image digest line in NAME.sha256.
Use test-serial-rx-pressure instead of test-trace-paired for rx.

    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img

For the separate [probe runs](probe/order) use an absolute private
SCHED_WORK with the [pinned header](../../dec24/trace-scheduler/README.md).
Build the observer from the evidence checkout. Return to the lab,
apply the schedule patch, then the marker patch. Use the same paired
command and save receipts under probe plus the compressed CSV per
profile. Reverse both patches and unset both probe variables before
the last restoration.

    make GUEST_OS=none qualification-trace-batch-budget-probe
    gzip -dc "$e/markers.patch.gz" | git apply -
    export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
    export AOS_SCHED_OUT="$SCHED_WORK/$profile.csv"

Unset SCHED_WORK for archived tests in the evidence checkout.

    make GUEST_OS=none qualification-trace-endpoint-replay
    make GUEST_OS=none qualification-trace-endpoint-sender
    make GUEST_OS=none qualification-trace-endpoint-server
    make GUEST_OS=none qualification-trace-endpoint-phases
    taskset -c 20-23 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

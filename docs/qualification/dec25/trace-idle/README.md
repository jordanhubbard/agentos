# Validating the idle requester slot under trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Campaign criteria](series.txt)

## False acceptance and boundary

On 5d751935, a [test fault](counter.patch.gz) in the actual PL011
service replaced RX count with 1 for every successful STATUS on a
nonzero slot. The old paired probe [passed](corrupt-before.log.gz).
Its STATUS transport checks covered framing but allowed arbitrary
counters. These measurements cannot qualify. With the new parent the
same injection [failed](corrupt-after.log.gz) with unexpected idle slot
status before timing credit. The fault exists only in the private build.

During fixed pool pressure the parent has no receive grant and sends
trace bytes through the collector's slot. Its own log slot should have
no RX, TX or error activity. The parent now checks this and the default
115200 rate after validating every successful eight-word STATUS frame,
including calls during the stall. Denials must still have the canonical
BAD_SLOT reply. Slot traffic from other clients or driver corruption
that changes those fields invalidates the measurement. The check cannot
detect a driver that supplies plausible but false data.

This property belongs to the fixed probe. The generic protocol permits
all counter values. The RX image deliberately receives and writes and
does not assert this property. xtask requires one idle receipt before
the framing receipt for fixed probes, rejects it in other live profiles
and records idle_slot_verified per boot in images.json. The paired and
adjacent series require it for qualification. Historical reports remain
readable without conferring new evidence. No extra IPC or clock reads
were added and the counter checks are included in the timed Call path.

## Candidate screen

The [private alternative](fused.patch) compares one of two complete
expected frames in a single predicate. It keeps the existing request,
seL4_Call and subsequent caller checks. [Criteria](fused.txt). The
[oracle](oracle.c) checks mixed headers and payloads and every single-bit
change across 12 input words for each combination. Both [Clang](clang.txt)
and [GCC](gcc.txt) passed 12,304 comparisons under ASan and UBSan.
The first build attempt used the freestanding include path for system
headers and lacked the host define. Use the corrected command below.
These cases are a regression check, not a proof of equivalence.

Each cell shows median rate loss % / p99 increase % against plain timing
within that boot. Lower is better. Negative values mean a lower observed
cost. No inference about speedup across independent boots follows.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[Reference 1](paired-1.log.gz)|8.74 / 321.56|18.73 / 84.40|49.88 / 84.26|
|[Reference 2](paired-2.log.gz)|6.51 / 106.63|2.90 / 3.99|2.47 / 4.06|
|[Reference 3](paired-3.log.gz)|1.20 / 6.11|−0.27 / −5.87|−0.99 / −6.27|
|[Fused 1](fused-1.log.gz)|1.88 / −88.73|14.14 / −0.77|14.11 / −12.16|
|[Fused 2](fused-2.log.gz)|3.11 / −0.85|44.18 / −14.75|46.20 / −14.80|
|[Fused 3](fused-3.log.gz)|6.15 / −1.83|−5.50 / −0.82|−8.09 / −3.45|

All six completed the protocol. Only reference 3 met every cost limit.
Keep the simpler two checks. The separate series uses the reference.

## Commands

Use the [lab environment](../../runbook.md), Linux i9-14900KF, QEMU
10.2.1 TCG Arm virt with one Cortex-A57 and 2 GiB, Microkit SDK
2.3.1-agentos-e60776ac-cr2. Separate local build trees shared a host
and used different affinity masks. Their Git metadata predates these
changes. The [source list](source.gz) records the actual build inputs.
No hardware was exercised. Each top-level Make log has an associated
.rc file. Concurrent host load can affect all timings.

    proof=docs/qualification/dec25/trace-idle
    gzip -dc "$proof/source.gz" | sha256sum -c -
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    for t in test-log-ring-host test-trace-paired test-trace-paired test-trace-paired test-serial-rx-pressure test-trace-adjacent test-trace-batch; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300
    done
    for t in test-trace-early test-trace-slices test-trace-equal; do
        timeout -k 15 600 taskset -c 0,2,4,6 make -j4 "$t" QEMU_TEST_TIMEOUT=300
    done
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300
    timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired

For each injection use a disposable copy with the absolute proof path.
For the old control start at 5d751935. For rejection use this change.

    gzip -dc "$proof/counter.patch.gz" | patch -p1
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

For the fused screen use a separate disposable copy at this change.

    patch -p1 <"$proof/fused.patch"
    for cc in clang gcc; do
        "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined -DAGENTOS_TEST_HOST=1 -iquote kernel/agentos-root-task/include "$proof/oracle.c" -o "_build/compare-$cc"
        timeout 20 "_build/compare-$cc"
    done
    for i in 1 2 3; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done

## Qualification failed

[Live Make run](campaign.log.gz) and [offline replay](offline.log.gz)
returned 2. The [same image pair](series/images.json) ran on 30 boots.
[Timings](series/timings.json) matched except for the replay flag.
Other JSON reports matched byte for byte except the run-specific result.
[Replay archive](offline.tar.gz). The [earlier campaign](historical.log.gz)
also failed replay with [no idle credit](historical.tar.gz).

Of 30 consecutive new boots, 21 completed. All 21 had valid framing and
idle receipts, [authority and pressure](series/authority.json), bound
priorities and matching [summaries](series/summaries.json). Only boots
1, 5, 9, 15, 17 and 20 met all six cost limits. Counts below refer to the
21 complete boots. Misses can overlap.

|Scope|Rate loss ≥5%|p99 increase ≥10%|Pass both|
|---|---:|---:|---:|
|Direct|7|4|11|
|Batch|1|10|11|
|Combined|2|9|11|

Eight [drain deadlines](series/cutoffs.json) expired before the collector
signal. All eight came in even generations with a plain batch between
the traced direct request and the traced batch. Ending the measurement
at signal dispatch would still fail. The remaining deadline failure was
an untraced batch alone. Durations below use 62500 ticks per ms. For
the eight traced failures these are ages since the direct call began.

|Boot|Generation|Work|Elapsed ms|
|---|---:|---|---:|
|[10](series/10.log.gz)|54|Traced through drain|1201.907|
|[11](series/11.log.gz)|32|Traced through drain|1009.063|
|[14](series/14.log.gz)|94|Traced through drain|1051.841|
|[24](series/24.log.gz)|10|Traced through drain|1004.557|
|[25](series/25.log.gz)|42|Plain batch|1138.960|
|[26](series/26.log.gz)|34|Traced through drain|1002.467|
|[27](series/27.log.gz)|6|Traced through drain|1034.198|
|[29](series/29.log.gz)|58|Traced through drain|1251.287|
|[30](series/30.log.gz)|82|Traced through drain|1249.451|

In four complete boots [direct IPC p99](series/ipc.json) alone reached
the limit versus the full plain p99. Reducing work after the reply alone
would leave those misses at the recorded IPC durations. These observations
include time off CPU. Neither the ordering pattern nor the delays identify
a single cause.

For replay from this directory's archive, run from the repository root.

    proof=docs/qualification/dec25/trace-idle
    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$proof/series/$i.log.gz" >"$work/$i.log"
        cp "$proof/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired

## Regression coverage

The [gate](gate.log.gz) passed 47 board checks. [Host](final-host.log.gz),
[ring](host.log.gz) and [xtask](final-xtask.log.gz) passed. Rust reported
577 passes including a filtered subprocess, with 15 ignored. Separate
[RX pressure](test-serial-rx-pressure.log.gz), [batch](test-trace-batch.log.gz),
[adjacent](test-trace-adjacent.log.gz), [early](test-trace-early.log.gz),
[slices](test-trace-slices.log.gz) and [equal work](test-trace-equal.log.gz)
passed their functional checks. None substitutes for the cost gate.

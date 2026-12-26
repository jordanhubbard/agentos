# Ordinary Arm peer deadline under child churn

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Original criteria](criteria.txt) · [Concurrent criteria](waves.txt)

## What changed

The [caec53f1 gate](../serial-baud/README.md#full-regression-gate-failed)
took 1.981 s on an untraced STATUS. At 10 ms per second a requester
can wait nearly the whole deadline for replenishment. The trace locates
the delay around the Call but cannot identify which context ran.

Only in the ordinary child-spawn image, root now assigns the parent
2.5 ms every 250 ms. This preserves 1% and trades burst capacity for a
shorter refill period. Serial retains 5 ms every 500 ms. Priorities
remain 150 and 225 respectively. No extra refills, clock changes,
retries, waits or deadline changes. The parent and serial service still
use separate scheduling contexts. Short and batch overrides take
precedence. No production guest or agent budget is changed.

The root receipt now follows successful ConfigureFlags and SetSchedParams
for both contexts. xtask rejects stale, duplicate or conflicting ordinary
receipts. Only the distinct pressure image uses the three 4% contexts
for paired costs. The ordinary image sends an immediate notification.

## Three consecutive ordinary child-spawn boots

Same requested affinity as the failing gate. Each row covers 100 plain
and 100 traced STATUS calls, including the usual lifecycle, authority,
trace stall, recovery and fault checks. The one-second bound applies to
every sample. Values include time off CPU. The immediate notification
costs remain high. None met both cost limits.

|Boot|Plain max ms|Traced max ms|Median rate loss %|p99 increase %|
|---|---:|---:|---:|---:|
|[1](child-1.log.gz)|495.606|495.816|70.75|288.75|
|[2](child-2.log.gz)|496.298|248.778|69.13|161.82|
|[3](child-3.log.gz)|247.590|249.687|69.94|75363.79|

[Third launch](child-3.command) · [Third image digests](child-3.sha256).
These observations neither establish a worst-case bound nor demonstrate
that the period caused the previous miss.

## Separate paired pressure pilot

These boots exercise the unchanged 4% profile. Every protocol check passed.
Only the third boot met every cost threshold. Values are median rate loss %
and p99 increase % against the respective plain samples. Negative values
mean lower observed cost in that run. Other tests ran concurrently.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|7.20 / 9.31|4.53 / −19.28|2.41 / −19.14|
|[2](paired-2.log.gz)|−15.17 / 44.76|1.90 / 3.64|1.80 / 20.91|
|[3](paired-3.log.gz)|−7.01 / −97.18|4.98 / −19.51|4.69 / −19.45|

Keep the strict 5% and 10% limits. This pilot cannot replace the required
30 consecutive boots. No hardware isolation, physical timing or release
qualification follows.

## Reproduction

Use the [lab setup](../../runbook.md), SDK 2.3.1-agentos-e60776ac-cr2 and
QEMU 10.2.1 TCG with Arm virt, one Cortex-A57 and 2 GiB per board. The
host was Linux on an i9-14900KF. Use separate build directories for
concurrent work. Unset AOS_TRACE_BATCH. Each Make log has a matching
exit status in a .rc file. The pressure tests need room for eight boards
at once. The harness retains per-wave serial logs and report.json under
the printed private _build/evidence directory.

    for i in 1 2 3; do
        timeout -k 15 600 taskset -c 1,3,5,7,9,11,13,15 make test-child-spawn QEMU_TEST_TIMEOUT=300
    done
    timeout -k 15 600 taskset -c 1,3,5,7,9,11,13,15 make test-log-ring-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300
    for i in 1 2 3; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    for target in test-peer-pressure-ordinary test-peer-pressure; do
        timeout -k 15 1280 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300
    done

## Concurrent boards

The original [short run](short/report.json) passed 24/24 before changing
the launcher. The launcher now accepts --peer-pressure=ordinary. Bare
--peer-pressure still selects short. Both run 3 waves of 8 fresh boards.
Each report identifies the profile, image and loader hashes, success,
timing and any failures by wave and slot. A hash change or a failing
board stops further waves. Compressed serial transcripts sit alongside
each report. The tests run on one host with an overlapping system gate.

|Launcher after change|Boards passed|Plain max ms|Traced max ms|
|---|---:|---:|---:|
|[Ordinary](ordinary/report.json) · [log](ordinary.log.gz)|24/24|472.999|498.436|
|[Short](short-final/report.json) · [log](short-final.log.gz)|24/24|498.262|498.776|

[Original short launcher log](short.log.gz) used the same command
with a 600 second process timeout. The target checks the deadline,
protocol and isolation independently of the reported cost fields.

[Host tests](waves-host.log.gz) passed after adding the selector.
[Rust tests](waves-xtask.log.gz) reported 576 passes and 15 ignored
including the filtered subprocess in the pass count. The [earlier
host](final-host.log.gz), [Rust](final-xtask.log.gz) and [log ring](ring.log.gz)
checks preceded the selector.

## Prior schedule control

The [control](control/report.json) used caec53f1 target sources and the
new ordinary wave selector, adjusted to require the old binding receipt.
[Control criteria](control.txt) · [log](control.log.gz). Run it in a
disposable checkout of this change before any subsequent source edits.

    git restore --source=caec53f1 -- kernel/agentos-root-task/src/main.c kernel/agentos-root-task/include/contracts/child_spawn_contract.h
    sed -i 's/parent 2500\/250000 us bound priorities 225\/150/parent 10000\/1000000 us/' xtask/src/cmd_test.rs
    timeout -k 15 1280 taskset -c 8,10,12,14 make -j4 test-peer-pressure-ordinary QEMU_TEST_TIMEOUT=300

The prior schedule passed all 24 boots too. It did not reproduce the
original deadline failure. For each boot take the larger of baseline_max
and traced_max, divide by 62500 for milliseconds and sort. Median is the
mean of entries 12 and 13. The 900 ms screen is descriptive only.

|Requester budget / period ms|Median boot maximum ms|Largest ms|Boots reaching 900 ms|
|---|---:|---:|---:|
|10 / 1000 (previous)|990.847|991.566|17/24|
|2.5 / 250 (ordinary)|248.859|498.436|0/24|
|5 / 500 (short)|496.367|498.776|0/24|

The new configuration had more observed deadline headroom in these
sequential campaigns. Host load and phase relative to replenishment can
differ. Only the short profile was run both before and after extending the
launcher and its image hashes matched.

There is a throughput tradeoff. The median of the host worker elapsed_ms
fields was 41.032 s under the previous schedule, 53.744 s under the
ordinary schedule and 47.132 s under the short schedule. Worker timing
begins after all boards in a wave have launched and covers waiting for
the complete child workload, including teardown checks. The ordinary
schedule ran about 31% longer by this measure in exchange for improved
observed per-request headroom. The workloads are concurrent, so these
figures do not isolate the effect of changing the parent burst limit.

## Regression gate

The [full gate](gate.log.gz) passed 47 board checks in one invocation
including Arm child-spawn, late-write, RX and two-guest VNET. It ran
on the final target sources with the new binding validator before
extending the host pressure selector. With the final selector and target
sources the [ordinary child](test-child-spawn.log.gz), [late store after
withdrawal](test-child-late-write.log.gz) and [RX](test-serial-rx.log.gz)
also passed independently.

    for target in test-child-spawn test-child-late-write test-serial-rx; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300
    done

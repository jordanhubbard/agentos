# Capture worker placement, wakeups and failure detection

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Two independent comparisons on 1b68e689, using the [bounded PL011 setup](../trace-tmpfs/README.md).
QEMU 10.2.1, one Cortex-A57 TCG vCPU, Arm virt, release Microkit
2.3.1-agentos-e60776ac-cr2 on a shared Linux i9-14900KF host.
Each comparison used a separate build directory. Loader and image
hashes were stable within each set of six, different across sets.
Do not pool the two sets. Affinity masks do not reserve CPUs.

## Placement and wakeups

Apply one diagnostic patch at a time to a clean disposable baseline.
See [placement criteria](criteria.txt) and [coalescing criteria](coalesce.txt).
Both patches mark the transcript as diagnostic so the qualification
reader rejects it. Unset both AOS_LAB variables before starting.

    gzip -dc "$evidence/lab.patch.gz" | patch -p1
    for mode in shared split split shared shared split; do
        unset AOS_LAB_SPLIT
        if test "$mode" = split; then export AOS_LAB_SPLIT=1; fi
        timeout -k 15 580 taskset -c 6,8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done

The launcher narrows its mask to 8,10,12,14 before starting QEMU.
The worker verifies its own mask, either the same or CPU 6 alone.
One split boot met all costs. Neither arrangement was consistent.

    gzip -dc "$evidence/coal.patch.gz" | patch -p1
    for mode in plain coal coal plain plain coal; do
        unset AOS_LAB_PAUSE
        if test "$mode" = coal; then export AOS_LAB_PAUSE=1; fi
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done

The second diagnostic sleeps 250 microseconds after each successful
non-RX capture write in coal mode. Median [worker reads](counters.txt)
fell from 29,029 to 441, voluntary context switches from 4,861 to 610.
No boot here met all costs. Fewer wakeups alone did not fix guest
timing. Keep both experiments out of the launcher. Host checks and
a fault injection shared the machine during this second comparison.

All twelve completed the protocol. [Raw timings and identities](data.jsonl).
Each cell gives median rate loss / p99 latency increase in percent.
Negative values mean improvement. Limits remain strictly below 5 / 10.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[shared-1](shared-1.log.gz)|6.59 / -47.74|83.62 / 5.71|81.15 / 5.51|
|[shared-2](shared-2.log.gz)|1.88 / 177.27|15.01 / 86.78|14.38 / 86.01|
|[shared-3](shared-3.log.gz)|4.2 / 1362.74|84.78 / 12.08|85.5 / 78.22|
|[split-1](split-1.log.gz)|3.37 / -58.15|1.32 / 1.4|0.45 / -3.62|
|[split-2](split-2.log.gz)|4.51 / 14.23|16.02 / -1.59|14.52 / -1.32|
|[split-3](split-3.log.gz)|9.63 / 2505.57|-708.07 / 1.7|-677.24 / 2.75|
|[plain-1](plain-1.log.gz)|10.47 / 1142.99|-1.6 / -0.5|-0.52 / -0.03|
|[plain-2](plain-2.log.gz)|6.1 / -76.58|5.66 / 1.91|3.95 / 1.48|
|[plain-3](plain-3.log.gz)|8.29 / -94.76|13.05 / 2.34|11.04 / 4.68|
|[coal-1](coal-1.log.gz)|4.64 / 405.32|5.97 / -1.75|7.53 / -1.1|
|[coal-2](coal-2.log.gz)|10.94 / 31.34|15.81 / 1.23|14.59 / 1.19|
|[coal-3](coal-3.log.gz)|9.14 / -44.21|-1.59 / -0.84|-1.49 / -0.69|

## Worker failure

[Acceptance](fault.txt). The [worker](../../../../xtask/src/trace_capture.rs)
used to be joined after a marker timeout or successful completion.
A write error could leave the host waiting on a live board with no
collector. The marker loop now checks the worker every poll (200 ms
sleep) and the launcher checks again before stopping the board.
The CPU comparison also joins on failed checks. A completed worker
including clean EOF fails a live check. Join preserves the underlying
write error. This samples liveness. It cannot distinguish a disconnect
after the last check from teardown, or detect a stuck writer immediately.

The [first build](build-error.log.gz) caught a missing CPU caller.
After correcting it, apply the [fault patch](full.patch.gz) to this
revision in a disposable tree and run the following command.

    timeout -k 15 580 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

The [real QEMU launch](full.log.gz) failed as required with ENOSPC.
[Elapsed time](full.txt) was 12 seconds including compilation. The
reported PID was absent after exit. Discard the injection before tests.

## Regression

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

[xtask](final-xtask.log.gz) passed 586 with 15 ignored.
[Host checks](final-host.log.gz) passed.

In a separate build tree while the regression gate runs, use the
following commands with both diagnostic patches absent.

    for t in test-trace-paired test-serial-rx-pressure test-child-spawn test-trace-cpu-pair; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[Paired](trace-paired.log.gz), [RX pressure](serial-rx-pressure.log.gz),
[child](child-spawn.log.gz) and [CPU comparison](trace-cpu-pair.log.gz)
passed functional checks. The CPU comparison missed costs.

[All 30 launches](series/timings.json) completed the protocol within
deadline. Seven met direct costs, twelve batch and fourteen combined.
Only boots 2 and 24 met all three. The [campaign](campaign.log.gz)
failed as required. The host checks change failure handling and
do not reduce guest work. Variation between campaigns on the shared
host cannot establish a regression or improvement from this change.

[Replay](offline.log.gz) matched the timing samples and auxiliary
reports, excluding replay and result metadata, and failed the same gate.

    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$evidence/series/$i.log.gz" > "$work/$i.log"
        cp "$evidence/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" timeout 240 taskset -c 24-27 make qualification-trace-paired

The [regression gate](gate.log.gz) passed 27 Arm, ten RISC-V and
ten generic x86 checks including two-guest VNET reconciliation.
After the gate run the concurrent worker checks in the gate tree.

    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300

[All three waves](parallel.log.gz) of eight passed with stable image
hashes. The [archive](parallel.tar.gz) includes the report and per-board
serial logs. This checks concurrent collection, not the paired cost gate.
No physical execution or new soak is claimed.

# Interrupts after the direct STATUS syscall

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Lab base](base) · [Reader parent](reader) ·
[Toolchain](versions) · [Replay](replay.gz)

The [direct cost analysis](../trace-direct-cost/) found two large
residual delays around decode in an instrumented eight-refill boot.
This new diagnostic tests whether execution in that region can be
interrupted under the stock schedule. It uses a different image and
cannot attribute the earlier observations to an interrupt.

**Only one of 42 direct calls with at least 1 ms through IPC return
included an interrupt inside the measured decode interval.** All 42
had an interrupt somewhere in the enclosing direct interval, which
includes validation and publication after IPC. The latter count
cannot establish whether an interrupt delayed IPC. Rewriting reply
decoding alone has little support from this sample.

## What ran

Three single-vCPU Arm virt TCG boots with the pinned release seL4 MCS
kernel and the stock pressure image, then a fourth without the observer.
All passed the protocol. Each exercises 100 replacements and both arms
of direct STATUS and 64-call batches. No guest, scheduling or authority
change. The private [launcher patch](launcher.patch) adds a diagnostic
marker and a host plugin with broad VM visibility. Use only in a private
lab. The normal measurement path rejects marked logs. The
[restoration](restored.images) matched [both initial digests](before).

The [plugin extension](decode.h) uses the [same outer observation](../../dec29/trace-interval-cpu/).
It matches [instruction addresses and words](sites) at 0x4020d0,
the first user instruction after SVC, and 0x402180, the IPC clock
read. The callbacks run before those instructions. An interrupt
before user execution resumes is outside this bracket. The elapsed
value uses host monotonic ns. It includes observer overhead and any
host descheduling. It is separate from the 62.5 MHz guest clock used
for acceptance. Kernel entry counts identify executed sites. They
do not identify the thread enqueued, interrupt source, CPU time
spent in the decoder or a specific cause of delay.

| Boot and arm | Direct IPC ≥1 ms | Decode p99 ns | Decode max ns | Decode intervals with IRQ |
|---|---:|---:|---:|---:|
| 1 plain | 6 | 4833 | 8994 | 0 |
| 1 traced | 7 | 4720 | 49741 | 0 |
| 2 plain | 9 | 88704 | 1036591 | 2 |
| 2 traced | 7 | 7265 | 49276 | 0 |
| 3 plain | 4 | 4196 | 4769 | 0 |
| 3 traced | 9 | 12993 | 232239 | 0 |

In [boot 2](run2.rows.gz) row 373, generation 94, the 1036591 ns
interval included two interrupt entries, one release enqueue, one
endTimeslice entry and zero QEMU idle time. Row 298, generation 75,
also included two interrupt entries, with 15175 ns idle. Both were
plain calls. The other 598 direct decode intervals recorded no interrupt.
No batch call receives a decode bracket in this test.

The [reader](../../../../xtask/src/qualification/trace_interval_wait.rs)
checks all 400 interval rows per boot against serial timings, launch
PID, site order and nested counters. The final eight fields are begin
and end ns, idle ns, WFI, enqueue, interrupt, endTimeslice and resume
counts. Batch rows require zeros. RETURN arrays contain elapsed ns,
generation, IPC ticks, inner interrupt count, inner idle ns and outer
interrupt count. An [injected resume](invalid.gz) without idle time
failed as expected. To reproduce, copy the receipts to a private
SCHED_WORK and replace the last zero in row 1 of run1.rows.gz with 1.

## Timing and decision

Values are median rate loss / p99 latency increase in percent relative
to each plain arm. The unchanged strict limits are below 5% / 10%.
None met all six. Keep the [earlier campaign](../../dec29/trace-bounded/)
failure. This diagnostic supplies no new qualifying series.

| Run | Direct | Batch | Combined |
|---|---:|---:|---:|
| 1 | 7.78 / −63.39 | 1.78 / 46.64 | 0.39 / 45.94 |
| 2 | 4.91 / −1.33 | −2.00 / 29.72 | −1.44 / 27.86 |
| 3 | 1.54 / 19.40 | −6.69 / 6.95 | −4.70 / 54.85 |
| Restored | 1.43 / −40.90 | −1.55 / 53.03 | −1.18 / 52.99 |

## Reproduction

In the evidence checkout set e to this directory's absolute path.
Set both SDK variables to the pinned SDK. Put the [pinned QEMU
header](../../dec24/trace-scheduler/header.sha256) in a fresh private
SCHED_WORK. The [rebuild](rebuild.txt) with reduced patch context
reproduced [identical plugin bytes](plugin.sha256).

    make GUEST_OS=none qualification-trace-return-probe

Use a disposable initialized lab checkout at base with the same build
path and cached dependencies. Disable core dumps. Compare the linked
instruction sites and digests. Keep every exit code as NAME.rc and
compress NAME.log and NAME.rows with gzip -n.

    ulimit -c 0
    git apply "$e/launcher.patch"
    export AOS_SCHED_PROBE="$SCHED_WORK/return.so"
    for name in run1 run2 run3; do
        export AOS_INTERVAL_OUT="$SCHED_WORK/$name.rows"
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$name.log" 2>&1
        echo $? >"$SCHED_WORK/$name.rc"
    done
    git apply -R "$e/launcher.patch"
    unset AOS_SCHED_PROBE AOS_INTERVAL_OUT
    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/restored.log" 2>&1
    echo $? >"$SCHED_WORK/restored.rc"

Back in the evidence checkout, [regressions](regression.gz) and
[host tests](host.gz) passed with 677 focused tests and 163 ignored.
Host work overlapped part of acquisition on separate CPU sets.

    unset SCHED_WORK
    make GUEST_OS=none qualification-trace-return-replay
    make GUEST_OS=none qualification-trace-interval-cpu-replay qualification-trace-interval-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

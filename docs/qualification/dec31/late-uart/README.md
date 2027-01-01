# Locate late Arm STATUS failures in a disposable QEMU pair

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Earlier zero-byte failure](../usb-realtek/installed/) ·
[SSH frame checks](../arm-late/) · [Replay code](../../../../xtask/tests/management/reboot/uart.rs)

The two earlier stopped-target trials returned zero of 39 bytes despite
the retry guard refusing the second command. Neither trial recorded the
emulated UART. Replaying only a management error cannot tell us whether
the target received the request.

## What the diagnostic checks

For a private Arm reboot only, enable QEMU PL011 FIFO push, FIFO read
and register write events. Keep the boot image, control service, stop
point, guarded retry, complete SSH frame requirement and all deadlines
unchanged. Diagnostics remain off by default. Keep this lab private.
Register traces can expose console output, command data and worker counters.
They belong to the trusted test operator. Do not enable them on a
multi-tenant target.

The [event format](https://github.com/qemu/qemu/blob/v10.2.1/hw/char/trace-events)
does not label which PL011 emitted an event. Count 112 input bytes
before the final two requests, including the stale probe and duplicate
sequence 6. Match STATUS 13 and 14 pushes, FIFO depths and dequeues.
Require the exact 39 register writes for each reply against the final
worker counters. Interleaved console writes in this tail invalidate
the comparison. Earlier output is outside this check. The independent
shell receipt must also bind all bytes, exit status and trailer, with
the retry refused. An incomplete trace can identify the last recorded
event. Absence of an event alone cannot establish a lost byte, UART
identity, execution failure or transport cause.

## Reproduce

Use the [installer prerequisites](../usb-realtek/) and
[installed pair setup](../usb-pair/) with QEMU 10.2.1. Use a private
output path. Run the replay separately on failures if a complete
STATUS 13 is available. Preserve the original live exit and all logs.

    umask 077
    work=$(mktemp -d)
    export MGMT_RESULT="$work/observed"
    make GUEST_OS=none test-usb-placement-uart
    make GUEST_OS=none test-usb-placement-uart-replay
    MGMT_RESULT="$work/plain" make GUEST_OS=none test-usb-placement
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

The management tests decompress and check all four archived traces
without starting a VM. They also exercise missing, truncated, extra
and substituted events and changed counters. The live test needs its
own run. Neither replay nor a successful later launch overrides a miss.

## Results

The [initial diagnostic patch](trial.patch.gz) enabled the three events
on the restarted Arm target. The four captures preceded the opt-in Make
rule. Each was independently replayed with that reader. Capture 4 ran
alongside a [full disk test](load/result.json) after the first two passes.
The original workload, refusal checks, three-second remote read and
39-byte acceptance remained unchanged.

| Run | Elapsed s | Observed outcome |
|---|---:|---|
| [trace1](trace1/) | 57.390 | 8 pushes, 8 reads, 39 writes, matching SSH bytes |
| [trace2](trace2/) | 52.239 | same |
| [trace3](trace3/) | 50.878 | same |
| [trace4](trace4/) | 51.691 | same, concurrent disk test passed |
| [plain](plain/) | — | retry refused, reader returned 143 and 0/39 |
| [opt](opt/) | 51.731 | final Make target passed live and replay, 8/8/39 |
| [queues](queues/) | 55.758 | default QEMU with external socket sampling, full SSH reply |

Each row includes a result and private-lab logs.tar.gz without keys.
Inspect as data. The trace1 through trace4 directories additionally
contain the individual replay inputs. The uninstrumented failure is
a third zero-length response following the two earlier failures.
There is no evidence of causation by disk traffic or a reliability
fix from tracing. These are separate launches with varying overlap.
The opt-in rule leaves normal QEMU flags alone.

For the final plain launch, identify the restarted process by matching
its stdout to the run's arm-runtime-restart/target.qemu. Inspect ss -xnpH
for the target PID and match both socket inodes to the manager's
[control and channel endpoints](queues/peers). Save only target rows.
The [capture](queues/ss.gz) contains UTC HHMMSS.mmm, process state from
/proc/PID/status and ss rows, sleeping 60 ms between polls. The
[transitions](queues/transitions) are for control fd 11, showing time,
state, receive and send queues. During SIGSTOP the receive queue went
from zero to eight bytes and after resume it returned to zero. These
non-atomic observations describe one successful run. They cannot
identify packet contents or explain the unobserved failed runs.

[Management tests](uartunit.gz) passed 17 active, 21 ignored. [Host
tests](uarthost.gz) passed including 717 xtask tests, 195 ignored.
The five live instrumented jobs are separate from those counts. No
target code, installed payload or physical acceptance changed.

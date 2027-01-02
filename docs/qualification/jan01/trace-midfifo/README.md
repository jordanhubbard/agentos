# QEMU PL011 grouped output with 25 ms endpoints

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Full patch](trial.patch.gz) ·
[Order](order) · [Toolchain](versions)

After the [17 ms serial trial](../trace-serial17/) missed all batch
median targets, return to its [mid control](../trace-frame-mid/).
Hold requester and serial service at 1000/25000 µs, collector at
2000/50000 µs, priorities 150/225/235, 56 extra refills, zero flags.
Instead of changing reservation timing, reduce status register reads
during the collector's synchronous WRITE. Apply the exact
[FIFO16 source delta](../trace-fifo16/extra.patch.gz) previously tested
at 5 ms. The requester and collector binaries stay fixed. Both profiles
use full STATUS frames and grouped collector output.

With an enabled 16-byte FIFO and one writer, observing empty allows
up to 16 payload bytes before polling again. Observing nonempty with
space allows just one. A full FIFO consumes the common stall budget.
No credit crosses a WRITE. Banner polling and the acknowledgement
contract stay unchanged. The experiment measures neither actual MMIO
read counts nor a physical FIFO. Do not apply this assumption to
another UART without checking its depth, configuration and ownership.

## Checks

The [host test](../../../../tests/platform/test_trace_fifo_space.c)
calls the patched payload routine on a register page. For each possible
occupancy and compatible saved credit count it varies how many bytes
leave between calls. Each accepted byte must fit and leave no more
credit than free slots. A full FIFO must exhaust the bounded wait with
no data write. The test forces a stall after every transition, including
ones with credit remaining. Both [Make targets](fifo.gz) and an
[ASan/UBSan build](san.gz) passed 968 cases. In a scratch copy, changing
the empty allowance from 16 to 17 [failed](mutate.gz) at the first
incorrect credit. These checks model the register inputs only.

The live lab uses one Arm virt QEMU vCPU with seL4 MCS. The paired
protocol measures direct STATUS and 64 decisions per batch including
four denials under resource pressure. The traced batch pays for both
records through consumption. Each boot alternates the execution order
across 100 generations. Combined costs rank the generation sums.
Guest ticks at 62.5 MHz include host delays. The one second deadline
runs from direct start through batch drain.

## Reproduce

    unset SCHED_WORK MIDFIFO_SCREEN
    make GUEST_OS=none test-trace-midfifo test-trace-fifo16
    make GUEST_OS=none qualification-trace-midfifo-replay
    make GUEST_OS=none qualification-trace-midfifo-screen
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

Use an isolated clean [lab](../trace-frame-five/) at [base](base)
with matching vendor trees and MICROKIT_SDK. Paths affect ELF hashes.
Run from the reporting checkout.

    export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-midfifo-live \
        TRACE_FRAME_LAB="$lab" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-midfifo-replay SCHED_WORK="$work/live"

## Decision

Reject this profile. The original [live run](live.gz) completed all
eight launches. The reporting branch recovered the archived logs and
patch from the interrupted lab. No new boots were run for recovery.
The [first replay](initial-replay.gz) and [first screen](initial-screen.gz)
both refused RX because its expected hash was still a placeholder.
The [launch record](paired/rx.log.gz) and [image digest](paired/rx.sha256)
agree on aa96057b. The reader now requires that complete hash and the
FIFO service digest, including on RX. Schedule alone cannot distinguish
the control. Negative checks swap the image and service identities.

[Replay](replay.gz) and [Git archive replay](exported.gz) passed,
including restored stock. [Screen](screen.gz) exited 2 as required.
Each profile passed all six checks in only one boot. [Costs](costs.jsonl)
show median rate loss / p99 growth in percent, with the strict limits
applied before rounding.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| midfifo-1 | 0.33 / −8.21 | 1.55 / −7.50 | 1.65 / −7.51 |
| mid-1 | −2.55 / −3.31 | 1.97 / 10.88 | 2.20 / 21.90 |
| mid-2 | −2.44 / −1.61 | 1.85 / 0.23 | 1.90 / 0.24 |
| midfifo-2 | 0.76 / 10.58 | 1.70 / 45.30 | 1.89 / 45.25 |
| midfifo-3 | 3.24 / 0.18 | 1.55 / 16.65 | 1.74 / 16.53 |
| mid-3 | 2.35 / −0.91 | 4.96 / 78.79 | 4.69 / 55.32 |

All median checks passed. In midfifo-2 direct generations 51 and 93
crossed the limit by IPC return. In the same boot the batches alone
exceed the combined ceiling in generations 6, 14 and 15. In midfifo-3
the same holds for 94 and 95. With those samples fixed, eliminating
direct work after IPC return cannot rescue either boot. This comparison
does not predict how a scheduling change would affect the samples.

[Both FIFO guards](guards.gz), [serial17 and FIFO16 replay](previous.gz)
and [final host tests](final-host.gz) passed. The host check requires
all eight text ELF digest reports in Git for each of serial17 and midfifo.
No production change, physical device test or 30-boot qualification.

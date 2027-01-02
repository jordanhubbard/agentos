# Grouped FIFO output with a 25 ms collector period

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch base](base) · [Reporting parent](parent) ·
[Versions](versions) · [Order](order)

The [earlier FIFO service](../../jan01/trace-midfifo/) met all three
median limits in three boots but missed tails in two. Test whether
providing more frequent collector refills alongside that service can
meet the complete cost gate. The paired control is [mid](../../jan01/trace-frame-mid/).
This compares a joint change. Separate earlier runs cannot isolate the
effect of either factor here.

| Role | Control µs per period µs | Trial µs per period µs | Priority |
|---|---:|---:|---:|
| Requester | 1000/25000 | 1000/25000 | 150 |
| Serial | 1000/25000 | 1000/25000 | 225 |
| Collector | 2000/50000 | 1000/25000 | 235 |

All retain 4%, 56 extra refills and zero flags. The private service
uses up to 16 bytes of credit on an empty QEMU PL011 transmit FIFO
within one WRITE. The guard compares the full source of the seven
affected files against [all25](../../jan01/trace-all25/) plus the
[FIFO16 delta](../../jan01/trace-fifo16/extra.patch.gz). The tests cover
stall and rollback, status replies, and 968 FIFO transitions. No
physical UART assumptions transfer to other devices.

## Reproduction

Use the [isolated lab setup](../../jan01/trace-frame-five/) on Linux
with one Arm virt vCPU running seL4 MCS. The archive needs no VM.
For live measurements TRACE_FRAME_LAB must name a dedicated clean
checkout at the launch base. The checkout path affects debug info
and may require independent review of new image identities.

```sh
set -eu
umask 077
export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset SCHED_WORK FIFO25_SCREEN
make GUEST_OS=none test-trace-fifo25
work=$(mktemp -d)
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo25-live \
    TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live"
make GUEST_OS=none qualification-trace-fifo25-replay SCHED_WORK="$work/live"
make GUEST_OS=none qualification-trace-fifo25-replay
make GUEST_OS=none qualification-trace-fifo25-screen
```

Each timed boot has 100 generations under pool exhaustion. Each
generation alternates plain and traced order relative to the previous
generation. The direct call publishes its decision into the ring.
The batch includes 64 STATUS calls, four denials and the shared drain.
Combined costs rank sums within the same generation. The 62.5 MHz
counter includes scheduling and emulation delays. The original
one-second deadline applies. Each boot compares to its own plain arm.
No averaged result can rescue a failed boot.

## Decision

Keep stock. In fifo25-2 the plain direct p99 was 23,648 ticks (0.378 ms).
The traced p99 at generation 38 was 1,467,719 ticks (23.484 ms), of which
1,467,628 had elapsed by STATUS return. Generation 54 also spent 1,481,971
ticks before return. With those measured IPC intervals fixed, removing
all later direct publication time cannot pass that boot. The plain
maximum was 1,461,423 ticks. The large relative change is sensitive to
the second-largest rank in 100 samples. This does not establish the
cause of those intervals or forecast the result of changing scheduling.

[Costs](costs.jsonl) in percent, median rate loss / p99 increase.
Apply the limits to unrounded results.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| fifo25-1 | 3.649 / 5.929 | 1.834 / 13.557 | 2.806 / 13.455 |
| fifo25-2 | 8.706 / 6106.525 | 1.969 / -33.083 | 2.055 / -4.061 |
| fifo25-3 | -2.279 / -59.110 | 1.919 / 13.422 | 1.959 / 13.377 |
| mid-1 | 3.909 / -44.396 | 20.525 / 48.681 | 26.400 / 48.510 |
| mid-2 | 1.439 / 2.044 | 5.132 / 14.137 | 6.691 / 3.474 |
| mid-3 | 7.912 / 3.061 | 4.896 / 24.024 | 8.167 / 24.072 |

All three candidate boots passed the batch and combined median checks.
The first and third missed both longer-scope p99 limits. Neither profile
passed all six checks in any boot. This is a rejected pilot, without
production changes or credit toward the [30-boot campaign](../../dec29/trace-bounded/).

## Validation

[Eight launches](live.gz) returned zero, including receive pressure and
the final stock boot. The launch checkout was clean afterward. The
[archive replay](archive.gz) using the Git index and [live-directory
replay](replay.gz) produced identical PILOT rows. A separate calculation
from peer-ticks and batch-ticks, ranking the paired sums before taking
rank 99, agreed on all 36 rounded costs. BATCH_BANDS counts intervals
within 1 ms of 25, 50, 75 and 100 ms respectively. In fifo25-2 six
traced direct calls crossed the ceiling by return, with no additional
crossings during publication.

The [screen](screen.gz) returned 2 for 0/3. Substituting fifo25-1.log.gz
for fifo25-2.log.gz in a disposable export [failed](duplicate.gz) with
duplicate guest timing series, exit 2. [Host checks](host.gz) passed
including 761 focused xtask tests with 218 ignored. Both RX and timed
captures must match the FIFO service and collector schedule. Tests reject
a stock service digest or the earlier 50 ms collector for these inputs.
[Earlier replays](final-prior.gz) passed on the final reader.

    make GUEST_OS=none qualification-trace-rq20-replay qualification-trace-midfifo-replay \
        qualification-trace-all25-replay qualification-trace-fifo16-replay
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

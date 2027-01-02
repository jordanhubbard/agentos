# Serial service at 32 ms with bounded FIFO credit

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch base](base) · [Reporting parent](parent) ·
[Versions](versions) · [Order](order)

The [25 ms FIFO pilot](../trace-fifo25/) met the batch median limit
in every boot, but two boots missed the batch tail. The [32 ms serial
trial](../../jan01/trace-serial32/) met the direct tail limit in all
three boots, with variable batch cost. Test whether a larger serial
burst with fewer PL011 status reads can meet **all** limits.

The [trial](trial.patch.gz) applies the earlier [FIFO change](../../jan01/trace-fifo16/)
to serial32. Only a single writer observing an empty transmit FIFO uses
up to 16 bytes of credit within that WRITE. No credit crosses requests.
The [guard](guard.gz) compares all seven files against this composition,
checks STATUS replies, stalls and rollback, and exercises 968 transitions.
The live control is [mid](../../jan01/trace-frame-mid/), so these data
cannot distinguish the two changes independently.

| Role | Control µs / period µs | Trial | Priority |
|---|---:|---:|---:|
| Requester | 1000 / 25000 | 1000 / 25000 | 150 |
| Serial | 1000 / 25000 | 1280 / 32000 | 225 |
| Collector | 2000 / 50000 | 2000 / 50000 | 235 |

All roles retain 4%, 56 extra refills and zero flags. Each timed QEMU
boot runs seL4 MCS on one emulated Arm virt CPU under pool exhaustion.
The requester alternates traced and plain order over 100 generations.
Each arm measures a direct STATUS and a 64-call batch with four denials.
Combined ranks use sums within each generation. Guest ticks at 62.5 MHz
include time spent waiting and host emulation effects. A threshold near
a replenishment period does not establish a refill as the cause.

## Reproduce

Use the [isolated lab](../../jan01/trace-frame-five/) with the same
checkout path for the pinned debug images. Archive replay needs no
launch lab. Use a new private SCHED_WORK for live measurements. Stop on failure.
Run the last two commands separately to check this saved archive.
The screen is expected to exit 2.

```sh
set -eu
umask 077
export SEL4_SDK="$MICROKIT_SDK" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset SCHED_WORK FIFO32_SCREEN
make GUEST_OS=none test-trace-fifo32
work=$(mktemp -d)
taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo32-live \
  TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/live" || exit $?
make GUEST_OS=none qualification-trace-fifo32-replay SCHED_WORK="$work/live"
make GUEST_OS=none qualification-trace-fifo32-replay
make GUEST_OS=none qualification-trace-fifo32-screen
```

## Deadline failure

[Live](live.gz) stopped with Make exit 2 on fifo32-3. The exact
[failed receipt](paired/fifo32-3.log.gz) and exit code remain in the
archive. The launcher normally writes digest reports only after success.
For this boot we hashed the retained image and three linked ELFs before
the next launch. They match fifo32-1 byte identities. The launcher's
image digest matches too. The stopped guest emitted no final schedule
or teardown receipt. Its failed generation contributes no cost sample.

The deadline was 62,500,000 ticks. In generation 16 the elapsed interval
reached 88,479,459 ticks before Signal. The direct call accounted for
712,093 ticks, the intervening plain batch 48,822,549, transition 565
and traced work before Signal 38,944,252. Even the two batch intervals
alone exceeded the deadline. Signal took 163,595 ticks and the following
interval 122. The producer finished at 88,643,176 ticks (1.418 seconds),
418.29 ms late. Zero yields and no expired poll were recorded. Removing
only the measured signal and post-signal time cannot rescue this sample.
These are inclusive elapsed intervals, without attribution to CPU use,
host contention or any particular refill.

Run the remaining diagnostics separately after a stop here. The tail
target uses a fresh directory and cannot complete the failed screen.

    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-fifo32-tail \
        TRACE_FRAME_LAB="$TRACE_FRAME_LAB" SCHED_WORK="$work/tail"

[Stopped order](stopped-order) and [tail order](tail-order) concatenate
to [order](order) for chronological checks. The data directory contains
the union of the two disjoint sets of paired files.

## Decision

Reject this candidate. No timed candidate met all six limits. Do not
start the 30-boot campaign on this profile. There is no production
schedule or service change.

Cells show median rate loss / p99 increase in percent. Negative favors
tracing. Each boot uses its own plain arm. Strict limits are below
5% / 10%, using unrounded ticks. See [complete measurements](costs.jsonl)
and [cutoff](deadline.json).

| Launch | Direct | Batch | Combined |
|---|---:|---:|---:|
| fifo32-1 | −7.66 / −33.96 | 8.27 / −0.37 | 9.42 / 1.13 |
| mid-1 | 23.87 / 1.12 | 40.12 / −12.20 | 39.95 / −16.86 |
| mid-2 | 4.01 / 9.93 | 33.05 / 10.07 | 32.98 / 14.65 |
| fifo32-2 | 16.06 / 9.63 | 4.85 / 1.22 | 3.05 / 4.47 |
| fifo32-3 | failed | deadline | incomplete |
| mid-3 (separate) | −2.46 / 1.13 | 48.78 / 7.33 | 48.72 / 7.26 |

The first two trials passed all tail limits but missed different median
limits. Plain batch medians in the controls ranged from 74.9 to 101.0 ms,
versus roughly 25 ms for the same control in the earlier FIFO25 series.
Avoid comparing percentages across campaigns as a causal estimate.
The failed generation suggests investigating time already consumed by
the intervening plain batch and traced calls before changing wakeup policy.
Retain both arms and the entire current deadline interval.

## Validation

[Separate launches](tail.gz) passed mid-3, FIFO32 receive pressure and
restored stock. The lab was clean afterward. [Diagnostic replay](replay.gz)
and [Git archive replay](archive.gz) produced identical five complete
rows and one deadline report. An independent ranking of the direct and
batch samples and per-generation sums matched all 30 costs. The
[screen](screen.gz) rejected the incomplete series with Make exit 2.
Changing only fifo32-3.rc to zero in a temporary export also
[failed](false-success.gz) with an expired trace in a passing log.
The [host suite](host.gz) passed 766 focused tests with 219 ignored.
Tests cover changed counters, verdicts, service digests and schedules.
[Prior replays](prior.gz) passed for FIFO25, serial32, midfifo and rq20.

    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-fifo25-replay qualification-trace-serial32-replay \
        qualification-trace-midfifo-replay qualification-trace-rq20-replay

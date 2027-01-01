# Collector scheduling at 25 ms

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Trial patch](trial.patch.gz) ·
[Reader](../../../../xtask/src/qualification/trace_frame_five.rs)

The [mid trial](../trace-frame-mid/) shortened the requester and serial
periods together but still missed batch costs. Here both keep 1000 µs
per 25000 µs. Only the collector reservation changes between profiles,
from 2000/50000 µs (mid) to 1000/25000 µs (all25). This halves both
the refill period and the burst. The three timed application ELFs are
identical. The private root configuration, binding checks and schedule
labels differ. Both profiles use 4% each, 56 extra refills, zero flags,
priorities 150/225/235, register STATUS and grouped writes.

One Arm virt QEMU vCPU runs seL4 MCS. Each timed launch compares 100
paired generations under resource pressure. Direct times one request,
batch times 64 including four denials and the drain, and combined ranks
each generation's sum. All decisions compare traced to plain in the
same boot. The 62.5 MHz guest counter includes scheduling and emulation
delays. The pending window starts at the traced direct request and ends
at batch completion. It includes a plain direct request on odd generations
and a plain batch on even ones. The reader reports the sum of central
ranks 25 and 26, maximum and count at or above 250 ms separately for
each half. These intervals cannot isolate collector CPU or count refills.

## Reproduce

    unset SCHED_WORK ALL25_SCREEN
    make GUEST_OS=none qualification-trace-all25-replay
    make GUEST_OS=none qualification-trace-all25-screen
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

For live runs use the [clone setup](../trace-frame-five/) at [base](base)
and these [versions](versions). Absolute build paths affect image pins.
Use a clean disposable clone for lab and launch from the reporting checkout.

    export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-all25-live \
        TRACE_FRAME_LAB="$lab" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-all25-replay SCHED_WORK="$work/live"

## Decision

Reject the schedule. The [live run](live.gz) and [archive replay](replay.gz)
passed protocol and identity checks including receive pressure and the
restored stock image. The [strict screen](screen.gz) failed with Make exit
2. Each profile passed only one boot. No production schedule changes or
30-boot qualification follow.

[Measured costs](costs.jsonl) give median rate loss / p99 growth in percent.
Each pair must be strictly below 5 / 10 before rounding. Negative is better.
The last column counts pending windows at least 250 ms among 50 odd and
50 even generations respectively. The deadline remains one second.

| Boot | Direct | Batch | Combined | Peak pending ms | ≥250 ms odd / even |
|---|---:|---:|---:|---:|---:|
| all25-1 | −0.98 / −73.72 | 1.90 / −20.00 | 1.89 / −26.66 | 327.80 | 0 / 2 |
| mid-1 | −1.10 / 2.15 | 2.22 / −0.58 | 2.28 / −0.52 | 274.34 | 1 / 1 |
| mid-2 | 11.91 / −1.64 | 14.59 / 62.63 | 46.68 / 62.59 | 426.35 | 0 / 8 |
| all25-2 | 10.40 / −1.06 | 46.07 / 27.67 | 47.57 / 27.60 | 302.32 | 1 / 2 |
| all25-3 | −0.77 / 6.67 | 3.61 / 70.21 | 3.91 / 67.97 | 327.74 | 1 / 2 |
| mid-3 | 0.68 / 7438.42 | 2.67 / 15.25 | 2.70 / 15.16 | 278.07 | 0 / 3 |

The large [mid-3](paired/mid-3.log.gz) direct ratio uses plain rank 99
of 19,549 ticks (generation 62) and traced rank 99 of 1,473,685 ticks
(generation 2). Of the latter, 1,473,589 ticks were already inside the
STATUS call before appending the trace. This locates the delay without
establishing why it occurred. Faster publication alone cannot recover
that sample with the IPC interval held fixed. In all25-3 direct passed
while batch p99 grew 70%. The smaller collector burst did not reliably
address either workload across boots.

[Prior mid](mid.gz) and [five](five.gz) replays passed. Replacing
paired/all25-2.log.gz with paired/all25-1.log.gz in a scratch copy and
passing its root as SCHED_WORK to the replay [failed](duplicate.gz)
with duplicate guest timing series and Make exit 2. [Host tests](host.gz)
passed with 745 focused tests and 212 ignored. The new host checks
exchange collector schedules, change refill counts, flags and priorities,
and check parity and the deadline boundary. Both private images enter
the existing stock-image exclusion checks.

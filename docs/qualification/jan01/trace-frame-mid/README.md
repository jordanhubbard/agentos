# 25 ms IPC endpoint periods under trace pressure

[Criteria](criteria.txt) · [Lab patch](trial.patch.gz) · [Launch order](order) · [Versions](versions) · [Issue 492](https://github.com/jordanhubbard/agentos/issues/492)

The [5 ms schedule](../trace-frame-five/) missed batch throughput.
Here the requester and serial service each receive 1 ms every 25 ms,
against a 2 ms every 50 ms control. The collector retains 2 ms every
50 ms. Both endpoint periods and bursts change together. Each retains
4%, 56 extra refills and zero flags. The [reader](../../../../xtask/src/qualification/trace_frame_five.rs)
calls this schedule frame25 to distinguish it from an older mid pilot.
The raw filenames follow the predeclared order.

One Arm virt QEMU vCPU runs seL4 MCS. Each timed boot pairs plain and
traced work over 100 generations under pool pressure. Direct measures
one request, batch measures 64 with four denials, combined includes both.
The comparison is within each boot. Time includes scheduling and host
delays. A 25 ms interval does not establish that a refill occurred.
The direct IPC subinterval counts in IPC_PAIRS use inclusive thresholds
and list neither, traced only, plain only and both, in that order.

## Reproduce

    unset FRAME_MID_SCREEN SCHED_WORK
    make GUEST_OS=none qualification-trace-frame-mid-replay
    make GUEST_OS=none qualification-trace-frame-mid-screen

For live runs follow the [same clone and SDK setup](../trace-frame-five/).
Absolute paths affect packed image identities. Compare new identities
separately if rebuilding elsewhere. Use a clean disposable clone at
[base](base) and run from the reporting checkout.

    export SEL4_SDK="$MICROKIT_SDK" CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    work=$(mktemp -d)
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-mid-live \
        TRACE_FRAME_LAB="$lab" SCHED_WORK="$work/live"
    make GUEST_OS=none qualification-trace-frame-mid-replay SCHED_WORK="$work/live"
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

## Decision

Reject the schedule. Both profiles passed 0/3 complete cost checks.
The [replay](replay.gz) passes transcript validation. The [screen](screen.gz)
correctly exits 2. No production change or 30-boot qualification follows.

[Measured values](costs.jsonl) below give median throughput loss / p99
latency increase, both in percent. Negative values indicate improvement.
Each pair must be below 5 / 10 before rounding. Drain must stay under 1 s.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| mid-1 | 9.79 / 11.28 | 2.83 / 27.14 | 2.98 / 27.21 | 452.29 |
| framegroup-1 | −2.24 / 1642.91 | −0.03 / 24.95 | 0.10 / 24.94 | 352.09 |
| framegroup-2 | −0.65 / 1347.29 | −1.88 / 33.41 | −1.88 / 62.20 | 301.80 |
| mid-2 | −0.08 / 19.12 | 10.42 / 65.36 | 11.81 / 65.23 | 402.86 |
| mid-3 | 2.18 / −2.42 | 5.26 / −0.75 | 7.39 / −0.80 | 449.95 |
| framegroup-3 | 2.85 / −3.20 | 87.41 / 33.00 | 85.53 / 33.11 | 301.58 |

No direct IPC subinterval reached 25 ms in the three candidate boots.
Six traced and three plain control subintervals did, all on different
pairs. None reached 50 ms. Avoiding those long single calls was
insufficient even for direct costs. Batch medians still missed in two
candidate boots. These observations do not establish causality.

All six timed application ELF triples matched the prior 5 ms trial.
The [live run](live.gz) passed receive pressure and stock restoration.
The [patch guard](guard.rc) passed, as did [earlier replays](prior.gz)
and [host tests](host.gz) including 744 xtask tests with 210 ignored.
Replacing mid-2.log.gz with mid-1.log.gz in a copy of paired
[failed replay](duplicate.gz) as required.

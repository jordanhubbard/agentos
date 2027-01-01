# STATUS register IPC and grouped output under different CPU periods

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Predeclared criteria](criteria.txt) · [Order](order) · [Versions](versions) ·
[Reader](../../../../xtask/src/qualification/trace_frame_period.rs)

The [previous joint build](../../dec31/trace-frame-group/) passed direct
costs three times but passed all costs once. In the [instrumented
follow-up](../../dec31/trace-frame-phases/), even removing all measured
batch time outside STATUS left five of six boots over a cost limit.
This experiment changes the size and spacing of CPU replenishments.
It retains the STATUS and collector changes in **both arms** of every
pair and holds all three participating user binaries fixed.

| Profile | Requester | Serial | Collector |
|---|---:|---:|---:|
| framegroup | 2/50 | 2/50 | 2/50 |
| deepgroup | 4/100 | 2/50 | 2/50 |
| serial20 | 4/100 | 0.8/20 | 2/50 |

Entries are budget/period in ms. The collector groups serial output.
Each STATUS still uses an eight-word envelope. The two endpoints use
registers for the first four words. The same active 4% reservations,
56 extra refills, zero flags and priorities 150/225/235 apply across
these private builds. The labels deepgroup and serial20 describe the
schedule in this archive. Their image hashes differ from the earlier
experiments without register IPC.

Each Arm virt QEMU TCG boot alternates the traced arm's position over
100 generations. The measured costs cover direct publication, a
64-call batch and their per-generation sum. Pair order, four denials,
pool pressure, loss, recovery, authority and one-second delivery checks
remain in effect. Elapsed guest ticks include scheduling and host delay.
No ruling on physical performance follows. Some host builds and tests
ran concurrently on other logical CPUs.

## Reproduction

Use the [lab setup](../../dec31/trace-asymmetric/) and a separate clean
launch clone at [base](base) with the pinned dependencies. The [reader
parent](reader) identifies the reporting tree before this increment.
The live target locks the launch checkout, applies only archived
patches and reverses them after each launch. It combines the
[register implementation](../../dec31/trace-status-frame/trial.patch.gz)
with [deepgroup](../../dec31/trace-deep-group/trial.patch.gz) or
[serial20](../../dec31/trace-serial20/trial.patch.gz) and uses the
[original joint patch](../../dec31/trace-frame-group/trial.patch.gz)
for the control. Use a private clone, since an interruption can leave
an applied patch. Verify state after any interruption. Build paths can
affect hashes. Do not replace existing pins to accept new captures.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK FRAME_PERIOD_SCREEN
    test -f Cargo.lock || cargo generate-lockfile --offline
    make GUEST_OS=none qualification-trace-frame-period-replay
    make GUEST_OS=none qualification-trace-frame-period-screen

For a new rotation, set lab to the absolute launch checkout path.

    out="$(mktemp -d)/live"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-period-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-frame-period-replay SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-frame-period-screen SCHED_WORK="$out"

## Observations

**Keep the stock configuration.** All nine timed launches passed the
protocol checks. The serial20 candidate passed all six costs in zero
of three boots. The intermediate schedule passed zero and the control
passed one. The [screen](screen.gz) failed with Make exit 2. This is
a failed screen and earns no credit toward the 30-boot gate.

Values below are median throughput loss / p99 latency increase in
percent. Negative favors tracing. Use the [unrounded costs](costs.jsonl)
for detail. The reader verifies the strict 5% and 10% comparisons
against integer ranks. No replacement runs or exclusions.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| serial20-1 | 13.23 / 3.52 | 6.66 / 18.78 | 6.11 / 18.8 |
| framegroup-1 | -1.82 / -83.15 | 2.15 / 55.22 | 1.66 / 55.6 |
| deepgroup-1 | -0.28 / -11.46 | 4 / 28.77 | 3.09 / 28.83 |
| framegroup-2 | 3.87 / 11.85 | 3.2 / 27.36 | 3.94 / 27.11 |
| deepgroup-2 | 5.94 / -83.17 | 9.55 / 3.12 | 5.19 / 3.17 |
| serial20-2 | 3.76 / 101.08 | 41.56 / -0.83 | 40.51 / -0.58 |
| deepgroup-3 | 1.94 / -83.99 | -254.52 / 30.05 | -255.21 / 29.89 |
| serial20-3 | 7.7 / 632.09 | 0.8 / -0.61 | 1.03 / -0.61 |
| framegroup-3 | 1.37 / -92.79 | 0.71 / 1.81 | 0.25 / 1.81 |

The third serial20 direct p99 went from 140,307 to 1,027,168 ticks
(2.245 to 16.435 ms). Its traced IPC p99 alone was 1,027,070 ticks.
The second run crossed its direct threshold by IPC return in generations
1 and 53. The third did so in 9, 43, 57 and 89. All six had traced
first, and no extra crossing occurred after IPC return. This pattern
is exploratory. It does not establish that order caused the misses.
Optimizing the publication after return alone with all other intervals
fixed cannot rescue these tails. The first run already missed its
median rate limit by return. See DIRECT_CROSSINGS and DIRECT_RATES
in the [replay](replay.gz).

The [additional comparisons](comparisons) hold each fresh framegroup
plain arm fixed and compare both arms of each altered schedule against
it. Only one of the nine serial20 traced versus framegroup plain
combinations met all six limits. This comparison spans different boots
and schedules and has no effect on acceptance. None of these timings
identifies a CPU consumption cause or supplies a worst-case bound.

The [RX test](paired/rx.log.gz) and [unmodified boot](paired/restored.log.gz)
passed. The restored image matched the prior stock digest and the lab
returned to a clean checkout. Replay rejected replacing deepgroup-1.elf
with restored.elf and separately rejected reusing the serial20-1 capture
as serial20-2, each with exit 2. Regressions covered frame-group,
frame-phases, deep-group and serial20 replays. The host suite passed
with 722 focused tests and 199 ignored. The reporting reader excludes
the new private images from production evidence even with stock labels.

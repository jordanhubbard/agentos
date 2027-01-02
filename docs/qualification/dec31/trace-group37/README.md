# Grouped trace output with a 37 ms serial period

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492).
The [criteria](criteria.txt) fix the [order](order) and six strict costs
before the run. Each arm uses its own plain measurements from the same
boot. The three rotations compare these private configurations.

| Arm | Requester, serial, collector budget/period in µs | Collector |
| --- | --- | --- |
| group | 2000/50000 each | grouped |
| serial37 | 4000/100000, 1480/37000, 2000/50000 | separate |
| group37 | 4000/100000, 1480/37000, 2000/50000 | grouped |

The [joint patch](trial.patch.gz) concatenates the two earlier patches.
Grouping allows two tagged records in one synchronous WRITE if the
snapshot and remaining space permit it. Component tests exercise this
path. The timed runs do not count actual grouped writes. Reservations
stay at 4% each. Priorities, refill counts and flags remain unchanged.
Each of 100 generations under exhaustion alternates the order of plain
and traced work with two direct calls and two 64-call STATUS batches,
including four denials per batch. Keep the original protocol and 1 s
deadline checks.

## Results

Zero of three boots per arm met all costs. The [nine rows](costs.jsonl)
give full precision. Joint results in percent, each pair showing median
rate loss and p99 latency increase, respectively, are below.

| Run | Direct | Batch | Combined |
|---|---|---|---|
| 1 | 1.68 / 103.11 | 5.68 / 38.21 | 10.89 / 51.48 |
| 2 | 0.63 / 150.39 | 0.75 / 11.77 | 1.01 / 11.67 |
| 3 | 7.92 / 28.73 | 2.26 / −7.35 | 3.67 / −7.27 |

In [replay](replay.gz), DIRECT_CROSSINGS counts 3, 3 and 2 joint
samples already past the direct p99 ceiling at IPC return. No extra
crossings occur after return. Removing only the subsequent publication
time at fixed call durations cannot rescue this result. The elapsed
intervals include scheduling and host effects. This does not establish
their cause. No promotion or 30-boot claim.

All eleven [launches](paired/) exited zero, including RX pressure
and the restored stock image. The lab was clean afterward and its
rebuilt image matched restored.sha256. The reader checks build identities,
capture reuse, protocol and timing. Replay passed. Strict screen exited 2
as required for the misses. Component and earlier serial37, group and
deep-group replays passed. Host suite passed (719 xtask tests, 196
ignored). Initial build lacked a local lockfile and initial formatting
check found module ordering. Both failures and successful reruns are
retained. Host-side checks used other CPUs during part of the experiment.
No exclusive host or hardware qualification.

## Repeat

Use the [lab setup](../trace-asymmetric/) at [base](base) and the
[recorded tools](versions). The reader started from [reader](reader).
In the reporting checkout with MICROKIT_SDK configured, run

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK GROUP37_SCREEN
    test -f Cargo.lock || cargo generate-lockfile --offline
    make GUEST_OS=none test-trace-group37 qualification-trace-group37-replay
    make GUEST_OS=none qualification-trace-group37-screen
    make GUEST_OS=none qualification-trace-serial37-replay qualification-trace-group-replay qualification-trace-deep-group-replay
    make GUEST_OS=none test-host

For a fresh run set lab to the isolated clean lab directory.

    out="$(mktemp -d)/live"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-group37-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-group37-replay SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-group37-screen SCHED_WORK="$out"

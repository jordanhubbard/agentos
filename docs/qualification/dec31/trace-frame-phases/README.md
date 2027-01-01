# Where the grouped batch misses occur

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) stays open.
In these six instrumented Arm virt boots, even deleting every traced
interval outside STATUS leaves **four median misses and three tail
misses across five boots**. A drain-only speedup with unchanged STATUS
timings cannot clear those five. This conclusion holds only for the
recorded intervals. A different collector could change scheduling.

## Design and measurements

[Criteria](criteria.txt) and [order](order) cover three repetitions of
each [register IPC variant](../trace-frame-group/). Joint also uses
grouped writes. The reader checks requester, collector and service
identities, image and loader, the 2 ms per 50 ms reservations, protocol,
pressure, recovery and one-second delivery limit. Each boot alternates
order over 100 generations with 60 allowed and four denied STATUS calls
per batch per arm. The records summarize 76,800 calls across both arms
and six boots, with peaks and checks against the four 16-call groups.
Elapsed times include instrumentation, scheduling and host delays under
QEMU TCG. Host tests ran on separate CPUs during part of the rotation.

Each cell gives median rate loss / p99 latency increase in percent.
Strict limits are below 5 / 10. Negative numbers favor tracing. Hold
each boot's full plain batches fixed and rerank all 100 traced batches
separately for every subtraction. No adjusted value earns credit.

| Boot | Full batch | Remove Signal through finish | STATUS only |
|---|---:|---:|---:|
| joint-1 | 80.06 / -16.27 | 79.95 / -16.36 | 79.60 / -16.46 |
| frame-1 | 87.66 / -1.12 | 87.60 / -1.29 | 87.58 / -3.30 |
| frame-2 | 8.56 / 65.89 | -0.99 / 64.35 | -10.98 / 33.28 |
| joint-2 | 71.51 / 36.75 | 70.22 / 36.53 | 70.12 / 15.46 |
| joint-3 | 10.04 / 11.64 | 6.77 / 11.22 | 5.08 / 11.04 |
| frame-3 | -5.72 / -0.11 | -10.64 / -0.52 | -12.74 / -0.86 |

[Results](results.jsonl) retain actual traced ranks 50, 51 and 99,
including each generation's plain sample. decision_other is decision
time outside STATUS. append spans the final group checkpoint to wake,
including publication. signal includes time until the syscall returns,
and after_signal continues through finish. These spans cannot attribute
CPU consumption to the caller or service.

Two exploratory comparisons were added after seeing initial records.
Removing all four denied intervals from each full traced batch still
leaves five failing boots. Removing the largest single allowed or denied
interval from **every** traced batch instead puts all six under both
limits. That deletes 600 real calls asymmetrically. It motivates locating
delays inside the longest call windows, without identifying a cause or
changing any acceptance criterion. The prior ordinary screen remains
failed. No diagnostic counts toward the strict 30 boots.

## Replay

Use the [isolated lab setup](../trace-asymmetric/) with [base](base)
and [versions](versions). The reader file records the reporting parent.
A changed path or toolchain may change image pins.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK
    test -f Cargo.lock || cargo generate-lockfile --offline
    make GUEST_OS=none qualification-trace-frame-phases-replay
    make GUEST_OS=none qualification-trace-frame-group-replay qualification-trace-asymmetric-replay
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For a fresh run set lab to a dedicated clean launch clone. Check its
state after any interruption.

    out="$(mktemp -d)/live"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-phases-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-frame-phases-replay SCHED_WORK="$out"

Live, archived replay, both prior regressions, guard tests and host
checks passed (721 Rust tests passed, 198 ignored). The final clean
lab image matched [restored.sha256](restored.sha256). In disposable
copies of paired and order, replacing joint-2.elf with frame-2.elf
or replacing joint-2.log.gz with joint-1.log.gz independently failed
replay as required (swapped and duplicate logs, Make exit 2).
No production image change or physical test.

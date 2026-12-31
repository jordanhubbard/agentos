# QEMU thread placement under paired serial pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Predeclared comparison](criteria.txt) · [Launch order](order) ·
[Toolchain and topology](versions) · [Guest transcripts](paired/)

The [serial-only reservation](../trace-serial-period/) missed every
direct tail even counting just IPC against the entire plain interval.
Hold the guest, the timer and all scheduling parameters fixed. Vary
host affinity independently of the guest. The earlier
[host wait test](../../dec29/trace-host-wait/) measured the vCPU.
Here the reader also accounts for the QEMU main thread.

The [private launcher](launcher.patch.gz) starts paused and checks
QMP running state and query-cpus-fast on either side of execution.
It verifies process membership before setting affinity, records the
observed masks and reads Linux schedstat. CPUs 8 and 10 are distinct
physical cores. Shared allows both threads on 8,10,12,14. Split places
main on 8, vCPU on 10. Reverse swaps those masks. There is no exclusive
reservation. Helper threads have no explicit pin and new threads may
inherit narrower masks. The observations bracket execution, without
continuous affinity monitoring. Serial is still captured over the
ordinary bounded socket. No launch patch is installed in production.

## Result

Keep the launcher unchanged. [Replay](replay.gz) verified the nine
diagnostic boots and restored stock boot. All ran the same loader
and image and passed the paired protocol. The [cost screen](screen.gz)
failed with exit 2. Shared passed all limits once, split zero times,
reverse once. Restoration passed all costs on its single boot. These
results cannot replace the failed thirty-boot campaign.

Each cost cell gives median throughput loss / p99 latency increase
in percent. Negative favors tracing. Use unrounded guest ranks and
strict limits of 5% / 10% for each scope. Last three columns show
whole observation runnable wait per thread and the lower bound on
required savings, all in milliseconds.

| Boot | Direct | Batch | Combined | Main | vCPU | Required |
|---|---:|---:|---:|---:|---:|---:|
| shared-1 | 1.39 / -91.87 | -0.55 / -0.11 | -2.27 / -0.15 | 143.15 | 58.37 | 0 |
| shared-2 | 7.33 / 6715.49 | 9.49 / -45.88 | 10.35 / -4.72 | 113.34 | 25.45 | 90.36 |
| shared-3 | 4.9 / 3.98 | -0.18 / -0.36 | -1.08 / 22.02 | 125.21 | 55.79 | 24.34 |
| split-1 | 2 / 1012.51 | 0.26 / 1.12 | 0.13 / -0.27 | 263.78 | 189.52 | 117.75 |
| split-2 | 2.69 / 1497.4 | -4.11 / 39.34 | 0.44 / 37.28 | 114.08 | 68.39 | 66.75 |
| split-3 | 4.1 / 3381.36 | 3.69 / 65.05 | 3.52 / 65.02 | 338.1 | 197.32 | 311.92 |
| reverse-1 | 5.61 / 1707 | 3.82 / 0.57 | 4.9 / 0.58 | 180.42 | 145.15 | 70.98 |
| reverse-2 | 3.35 / -4.49 | 2.37 / 36.57 | 2.26 / 36.57 | 160.34 | 103.11 | 117.26 |
| reverse-3 | -2.44 / -0.17 | 2.07 / 1.73 | 2.28 / 1.59 | 340.73 | 158.37 | 0 |
| restored | 4.38 / -97.46 | 2.41 / -18.30 | 2.38 / -18.26 | — | — | 0 |

On shared-2, split-3 and reverse-2, vCPU wait alone falls short
of required savings. Adding main-thread wait makes the sum larger
than the bound on every miss. This leaves timing attribution open.
For example, the main thread could have been waiting while the vCPU
made progress. Further attribution needs observations inside the
missed intervals, with care for observer cost. Neither direction of
thread separation consistently avoids the misses.

## Interpretation

Each result reports main and vCPU deltas as CPU ns, runnable wait ns
and timeslices. The [reader](../../../../xtask/src/qualification/trace_host_placement.rs)
reuses the [rank calculation](../../../../xtask/src/qualification/trace_host_wait.rs).
The additional two-thread calculation is exploratory. Hold the plain arm
fixed and allow removal of any additive delay from the traced samples.
For each scope find the minimum total savings to meet both strict limits.
Use the larger of combined savings and the sum of direct and batch
savings since the same time contributes to combined. Convert ticks to
nanoseconds at 16 ns/tick. Even this lower bound may exceed total
runnable wait across both threads. The sum deliberately gives credit
for overlapping waits and time outside measurements. A sufficient sum
cannot locate or explain a miss. Blocked time, other threads, emulator
execution and scheduling changes fall outside this model.

## Reproduction

Use a private checkout of [base](base), pinned submodules and the
recorded SDK as MICROKIT_SDK and SEL4_SDK, with offline Cargo cache.
The image pins require the recorded lab path. Set e to this evidence
directory by absolute path. Use a fresh directory for output. From the
lab, with CPUs 8,10,12,14 available and no trace overrides, run

    out=$(mktemp -d)
    gzip -dc "$e/launcher.patch.gz" >"$out/launcher.patch"
    git apply "$out/launcher.patch"
    while read -r id stamp; do
        export TRACE_PLACE=${id%-*}
        if test "$id" = restored; then
            unset TRACE_PLACE
            git apply -R "$out/launcher.patch"
            git diff --exit-code || exit 1
        fi
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$id.log" 2>&1 || rc=$?
        echo "$rc" >"$out/$id.rc"
        gzip -nc "$out/$id.log" >"$out/$id.log.gz"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$out/$id.sha256"
        test "$rc" = 0 || exit "$rc"
    done <"$e/order"

In the [reader checkout](reader) with the reader changes applied, use
the default archive or set SCHED_WORK to a directory containing paired/
with the above receipts.

    make GUEST_OS=none qualification-trace-host-placement-replay
    make GUEST_OS=none qualification-trace-host-placement-screen
    make GUEST_OS=none qualification-trace-host-wait-replay qualification-trace-serial-period-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Development failures and regression checks

The [first compiler check](check-before.gz) referenced an obsolete
launcher variable. The [initial paused launch](paused/) failed before
cont because the vCPU comm name matched the main thread. The revised
launcher uses the QMP thread ID and Linux thread group. The first
[unit build](unit.gz) attempted to serialize an internal classification.
The [corrected test](unit2.gz) checks identity, masks, phase ordering
and counters. The [substitution test](wrong.gz) placed split-1 under
shared-1 including both sidecars and failed placement binding. Both
[prior replays](regression.gz) passed. The [host suite](host.gz)
passed including 679 focused tests with 165 ignored.
The [duplicate trial](duplicate.gz) reused shared-1 as shared-3 and
failed capture uniqueness.

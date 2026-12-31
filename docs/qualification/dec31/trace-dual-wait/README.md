# Runnable wait within paired serial intervals

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch order](order) · [Host and SDK](versions)

**Keep the ordinary launcher.** The [placement comparison](../trace-host-placement/)
left enough whole-run wait on the two threads to cover all misses
arithmetically. Sampling around each interval narrows that observation.
Run 3 still misses batch and combined throughput when credit is confined
to the intervals where the counters advanced.

## Qualification reader correction

The [regression before the fix](before.gz) accepted shared-1 as stock.
The prior private launcher printed PLACEMENT records and used the stock
guest image. The ordinary reader checked other diagnostic markers but
missed these records. The [corrected test](after.gz) checks shared,
split and reverse rejection plus a real unmodified control. The separate
placement replay still authenticates no host data. It checks the four
records against the PID, masks, roles and timing report before using
the shared protocol, workload and cost checks. The dedicated comparison
still yields 1/3, 0/3 and 1/3. All three new instrumented boots also
require rejection by ordinary measurement before diagnostic replay.

## Measurements

Each cell reports median throughput loss / p99 increase in percent.
Negative favors tracing. The strict limits remain below 5% and 10%.
The [replay](replay.gz) matched 400 windows and 200 direct IPC durations
per instrumented boot. All four launches passed protocol including the
one-second deadline on the same stock image. Only run 1 met all costs
in this sample. The [archived 30-boot failure](../../dec29/trace-bounded/)
stands. No new 30-boot campaign or hardware qualification follows.

| Guest | Direct | Batch | Combined |
|---|---:|---:|---:|
| [1](run1.log.gz) | 0.11 / -93.76 | -2.38 / -17.60 | -1.61 / -17.62 |
| [2](run2.log.gz) | 6.10 / 7.79 | -2.31 / -19.63 | -2.25 / -19.58 |
| [3](run3.log.gz) | -5.78 / -66.69 | 10.35 / 1.67 | 6.11 / 1.70 |
| [Restored](restored.log.gz) | 7.85 / -38.09 | 6.86 / 21.14 | 6.53 / 22.65 |

The [diagnostic reader](../../../../xtask/src/qualification/trace_dual_wait.rs)
holds plain samples fixed. For each traced interval subtract observed
counter deltas rounded up to 16 ns ticks, retaining at least one tick.
Sum direct and batch by generation before reranking combined time.
Recompute all 100 ranks even when the original median rows had no
counter updates. The following are modeled rate losses only.

| Miss | Measured | vCPU wait | Both waits | Both plus idle |
|---|---:|---:|---:|---:|
| 2 direct | 6.10 | 6.10 | 4.11 | 4.11 |
| 3 batch | 10.35 | 10.35 | 9.73 | -548.46 |
| 3 combined | 6.11 | 6.11 | 5.73 | -439.30 |

Run 2 traced direct ranks 50 and 51 recorded zero waits and zero idle.
Other samples moved across those ranks. Run 3 traced batch ranks 50
and 51 recorded about 24.84 and 35.00 ms idle. Removing idle can
remove genuine guest replenishment waits. The large modeled gains
illustrate why that subtraction cannot qualify the system.

The [probe](probe.patch) brackets vCPU schedstat reads with main
thread reads. Main thread wait can be accounted across boundaries.
In [run 1](run1.rows.gz) row 48 the counter grew by 2,945,831 ns in
1,838,573 ns. In [run 3](run3.rows.gz) row 192 it grew by 2,616,675 ns
in 2,074,532 ns. [Run 2](run2.rows.gz) had no such row. Updates can
include earlier waits or omit ongoing waits. Both threads can wait at
once and idle callbacks can overlap both. The direct bracket includes
validation and publication after IPC. This does not isolate IPC wait,
assign causality or predict an uninstrumented run.

Columns 1–13 follow the [interval format](../../dec29/trace-interval-wait/),
14–21 the [CPU observer](../../dec29/trace-interval-cpu/). The last
seven are main TID and two triples of monotonic time before read,
cumulative wait and time after read in ns. Replay ranks list plain
direct, traced direct, plain batch and traced batch, each with ranks
50, 51 and 99. Fields are guest ticks, generation, IPC ticks, vCPU wait,
main wait, idle and vCPU CPU ns, WFI and release counts.

## Reproduction

Use a private disposable single-vCPU QEMU Arm virt lab at [base](base)
with both SDK variables pointing at the recorded SDK. The plugin has
emulator privileges and reads timer registers at [fixed sites](sites).
Use only trusted test guests. The probe may change scheduling.
Build it in the reader checkout with GLib development files and the
[pinned](checksums) QEMU 10.2.1 header in a fresh directory. The initial
[build](build.txt) used the edited probe in place. The [final rule](rebuild.txt)
applies the patch in scratch and produced byte-identical dual.so.

    out=$(mktemp -d)
    e=$PWD/docs/qualification/dec31/trace-dual-wait
    curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$out/qemu-plugin.h"
    make GUEST_OS=none qualification-trace-dual-wait-probe SCHED_WORK="$out"
    (cd "$out" && sha256sum -c "$e/checksums")

From the disposable lab with the above absolute paths retained

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    ulimit -c 0
    git apply "$e/launcher.patch"
    for n in run1 run2 run3 restored; do
        export AOS_SCHED_PROBE="$out/dual.so" AOS_INTERVAL_OUT="$out/$n.rows"
        if test "$n" = restored; then
            unset AOS_SCHED_PROBE AOS_INTERVAL_OUT
            git apply -R "$e/launcher.patch"
            git diff --exit-code || exit 1
        fi
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$out/$n.log" 2>&1 || rc=$?
        echo "$rc" >"$out/$n.rc"
        gzip -nk "$out/$n.log"
        if test -f "$out/$n.rows"; then gzip -nk "$out/$n.rows"; fi
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$out/$n.sha256"
    done

In the reader checkout use SCHED_WORK="$out" for new dual captures
or unset it for the archive. [Swapping](swapped.gz) run 2 rows into
run 1 failed identity binding. [Final regressions](final.gz) preserved
the archived cost failures. [Host tests](host-final.gz) passed including
681 focused tests and 166 ignored.

    make GUEST_OS=none qualification-trace-dual-wait-replay qualification-trace-host-placement-replay qualification-trace-interval-replay qualification-trace-interval-cpu-replay qualification-trace-return-replay qualification-trace-bounded-replay qualification-trace-call-series-replay qualification-trace-span-call-series-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

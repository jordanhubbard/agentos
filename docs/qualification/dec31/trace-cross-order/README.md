# Separating direct and batch order under serial pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launches](order) · [Lab base](base) ·
[Reader parent](reader) · [Tools](versions)

## Experiment

The [earlier reversal](../trace-invert/) swapped both pairs together.
In both configurations, when the traced direct call ran first, its
batch also ran first. Two new private images cross the factors while
retaining the two direct calls followed by two 64-call batches. The
same 100 generations alternate order. Within a batch the four slot
denials still rotate with generation. Each role retains its 2 ms per
50 ms reservation, 56 extra refills, flags zero and original priority.

| Image | Traced direct first | Traced batch first | Extra plain work inside deadline on odd / even |
|---|---|---|---|
| Stock | odd | odd | direct / batch |
| [Both reversed](invert.patch.gz) | even | even | batch / direct |
| [Direct reversed](direct.patch.gz) | even | odd | neither / both |
| [Batch reversed](batch.patch.gz) | odd | even | both / neither |

The one-second deadline runs from traced direct start through drain.
The [reader](../../../../xtask/src/cmd_test.rs) requires that duration
to cover both traced intervals and all intervening plain intervals.
[Boundary tests](unit.gz) reject a one-tick shortfall on either parity.
Changing the order can alter scheduling and the gap before the shared
notification. No diagnostic can replace the original acceptance run.

## Evidence separation

The [offline comparison](../../../../xtask/src/qualification/trace_invert.rs)
checks each loader/image pair, exact marker, scheduling, protocol,
authority, status, pressure, uniqueness and reported costs. It adapts
only the completion marker for the shared parser. Ordinary replay
refuses each private image and marker independently. The comparison
also challenges missing and duplicated markers and image swaps.

The private reader previously entered the common serial checks after
the host placement exclusion. In a disposable copy of the earlier
reversal archive I inserted one PLACEMENT line after the launcher PID
in invert-1. [Before](placed-before.gz) the private comparison passed.
[After](placed-after.gz) the same input failed on the host affinity
diagnostic. The ordinary path already rejected that marker. The
exclusion now applies to all three private orders as well. These
checks address accidental mixing of evidence, without providing
attestation against an operator who can rewrite the archives.

## Results

**First direct IPC was slower at the median in all 24 comparisons**
(12 boots × two arms). Across these comparisons first medians ranged
from 2,947 to 3,175.5 ticks and second medians from 1,852 to 2,071.5.
Each median covers 50 generations. This persisted when batch order
changed independently. These are elapsed intervals through STATUS
return at 62.5 MHz, including scheduling. The comparison cannot
separate request position from prior work or explain individual tail
events. In particular the later batch in a generation has not run
yet at direct return. Changing order can affect subsequent generations.

All 12 comparison boots passed the paired protocol and pressure
checks. Only stock-1 met all six cost limits. None of the six
single-loop reversals passed. Keep production order and the
[failed 30-boot result](../../dec29/trace-bounded/) in force.
The maximum measured delivery interval was 499.77 ms in batch-1.
All 13 individual launch statuses were zero, including the separate
stock restoration with matching loader and image hashes.

IPC columns are first / second median ticks. Cost columns are
median rate loss / p99 latency increase in percent. Negative values
favor tracing. Strict limits are below 5% and 10% respectively.

| Boot | Plain IPC | Traced IPC | Direct cost | Batch cost | Combined cost | Max drain ms |
|---|---|---|---|---|---|---:|
| stock-1 | 3093.0 / 1954.5 | 3112.5 / 1922.5 | -2.31 / -83.14 | -0.86 / 1.08 | -1.56 / -0.03 | 404.53 |
| stock-2 | 2991.0 / 1921.5 | 3083.5 / 1909.0 | 3.7 / 471.87 | -51.21 / 78.93 | -51.16 / 80.09 | 103.96 |
| stock-3 | 3057.0 / 1911.0 | 3000.5 / 1991.0 | -0.32 / 6.65 | -1.03 / 0.91 | -0.38 / 23.13 | 350.63 |
| invert-1 | 3103.5 / 1892.0 | 3057.5 / 1912.0 | 2.78 / 623.85 | 2.19 / 0.35 | 2.24 / 0.06 | 99.07 |
| invert-2 | 3175.5 / 1909.0 | 3049.0 / 1928.0 | 0.68 / 908.89 | -69.2 / 39.48 | -70.56 / 39.5 | 99.74 |
| invert-3 | 2947.0 / 1907.5 | 2983.0 / 1903.0 | 8.64 / 1444.42 | 5.62 / 23.18 | 7.41 / 23.19 | 350.08 |
| direct-1 | 2969.0 / 1858.0 | 3033.0 / 1855.5 | 10.09 / 1086.52 | 0.06 / 7.71 | 2.32 / 7.37 | 200.12 |
| direct-2 | 3022.0 / 1873.5 | 3071.5 / 1928.5 | 7.4 / 20.45 | 70.57 / 1.96 | 37.19 / 1.53 | 97.89 |
| direct-3 | 3123.0 / 1928.0 | 3115.5 / 1971.5 | 7.31 / 3747.58 | 4.25 / 1.85 | 4.26 / 1.58 | 343.42 |
| batch-1 | 3013.5 / 1942.0 | 3035.5 / 2071.5 | 6.46 / 1052.22 | 0.78 / -13.56 | 2.4 / -4.62 | 499.77 |
| batch-2 | 3096.5 / 1881.5 | 3083.0 / 1872.5 | 7.91 / -64 | 2.1 / 32.97 | 1.39 / 32.9 | 252.62 |
| batch-3 | 2970.0 / 1922.0 | 3076.5 / 1852.0 | 3.38 / -60.34 | 1.33 / 67.62 | 1.35 / 92.76 | 392.67 |

[Replay](replay.gz) passed and a [duplicate control](duplicate.gz)
using stock-1 in place of stock-3 failed as expected. The
[70 regression targets](regressions) [passed](archivefinal.gz).
[Host suite](hostfinal.gz) passed with 682 passed and 168 ignored
in focused xtask. Host CPU masks limited affinity without reserving
the machine. Some build and replay work ran concurrently.

## Reproduce

Use an isolated disposable checkout at the lab base with the same
SDK variables, installed vendor revisions, offline Cargo, QEMU,
TMPDIR=/var/tmp and no tracing overrides. Absolute paths can affect
image pins. From the lab, with e set to the absolute archive path,
run the recorded order once. The two crossed patches also change
the private launcher to check the corresponding drain lower bound.

    set -e
    out=$(mktemp -d)
    mkdir "$out/paired"
    while read -r n stamp; do
        v=${n%-*}
        case "$v" in stock|restored) v= ;; esac
        git diff --exit-code
        if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -; fi
        f="$out/paired/$n"
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
        if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -R -; fi
        git diff --exit-code
        echo "$rc" >"$f.rc"
        gzip -nk "$f.log"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
    done <"$e/order"

From the evidence checkout leave SCHED_WORK unset to replay this
archive. Use SCHED_WORK="$out" on the first command for fresh logs.

    make GUEST_OS=none qualification-trace-cross-order-replay
    cargo test --offline --locked -p xtask --lib shared_signal_requires_order_complete_timing_and_end_to_end_deadline
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

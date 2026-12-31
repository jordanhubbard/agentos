# Reversing peer and batch order under stock reservations

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Images](images) ·
[Environment](versions)

The [previous comparisons](../trace-short-pair/) found that the first
direct call usually had a higher median than the second one. The
original workload always executed the traced direct call and traced
batch first on odd generations. This couples execution position to
generation parity within each arm. The [private patch](invert.patch.gz)
reverses both pairs on every generation. The same generation still
uses the same slot denials and records. Both images use the stock
2 ms / 50 ms reservation per role, 56 extra refills, flags zero and
priorities 150/225/235. There is no observer plugin.

| Generation | Stock | Reversed |
|---|---|---|
| Odd | traced direct, plain direct, traced batch, plain batch | plain direct, traced direct, plain batch, traced batch |
| Even | plain direct, traced direct, plain batch, traced batch | traced direct, plain direct, traced batch, plain batch |

The one-second publication deadline includes the intervening plain
operation. On odd generations the reversed reader includes the plain
batch, on even generations the plain direct call. The live ordinary
launcher always retains its original rule. A unit test constructs
both exact lower bounds and rejects either shortened by one tick.

## Observations

Each cell gives first / second median elapsed ticks at 62.5 MHz over
50 samples per position. IPC covers the direct STATUS call through
return. Direct includes validation and any publication. These intervals
include scheduling delays. IPC and direct medians can come from
different samples.

| Launch | Plain IPC | Traced IPC | Plain direct | Traced direct | Plain batch | Traced batch |
|---|---:|---:|---:|---:|---:|---:|
| stock-1 | 2967.0 / 2148.5 | 3979.0 / 1969.5 | 3008.5 / 2394.5 | 4182.5 / 2069.0 | 617148.5 / 2327095.5 | 2534916.0 / 2827955.0 |
| stock-2 | 3005.0 / 1975.5 | 3086.5 / 1917.0 | 3049.0 / 1999.5 | 3187.5 / 2010.0 | 2705677.0 / 2843787.0 | 2694678.5 / 2866687.5 |
| stock-3 | 3083.0 / 1893.0 | 3046.0 / 1840.5 | 3128.0 / 1917.5 | 3168.0 / 1968.0 | 2490810.5 / 2668988.0 | 683152.0 / 2447143.5 |
| invert-1 | 3082.5 / 1869.5 | 2970.0 / 2035.5 | 3106.5 / 1897.5 | 3088.5 / 2133.0 | 2863287.5 / 450167.0 | 2931530.5 / 2973789.5 |
| invert-2 | 3017.5 / 1928.5 | 3028.0 / 1900.0 | 3046.5 / 1949.5 | 3136.0 / 1992.5 | 1628946.5 / 2863607.0 | 2816537.0 / 2831322.5 |
| invert-3 | 3137.0 / 1919.5 | 3044.0 / 1891.5 | 3163.0 / 1954.0 | 3170.5 / 2007.5 | 1599052.5 / 2876051.0 | 566551.5 / 2786808.0 |

The first direct median exceeded the second in both arms on all six
comparison boots. The same direction is already visible at IPC return
in all twelve arm comparisons, before publication. The batch pattern
differs. The first traced batch median was lower in all six. The
plain batch shows an exception on invert-1. Both orders exercised
both arms across 100 generations. Generation parity alone cannot
explain the direction of the direct effect in this sample.

The trace and plain direct medians differ even before the append.
The next useful distinction is between waiting to enter the serial
service and waiting to return from it on the first direct call after
child activity. The timings here include client code, scheduling and
host delay. They do not establish that either endpoint or cache state
caused the observed differences.

## Costs

Each cell is median rate loss / p99 latency increase in percent.
Negative values favor tracing. The original limits use unrounded
ticks and require less than 5% and 10% respectively in every scope.

| Launch | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 8.61 / 1.86 | 68.85 / -19.46 | 68.62 / -19.28 |
| stock-2 | -0.49 / 101.38 | 1.49 / 30.86 | 2.89 / 1.83 |
| stock-3 | -0.36 / 2774 | -5.9 / 2.09 | -4.99 / 2.64 |
| invert-1 | 1.07 / 2.96 | 7.17 / 26.04 | 6.96 / 26.11 |
| invert-2 | -4.25 / -97.7 | 1.71 / 5.67 | 2.19 / 5.68 |
| invert-3 | 0.77 / -33.24 | -50.43 / 4.26 | -23.07 / -23.89 |

All three stock boots missed at least one limit. Invert-2 and
invert-3 were inside all six limits but the reversed workload is
excluded from acceptance. The traced direct crossing counts at or
above 110% of the corresponding full plain p99 were four first and
one second on stock, two first and zero second on reversed. Retain
the original workload, timing gate and schedule. No new 30-boot
campaign or production OS change follows.

## Validation

The [first replay](replay.gz) failed the fixed-pressure check because
the stock parser expected the ordinary publication line. The
[reader](../../../../xtask/src/qualification/trace_invert.rs) now
requires the pinned reversed image and exactly one complete diagnostic
line before adapting that line for the common authority, schedule
and pressure checks. Payloads and numeric fields stay untouched.
It verifies all reported costs against the original measured rows,
including the reversed drain rule. Ordinary replay rejects either the
image or marker on its own. Removing either from a reversed capture
also fails the private check. These checks guard against accidental
mixing of lab evidence. They provide no hostile-owner attestation.

[Final replay](replay-final.gz) passed on the same seven launches.
Stock restoration matched the three control digests. In a separate
copy of paired, substituting stock-1 receipts for stock-3
[failed on duplicate timing](duplicate.gz). Set SCHED_WORK to the
parent of that copy to repeat the challenge.

The [position test](unit.gz) and [host suite](host-final.gz) passed
with 674 focused tests and 159 ignored. The [61 regression targets](regressions)
[passed](archive-final.gz) after the reader correction. These are
host tests and QEMU experiments only. No physical result is claimed.

## Reproduce

Use a private checkout at [base](base) with the pinned SDK and
submodules, offline Cargo cache, Clang, QEMU and the recorded lab
path for identical binaries. The [reader parent](reader-base) matches
that revision in kernel, platform, services, tests/child-spawn,
Makefile and xtask/src/cmd_test.rs. Set e to this directory's absolute
path and follow [order](order). Apply the patch only for invert boots
and reverse it immediately afterwards. Use unpatched stock for restored.

    gzip -dc "$e/invert.patch.gz" | git apply -
    timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$e/invert.patch.gz" | git apply -R -

Store combined output in paired/NAME.log.gz, the return code in
NAME.rc and the digest line in NAME.sha256. In the evidence checkout
with SCHED_WORK unset, run the following.

    make GUEST_OS=none qualification-trace-invert-replay
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

# Child CPU use while the parent measures serial IPC

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Revision, submodules and tools](versions) ·
[Timing captures](paired/) · [Accounting captures](observe/)

## What changed

The [prior Yield trial](../trace-yield-space/) improved some batch
comparisons but left direct latency failures before publication.
The [child](../../../../tests/child-spawn/child_pd.c) signals completion
and loops on WFE. The parent probes serial IPC before waiting on the
notification. The child can run when higher priority threads block.
Recreating it also creates another scheduling context with a fresh
initial budget. A nominal 1% per context cannot guarantee a 1% share
across the sequence.

The [candidate](short.patch.gz) changes only the child scheduling
context in the lab checkout from 10,000 µs per second to 500 µs per
50 ms. Both allocations are 1% over their own period. WFE, service,
IRQ routing, workload, log publication and authority are unchanged.
The requester, serial service and collector each retain 2 ms per
50 ms with 56 extra refills at priorities 150, 225 and 235. Both
arms run the same 65 STATUS calls under pool pressure in alternating
order. One QEMU Arm virt board at a time used a Cortex-A57 TCG vCPU
and 62.5 MHz guest counter. The shared Linux host ran concurrent
builds and tests. Guest timing can include host descheduling.

## Decision

Keep the original allocation. All six ordinary boots passed protocol
checks. No candidate passed every cost check. The shorter allocation
passed direct checks twice. Its other boot missed direct p99. All
three controls also missed at least one limit. The separate RX trial
passed 41,608 input bytes, 1,300 rejections and four TX checkpoints.
No new 30-boot campaign was warranted.

[Results](measurements.jsonl) show median rate loss and p99 increase
in percent relative to each boot's plain arm. Each pair must be below
5 / 10. Negative values favor tracing. The last column is maximum drain
in ms with a separate one-second deadline.

| [Boot](order.txt) | Direct | Batch | Combined | Max drain |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | 11.94 / 1352.56 | 48.10 / 48.39 | 47.72 / 48.34 | 400.16 |
| short-1 | −1.70 / −2.30 | 47.85 / 24.52 | 48.79 / 47.77 | 399.43 |
| short-2 | 3.44 / 0.88 | 2.51 / 51.15 | 3.20 / 51.14 | 447.97 |
| stock-2 | 18.37 / 1024.28 | 48.29 / 26.08 | 47.92 / 26.02 | 383.88 |
| stock-3 | 9.01 / 1973.14 | 1.31 / 24.40 | 1.30 / 23.97 | 350.68 |
| short-3 | 2.60 / 804.29 | −12.17 / 4.92 | −4.40 / 6.26 | 98.69 |
| RX | −13.76 / −1.18 | 93.29 / −0.87 | 92.66 / −0.85 | 140.59 |

## Accounting boundary

The separate [instrumentation](observe.patch.gz) uses the scheduling
context cap the test parent already holds. The child gets no new grant.
After suspending each child the parent requires a second read of zero.
After revoking the private pool it checks that a copy from the old
slot fails with FailedLookup. Results are printed only after the last
generation. The reads themselves change scheduling. None of these
boots count toward the timing gate.

The [reader](../../../../xtask/src/qualification/trace_child_budget.rs)
requires one child-cpu row per generation between peer-ticks and
peer-ipc. The three charge fields measure microseconds up to the first
query before peer_probe, through the query after peer_probe, and from
there through suspension. They include any execution while waiting for
the parent. The final field spans the parent's call to spawn through
the accounting query after suspension in guest ticks. That interval
includes construction and downstream waiting and omits later teardown.
The charge fraction divides total charged microseconds by the sum of
these elapsed intervals. It describes this sequence of lifetimes,
without identifying which parent IPC calls overlapped child execution.

The pinned seL4 tree at e60776ac charges consumed time in
vendor/sel4/src/kernel/thread.c and returns and clears it in
vendor/sel4/src/object/schedcontext.c for these small intervals.
These are integer microseconds charged by the guest kernel. Timer
delivery, accounting boundaries and emulation can affect this value.
No physical CPU, formal isolation or worst-case guarantee follows.

## Consumption and interpretation

All 600 observed child generations completed the suspend, read, reset
and old-slot checks. The [charge report](cpu.txt) uses the sum of all
three reads. The last column counts individual intervals whose charge
exceeded 1% of their duration. A burst within a period is permitted.

| [Run](observe/order.txt) | Total µs | Median µs | Max µs | Charged share | Above 1% |
| --- | ---: | ---: | ---: | ---: | ---: |
| stock-1 | 976439 | 10036.5 | 11014 | 5.24% | 100/100 |
| stock-2 | 953640 | 10027.5 | 11162 | 5.89% | 99/100 |
| stock-3 | 985951 | 10026.5 | 10080 | 17.52% | 100/100 |
| short-1 | 121733 | 675.5 | 4565 | 1.07% | 65/100 |
| short-2 | 118333 | 614.5 | 5303 | 0.96% | 59/100 |
| short-3 | 72640 | 507 | 3543 | 1.32% | 77/100 |

Across 300 stock lifetimes the child contexts accrued 2.916030 s in
40.450 s (7.21%). The short schedule accrued 0.312706 s in 29.126 s
(1.07%). The query bracketing the probe returned nonzero charges in
282 and 288 generations respectively. Lower total CPU did not remove
the scheduling delays. In the uninstrumented short-3 boot, six traced
direct calls had already exceeded the threshold at IPC return. The
[replay](final.gz) identifies generations 5, 20, 49, 50, 54 and 96.

The trusted parent can repeatedly provision fresh contexts from its
private pool. The child lacks that power. A tenant-wide CPU contract
would require trusted admission spanning child replacement, with
aggregate launch and replenishment limits. Neither tested setting
provides that property by itself.

## Validation

An [initial regression](before.gz) demonstrated that inserting an
observer row in a stock log still allowed admission. The reader now
excludes observer images and probe fragments. The [new replay](final.gz)
ran with both SDK environment variables unset. It checks both image
digests against a relabeled control, verifies canonical records and
rejects reusing timing columns across ordinary and diagnostic captures.
In scratch copies of observe/stock-1, deleting the final CPU row,
duplicating row 99 and replacing row 99 with a charge exceeding its
elapsed duration each caused [replay failure](tamper.gz) as expected.

The [host tests](host.gz), policy check, formatting and [54 prior replays](history.gz) passed. The [xtask suite](rust.gz)
passed with 638 library passes and 87 ignored tests. The [restored
stock boot](restore.gz) passed the protocol and matched the original
image hash. No full OS gate or physical qualification ran.

## Reproduction

From this revision after fetching Cargo dependencies, replay the archived
measurements with

```sh
data=docs/qualification/dec28/trace-child-budget
make GUEST_OS=none qualification-trace-child-budget-replay
make -k GUEST_OS=none BUILD_TMP_DIR="$(mktemp -d)" $(cat "$data/targets.txt")
cargo test --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
```

For fresh runs use an initialized disposable checkout and the recorded
SDK. Set MICROKIT_SDK and SEL4_SDK and adjust CPU affinity if necessary.
The original experiment started at the base in versions. Host-side
replay checks were developed during the runs. The launcher records
loader and guest image digests and the replay pins both. Fresh timings
are independent. Do not replace the archived logs.

```sh
set -eu
data=docs/qualification/dec28/trace-child-budget
work=$(mktemp -d)
gzip -dc "$data/short.patch.gz" > "$work/short.patch"
gzip -dc "$data/observe.patch.gz" > "$work/observe.patch"
for mode in paired observe
do
    mkdir "$work/$mode"
    if test "$mode" = observe; then git apply "$work/observe.patch"; fi
    for n in stock-1 short-1 short-2 stock-2 stock-3 short-3 rx
    do
        case "$n" in
            short-1|short-3) git apply "$work/short.patch" ;;
            stock-2) git apply -R "$work/short.patch" ;;
        esac
        target=test-trace-paired
        if test "$n" = rx; then
            if test "$mode" = observe; then continue; fi
            target=test-serial-rx-pressure
        fi
        p="$work/$mode/$n"
        rc=0
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" \
            QEMU_TEST_TIMEOUT=300 > "$p.log" 2>&1 || rc=$?
        echo "$rc" > "$p.rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img > "$p.sha256"
        gzip "$p.log"
        test "$rc" = 0
    done
    git apply -R "$work/short.patch"
done
git apply -R "$work/observe.patch"
git diff --exit-code
make GUEST_OS=none qualification-trace-child-budget-replay SCHED_WORK="$work"
```

An incomplete or different build should fail replay. The .rc files are
Make or Cargo exit statuses. A successful replay confirms the evidence
including the performance misses.

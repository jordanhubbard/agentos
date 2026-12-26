# Trace windows under matched allocation pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](../../acceptance.md#contiguous-workload-under-matched-pool-pressure-492) ·
[Interleaved deadlines](../trace-deadline/README.md#ordinary-30-boot-campaign)

## Why match the pool

Three recent paired deadline misses occurred on even generations, when
a plain batch sits between the traced status and the traced batch.
The [adjacent mode](../trace-adjacent/README.md) already executes
each mode's status and batch together. It also used a different sequence
of kernel operations before each timed generation. The [earlier build](before-1.log.gz)
passed functionally without a receipt for a fixed group allocation.
That path exhausted the pool one chunk at a time.

[Build modes 4 and 5](../../../../kernel/agentos-root-task/Makefile)
now both select the [same pressure code](../../../../tests/child-spawn/parent_pd.c).
Each generation must allocate 60 chunks together and fail to allocate
the next chunk in an empty slot. The parent revokes authority and
checks both boundary slots. Ordinary non-test images are unaffected.
The status and batch protocol, three 2 ms per 50 ms scheduling contracts,
trace permissions, signals and one-second deadlines are unchanged.

The [live checker](../../../../xtask/src/cmd_test.rs) requires the
receipt between the signal count and completion markers. The
[replay checker](../../../../xtask/src/qualification/trace_series.rs)
keeps historical measurements readable and marks missing pressure
evidence unverified. The [regression](../../../../xtask/src/qualification/trace_fanout.rs)
replays the pre-change and first standard captures. It rejects missing,
duplicate, incorrect, reordered and wrapper-only proof. Schedule and
authority must still match. A receipt is a test assertion by the
measured build, not independent attestation.

## Pilots

All six matched runs completed the functional checks and reported one
fixed allocation receipt. Only short 1 passed every cost limit. Keep
the original interleaved qualification workload and default writer.
The visible improvement in some boots cannot be attributed to the copy
alone. The runs were sequential on a shared host and CPU speeds vary.
The [timing records](data.jsonl) include the individual, batch, sum
and full-window comparisons. The table shows median rate loss and
p99 increase in percent. Maximum drain is in ms rounded to nearest.

|Boot|Individual|Batch|Sum|Full window|Max drain|
|---|---:|---:|---:|---:|---:|
|[Earlier build](before-1.log.gz)|30.71 / −3.11|32.55 / 44.12|36.92 / 44.13|37.70 / 44.13|897|
|[Standard 1](standard-1.log.gz)|26.38 / 1.16|11.61 / 9.10|11.60 / 9.17|19.46 / 9.17|699|
|[Standard 2](standard-2.log.gz)|27.12 / −46.97|2.30 / −22.77|2.76 / −22.53|2.87 / −22.53|506|
|[Standard 3](standard-3.log.gz)|8.71 / 4.83|1.00 / −1.10|1.23 / −1.04|1.26 / −1.04|100|
|[Short 1](short-1.log.gz)|1.14 / −91.90|0.87 / −23.33|0.96 / −35.99|0.93 / −35.99|199|
|[Short 2](short-2.log.gz)|6.10 / −0.17|1.32 / 24.00|1.91 / 24.06|2.14 / 24.06|448|
|[Short 3](short-3.log.gz)|5.11 / 1.17|1.24 / −3.81|1.53 / −16.51|1.49 / −16.44|302|

## Reproduction

Use the [lab setup](../../runbook.md), release SDK 0.8.0 and QEMU
10.2.1 TCG on Arm virt with one Cortex-A57 vCPU. Use fe5740e7a3
for the [historical inputs](before.gz) and the changed sources for
the matched [pilot inputs](pilots.gz). The subsequent host test
change only affects the replay of saved logs. In a disposable checkout
use the following commands. The short patch is experimental.

```sh
set -eu
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_TRACE_REPLAY AOS_TRACE_ICOUNT AOS_SCHED_PROBE AOS_SCHED_OUT
cargo test --locked --offline -p xtask --lib trace_fanout
for variant in standard short
do
    if test "$variant" = short
    then git apply docs/qualification/dec24/trace-icount/short.patch
    fi
    for i in 1 2 3
    do
        timeout -k 20 540 taskset -c 28-31 make test-trace-adjacent QEMU_TEST_TIMEOUT=300 >"$variant-$i.log" 2>&1
        sha256sum _build/qemu_virt_aarch64/agentos.img
    done
done
```

[Host checks](host.log.gz), [Rust tests](xtask.log.gz) and
[make gate QEMU_TEST_TIMEOUT=300](gate.log.gz) passed on the standard
writer. Rust reported 482 passes and 10 ignored tests. The gate
reported 47 board passes and skipped the unavailable optional
RemoteOS SDL binary. [Host](checks.gz) and [gate](gate.gz) source
lists match. The [later host rerun](../trace-placement/README.md)
added the placement replay test.

# Publishing small records at arbitrary ring offsets

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Previous requester](../trace-funded/README.md)

QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU, 2 GiB, release
Microkit 2.3.1-agentos-e60776ac-cr2 on shared i9-14900KF Linux.
The pressure requester publishes 19 bytes followed by a 75-byte
decision batch. A pair advances the cursor by 94 bytes. Starting
at an odd position can keep all direct records odd even across
wraps of the 4080-byte ring.

## Path selection

Three builds use 410a2a8f as the base. Use an isolated build tree
for each. **before** is unchanged. **after** is the discarded
[alignment experiment](aligned.patch.gz) applied to the base.
**byte** is the delivered source. Its contiguous fast path uses
volatile stores for constant lengths up to 32. This keeps the
strict-alignment compiler from replacing the byte loop with a call.
The release store still publishes the record. Longer or dynamic
records retain memcpy. Wrap, prefix retention and loss ordering
are unchanged. The [earlier lab](../trace-intervals/README.md)
tested byte stores with a different requester and driver.

[Host tests](../../../../tests/platform/test_log_ring.c) compare
a complete page and return value at every head for both source
parities, five capacities and literal sizes 19, 32 and 75. The
allocations end at the last readable byte. See [Clang](clang-21.log)
and [GCC](gcc.log) on byte and [aligned](bounds.log).

    make test-log-ring-host
    for cc in clang-21 gcc
    do
        "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
          -fno-sanitize-recover=all -Iplatform/include tests/platform/test_log_ring.c -o "$work/check"
        "$work/check" || exit 1
    done

## Counting instructions

Use the [pinned header](../../dec24/trace-scheduler/README.md) in
an empty SCHED_WORK directory per build. Export PROOF as this
directory's absolute path and id as before, after or byte. The
[observer](count.c) checks each translated block against linked
requester code and drops a sample on a mismatch, including kernel
entry. Matching code bytes alone cannot authenticate a PD. Counts
include the ring magic load through the successful head release.
These diagnostic launches are separate from the timing campaign.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    elf=_build/qemu_virt_aarch64/child_spawn_parent.elf
    export AOS_TEXT="$SCHED_WORK/$id.text" AOS_COUNT="$SCHED_WORK/$id.csv"
    llvm-objcopy --dump-section .text="$AOS_TEXT" "$elf" "$SCHED_WORK/copy"
    (cd "$SCHED_WORK" && grep "  $id.text$" "$PROOF/text.sha256" | sha256sum -c -) || exit 1
    export AOS_SITE=$(awk -v id="$id" '$1==id {print $2}' "$PROOF/sites.txt")
    make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/count.c"
    git apply "$PROOF/../trace-direct/launcher.patch"
    export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objcopy --dump-section .text="$SCHED_WORK/confirm" "$elf" "$SCHED_WORK/copy"
    cmp "$AOS_TEXT" "$SCHED_WORK/confirm"
    sort "$AOS_COUNT" | uniq -c

|Build|Samples by instruction count|Clean plain / traced median ticks after return|
|---|---|---|
|[before](before.dis.gz)|[98 × 134](before.csv.gz)|[32 / 158](clean-before.log.gz)|
|[after](after.dis.gz)|[97 × 134](after.csv.gz)|[31 / 130](clean-after.log.gz)|
|[byte](byte.dis.gz)|[99 × 69, 1 × 179](byte.csv.gz)|[45.5 / 128.5](clean-byte.log.gz)|

The aligned loop is present at 0x40225c but the observed paths
still cost 134 instructions. Byte stores remove the general copy
call from the contiguous direct path. The longer sample is consistent
with the wrap loop. The observer does not record cursor values.
Each median here comes from one **uninstrumented** boot and includes
validation. Direct p99 increased by 1301.78% in clean-byte. Counts
do not measure ticks, service queueing or scheduling delays.

## Regression and campaign

Run the following from ordinary source without the diagnostic
launcher or probe environment. Separate build trees ran concurrently.
The first host, gate and pressure runs used the discarded aligned
variant. Those logs are at the top level. For the delivered byte
version use [byte](byte/) for those checks. The four targeted launches
and the qualification series at top level use the delivered source.

    taskset -c 20-23 cargo test --offline --locked -p xtask
    taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    timeout -k 20 2400 taskset -c 1,3,5,7,9,11,13,15 make gate QEMU_TEST_TIMEOUT=300
    for t in trace-equal trace-slices trace-adjacent trace-early child-late-write
    do
        timeout -k 15 580 taskset -c 24-27 make -j4 "test-$t" QEMU_TEST_TIMEOUT=300
    done
    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300
    for t in trace-paired serial-rx-pressure child-spawn trace-cpu-pair
    do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "test-$t" QEMU_TEST_TIMEOUT=300
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[Host](byte/final-host.log.gz) passed with optional RemoteOS SDL
skipped. [Rust](byte/final-xtask.log.gz) passed 589, ignored 15.
Equal-work, slices, adjacent, early notification and late-write
checks passed. [Parallel pressure](byte/parallel.tar.gz) passed
24 boards across three waves. Paired, RX pressure and child-spawn
checks passed. [CPU comparison](trace-cpu-pair.log.gz) passed
protocol and missed costs.

[Ordinary campaign](series/timings.json) completed all 30 within
deadline with scheduling verified. Direct passed 15, batch 19 and
combined 18. Boots 1, 4, 5, 6, 7, 20, 22, 24 and 29 passed all
limits. [Live](campaign.log.gz) and [offline](offline.log.gz) both
failed costs. Timing rows and auxiliary reports agreed excluding
replay and result metadata. Use [replay instructions](../trace-pump/README.md)
with this series.

Median across the 30 traced per-boot post-return medians fell
from 226.5 ticks in the [prior campaign](../trace-funded/series/timings.json)
to 113.25. Host load and scheduling varied. Keep the smaller common
instruction count without inferring a reliable end-to-end speedup.
The [optimistic replay](series/post-return.json) holds actual IPC,
plain and batch samples fixed. Even deleting all traced direct work
after return leaves 14 direct misses. Only one additional boot
could pass all limits. Further copy tuning alone cannot repair this
recording. No physical or soak claim.

    jq '[.samples[].publication.direct_components[1].post_median] | sort | (.[14]+.[15])/2' series/timings.json
    jq '[.[] | select(.post_return.direct_ticks==null)] | length' series/post-return.json
    jq '[.[] | select(.post_return.all_ticks!=null)] | length' series/post-return.json

The [OS gate](byte/gate.log.gz) passed 47 checks including two-guest
VNET routing and durable reconciliation.

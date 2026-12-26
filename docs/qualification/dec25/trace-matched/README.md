# Direct IPC timing before trace publication

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
This comparison uses the [ordinary series](../trace-status-owner/series/timings.json)
at fda9d4d8 and three separate [diagnostic boots](criteria.txt) on that revision.
The host report changes no target code, clock reads, costs or acceptance criteria.

## Ordinary boots

The [requester](../../../../tests/child-spawn/parent_pd.c) times STATUS
through reply validation in status_call before the branch that appends
the direct event. A second timestamp measures the complete operation.
The [reader](../../../../xtask/src/qualification/trace_before.rs)
uses only the earlier intervals and the original 100-generation ranking
function. Each entry in [before-publication.json](before-publication.json)
includes the source log hash. Missing or failed observations without
full IPC rows have null diagnostics. No missing interval is imputed.

|Reference → comparison|Higher comparison median|Rate miss|p99 miss|Inside both limits|
|---|---:|---:|---:|---:|
|Plain → traced labels|17|2|13|16|
|Second → first position|28|28|8|2|

The second row groups the same observations by position. Odd generations
run traced first, even generations run plain first. Each position therefore
has 50 observations from each label. This is a comparison of elapsed
guest ticks, including waits. The second call on odd generations follows
publication. Prior work, replenishments and host contention can affect
both positions. Position alone does not identify the source of a delay.

|Both IPC limits met with original labels|Full direct pass|Full direct miss|
|---|---:|---:|
|Yes|11|5|
|No|1|13|

In 13 of 18 direct misses the two IPC intervals already differed enough
to cross a limit before counting either arm's remaining work. One boot
went the other way. Both arms have post-return work and the ranks can
change. Do not subtract these values from the direct measurement.
A change confined to copying the trace payload cannot be evaluated by
assuming the rest of the cost is a constant.

[Replay](offline.log.gz) returned 2 for the original M3 cost failure.
All pre-existing diagnostic JSON matched byte for byte. Timings matched
after excluding the replay flag. Result metadata varies.

    series=docs/qualification/dec25/trace-status-owner/series
    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$series/$i.log.gz" > "$work/$i.log"
        cp "$series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

## Additional identical-work comparisons

[Setup and pairing](../trace-equal/README.md). QEMU 10.2.1 Arm virt,
one Cortex-A57 TCG vCPU, SDK 2.3.1-agentos-e60776ac-cr2, shared Linux
i9-14900KF host. Host tests overlapped the launches. The separate control
calls run under pool exhaustion after the measured pair and drain.
A and B both execute untraced STATUS requests. The extra work changes
the workload, so none of these boots contributes qualification credit.

    export TRACE_CONTROLS=$(mktemp -d)
    for i in 1 2 3; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-equal QEMU_TEST_TIMEOUT=300 >"$TRACE_CONTROLS/$i.log" 2>&1 || exit 1
    done
    make qualification-trace-controls-report

All three passed protocol checks. A → B median rate loss / p99 increase
in percent, with negative values for improvements. [Both directions](controls.json)
and [label sensitivity](labels.json) are retained.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](1.log.gz)|-4.33 / -0.39|47.6 / 1.02|47.13 / 1.03|
|[2](2.log.gz)|-3.17 / -0.12|0.03 / 30.1|-0.13 / 30.05|
|[3](3.log.gz)|-1.61 / -69.23|-0.32 / 1.88|-0.32 / 1.85|

Boot 1 missed the batch and combined rate limits. Boot 2 missed their
p99 limits. Direct passed in all three. This demonstrates sensitivity
to run conditions without quantifying how much of the ordinary campaign
failure tracing caused.

[Host suite](final-host.log.gz) passed with make test-host QEMU_TEST_TIMEOUT=300.
[Cargo](final-xtask.log.gz) passed with cargo test --offline --locked -p xtask
(583 passed, 15 ignored). Tests cover alternating position, fractional
medians, strict equality at each limit and a single maximum outlier.

# Serial scheduling and measurement order

[#492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
[Preflight criteria](criteria.txt) apply to the new boots only.

## Replaying the earlier ordinary series

The new [order.json](order.json) records the same 62.5 MHz observations
as the [30-boot campaign](../trace-thread/series/timings.json). In 13 of
14 completed boots, median direct latency was higher with tracing in the
50 traced-first generations and lower with tracing in the 50 plain-first
generations. Batch and combined medians each reversed direction in four
boots. Order is coupled to odd/even generation, so this does not establish
causality. Comparing only one order could obscure a regression.

For each scope compare sums of the two middle ticks per arm. Combined
adds both durations within each generation before ranking. Counts compare
paired durations. Ties in ranks use increasing generation. The new report
is descriptive and never substitutes a subset for the full cost gate.

    a=docs/qualification/dec25/trace-thread/series
    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$a/$i.log.gz" > "$work/$i.log"
        cp "$a/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

[Replay](offline.log.gz) correctly exited 2 with 16 failed boots
(null order) and four complete cost passes. All previous diagnostic JSON
files matched byte for byte. Timing JSON matched after excluding replay
mode. Result metadata varies. No new 30-boot claim.

## Shorter periods

Use two disposable trees at 4c4fa13a with the [lab setup](../trace-thread/README.md).
Apply one patch in each tree using the absolute path to this directory.
Run eight-1, five-1, five-2, eight-2, eight-3, five-3, then RX in each tree.
The shared Linux i9-14900KF host also ran host checks during the comparison.
QEMU 10.2.1 Arm virt Cortex-A57 TCG, release SDK 2.3.1-agentos-e60776ac-cr2.

    gzip -dc "$evidence/$period.patch.gz" | patch -p1
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

Use period=eight for 320/8000 µs or period=five for 200/5000 µs.
Each cell shows median rate loss / p99 increase in percent. Negative
values indicate improvements. [Unrounded results and image hashes](data.jsonl).

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[eight-1](eight-1.log.gz)|26.63 / -1.63|14.14 / -8.19|11.06 / -10.55|
|[eight-2](eight-2.log.gz)|1.91 / 90.52|9.84 / 0.49|9.51 / 6.67|
|[eight-3](eight-3.log.gz)|11.39 / 1.27|0.29 / 41.92|-22.36 / 24.84|
|[five-1](five-1.log.gz)|4.53 / 1.51|25.14 / -4.4|22.17 / -4.39|
|[five-2](five-2.log.gz)|0.73 / 0.68|-13.16 / 4.98|0.24 / 4.98|
|[five-3](five-3.log.gz)|3.94 / 78.64|22.15 / 44.43|22.19 / 47.99|

All six functional checks passed. Only five-2 met all three cost targets.
[Eight](eight-rx.log.gz) and [five](five-rx.log.gz) each reported 41,608
bytes, 1,300 rejections and four TX checkpoints under receive pressure
and passed recovery. Neither configuration advances to a full series.
The experimental patches are archived only.

[Host suite](final-host.log.gz) passed with make test-host QEMU_TEST_TIMEOUT=300.
[Cargo](final-xtask.log.gz) passed with cargo test --offline --locked -p xtask
(581 passed, 15 ignored). No production image change or physical test.

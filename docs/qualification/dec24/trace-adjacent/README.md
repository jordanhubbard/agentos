# Contiguous status and decision batches

[Acceptance](../../acceptance.md#contiguous-status-and-decision-batches-492) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Original paired workload](../trace-paired/README.md)

The [requester](../../../../tests/child-spawn/parent_pd.c) has an opt-in
test mode that runs each 64-decision batch immediately after the same
mode's single status request. This removes unrelated control work from
the publication-to-drain interval. The traced stream still publishes
its individual result immediately and signals once after its batch.
The original paired mode remains the interleaved comparison.

|Profile|Odd generation|Even generation|
|---|---|---|
|Paired|Trace 1, plain 1, trace 64, plain 64|Plain 1, trace 1, plain 64, trace 64|
|Adjacent|Trace 1 + 64, plain 1 + 64|Plain 1 + 64, trace 1 + 64|

The new field `window-ticks generation plain traced` measures the whole
interval from the single call's start through batch completion. It
includes validation, bookkeeping and setup between segments. The
traced interval ends after observing the collector's ring cursor and
must equal the reported drain time. The plain interval ends after the
last reply check. Both must include at least the sum of the two timed
segments and remain below 62,500,000 guest ticks. The cursor does not
prove durable storage. The harness separately checks ordered serial
output, 32 failed writes during a stall, recovery and the original
bound scheduling contexts. There are no new capabilities, buffers
shared across domains, priority changes or privileged timing sources.

The [reader](../../../../xtask/src/cmd_test.rs) preserves the original
interleaved drain lower bound. A [campaign](../../../../xtask/src/qualification/trace_series.rs)
requires 30 functional boots with verified schedules. Each boot must
meet the original direct, batch and component-sum cost limits.
Adjacent campaigns additionally require the full-window cost limits.

## Pilot results

Single host QEMU 10.2.1 TCG, Arm virt with one Cortex-A57 and 2 GiB,
100 alternating generations per boot. Each linked log retains the
serial stream and host verdict. Cells show median rate loss / p99
increase in percent. Limits are strictly below 5% and 10%. Negative
numbers favor the traced mode. The final column shows traced p99
elapsed time from the initial call through consumption in milliseconds.

|Profile / boot|Publication|Batch|Sum|Full window|Drain p99 ms|
|---|---:|---:|---:|---:|---:|
|[paired/1](paired/1.log)|4.65% / -98.25%|0.86% / 0.24%|0.83% / -30.81%|—|147.17|
|[paired/2](paired/2.log)|3.47% / 5.48%|0.99% / 1.73%|0.98% / 42.86%|—|199.73|
|[paired/3](paired/3.log)|3.43% / -92.46%|0.71% / 1.63%|0.63% / 1.66%|—|149.38|
|[adjacent/1](adjacent/1.log)|8.27% / 1.35%|1.33% / 49.97%|1.27% / 50%|1.33% / 50.55%|150.96|
|[adjacent/2](adjacent/2.log)|12.33% / 2406.17%|1.71% / 2.01%|1.96% / 1.25%|2.05% / 1.25%|99.45|
|[adjacent/3](adjacent/3.log)|5.07% / 2538.67%|1% / 1.78%|1.18% / 1.97%|1.22% / 1.97%|101.73|

All six pilots passed the protocol checks. All three adjacent pilots
missed direct throughput. In adjacent boots two and three the traced
p99 single requests spent 2,794,067 and 2,883,277 ticks through IPC,
respectively, leaving 313 and 283 ticks for validation and publication.
The untraced p99 calls took only 111,500 and 109,281 ticks in total.
The large ratios involve the service call and scheduling before
publication. This does not measure CPU time spent in the writer.
The original paired control also missed combined p99 once.

The paired control used caa2889d94 on CPUs 16–23. The adjacent image
used the [current target sources](inputs.sha256) on CPUs 24–27. Series
ran sequentially within each checkout and overlapped each other, other
builds and the ongoing soak. The host reader gained additional ordering
and replay checks after capture. All six pilots were reprocessed using
the final reader. Comparing the two three-boot ranges cannot establish
a causal speedup or qualify performance. No 30-boot campaign was started
on this failing prototype. Original [paired](paired/images.sha256) and
[adjacent](adjacent/images.sha256) image digests are in run order.

## Reproduction

Use the [lab setup](../../runbook.md), the qualification lock and two
private checkouts. Set PROOF to the absolute directory containing this
file. In the control checkout at caa2889d94 set mode=paired. In the
updated checkout set mode=adjacent.

```sh
set -eu
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_TRACE_REPLAY
case "$mode" in
  paired) cores=16-23 ;;
  adjacent) cores=24-27; sha256sum -c "$PROOF/inputs.sha256" ;;
  *) exit 2 ;;
esac
for i in 1 2 3; do
  timeout -k 20 500 taskset -c "$cores" make -j4 "test-trace-$mode" QEMU_TEST_TIMEOUT=300
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

For a fresh series use `make qualification-trace-adjacent` in the
updated tree. As with `make qualification-trace-paired`, a protocol
pass alone cannot establish the performance gate.

[Adjacent replay](adjacent-replay.json) and [paired replay](paired-replay.json)
are intentionally incomplete negative runs. Each report retains the
first seven sample objects and the full counts. Both rejected the
other profile's three captures and accepted only their own three.
The adjacent reader rejected a duplicate at position seven. Positions
8 through 30 were left empty. Both commands must fail for incomplete
series. The zero status files reproduce the observed pilot exit codes.

```sh
set -eu
dir=$(mktemp -d)
for i in 1 2 3; do
  cp "$PROOF/adjacent/$i.log" "$dir/$i.log"
  cp "$PROOF/paired/$i.log" "$dir/$((i+3)).log"
done
cp "$dir/1.log" "$dir/7.log"
for i in 1 2 3 4 5 6 7; do echo 0 >"$dir/$i.rc"; done
for mode in adjacent paired; do
  rc=0
  AOS_TRACE_REPLAY="$dir" make "qualification-trace-$mode" || rc=$?
  test "$rc" = 2
done
cargo test --locked --offline -p xtask
make test-host policy-check
```

## Final regression

The [host suite](host.txt) and [xtask runs](xtask.txt) passed. The
latter reported 457 passes and nine ignored tests. A separate
[historical replay](legacy.json) of the 30 archived trace-rank boots
reproduced every sample object after removal of the newer scheduling
field. It still fails qualification with no post-bind records.

All four [Arm regression boots](regression/) passed their functional
checks. Adjacent direct rate loss was 5.06%, outside the strict limit,
even with both full-window costs within limits. The interleaved
profile missed batch and combined p99. Batch with separate notifications
missed direct rate. The ordinary child test retained its own deadline
and protocol checks. These targeted regressions cover the changed
test paths. No new platform or release claim follows.

```sh
set -eu
for target in test-trace-adjacent test-trace-paired test-trace-batch test-child-spawn; do
  timeout -k 20 500 taskset -c 24-27 make -j4 "$target" QEMU_TEST_TIMEOUT=300
done
```

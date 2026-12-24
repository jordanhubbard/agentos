# Scheduling both serial endpoints under pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains
open. The [trial](dual.patch) keeps 4% per endpoint, changes both
requester and serial to 800 µs per 20 ms with refills, and confirms
both configurations once after measurement. Collector scheduling,
authority and acceptance limits stay fixed. See [criteria](../../acceptance.md)
and [paired protocol](../trace-paired/README.md).

## Six uninstrumented AArch64 QEMU boots

Every boot passed ordering, denial, collector stall, loss accounting,
recovery and one-second checks. Every boot missed the batch rate
limit. Signed percentages below use guest ticks. Negative values mean
improvement. Require rate loss below 5% and p99 increase below 10%
in each column pair. Each link includes the timing JSON.

|Writer and boot|Direct rate loss|Direct p99 increase|Batch rate loss|Batch p99 increase|Combined rate loss|Combined p99 increase|
|---|---:|---:|---:|---:|---:|---:|
|[Original 1](original/1.log)|2.60|−0.21|24.80|−13.89|24.70|−13.88|
|[Original 2](original/2.log)|−3.92|−3.29|16.90|−7.18|2.41|−7.14|
|[Original 3](original/3.log)|5.03|3.45|23.78|−0.59|23.80|−3.65|
|[Inline 1](inline/1.log)|2.30|1.48|23.13|23.56|22.75|34.29|
|[Inline 2](inline/2.log)|3.14|1.55|24.02|26.78|24.22|26.83|
|[Inline 3](inline/3.log)|8.35|1.74|24.26|−18.59|24.66|−18.58|

The [original](original/image.sha256) and [inline](inline/image.sha256)
images remain lab variants. Host load included the separate soak and
overlap with diagnostic boots. No causal comparison between writers
or change to default scheduling follows from these results.

## Batch waits

[Markers](batch.patch) bracket each batch and separate 64 decisions
from publication, signaling and waiting for consumption. The
[host observer](../trace-wait/README.md) records release queue events.
The [reader](../../../../xtask/tests/trace_wait/batch.rs) matches
alternating execution order to guest ticks. Counts below are windows
with at least one matched wait of 10 ms or more in host time in the
indicated portion. A wait crossing the boundary is split there.
Roles may overlap. Unmatched intervals are excluded.

|Boot and events|Mode|Requester before|Serial before|Requester after|Serial after|
|---|---|---:|---:|---:|---:|
|[1](batch/1.txt) [events](batch/1.csv)|Plain|75|33|1|0|
|1|Traced|97|17|37|31|
|[2](batch/2.txt) [events](batch/2.csv)|Plain|80|29|1|0|
|2|Traced|97|12|30|18|
|[3](batch/3.txt) [events](batch/3.csv)|Plain|75|35|0|0|
|3|Traced|100|10|39|31|

The [report](batch/report.json) includes center and p99 samples.
All 106 traced windows with at least 10 ms after the last decision
contained a long requester wait in that portion. No matched collector
wait met the threshold. This motivates testing a blocking completion
notification in place of repeated yields, preserving consumption
confirmation and bounding collector failure. The plugin perturbs
execution. These three runs are excluded from cost qualification.

The [first capture](batch/overflow.txt) hit the 512-event guard after
[146 complete windows](batch/overflow.csv). Only the batch observer
uses 32768 slots on retry. The first reader also mistook an early
root banner for the footer and rejected distinct captures as duplicates.
Matching the entire footer line fixed replay. Duplicate CSV and existing
output were rejected in separate negative runs. [Host tests](host.txt)
and [xtask tests](xtask.txt) include replay and malformed input checks.
[Capture hashes](batch/capture.sha256) cover local raw logs, observer,
events and image. Serial excerpts retain the runtime verdict.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) at
ea28c41b04 with the December 23 qualification lock. Set PROOF to this
archive's absolute path. In a fresh disposable checkout per writer,
set WRITER to original or inline.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/dual.patch"
if test "$WRITER" = inline; then git apply "$PROOF/../trace-median/short.patch"; fi
sha256sum -c "$PROOF/$WRITER/inputs.sha256"
for i in 1 2 3; do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  test "$(grep -c '^\[rt\] paired parent and serial 800/20000 with refills' "$i.log")" = 1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
```

For diagnostics set BASELINE to a third fresh checkout, SEL4_SDK to the
four-board SDK and SCHED_WORK to a fresh private directory containing
the [pinned header](../trace-scheduler/header.sha256). Run from the
current checkout on an isolated host. The plugin runs with QEMU authority.

```sh
set -eu
ulimit -c 0
export SCHED_WORK SEL4_SDK
make qualification-trace-wait-batch-probe
(
  cd "$BASELINE"
  git apply "$PROOF/dual.patch" "$PROOF/batch.patch" "$PROOF/../trace-identity/bind.patch"
  sha256sum -c "$PROOF/batch/inputs.sha256"
  export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
  for i in 1 2 3; do
    export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"
    timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/$i.log" 2>&1
  done
)
make qualification-trace-wait-batch-replay
cargo test --locked --offline -p xtask --test trace_wait
```

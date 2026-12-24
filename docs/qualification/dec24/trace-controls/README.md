# Identical untraced control workloads

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#identical-untraced-workload-timing-control-492)

The [serial regression](../trace-uart/README.md) passed individual and
batch cost comparisons but missed combined p99. Before selecting another
scheduler change we tested the sensitivity of the comparison itself.
Both labels A and B execute untraced requests. No cost threshold changes.

## Design

The [lab patch](controls.patch) keeps the original paired protocol and
adds four measurements after each pair, while the object pool is still
exhausted. It calls [one linked function](calls.txt) twice with a single
request and twice with 64 requests. The labels are assigned after timing.
B runs first in odd generations and A first in even generations. Each
batch verifies 60 approvals and four denials, each direct call verifies
a successful status reply at 115200 baud. Missing replies, wrong lengths
and intervals outside (0, 62500000) ticks fail the guest workload.

The 62.5 MHz guest clock includes time waiting for service and time off
CPU. These extra calls change the pressure and period alignment. The
two labels see different positions in the schedule. The experiment
cannot estimate the trace overhead by subtraction or identify a CPU
cost for an individual instruction. The [reader](../../../../xtask/src/qualification/trace_controls.rs)
reuses the exact timing calculation in both directions. The normal
[series reader](../../../../xtask/src/qualification/trace_series.rs)
rejects logs containing these control rows.

## Procedure

These diagnostics preceded the Arm service period change. Reverse only that change in the disposable tree. Use the [paired setup](../trace-paired/README.md#procedures) with the
current checkout and a separate private checkout at the same revision.
Set PROOF to this archive, BASELINE to the private tree and TRACE_CONTROLS
to a new empty private directory. The three sequential QEMU 10.2.1 TCG
boots ran alongside the separate default gate and endurance job.

```sh
set -eu
export TRACE_CONTROLS
(
  cd "$BASELINE"
  unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH AOS_TRACE_PAIRED
  git apply -R "$PROOF/../trace-uart/period.patch"
  git apply "$PROOF/controls.patch"
  sha256sum -c "$PROOF/inputs.sha256"
  for i in 1 2 3; do
    timeout -k 20 490 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$TRACE_CONTROLS/$i.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img
  done
  llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf | grep '<plain_control>'
)
make qualification-trace-controls-report
cargo test --locked --offline -p xtask --lib trace_controls
```

## Observations

All three boots used one [image](image.sha256) from the [recorded
inputs](inputs.sha256). Each completed 100 generations, the original
ordered paired workload, the controlled stall with 32 rejected writes
and subsequent recovery. All 600 additional single calls and 600
additional 64-call batches completed within their individual deadlines.
See the [raw comparison report](controls.json) for both directions.

|Boot|A → B direct rate loss|Direct p99 change|Batch rate loss|Batch p99 change|Combined rate loss|Combined p99 change|
|---|---:|---:|---:|---:|---:|---:|
|[1](1.log)|−4.22%|−95.41%|0.02%|42.83%|−0.13%|42.81%|
|[2](2.log)|−1.57%|8.46%|0.32%|−31.84%|0.32%|−31.26%|
|[3](3.log)|−2.71%|−63.60%|0.37%|−33.80%|0.41%|−33.76%|

The A and B combined p99 values were 6,552,349 and 9,357,165 ticks
in boot 1. The slower label flipped in boots 2 and 3. In each boot at
least one direction crossed the 10% latency threshold even though both
labels performed identical untraced work. Each pair gives two views of the same observations.
A negative change indicates a shorter time
or higher rate for B. Neither subtraction nor relaxing the p99 threshold
would demonstrate that a traced configuration meets the original target.

The next optimization needs to address latency on the untraced IPC
path as well as the additional work on the traced path. This result
supports examining when threads are released relative to the limited
service budgets. It cannot show that any particular scheduler policy
would fix the tail or that the additional trace work is free.

Replacing the first three logs in a private copy of the [30-boot
series](../trace-rank/series) with these diagnostic captures yielded
[three refusals](rejected.json) and 27 functional passes. Repeating
the first control capture three times was separately rejected before
report creation. The [tests](../trace-uart/xtask.txt) replay all
three accepted control logs and reject malformed control rows.

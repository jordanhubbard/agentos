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

## Balanced relabeling of identical work

[Criteria](../../acceptance.md#paired-null-workload-sensitivity-492) ·
[Exact counts](labels.json) · [Implementation](../../../../xtask/src/qualification/trace_controls.rs)

How often can the strict p99 comparison miss on these same timings
solely by changing labels? Each pair of generations (1–2 through
99–100) has two choices. Leave both generations alone, or swap A
and B in both. Apply the same choice to direct and batch observations,
keeping the combined sums intact. Each label gets the first call once
per block. The original global alternation need not hold across block
boundaries. Neither the guest instructions nor the recorded ticks change.

|Boot|Direct p99 miss|Batch p99 miss|Combined p99 miss|At least one miss|
|---|---:|---:|---:|---:|
|1|18.75%|31.25%|31.25%|46.48%|
|2|10.94%|25.00%|50.00%|53.52%|
|3|50.00%|12.50%|6.25%|56.25%|

Each denominator is 2^50 assignments of the same 100 generations.
The output histogram uses index bits 1 for direct, 2 for batch and
4 for combined misses. Index 0 passes all three p99 comparisons.
For each scope a miss means ten times B's second highest duration
is at least eleven times A's. Equal durations occupy separate ranks.
The replay retains only the two highest values per label and scope.
Every continuation gives the same final ranks for equal retained
states, so their multiplicities add. The test compares against sorting
every assignment for two through eighteen generations in steps of two.

Even without a trace, a single slow generation can affect multiple
scopes. The spread in the combined column across boots argues for
checking untraced latency stability before attributing changes to
publication. These are conditional fractions of assignments. They
cannot predict a fresh boot, estimate causal cost, or infer the
probability of passing 30 boots. No median, timer, deadline, order or
threshold changes apply to the real campaign.

To regenerate both files from the archived serial logs, run from
the repository root with a fresh output directory.

```sh
export TRACE_CONTROLS=$(mktemp -d)
cp docs/qualification/dec24/trace-controls/[123].log "$TRACE_CONTROLS/"
make qualification-trace-controls-report
cargo test --locked --offline -p xtask --lib trace_controls::
```

During development the new fixture check initially failed with
[the expected file absent](balance/initial.log). After recording the
histogram the [Make capture](balance/capture.log) reproduced all JSON
values in both files.

[make test-host](balance/host.log.gz) passed. [The xtask suite](balance/xtask.log.gz) passed 520 tests with ten ignored on the [host sources](balance/host.gz).

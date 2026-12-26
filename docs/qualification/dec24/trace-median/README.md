# Direct publication at the median

[Criteria](../../acceptance.md#individual-median-cost-under-paired-pressure-492) ·
[Prior p99 campaign](../trace-rank/README.md) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492)

The earlier paired receipts identify the two direct observations at
the tail. The [measurement patch](median.patch) retains the existing
through-IPC interval for every generation in an additional 800 bytes
of private storage. There are no extra clock reads. The producer saves
each value after the measured request and prints it after all timed
work. These stores and the resulting code layout can affect later
scheduling. The original median rate and p99 limits still apply.

The [reader](../../../../xtask/tests/trace_median.rs) checks row order,
duration bounds, the peak and p99 phase reports, and the total medians.
For each mode it sorts totals with earlier generations first on ties.
The center entries are ranks 50 and 51, each shown with IPC and
remaining ticks. The latter covers reply validation in both modes
and immediate record append in traced mode. Both intervals include
descheduling. Independently sorted component medians generally come
from other observations. Adding those medians would misstate total
elapsed time.

The [copy variant](short.patch) changes only contiguous writes of 16
through 31 bytes under Clang. It copies the first 16 bytes inline,
then the remaining bytes. The original producer handles wrapping,
loss and the 75-byte batch as before. No change to the reader,
consumer authority, serial calls, pool pressure, IPC, notification
timing or service budgets. See the linked requester instructions for
the [control](control/linked.txt) and [variant](short/linked.txt).

## Reproduction

Use the [paired environment](../trace-paired/README.md#procedures)
on dd99226f0e with the December 23 lock in a private Linux clone.
Set PROOF to this directory. The soak ran concurrently. Run the
following once with variant=control and once with variant=short
in separate workspaces. The recorded runs used the same build tree
sequentially, with the requester rebuilt before the second series.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_PAIRED AOS_TRACE_BATCH
git apply "$PROOF/median.patch"
if test "$variant" = short
then
  git apply "$PROOF/short.patch"
  make test-log-ring-host CC=clang
  clang -std=c11 -Wall -Wextra -Werror -I platform/include -O1 -g \
      -fsanitize=address,undefined -fno-omit-frame-pointer \
      tests/platform/test_log_ring.c -o _build/tmp/test-sanitized
  timeout 60 _build/tmp/test-sanitized
fi
sha256sum -c "$PROOF/$variant/code.sha256"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

Replay the recorded measurements from the ordinary checkout with
`cargo test --locked --offline -p xtask --test trace_median -- --nocapture`.

## Six measured boots

All six boots passed the protocol, ordering, stall, loss and deadline
checks. Times below are independently ranked medians in ticks at
62.5 MHz. The [measurements](analysis.jsonl) also include the IPC and
remaining ticks of both actual center observations for each mode.

|Boot|Plain total|Traced total|Plain IPC|Traced IPC|Plain after return|Traced after return|Rate loss|Cost misses|
|---|---:|---:|---:|---:|---:|---:|---:|---|
|[Control 1](control/1.log)|5049.5|5414.5|4948.5|5060.5|55|290|6.74%|Individual rate, batch and combined p99|
|[Control 2](control/2.log)|5108.5|5526.5|5043|5125|57|267.5|7.56%|Individual rate|
|[Control 3](control/3.log)|4930.5|5101|4855.5|4849.5|58|245.5|3.34%|None|
|[Short 1](short/1.log)|4925|5126|4857.5|4947.5|53|168.5|3.92%|Individual p99|
|[Short 2](short/2.log)|4951.5|5020|4882.5|4840.5|45.5|159|1.36%|None|
|[Short 3](short/3.log)|5053.5|5184.5|4969.5|5016.5|54|172|2.53%|None|

The post-return medians on traced calls were lower in each short-copy
boot than any control. The [host comparison](short/host.txt) covered
all offsets with lengths 15 through 33 and wrap, truncation, loss and
invalid cursors. The [sanitizer run](short/sanitizers.txt) passed.
These sequential boots cannot establish a causal speedup across hosts.
In short boot 1 the traced p99 was 2,795,755 ticks. Of those, 2,795,579
elapsed before IPC returned, compared with the entire plain p99 of
46,157 ticks. The observed median improvement cannot establish a
latency guarantee.

## Copy change alone

For the [uninstrumented comparison](../../acceptance.md#fixed-copy-without-median-diagnostics-492)
use variant=short and omit median.patch in the procedure above. Check
[plain/code.sha256](plain/code.sha256) instead. All three boots retained
the paired p99 reports without the 100 extra IPC rows.

|Boot|Individual rate loss|Individual p99 change|Request through IPC at traced p99|Remaining ticks|Verdict|
|---|---:|---:|---:|---:|---|
|[1](plain/1.log)|−0.08%|4618.60%|2,828,630|168|Latency miss|
|[2](plain/2.log)|2.62%|−3.65%|2830995|190|Pass|
|[3](plain/3.log)|10.28%|2304.50%|2,825,390|189|Rate and latency miss|

All three passed the functional checks and both batch and combined
cost limits. The individual results fail the pilot requirement. Keep
both patches confined to the lab. The repository changes are host
analysis, tests and receipts. [Host and policy checks](host.txt)
and [xtask tests](xtask.txt) passed. The [previous default gate](../trace-rank/gate.txt)
does not exercise either patch.

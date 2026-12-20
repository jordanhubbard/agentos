# Serial IPC under pool exhaustion

Use the [lab setup](runbook.md) on AArch64 QEMU virt. Run sequentially
in one checkout. The second command builds a separate test image.

```sh
unset AOS_TRACE_BATCH
make test-child-spawn QEMU_TEST_TIMEOUT=240
make test-trace-batch QEMU_TEST_TIMEOUT=240
```

The first uses the default scheduler and requires its own marker.
The second uses CHILD_SPAWN_TEST=2. Only this variant gives the parent,
serial service and log drain each 2 ms per 50 ms with extra refill slots.
It waits up to 30 seconds for the first collector drain during boot.
Neither setting applies to ordinary boot images.

The [parent](../../tests/child-spawn/parent_pd.c) checks 100 generations
under private pool exhaustion. In addition to the [direct experiment](followup.md#service-pressure-and-tracing),
the second image alternates which batch runs first. Both batches make
64 real serial status calls, of which four rotate through invalid slot
zero. The traced batch emits one line with generation and 64 ordered
admit or deny outcomes. The [host](../../xtask/src/cmd_test.rs) checks
the collector label, exact sequence, positions, counts, elapsed times in
ticks and the original 32 rejected writes under withheld notification.
A terminal parent failure now stops the wait immediately.

Each batch has one second including IPC, reply checks and, when traced,
append, notification and waiting for ring consumption. Prior direct trace
drain has its own second outside this interval. Direct timings end after
signal. Ring consumption can precede serial delivery. The host checks
eventual serial output. The guest counter runs at 62.5 MHz and includes
scheduling delays. Reciprocal median rate loss uses one minus the ratio
of control to traced median. P99 increase divides the 99th sorted traced
sample by its control equivalent and subtracts one.

## December 20 trials

|Runs|Budget per period|Outcome|
|---|---|---|
|1, 2, 6|10 ms per second|Deadline misses at generations 96, 76 and 95. Run 6 untraced took 1.010 s.|
|3, 4|1 ms per 100 ms|Both completed. Batch median rate loss 0.115% and 0.273%. P99 changed by −32.95% and +66.77%.|
|5, 7|1 ms per 100 ms|Missed drain at generation 84 and prior direct drain during startup respectively.|
|8, 9|250 µs per 25 ms|Both exceeded five seconds waiting for startup drain.|
|10, 11|1 ms per 100 ms|With separate startup wait, traced generation 13 took 1.401 s and control generation 33 took 1.102 s.|

The early experiments used development variants of test-child-spawn.
Runs 1, 2 and 5 were stopped manually after the serial failure. Runs
6 onward include early failure detection. Boot readiness alone did
not prevent misses. At least two failures involved untraced work.

## Separate images

The [source hashes](dec20/batch-source.sha256) match the six changed
build and implementation files used in all three final batch trials and
the default regression. The default passed its functional checks. Direct
notification reduced reciprocal median rate by 73.15% and increased p99 by
414.58%. The default trial followed cargo test -p xtask (180 unit and
two additional tests), make test-host and policy-check. Those passed
with remoteos-sdl skipped. The full earlier board gate is recorded in
[receiver qualification](receiver.md).

The first two 4% trials ran concurrently in separate checkouts. Each
checked 12,800 batch calls, including 800 denials, plus the direct probe.
The third started while the default test was finishing. These are
single-host QEMU measurements with host contention. See [raw timing
summaries](dec20/batch-costs.json) for control and traced ticks.

|Run|Median rate loss|P99 increase|
|---|---:|---:|
|12|2.516%|0.984%|
|13|0.0055%|0.460%|
|14|2.387%|74.505%|

All three passed the functional assertions. **M3 cost remains open.**
Run 14 exceeded the 10% p99 limit, from 199.60 to 348.31 ms. Direct
notification missed the 5% median rate target in every complete series.
The Make exit code covers functional assertions. Use within_cost_target
for each timing row independently. Three boots do not cover the required
30 paired runs. Producer-supplied outcomes cannot authenticate a hostile
client. Withholding notification exercises a stalled ring and recovery,
leaving actual collector death and authenticated readers open.

Private logs, serial captures, exit codes and SHA256SUMS are in
`_build/evidence/dec20-import/`. A missing timing series on a failed
boot is recorded as an empty array. Keep those failures when comparing
future scheduling changes.

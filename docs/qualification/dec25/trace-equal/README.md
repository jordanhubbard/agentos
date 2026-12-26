# Identical untraced STATUS comparisons on the current scheduler

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
[Criteria](criteria.txt). On the three integrated Arm QEMU boots, **every
untraced comparison from A to B missed at least one p99 limit**.
The code and data being timed are identical for both labels in each
comparison. The two executions can encounter different scheduling
and host delays. A single paired cost failure therefore does not by
itself measure overhead introduced by tracing. This result does not
discount any failure or change the gate.

## What ran

On madmax, one Cortex-A57 vCPU, QEMU 10.2.1 TCG, Microkit Arm virt,
62.5 MHz guest clock. Use the [paired prerequisites](../../dec24/trace-paired/README.md).
Two series of three launches each ran sequentially within their own
series under variable host load. The [pilot patch](equal.patch.gz) on
ca20fe00 preceded the Make target. Its [object](parent.asm.gz) calls
plain_control at 0x60c0 four times per generation. The integrated
version selects CHILD_SPAWN_TEST=11 only for the diagnostic. Compare
images within each series. Keep the two series separate.

After the measured pair and drain, with the pool still exhausted,
the [requester](../../../../tests/child-spawn/parent_pd.c) executes two
individual STATUS calls followed by two 64-call batches. Each batch
requires 60 approvals and four foreign-slot denials. Both labels run the
same function and full-frame reply checks. Assignment happens after
timing. B is first on odd generations and A first on even ones. Each
control has its own one-second limit. The 13,000 additional calls per
boot alter load and phase relative to replenishment. The [earlier
controls](../../dec24/trace-controls/README.md) used a different service
period and requester. No timing series are pooled.

[Live validation](../../../../xtask/src/trace_equal_work.rs) requires
the marker and 100 ordered drain, direct and batch triples. The normal
paired reader rejects the diagnostic. The [replay](../../../../xtask/src/qualification/trace_controls.rs)
checks original timing rows, the live control summaries when present,
and one image identity across all three current boots. The new
[regression tests](../../../../xtask/src/qualification/trace_equal.rs)
also require base pressure, authority, scheduling and different samples.
Each result includes a digest of the uncompressed input log.

## Observations

A to B, percentage rate loss / p99 increase, rounded to two decimals.
The two control labels have no tracing. The strict comparison is below
5% / 10%. Combined pairs use sums within each generation before sorting.
See [pilot](controls.json) and [integrated](integrated-controls.json) data
for ticks and the reverse comparison.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[Pilot 1](1.log.gz)|8.90 / −96.48|3.02 / −0.58|3.09 / −0.57|
|[Pilot 2](2.log.gz)|0.77 / −5.46|1.18 / 0.49|1.22 / 0.53|
|[Pilot 3](3.log.gz)|−2.91 / −99.57|−0.91 / 0.45|−1.13 / 0.48|
|[Integrated 1](integrated1.log.gz)|−6.58 / −97.87|−3.65 / 31.16|−2.23 / 31.11|
|[Integrated 2](integrated2.log.gz)|−0.27 / 108.35|1.82 / 56.89|1.82 / 52.71|
|[Integrated 3](integrated3.log.gz)|−0.20 / 29.50|−84.47 / 18.30|−84.40 / 18.88|

An [ordinary paired reboot](ordinary.log.gz) using the same build tree
passed protocol checks without control rows. Its direct costs were
8.78% / 4,649.70%, batch 3.11% / −63.05%, combined 5.21% / −62.92%.
It failed the cost screen. Do not subtract control results from it.

## How sensitive are the limits to label assignment?

Allow each successive odd/even generation pair to swap A and B as a
unit. Each label still runs first once per pair. The same swap applies
to direct and batch. The existing peak counter gives exact p99 miss
counts over all 2^50 assignments. The new median calculation bounds
the count for each scope independently. Use sorted ranks 50 and 51,
numbered from one. A rate miss means 20 times the median of A is at
most 19 times that of B.

* A sufficient condition uses A rank 51 and B rank 50.
* A necessary condition uses A rank 50 and B rank 51.

For a chosen A rank, each sample can be its pivot. Break A ties by
generation index. Fix the orientation of the pivot's pair. For each
remaining pair accumulate the number of A values preceding that pivot
and B values strictly below 20/19 of the pivot. Count the assignments
reaching the exact A rank and at most the allowed number of lower B
values. Each assignment has a unique pivot. All comparisons are in
integer ticks. Tests enumerate every swap up to 20 rows for selected
tied inputs, exercise equality at the threshold and check maximum
32-bit inputs. These fractions describe fixed observations. They
cannot predict future boots, identify a causal effect, or establish
a probability of qualification.

|Boot|Any p99 miss, %|Direct median miss bounds, %|Batch median miss bounds, %|
|---|---:|---:|---:|
|Pilot 1|49.51|25.391–50.000|0.121–0.610|
|Pilot 2|33.90|5.164–16.395|0.055–0.150|
|Pilot 3|17.19|0.021–0.244|0.019–0.059|
|Integrated 1|65.63|15.430–39.648|0.280–0.661|
|Integrated 2|56.25|1.107–4.023|1.082–1.923|
|Integrated 3|75.00|0.227–0.922|18.926–25.515|

[Exact pilot counts](labels.json) and [integrated counts](integrated-labels.json)
include combined bounds. Mask bits 0, 1 and 2 denote direct, batch and
combined p99 misses. Percentages are rounded. The intervals are bounds
on counts, not confidence intervals.

## Reproduce

Use one clean directory per capture. The reporting command refuses
to overwrite an existing result.

```sh
set -eu
export TRACE_CONTROLS=$(mktemp -d)
for i in 1 2 3; do
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-equal QEMU_TEST_TIMEOUT=300 >"$TRACE_CONTROLS/$i.log" 2>&1
done
make qualification-trace-controls-report
cargo test --offline --locked -p xtask --lib trace_controls::
timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

For the pilot only, apply equal.patch.gz to a disposable ca20fe00
checkout and run test-trace-paired in place of test-trace-equal.
To reanalyze the integrated archive without QEMU, decompress
integrated1.log.gz through integrated3.log.gz as 1.log through 3.log
in a new TRACE_CONTROLS directory and run the same report target.

The first integrated build exposed a [private Rust import](compile-failure.log.gz).
After correction an [incomplete disposable tree](missing-archive.log.gz)
lacked the prior group timing fixture. Restoring that archive enabled
the regression. A [mixed-image report](mixed-before.log.gz) originally
succeeded when integrated1 replaced pilot 3. The same input now
[fails before publication](mixed-after.log.gz). Removing the
[marker](absent.log.gz) or [batch control 64](damaged.log.gz) also
failed. The [integrated report](replay.log.gz) passed. The earlier
[30-boot replay](regression.log.gz) preserved all six deadline failures
and seven complete cost passes. Its nonzero exit is expected.
[Comparison](regression.txt) matched nine supporting reports byte for
byte and all timing values after excluding the replay flag.

## Failure injection and regression scope

Apply [drop.patch.gz](drop.patch.gz) to a separate copy of the
integrated requester and run test-trace-equal. This removed only row
64 after all calls completed. The [guest log](drop.log.gz) had 99
batch control rows. The launcher returned 2 for control timing order
and printed no equal-work result, as [required](drop-criteria.txt).

The final [xtask suite](final-xtask.log.gz) passed 566 tests with 15
ignored. [make test-host](final-host.log.gz) and cargo fmt --check -p
xtask passed. The [system gate inputs](inputs.gz) predate the last
[test-only changes](test-only.patch.gz) to the Rust report reader.
Those changes check integrated replay, live summaries and mixed
image rejection under cfg(test). They were exercised in the final
host suite. The system gate used the same kernel sources, diagnostic
code and live launcher as the final revision. Use the development
SDK and development keys only for these QEMU tests.

All 47 board checks in [make gate](gate.log.gz) passed. The
[final network evidence](vnet.tar.gz) includes both guest boot logs,
console, controller and receipt. The 1,932 input hashes matched before
and after the gate. No physical hardware was exercised.

    taskset -c 1,3,5,7,9,11,13,15 make gate QEMU_TEST_TIMEOUT=300

# Requester replenishment and IPC timing limits

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
On 570e5fcf use the [previous setup](../trace-final/README.md).
QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU, release Microkit
2.3.1-agentos-e60776ac-cr2, shared Linux i9-14900KF host.

## Changing only requester period and budget under caller funding

[Criteria](criteria.txt). All three private variants bind the serial
scheduling context to the IRQ notification. The caller pays for the
full eight-word service request. The collector and serial context
retain 2 ms per 50 ms. To avoid changing all three periods together,
vary only the requester at the same nominal 4% CPU share. Keep
priorities and refill counts. The startup checks and launcher require
the selected budget receipt. The ordinary reader excludes lab inputs.

Use a disposable copy for each [1250](1250.patch.gz),
[1750](1750.patch.gz) or [2000](2000.patch.gz) microsecond budget.
Periods are 31.25, 43.75 and 50 ms respectively. The order was
2000/1250/1750, 1250/1750/2000 and 1750/2000/1250. Apply the patch
once per copy. The ambient host load varied, including host tests.

    gzip -dc "$evidence/$budget.patch.gz" | patch -p1
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

[All nine](data.jsonl) completed the protocol with stable hashes
within each group. Each cell gives median rate loss / p99 increase
in percent. Negative values mean faster observed traced calls. The
strict limits are 5 / 10 in every column.

|Budget and round|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1250-1](1250-1.log.gz)|-2.83 / -18.67|0.84 / -13.73|0.51 / -13.66|
|[1250-2](1250-2.log.gz)|2.98 / 0.08|0.95 / 2.06|0.8 / 2.05|
|[1250-3](1250-3.log.gz)|3.64 / 7.29|1 / 48.68|1.04 / 49.55|
|[1750-1](1750-1.log.gz)|-1.04 / -99.04|3.73 / 30.86|1.83 / 30.4|
|[1750-2](1750-2.log.gz)|-8.96 / 195.64|0.72 / 1.38|0.71 / 2.69|
|[1750-3](1750-3.log.gz)|2.74 / 2825.54|0.92 / 19.4|0.88 / 20.24|
|[2000-1](2000-1.log.gz)|4.37 / -1.63|-5 / 62.42|-5.03 / 13.77|
|[2000-2](2000-2.log.gz)|5.07 / 69.64|-5.93 / -0.15|-1.99 / -0.04|
|[2000-3](2000-3.log.gz)|5.75 / 888.94|0.44 / 1.34|0.81 / 24.27|

[1250 RX](1250-rx.log.gz) and [1750 RX](1750-rx.log.gz) also passed
with test-serial-rx-pressure in place of test-trace-paired.
Neither schedule passed the cost criteria across all three trials.
Retain the ordinary active service and original 30-boot gate.

## Where do the batch overruns appear?

The third 1250 boot had a p99 difference of 1,927,762 ticks, close to
one requester period of 1,953,125 ticks. That alone cannot identify a
scheduling cause. For [three follow-ups](phases.txt) apply the
[phase patch](phases.patch.gz) on top of 1250 in a separate tree and
repeat test-trace-paired. Store three differences of existing clock
readings after each traced measurement and emit them after the run.
These extra stores and output can perturb execution. The two RX
launches overlapped part of this diagnostic on the same host CPU mask.

For [one](phases-1.log.gz), [two](phases-2.log.gz) and
[three](phases-3.log.gz), compare lab-end and batch-ticks rows
in order, each numbered 1 through 100. Require the three phase values
to sum exactly to that generation's traced batch time. Sort plain
times, use the second largest as P and count the first cumulative
phase satisfying 10 × ticks ≥ 11 × P. The phases end just before
Signal, on return, and after tail observation. All 300 sums matched.
[Crossings](boundaries.jsonl) numbered 2, 3 and 7. Every one occurred
before Signal. This includes service, IPC waits, decision recording
and ring append. It does not isolate any one of them. A single
crossing is allowed by the p99 definition.

## Replaying the ordinary campaign

The new [reader](../../../../xtask/src/qualification/trace_ceiling.rs)
adds ipc-ceiling.json for paired launches. For each validated traced
direct IPC duration I and total T, substitute T − max(I − C, 0) in
the diagnostic only. Keep every plain measurement, post-return cost
and batch unchanged, including generation pairing for combined costs.
Find the highest positive integer C up to the observed maximum IPC
that meets both strict limits. Increasing C cannot reduce either order
statistic. Binary search therefore gives the exact boundary. A null
limit means impossible under this model. A null ceiling object means
missing measurements. Zero affected calls means no change required.
The joint result also requires the unchanged batch to pass.

[Replay](offline.log.gz) of [the ordinary series](../trace-final/series)
reproduced the failing verdict and matched all previous timing and
auxiliary reports apart from replay and result metadata. Follow the
[replay commands](../trace-pump/README.md) with evidence set to the
absolute trace-final directory and use this revision without lab patches.

[New report](ipc-ceiling.json). Of 30 boots, 18 already missed batch
limits, two passed unchanged and four could meet all limits by clipping
one to four IPC calls each. The other six would clip 50 to 54 calls
at 2,549 to 2,956 ticks. These are fixed-observation calculations,
not new qualification samples or a prediction of different scheduling.

[Tests](test.log.gz) cover exhaustive integer comparisons, strict
boundaries, different worst generations and unrecoverable limits.
[xtask](final-xtask.log.gz) passed 589 tests, 15 ignored.
[Host](final-host.log.gz) passed.

    timeout 240 taskset -c 20-23 cargo test --offline --locked -p xtask --lib trace_series::ceiling
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

Only host diagnostics changed in the delivered source. The 30 boots
are archived inputs. No new ordinary campaign, OS gate, soak or
hardware qualification is claimed.

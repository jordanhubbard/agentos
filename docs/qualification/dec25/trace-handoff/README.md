# Scheduling the serial requester and collector together

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](handoff.patch.gz)

## Decision

Keep the existing reservations. [Shortening the requester period](../../dec24/trace-requester/README.md)
helped individual calls but did not consistently meet the batch limit.
This trial also shortens the collector period to reduce the wait for
consumption. Both receive 1 ms every 25 ms. Serial retains 2 ms every
50 ms. All three have extra refills. The root reports successful binding
at priorities 150/225/235 and marks the experiment separately. The
private launcher requires the new binding. The ordinary reader excludes
the lab marker.

Three Arm virt QEMU boots used the same image. Each completed 100
generations with one individual request and 64 batch decisions per
mode. All passed the protocol including refusal, ordering, loss and
recovery. None passed all six costs. Cells are median rate loss and
p99 latency increase in percent. Each must be strictly below 5 and 10,
respectively. The last column measures the maximum time through observed
consumption from the traced individual request at 62.5 MHz.

|Boot|Direct|Batch|Combined|Maximum ticks|
|---|---:|---:|---:|---:|
|[1](1.log.gz)|11.54 / −0.84|0.86 / 3.17|0.68 / 45.68|9352849|
|[2](2.log.gz)|−0.79 / 323.79|0.47 / −31.84|0.18 / −29.56|6253846|
|[3](3.log.gz)|0.02 / −98.48|0.65 / 28.98|0.44 / 28.98|7767508|

## Reading joint p99 misses

In boot 1 both segment p99s passed, yet the p99 of their sums failed.
Adding separate percentile values loses the generation pairing. The
[reader](../../../../xtask/src/qualification/trace_savings.rs) now
reports the least total reduction in traced ticks that could satisfy
all three p99 limits simultaneously, holding the plain measurements
fixed. It preserves each pair and keeps at least one tick per segment.
It tries every allocation of the one allowed exception per scope
using eight states per generation. For each allocation, cap the two
durations individually, then cap their sum. Subtract that attainable
sum from the observed sum once, avoiding double counting. Discard
infeasible allocations when a segment is frozen.

The report gives separate results for changes to direct alone, batch
alone and both together. A null mode means even arbitrary savings in
that mode cannot meet all p99 limits. A null minimum_ticks object
means the boot did not produce a usable sequence. These bounds ignore
the rate gate and changes to scheduling. They measure elapsed time
including descheduling, and cannot predict CPU savings or qualify a
different implementation.

[Replaying the ordinary 30 boots](savings.json) from the
[collector campaign](../trace-collector/README.md) yielded 13 that
passed all three p99 limits and 17 requiring some reduction.
Holding batch ticks fixed made 11 infeasible. Holding direct ticks
fixed made 9 infeasible. Both restrictions independently failed on
boots 11, 13, 14 and 23. Across all 30, the unrestricted lower bounds
sum to 84,373,229 ticks. A change affecting both paths deserves priority.
The [timings](timings.json) matched except for the replay flag. The
authority, images, IPC, long pairs, summary and tail files matched
byte for byte. The [offline Make command](offline.log.gz) still
returned 2 for cost failure. These are existing ordinary observations,
separate from the three new scheduling trials.

## Reproduction

For the pilot use a disposable copy of 772a1ab2 with the
[Arm setup](../trace-collector/README.md#setup) and PROOF set to this
directory. The private build copy had separate Git metadata. The
[base inputs](base.gz) and [reader inputs](reader.gz) list verified
Git blob IDs. QEMU 10.2.1 TCG, one Cortex-A57, Microkit
2.3.1-agentos-e60776ac-cr2. The host CPU mask is shared.

```sh
gzip -dc "$PROOF/handoff.patch.gz" | git apply -
for i in 1 2 3; do
  timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
done
gzip -dc "$PROOF/handoff.patch.gz" | git apply -R -
```

On the unpatched reader revision use the following. The targeted suite
checks the allocation algorithm against exhaustive small examples and
cross-checks all 30 original p99 verdicts. The diagnostic reader also
rejects a second root lab marker in a joint timing capture.

```sh
cargo test --locked --offline -p xtask --lib trace_series::
work=$(mktemp -d)
series=docs/qualification/dec25/trace-collector/series
for i in $(seq 1 30); do
  gzip -dc "$series/$i.log.gz" > "$work/$i.log"
  cp "$series/$i.rc" "$work/"
done
AOS_TRACE_REPLAY="$work" make qualification-trace-paired
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

[Targeted](targeted.log.gz) passed 76 tests with five ignored.
[Host](host.log.gz) passed. [Rust](xtask.log.gz) passed 543 tests
with 14 ignored. No deployment, release gate or hardware test ran.

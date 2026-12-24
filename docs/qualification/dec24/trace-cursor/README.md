# Bounded trace completion and recovery evidence

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#deadline-limited-cursor-polling-492) ·
[Paired timing definitions](../trace-paired/README.md#interpreting-the-measurements)

The [dual-period diagnostic](../trace-dual/README.md) observed long
requester waits after the final decision. The earlier [phase probe](../trace-phases/README.md)
saw few actual yields under the original reservations. To distinguish
the wait loop from the signal interval we kept the same wake and
confirmation point and removed yielding only in the timed batch loop.

The requester has a serial endpoint and a signal path to the collector.
Its [configuration](../../../../kernel/agentos-root-task/src/system_desc_aarch64.c)
provides no independent timeout notification. Blocking on a collector
acknowledgement could hang on collector loss. The [trial](wait.patch)
checks the consumer cursor with acquire ordering and a guest deadline.
This can spend the remaining requester budget. Both serial (225) and
collector (235) outrank the requester (150) on the single emulated CPU.
No scheduling rights, mappings or endpoints change. The cursor indicates
consumption by a trusted collector, without guaranteeing durable delivery.

After the last pair the requester fills the ring, forces 32 rejections
and withholds notification. The same routine must time out after at least
10 ms and before one second while the tail stays unchanged. The requester
then checks an actual serial reply, signals the collector, observes drain
and publishes the recovery and timeout evidence.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) and two
private checkouts at 4cf583119d with the December 23 qualification
lock. Set PROOF to this archive's absolute path. Run one shell per
variant with VARIANT set to original or dual. The two runs overlapped
on the same Linux host as the endurance test. Each variant had three
sequential QEMU 10.2.1 TCG AArch64 boots and no scheduler plugin.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH AOS_TRACE_PAIRED
git apply "$PROOF/wait.patch"
cores=24-27
if test "$VARIANT" = dual; then
  git apply "$PROOF/../trace-dual/dual.patch"
  cores=20-23
fi
sha256sum -c "$PROOF/$VARIANT/inputs.sha256"
for i in 1 2 3; do
  timeout -k 20 420 taskset -c "$cores" make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  test "$(grep -c 'cursor expired under withheld notification' "$i.log")" = 1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
```

## Results

Every boot completed the ordered workload, met the one-second timing
limits and passed the withheld-notification timeout and recovery.
Every boot missed batch p99. The [original](original/image.sha256)
and [dual](dual/image.sha256) trial images remain experimental.
No default scheduling or target changes. Each column is a signed
percentage and each link includes the three reports and serial log.

|Endpoint period and boot|Direct rate loss|Direct p99 increase|Batch rate loss|Batch p99 increase|Combined rate loss|Combined p99 increase|
|---|---:|---:|---:|---:|---:|---:|
|[50 ms 1](original/1.log)|4.66|3.12|6.32|29.03|18.23|29.01|
|[50 ms 2](original/2.log)|11.04|−6.88|45.72|33.38|45.73|32.42|
|[50 ms 3](original/3.log)|15.43|5712.73|3.14|34.55|3.19|34.46|
|[20 ms 1](dual/1.log)|4.05|−1.51|2.46|47.48|1.54|46.84|
|[20 ms 2](dual/2.log)|8.97|−1.19|0.56|28.97|0.84|34.16|
|[20 ms 3](dual/3.log)|9.20|−0.62|24.66|10.08|24.53|9.71|

The largest individual ratio comes from p99 values of 50,369 and
2,927,814 ticks at 62.5 MHz. These are different ranked observations.
The pilot cannot attribute a delay to a particular instruction.
The failure with both periods eliminates removing yields alone as
a sufficient fix under the tested conditions.

## Replay integrity

The [reader](../../../../xtask/src/qualification/trace_series.rs)
previously accepted a harness verdict without independently checking
the stall records. It now separates the serial stream and requires
the producer-tagged readiness, first reply, last batch, 32 losses
and recovery in order. This checks consistency within captured logs.
The host and telemetry producer remain trusted.

Both [control](control-replay.json) and [paired](paired-replay.json)
30-boot replays reproduced the [earlier sample arrays](../trace-paired/README.md)
exactly after JSON key sorting. A [negative replay](faults.json)
deleted the actual loss, recovery and readiness lines from separate
copies of paired boots 1, 2 and 3 respectively while keeping all PASS
reports. The reader rejected those three and accepted the other 27.
The excerpt includes just the three affected rows. The separate
[archived campaign replay](rank-replay.json) retained all 30 functional
passes. Every intact campaign still failed cost qualification.

Run in the current checkout with the qualification lock and SDK.
The final command is expected to return Make exit 2 for cost.

```sh
cargo test --locked --offline -p xtask trace_series::tests
make test-host policy-check
AOS_TRACE_REPLAY="$PWD/docs/qualification/dec24/trace-rank/series" make qualification-trace-paired
```

See [xtask tests](xtask.txt) and [host checks](host.txt).

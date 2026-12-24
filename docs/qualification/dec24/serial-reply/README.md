# PL011 reply encoding and invocation order

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#pl011-full-width-reply-encoding-492) ·
[Original quota run](../serial-quota/README.md)

## Decision

Keep the existing encoder. The [pilot](reply.patch) copies only the
declared little-endian reply fields and zeros the rest of the eight
register frame. The generic path handles other layouts. Requests,
identity checks, reply length, schedule, clocks, notification count and
tracing remain unchanged. The pilot was confined to a private build.

All three QEMU 10.2.1 Arm virt TCG boots of the same paired image passed
functionally. None passed every limit. Each row gives median rate loss
and p99 increase compared to its own interleaved plain requests.
The limits remain strictly below 5% and 10%. The longest drain was
354.46 ms on the 62.5 MHz guest counter. Other QEMU workloads, including
the mixed boot soak, ran concurrently.

|Boot|Individual|Batch|Combined|
|---|---|---|---|
|[1](1.log.gz)|7.74%, −96.19%|1.95%, −1.21%|0.28%, −1.27%|
|[2](2.log.gz)|9.62%, −4.10%|6.17%, 19.02%|−2.20%, 13.99%|
|[3](3.log.gz)|6.40%, 14.38%|1.87%, 32.89%|2.80%, 32.86%|

The [codec test](check.c) checked 1536 full frames against the original
encoder with zero-padded reference data. The [initial integration run](partial-workspace.log.gz)
lacked archived trace-fanout inputs. [Integration](integration.log.gz)
passed after copying the complete fixture directory. The [board isolation
check](serial-isolation.log.gz) passed. See the [timings](timings.jsonl)
and [pre-patch inputs](before.gz). No extended campaign on this variant.

## Separate analysis of the unchanged driver

The [regression](../../../../xtask/src/qualification/trace_series.rs)
replays the **earlier quota series**, checks each raw log and its stored
receipt, and confirms 9/30 complete cost passes. For every segment in
every generation, traced goes first for odd generations and second for
even ones. Compare traced and plain observations at the same position
across different generations. Each cell has 1500 observations. The
combined observation sums individual and batch ticks in one generation
for one mode. It excludes intervening work.

|Segment and position|Median ticks plain / traced|Rate loss|p99 ticks plain / traced|At least 25 ms plain / traced|
|---|---:|---:|---:|---:|
|Individual first|5236 / 5535.5|5.41%|2826099 / 2883197|26 / 37|
|Individual second|3468.5 / 3614.5|4.04%|2895994 / 2854698|41 / 41|
|Batch first|3133328.5 / 3160427.5|0.86%|9428313 / 9379574|1392 / 1416|
|Batch second|3139206.5 / 3176910|1.19%|9377146 / 9395566|1446 / 1465|
|Combined first|3140351 / 3169676|0.93%|9456924 / 9396971|1402 / 1427|
|Combined second|3145897.5 / 3185165|1.23%|9380333 / 9401492|1447 / 1465|

[Expected data](position.json) stores twice the median, nearest-rank
p99 and count at least 25 ms by segment, position and mode. First calls
show higher individual medians in both modes. Position is coupled to
generation parity and prior work, so these figures cannot isolate the
cause. Pooling masks per-boot tail misses. No qualification rule changes.

## Reproduction

Use the [lab environment](../../runbook.md) with SDK 0.8.0.
Run the regression on the unchanged checkout. Apply the pilot only
in a disposable copy. The extracted method is the driver's actual code.

```sh
set -eu
proof=docs/qualification/dec24/serial-reply
cargo test --locked --offline -p xtask --lib quota_pressure_by_position
git apply "$proof/reply.patch"
mkdir -p _build/tmp
sed -n '/^static inline void serial_reply_mrs(/,/^}/p' services/serial-mux/serial_pd.c >_build/tmp/encoder.h
cc -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=undefined -fno-sanitize-recover=all \
  -Wno-unused-parameter -idirafter kernel/agentos-root-task/include -I_build/tmp \
  "$proof/check.c" -o _build/tmp/check-encoder
_build/tmp/check-encoder
unset AOS_TRACE_REPLAY AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT
for target in test-integration test-serial-isolation test-trace-paired test-trace-paired test-trace-paired
do
  timeout -k 20 600 taskset -c 28-31 make "$target" QEMU_TEST_TIMEOUT=240
done
```

## Regression checks

After adding the order regression, [make test-host](host.log.gz),
[cargo test --locked --offline -p xtask](xtask.log.gz) and
[make gate QEMU_TEST_TIMEOUT=300](gate.log.gz) exited zero on the
unchanged encoder. There were 479 Rust passes, 10 ignored tests
and 47 board passes. The optional RemoteOS SDL binary was missing.
[Host](checks.gz) and [gate](gate.gz) source manifests matched on
1886 selected build inputs. The pilot encoder is absent from both.

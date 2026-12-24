# Serial service period under paired trace load

[Criteria](../../acceptance.md#serial-only-period-492) ·
[Requester experiment](../requester-period/README.md) ·
[Clock sensitivity](../trace-clock/README.md) ·
[Measurements and hashes](pilots.jsonl)

The requester-only period change did not meet the cost limits.
Keep the requester and collector at 2 ms per 50 ms. Give only the
serial service 1 ms per 25 ms. Retain the 4% share, original refill
capacity, normal guest clock, ordered decisions, delivery checks
and one second deadline. These runs overlapped the mixed Arm soak
and board regression on the same host. No plugin was loaded.

## Reproduce

Use the [paired setup](../trace-paired/README.md#procedures) on
0680deddd6 in a disposable checkout. Point PROOF to this directory
and SCHED_WORK to an empty private log directory.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/../trace-scheduler/paired-root.patch" "$PROOF/serial.patch"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/serial-$i.log" 2>&1
  sha256sum "$SCHED_WORK/serial-$i.log" _build/qemu_virt_aarch64/agentos.img
done
```

## Results

Rate loss and p99 latency increase are percentages. Negative entries
indicate an improvement relative to the matching untraced sample.

|Boot|Single loss|Single p99|Batch loss|Batch p99|Combined loss|Combined p99|Worst drain ms|
|---|---:|---:|---:|---:|---:|---:|---:|
|1|-1.26|76.47|25.65|29.44|25.35|19.57|654.18|
|2|6.25|19.03|25.68|53.82|6.03|53.85|574.269|
|3|4.18|3.39|31.02|-29.2|30.6|-16.86|225.691|

All three boots passed the protocol and latency deadline. All three
missed both batch and combined throughput targets. Keep the original
profile and leave [#492](https://github.com/jordanhubbard/agentos/issues/492)
open. This pilot gives no basis for a new 30-boot qualification.

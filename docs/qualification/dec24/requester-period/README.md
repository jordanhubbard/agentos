# Requester-only period experiment

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#requester-period-pilot-492) ·
[Role attribution](../trace-identity/README.md) · [Raw measurements and hashes](pilots.jsonl)

All three QEMU boots met the functional requirements. None met all
three cost limits. The worst request-to-drain interval was 876.092 ms.
The requester kept 4% of the CPU with full refill capacity. It received
1 ms every 25 ms instead of 2 ms every 50 ms. Both services kept their
original budgets and periods. No plugin or diagnostic markers ran.

|Boot|Individual median rate loss|Individual p99 increase|Batch rate loss|Batch p99 increase|Combined rate loss|Combined p99 increase|
|---|---:|---:|---:|---:|---:|---:|
|1|−3.95%|1.32%|1.31%|36.01%|1.37%|42.69%|
|2|0.61%|100.03%|13.07%|6.74%|12.37%|11.60%|
|3|2.11%|2.21%|0.03%|39.04%|0.13%|31.51%|

The first and third individual comparisons passed. Every batch and
combined comparison missed at least one threshold. Keep the original
profile. These pilots do not justify another 30-boot campaign with
this period. Shared host load from the Arm endurance run and the
overlapping fencing lab can affect timings.

## Reproduce

Use the [paired setup](../trace-paired/README.md#procedures) on a
disposable checkout of 0680deddd6 and a fresh private SCHED_WORK.
PROOF points to this directory on the evidence revision.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/../trace-scheduler/paired-root.patch" "$PROOF/period.patch"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/parent-$i.log" 2>&1
done
```

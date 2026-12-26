# Log collector scheduling pilot

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#collector-scheduling-window-492) ·
[Protocol and clock](../trace-paired/README.md#interpreting-the-measurements)

A shorter log collector period could reduce the wait for consumption
after a paired notification. The [experiment](drain492.patch) gives
only the collector 1 ms every 25 ms. The requester and serial PD keep
2 ms every 50 ms. All three retain 4% and full refill capacity.

The [initial patch](collect492.patch) was inactive. The requester
build defines AGENTOS_TRACE_PAIRED but the [root compile](collect492-flags.txt)
does not. The [corrected root flags](drain492-flags.txt) show both
defines in the rt_main.o command. The inactive image supplies
[additional control observations](collect492.jsonl). Both series ran
concurrently with other QEMU and build work on the same host on
different CPU sets. These timings cannot isolate a causal effect.

The [corrected measurements](drain492.jsonl) contain the image and
serial transcript digests, guest ticks and unrounded costs. All six
boots passed the ordered protocol, loss and deadline checks. None
passed all cost tests. The corrected batch p99 rose by at least 36%
on every boot. Reject this setting and retain the original scheduling.

|Corrected serial log|Publication rate loss|Batch p99 increase|Combined p99 increase|
|---|---:|---:|---:|
|[Boot 1](drain492-1.txt)|3.09%|36.80%|36.84%|
|[Boot 2](drain492-2.txt)|4.52%|48.43%|48.52%|
|[Boot 3](drain492-3.txt)|5.47%|50.26%|45.64%|

Use the [paired setup](../trace-paired/README.md#procedures) on
f3a5a5e35e in two disposable local clones. Set PROOF to this archive.
Use collect492 and 20-23 for the inactive build, drain492 and 24-27
for the corrected build. No scheduling probe ran.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/$variant.patch"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c "$cpus" make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
grep -m1 'rt_main\.o' 1.log
```

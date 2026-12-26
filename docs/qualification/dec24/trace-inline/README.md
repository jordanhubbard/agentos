# Short serial record copies (#492)

This [standalone experiment](inline.patch) includes the selective wakeup
mask from [the previous trial](../trace-badge/README.md). The linked
[mask build](badge492-calls.txt) has a 19-byte memcpy call that is absent
from the [inline build](inline492-calls.txt). The [host check](host.txt)
exercised lengths 0 through 33 as well as larger and wrapping records.

Each [QEMU boot](pilots.jsonl) completed 100 ordered pairs. The table
shows which comparisons met both existing cost limits.

|Boot|Direct|Batch|Combined|Combined p99 increase|
|---|---|---|---|---|
|1|Fail|Fail|Fail|47.54%|
|2|Fail|Pass|Fail|38.83%|
|3|Pass|Fail|Fail|39.47%|

Concurrent QEMU workloads may affect these measurements. No boot
met all limits. The experiment stops here and default images stay
unchanged. Reproduce on 0680deddd6 in the [paired environment](../trace-paired/README.md#procedures)
with PROOF set to this directory.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/inline.patch"
make test-log-ring-host CC=clang
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240
done
```

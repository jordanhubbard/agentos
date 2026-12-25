# Fewer extra refills on serial RPC endpoints

[Criteria](criteria.txt) · [Issue 492](https://github.com/jordanhubbard/agentos/issues/492)

The [larger context experiment](../trace-capacity/README.md) left long
waits. Test the other direction by limiting how many separate budget
refills the requester and serial service can retain. The collector keeps
56 extra refills. Both private patches preserve scheduling context size,
2,000 µs per 50,000 µs, flags, priorities, interleaved pressure workload,
guest clock, ordered decisions and the one-second drain deadline. The lab
launcher requires the corresponding altered binding receipt.

## Results

All six Arm QEMU boots passed protocol checks. Only 0-3 met the original
limits on every metric. Neither setting advances to 30 boots. Keep the
production scheduler unchanged. Values are median rate loss and p99
latency increase in percent. Each must be strictly below 5 and 10
respectively. The [unrounded metrics](data.jsonl) include phase ranks.

|Boot in launch order|Direct|Batch|Combined|
|---|---:|---:|---:|
|0-1|5.25 / −0.03|−1686.75 / −1.01|0.27 / −47.86|
|4-1|5.07 / 18.03|−0.73 / −2.23|2.01 / 2.08|
|4-2|−0.10 / 2220.73|2.17 / 28.88|2.20 / 28.75|
|0-2|0.44 / 24704.44|0.20 / 33.18|0.23 / 33.10|
|0-3|1.92 / −99.80|0.39 / 0.85|0.32 / −2.96|
|4-3|5.59 / −2.21|−1.07 / 2.16|−0.66 / 2.08|

On the three direct p99 misses the ranked traced call spent 2,992,761
to 3,013,603 ticks in IPC and 136 to 192 ticks after return. The opposite
split also occurred on 0-1 where the latency gate passed. Its ranked
call spent 1,763 ticks in IPC and 3,013,325 after return. These intervals
include time waiting to execute.

[Batch distribution](distribution.jsonl) rows give boot, mode (0 plain,
1 traced), number lasting at least 25 ms when run first and second, then
total ticks over 100 batches at 62.5 MHz. On 0-1 the long counts were
24 + 27 plain and 22 + 27 traced. The medians landed on opposite sides
of the threshold although the total fell only 3.4%. The two-count gap
occurred in first position. This observation does not establish an order
effect or a repeatable speedup.

## Reproduction

Use a disposable checkout of 20c59edb47 with the [same toolchain](../trace-periods/README.md)
and the patches from this directory outside the checkout. [Base](base.gz)
lists input Git blob IDs before patching. Set PROOF to the absolute path
of this evidence directory. Keep all replay, instruction clock and
scheduler probe environment options unset.

```bash
set -eu
for id in 0-1 4-1 4-2 0-2 0-3 4-3; do
    patch="$PROOF/${id%-*}.patch"
    git apply "$patch"
    rc=0
    timeout -k 20 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    git apply -R "$patch"
done
```

On the evidence revision run `cargo test --locked --offline -p xtask limited_endpoint_refills`.
The [replay](../../../../xtask/src/qualification/trace_periods.rs) verifies
image identities, distinct samples, authority, pressure, schedule labels,
launcher summaries and both datasets. It requires the release schedule
check to reject the experimental labels. The [early host run](early.log.gz)
failed because the private test tree lacked the still-running fixtures.

After staging all six fixtures, [make test-host](host.log.gz) passed and [cargo test --locked --offline -p xtask](xtask.log.gz) passed 506 tests with 10 ignored. [Tested sources](host.gz) include the replay.

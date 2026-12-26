# Five millisecond serial reservations

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pre-launch criteria](criteria.txt)

The [20 ms trial](../trace-dual/README.md) retained 4% per endpoint
but missed batch rate. The [50 ms refill trials](../trace-limited/README.md)
still showed direct IPC intervals near 48 ms. Test a tenfold reduction
from the original 50 ms period at the same 4% share. Change the serial
service [alone](serial.patch) or [with the requester](both.patch).
The collector retains 2 ms per 50 ms. Keep the original transport,
messages, 56 extra refills, priorities, loss checks and one-second
deadline. Each root binding receipt names the altered periods.

Use a disposable checkout of fff739b8d6 with the [Arm setup](../trace-periods/README.md)
and set PROOF to the absolute path of this directory. [Base](base.gz)
lists the source IDs. Clear replay and diagnostic options.

```bash
set -eu
for id in serial-1 both-1 both-2 serial-2 serial-3 both-3; do
    patch="$PROOF/${id%-*}.patch"
    git apply "$patch"
    rc=0
    timeout -k 20 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    git apply -R "$patch"
    test "$rc" = 0
done
```

Use `cargo test --locked --offline -p xtask five_ms_reservations` on
the evidence revision. The [reader](../../../../xtask/src/qualification/trace_periods.rs)
checks schedule identity and order, rejection under the original profile,
authority, pressure, image consistency, unique samples, ordered outcomes,
launcher summaries and both datasets. [Measurements](data.jsonl) give
median rate loss and p99 latency change below as percentages. Require
strictly less than 5 and 10 respectively in all three groups.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|serial-1|0.97 / -69.9|19.76 / -13.41|20.61 / -8.96|
|both-1|-40.27 / 206.82|5.36 / 21.52|0.96 / 21.51|
|both-2|6.62 / 2.45|15.16 / -26.53|14.63 / -26.47|
|serial-2|-2.16 / -73.54|-8.7 / 28.38|-10.09 / 22.69|
|serial-3|6.57 / 207.17|7.49 / 13.39|9.95 / 13.38|
|both-3|0.22 / -66.47|0.18 / 15.6|4.05 / 15.6|

All six boots passed protocol checks. Every boot missed a batch limit.
Neither setting advances to a 30-boot campaign. The release image and
acceptance thresholds remain unchanged.

[Direct calls](direct.jsonl) give two rows per boot, plain then traced.
Each lists boot ID, count at least 2.5 ms, count at least 25 ms and sum
of all 100 intervals in 62.5 MHz guest ticks. With only serial shortened,
64 of 600 calls reached 2.5 ms and 6 reached 25 ms. Shortening both
left 110 of 600 at or above 2.5 ms and 3 at or above 25 ms. All three
of those longer calls occurred in both-1. A short period on both
endpoints did not bound elapsed IPC to a single period. The measurements
include host and emulator delays. They do not attribute each interval
to a particular thread or establish a reliable change in event frequency.

[make test-host](host.log.gz) passed. [cargo test --locked --offline -p xtask](xtask.log.gz) passed 508 tests with 10 ignored. [Tested sources](host.gz) include the six-boot replay.

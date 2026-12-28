# How much of the tracing penalty follows the last decision?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Toolchain](versions.txt) · [Launch order](order.txt) ·
[Receipts and raw serial logs](paired/) · [Replay output](replay.gz)

Three consecutive launches of the same diagnostic Arm virt image
completed 300 generations, each with 65 plain and 65 traced STATUS
calls. The normal active reservations, authorization, decision order,
loss and recovery checks and one-second deadline held. All three
missed at least one cost target. Do not promote this diagnostic build.

Each cell gives median rate loss / p99 increase in percent. Strict
thresholds are 5 / 10. Negative values favor the traced arm.

|Boot|Direct|Batch|Combined|Combined excluding wait|Combined excluding entire tail|
|---|---:|---:|---:|---:|---:|
|1|26.46 / −95.82|4.30 / 1.85|3.68 / 1.79|−80.00 / 1.79|−83.01 / 1.55|
|2|−14.29 / 6.40|3.11 / 26.12|3.26 / 26.12|2.54 / 26.11|1.78 / 26.00|
|3|1.28 / 8.36|43.03 / 0.70|22.29 / 0.46|−41.24 / −18.84|−43.24 / −19.12|

The last two columns are optimistic arithmetic bounds. The
[reader](../../../../xtask/src/trace_slices.rs) validates all 100 rows
and separates time after the final decision into append, Signal through
resumption, and subsequent wait through observed consumption. The
[replay](../../../../xtask/src/qualification/trace_release.rs) removes
each subset of those intervals per traced generation, adds the matching
direct duration for combined results and ranks again. It holds all
plain samples fixed. The intervals include preemption and clock reads.
Removing one in a running system could change every later reservation
and the counters themselves.

Across the three runs 7 append, 4 Signal and 42 wait intervals reached
25 ms. Removing wait alone would bring boot 3 inside the limits at fixed
timings. No such change affects the direct miss in boot 1. In boot 2
the final decision timestamps in generations 96 and 61 already reached
21,554,885 and 15,645,358 ticks against a plain batch p99 of 12,416,658.
Investigate service and requester time during the 64 calls as well as
the delayed drain. No physical or aggregate speedup follows.

## Reproduction

Use the SDK in versions.txt and a host with the indicated CPUs or
adapt the affinity and record it. The counters run at 62.5 MHz. The
extra slice reads make this image ineligible for ordinary qualification.

```sh
for n in 1 2 3; do
  timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300 >"slices-$n.log" 2>&1 || exit 1
done
make GUEST_OS=none qualification-trace-wake-bounds-replay
make GUEST_OS=none qualification-trace-call-series-replay
cargo test --locked --offline -p xtask
make test-host
```

The first replay reads the archived receipts, checks loader and image
identity, rejects duplicate captures and compares the guest rows with
the recorded summaries. The [prior 30 boots](series.gz) retain their
original failure. See also the [other replays](regress.gz),
[xtask tests](tests.gz) and [host tests](host.gz).

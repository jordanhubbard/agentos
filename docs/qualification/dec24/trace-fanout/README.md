# Allocation work before paired serial calls

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#retype-fan-out-under-trace-pressure-492) ·
[Previous pressure results](../trace-join/README.md)

Arm virt, QEMU 10.2.1 TCG, one vCPU, release SDK 0.8.0, 62.5 MHz guest
counter. Other QEMU jobs shared the host. This test changes requester
work before either clocked status call. It keeps the 1 MiB parent pool,
16 KiB objects, permission checks, IPC protocol, collector stall, all
deadlines and three original cost gates. No production PD changes.

## Nine diagnostic boots

Starting on 558635bd4f532e062aef23d3adae58faab6ec9b6 apply
[fanout.patch](fanout.patch) once and change LAB_FANOUT to the second
number of each stem in order 1-1 1-8 1-32 2-8 2-32 2-1 3-32 3-1 3-8.
Run `taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300`
for each, recording output, status and SHA-256 of the patched parent
and image. Each refusal halves the next request size down to one.
Every generation ended with 60 allocations and a single-object
refusal. The test checks absence of both end slots after revocation.
Recheck the [per-run measurements](report.json) on this branch with
`cargo test --offline --locked -p xtask --lib retype_fanout_evidence -- --nocapture`.

|Initial group|Calls per generation|Sum of allocation ticks per 100 generations, millions|Boots meeting all cost targets|
|---:|---:|---|---:|
|1|61|172.02, 138.31, 168.93|0/3|
|8|12|30.21, 62.63, 37.55|1/3|
|32|10|19.42, 32.78, 39.09|1/3|

The smaller setup cost includes kernel work and scheduler waits.
The ordering cannot establish a causal change in the measured IPC
cost. Lab runs cannot count toward an ordinary series.

## Fixed footprint in the paired image

The paired test now asserts this exact footprint with two kernel calls.
First create the full group in consecutive slots. Require the next
single allocation to fail with NotEnoughMemory. The first and last
slots must both be absent after revoke. A different child footprint
now fails explicitly. Other test modes retain their original loops.

In a private copy change AOS_CHILD_PAIRED_CHUNKS in
[the contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
to 59, 61 and finally 60. Run
`taskset -c 28-31 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=240`
after each edit. [59](n59.log) left room for another object.
[61](n61.log) failed the first allocation. [60](n60.log) passed the
protocol and missed both batch and combined cost targets.

The standalone ordinary, late writer and paired logs with test- prefixes
exercise the first authority reader before changing the footprint.
[Historical replay](historical.log) reproduced the [old timing
report](../trace-snapshot/framing/series/replay.json) byte for byte.
The [new sidecar](historical.json) gives no current authority credit
for those older logs. The first host and gate attempts failed because
an archive test compared the two extra fields with old JSON. The test
now asserts both are false before comparing all original fields.

## Fresh paired series

[Source](source.gz) contains 1,885 Git blob IDs from the launch checkout.
This is a scratch build with a local Git base. The [live run](live.log)
used `taskset -c 24-27 make qualification-trace-paired` with
AOS_TRACE_REPLAY unset. The [image hash](live.image) was taken at the
end. It does not certify per-boot binary identity. A test-only archive
comparison changed after launch. The [corrected OS gate](gate.log.gz)
had 46 board passes. The optional RemoteOS SDL binary was unavailable.

All 30 boots passed protocol and scheduling checks. [Ownership and
footprint receipts](series/authority.json) matched the same captured
serial logs in all 30. Only **11/30** passed all three cost gates.
Keep the issue open. No percentage is pooled across boots.

|Interval|Median of per-boot rate losses|Median of per-boot p99 changes|Rate misses|p99 misses|Both limits met|
|---|---:|---:|---:|---:|---:|
|Direct publication|1.55%|−3.23%|4|10|18/30|
|64-call batch|0.75%|4.74%|0|13|17/30|
|Combined|0.75%|3.23%|0|10|20/30|

In the 12 boots missing at least one direct limit,
[recorded IPC time](series/timings.json) accounts for at least 99.68%
of each traced p99 sample. Seven of those samples exceeded 25 ms while
the corresponding control p99 stayed below 25 ms. The tail includes
scheduling and service work before append. A shorter append alone
cannot explain the difference. This comparison does not isolate a cause.

Both live and replay exited 2 with the original cost failure. To reproduce
the [offline result](series/offline.json) from this directory's receipts,
run from the repository root.

```sh
set -eu
src=docs/qualification/dec24/trace-fanout/series
work=$(mktemp -d)
for rc in "$src"/*.rc
do
    n=$(basename "$rc" .rc)
    cp "$rc" "$work/"
    gzip -dc "$src/$n.log.gz" >"$work/$n.log"
done
status=0
AOS_TRACE_REPLAY="$work" make qualification-trace-paired >"$work/run.log" 2>&1 || status=$?
test "$status" = 2
dir=$(sed -n 's/^Qualification evidence: //p' "$work/run.log")
cmp "$dir/timings.json" "$src/offline.json"
cmp "$dir/authority.json" "$src/authority.json"
sed 's/"replay": true/"replay": false/' "$dir/timings.json" | cmp - "$src/timings.json"
```

[OS gate inputs](gate-source.gz) include the archive assertion correction.
They match the staged source of the pressure change.

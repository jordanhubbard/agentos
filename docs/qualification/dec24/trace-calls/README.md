# Where serial batches spend their time

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_calls.rs)

A few long calls account for most elapsed time in both tracing modes.
The [refill experiments](../trace-capacity/README.md) left open whether
the time before signaling accumulated inside calls or between them.

## Individual calls

The [private requester](calls.patch) reads the 62.5 MHz guest counter
immediately before and after each sel4_call. The interval includes
message assembly, kernel execution, serial service, return, reply
decoding and descheduling. Validation, recording the duration and
forming the decision line fall outside it. A long interval is at least
1,562,500 ticks, half a 50 ms reservation period. This threshold is
descriptive. All original acceptance limits remain in force.

In [boot 1](timed-1.log.gz) generation 14 missed the deadline at
1,047.29 ms. The traced direct request preceded the plain batch and
then the traced batch. Their 128 calls spent 64,985,549 ticks inside
the brackets. **18 calls took 989.33 ms in total**, 95.15% of the time
inside the calls. All 18 used an authorized slot. The slowest plain
call took 143.47 ms at index 19, the slowest traced one 94.73 ms at
index 26. The plain batch took 40,435,191 ticks, including 40,180,677
inside the calls. The traced batch took 24,988,626 ticks up to the
signal, including 24,804,872 inside calls. The collector wake therefore
came after the deadline. No cost verdict is available for this boot.

|Complete diagnostic|Calls|Long|Long denials|Peak ticks|Generation / zero-based index|
|---|---:|---:|---:|---:|---:|
|[2](timed-2.log.gz) plain|6400|170|15|6125858|3 / 43|
|2 traced|6400|163|10|5847809|43 / 55|
|[3](timed-3.log.gz) plain|6400|146|13|6163843|55 / 28|
|3 traced|6400|144|13|6228719|20 / 55|

Across the two complete boots 623 of 25,600 calls accounted for
89.00% of the time inside calls and 82.09% of full batch time,
including publication and consumption. Of 1,600 denied queries, 51
were long. Of 24,000 permitted queries, 572 were long. These counts
cannot identify a kernel cause or establish a difference by authority.
The [prior scheduler observations](../trace-preempt/README.md)
were collected in different boots.

Each lab-calls row holds generation, tracing bit, starting index and
16 fixed-width hexadecimal durations. Rows are reported in plain then
traced order after the workload, or for the affected pair after a
deadline miss. The producer uses 51,200 bytes of additional private
storage. The [observations](observations.json) are ordered by boot
then by reporting order. Totals for the failure use the traced work
up to signal. Complete boots include the full traced batch. The extra
counter reads and stores perturb scheduling. The series reader rejects
these rows even if the lab banner is removed. Aggregate timing JSON in
[data.jsonl](data.jsonl) describes the two completed diagnostics only.

## Scheduling policy

The [earlier requester-only experiment](../trace-wait/README.md)
left the server on its default policy. Given the waits during calls,
try seL4_SchedContext_Sporadic for [serial alone](serial.patch) and
[both endpoints](endpoints.patch). Each retains 2 ms per 50 ms, 56
extra refills and its original priority. The collector stays on the
original policy. No new capability, clock, instrumentation, service
protocol, pool change or deadline adjustment. Root emits the selected
policy after the timed workload if all three schedulers were configured
and bound. These are caller-selected flags and successful syscall
receipts. There is no independent readback of kernel state.

All six boots without per-call counters passed the protocol, authority,
loss, stall recovery and one-second checks. The maximum drain was
599.08 ms. **None met all three cost targets**. Each cell below gives
median rate loss / p99 latency change in percent. The limits apply to
each boot independently. See [unrounded metrics](pilots.jsonl).

|Configuration and log|Single|Batch|Combined|
|---|---:|---:|---:|
|[Serial 1](serial-1.log.gz)|5.15 / 9.68|2.98 / 17.17|3.52 / 17.25|
|[Serial 2](serial-2.log.gz)|6.37 / 83.94|1.60 / 0.41|2.23 / 0.98|
|[Serial 3](serial-3.log.gz)|9.92 / −91.47|1.19 / 45.31|1.38 / 44.56|
|[Both 1](endpoints-1.log.gz)|28.28 / 791.04|2.84 / 3.92|5.70 / 3.80|
|[Both 2](endpoints-2.log.gz)|22.77 / −0.38|0.64 / 10.75|0.18 / 10.92|
|[Both 3](endpoints-3.log.gz)|0.17 / −0.97|2.38 / 18.51|2.82 / 18.25|

Neither configuration advances to 30 boots. No target changes are
promoted. The marked timings cannot establish whether a long call
spent its time waiting for a server, in the service or awaiting caller
resumption. Separating those intervals within the same call would
distinguish the competing explanations.

## Reproduce

Use fresh private checkouts of 4e3d2bcb1b, [paired prerequisites](../trace-paired/README.md#procedures)
and the [verified lockfile](../trace-capacity/qualification.lock) as
Cargo.lock. PROOF points at this evidence directory on the newer checkout.
The two [diagnostic](source.gz) and [policy](service.gz) manifests
match before patching. Use release seL4 from SDK v0.8.0, single-vCPU
Arm virt under QEMU 10.2.1 TCG on Linux. No physical machines were used.
The final timed boot overlapped startup of the separate service trials.
CPU sets below refer to the development host. Background load varies.

Set PROFILE to calls, serial or endpoints in a separate checkout each.
Keep all outputs, including nonzero make statuses.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_TRACE_PAIRED
git apply "$PROOF/$PROFILE.patch"
case "$PROFILE" in
    calls) name=timed; cpus=28-31 ;;
    serial|endpoints) name=$PROFILE; cpus=20-23 ;;
esac
for n in 1 2 3
do
    rc=0
    timeout -k 20 540 taskset -c "$cpus" make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$name-$n.log" 2>&1 || rc=$?
    echo "$rc" >"$name-$n.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$name-$n.sha256"
done
```

From the unpatched current checkout with the same dependencies, replay
the retained serial transcripts and run host regressions.

```sh
cargo test --locked --offline -p xtask --lib trace_series::calls::
make test-host
cargo test --locked --offline -p xtask
```

The [first host run](early.log.gz) started before the final scheduling
log existed and failed on that missing file. After copying all nine
transcripts the [host suite](host.log.gz) passed. The [locked Cargo
suite](xtask.log.gz) ran both replay tests with 492 total passes, zero
failures and ten ignored tests. The initial binary-only filter selected
zero tests. Use the library filter above. No full OS gate or new
hardware qualification is claimed.

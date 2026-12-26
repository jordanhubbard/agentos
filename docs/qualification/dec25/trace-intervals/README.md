# Direct serial call timings for every generation

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance](criteria.txt) · [Series](series-criteria.txt)

## Observation boundary

On 891d5fd7, the paired requester kept the two slowest end-to-end
observations per mode. [Earlier lab code](../../dec24/trace-rerun/phases/intervals.patch)
also measured individual IPC intervals. This revision moves ranking
out of the pressure loop and retains **all 200** IPC intervals in 800
bytes of private static storage. It uses the existing counter reads.
Ranking runs after all 100 generations, preserving first occurrence
for equal durations. No additional logging during the timed workload,
new rights, scheduling changes, deadlines or changes to service calls.
Additional reporting can lengthen the boot. It can also change code
layout, and removing the inter-call branches can affect scheduling.

The child spawn contract defines a peer-ipc row after each peer-ticks
row. Fields are generation and both elapsed values in plain, traced
order. IPC starts before status_call and ends after checking and
copying the reply. It includes local marshalling, seL4 and driver time
and any intervening preemption. The remaining ticks cover application
validation, conditional publication and measurement overhead. The
deferred notification and drain remain in the traced batch. All
intervals are guest wall time at 62.5 MHz (16 ns per tick).

For paired live boots the launcher requires all rows in order, positive
durations bounded by the corresponding totals and agreement with
the peak and p99 reports. Both ranks use total duration. The launcher
sorts the IPC and residual samples separately to compute their own
medians and p99s in direct_components. Those percentiles need not
come from the same generation and cannot be added. The series reader
checks the exact traced IPC p99 against the previous possible range
and emits equal lower and upper bounds in ipc.json. An old transcript
without any IPC rows retains the historical inference. These consistency
checks cannot establish the truth of guest clocks or detect every
plausible edit to a non-ranked value. Only whole-call and whole-batch
costs decide qualification.

## Four performance cores

On the same Linux host, run the following on CPUs 0, 2, 4 and 6 (see
cores.txt). No exclusive affinity. Tests overlapped other builds and
QEMU runs. Each boot is a single Arm virt board. Per-boot rate loss
and p99 increase are percentages. All six must be strictly below
5% and 10% respectively. Negative numbers favor the traced mode.

|Boot|Direct|Batch|Combined|Traced post-return median ticks|
|---|---:|---:|---:|---:|
|fast1|3.78 / 464.50|-1.63 / -50.28|-1.42 / -50.27|unavailable|
|fast2|5.07 / 117.42|-0.06 / -52.21|0.56 / -50.38|unavailable|
|fast3|3.34 / -86.63|4.13 / 49.56|3.12 / 49.58|unavailable|
|all1|-7.07 / -4.06|1.47 / 9.67|1.55 / 10.90|166|
|all2|8.16 / 498.68|65.90 / -0.71|58.34 / 43.24|146|
|all3|6.47 / -27.64|-30.24 / 3.78|-31.04 / 9.99|139|
|bytes1|3.04 / 4.00|31.87 / 7.93|29.82 / 59.99|96.5|
|bytes2|1.85 / -17.23|24.78 / -1.12|25.59 / 26.98|99|
|bytes3|6.42 / 170.59|37.53 / 1.99|37.39 / 39.29|105.5|
|small1|4.45 / -74.12|0.97 / 1.25|3.72 / 1.21|105|
|small2|12.14 / -2.78|63.14 / -5.07|63.77 / -0.74|104|
|small3|6.28 / 528.99|16.68 / 2.54|11.79 / 2.59|105|
|small4|4.33 / 7.51|-24.78 / 4.55|-2.07 / 14.62|108|
|small5|5.37 / 51.07|28.36 / 0.61|19.49 / -1.41|105|
|small6|-1.74 / 3207.69|5.16 / -0.37|5.78 / 0.97|109|

The fast pilots used the parent revision. The all1–all3 pilots used the updated guest before
final host reader hardening and unit tests. Bytes and small used
the final reader and separate disposable patches. The latter replace
contiguous constant copies up to 96 and 32 bytes respectively with
explicit byte stores under strict alignment. Compare the direct
append in parent.asm.gz, bytes.asm.gz and small.asm.gz. A memcpy
call became straight-line byte stores. Both experiments retained the
checked eight-word IPC. Neither met the full requirements. Neither
patch is enabled. The observed shorter post-return medians do not
establish a causal effect or predict full-request timings.

    taskset -c 0,2,4,6 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

For each variant start with a fresh disposable copy and apply the
corresponding patch with gzip -dc and patch -p1. Use a 540 s outer
timeout. Logs, serial streams and return codes use the table prefixes.

## Regression and fault injection

Use an SDK-equipped Linux checkout, Microkit 2.3.1-agentos-e60776ac-cr2,
QEMU 10.2.1, and the source object IDs in inputs.gz. Separate build
trees prevent parallel Make jobs from replacing each other's images.

    cargo fmt --check -p xtask
    cargo test --locked --offline -p xtask
    taskset -c 16-19 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 16-19 make gate QEMU_TEST_TIMEOUT=300
    taskset -c 0,2,4,6 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    taskset -c 0,2,4,6 make -j4 test-trace-adjacent QEMU_TEST_TIMEOUT=300
    taskset -c 0,2,4,6 make -j4 test-trace-batch QEMU_TEST_TIMEOUT=300
    taskset -c 0,2,4,6 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
    taskset -c 24-27 make -j4 test-trace-early QEMU_TEST_TIMEOUT=300

Formatting, 557 enabled Rust tests (15 ignored), test-host, paired,
adjacent, batch and IRQ pressure passed. In fresh trees apply just
missing.patch.gz or swapped.patch.gz then rerun test-trace-paired.
The launcher rejected both real boots with missing intervals and
rank mismatch respectively (missing2 and swapped, Make status 2).

The optional early image on CPUs 0,2,4,6 twice failed to exercise
early consumption (test-trace-early and early2). The highest age at
the sampled opportunities was 49.97 and 50.07 ms respectively, below
the 100 ms trigger. On the original CPU set 24–27 all three coverage
runs passed with 27/27, 10/10 and 24/24 early observations per extra
notification. This does not qualify early notification for deployment.

An initial host run was interrupted to serialize the gate (interrupted.log.gz).
A later session stopped during gate, a negative boot and boot eight of
a campaign. See gate-interrupted.log.gz, missing-interrupted.log.gz
and partial-series.tar.gz. Those seven finished launches do not
contribute to the new campaign. Each interrupted run started over.

Historical replay of ../trace-status-reply/series reproduced the expected
incomplete functional series, identical ipc.json and identical timings.json
after removing the replay flag. The historical profiles retain bounds.

## Full campaign

    timeout -k 30 4800 taskset -c 20-23 make qualification-trace-paired
    export AOS_TRACE_REPLAY=$(mktemp -d)
    p=docs/qualification/dec25/trace-intervals/series
    for i in $(seq 1 30)
    do
        gzip -dc "$p/$i.log.gz" >"$AOS_TRACE_REPLAY/$i.log"
        cp "$p/$i.rc" "$AOS_TRACE_REPLAY/"
    done
    make qualification-trace-paired
    unset AOS_TRACE_REPLAY

Both Make commands exited 2. The [30-boot results](series/timings.json)
show 24 complete boots, 12 direct passes, 13 batch passes, 12 combined
passes and seven passing all six costs. The 30 launch identities were
consistent. Replay reproduced timings after excluding the replay flag
and matched all nine auxiliary analysis reports byte for byte.

Of the 24 complete launches, six missed direct p99. In every such
boot, 10 times the traced IPC p99 alone was already at least 11 times
the plain total p99. Nine missed direct median rate. In two, 19 times
the traced IPC median was already at least 20 times the plain total
median. This optimistic comparison removes all post-return time with
observed intervals held fixed. It cannot predict rescheduling, and
does not imply seven median misses can be fixed by faster copying.

All six timeouts were in even generations. A plain batch intervened
between direct publication and the traced batch. In each case the
deadline had expired before the final signal. Optimizing delivery
after that point alone cannot recover these observed intervals.
See [cutoffs](series/cutoffs.json) for exact guest ticks.

|Boot|Generation|Age at traced batch start (ms)|Age at finish (ms)|
|---|---:|---:|---:|
|10|96|901.53|1252.03|
|13|14|628.58|1147.59|
|16|38|811.90|1063.79|
|18|90|554.19|1348.12|
|19|32|699.23|1200.54|
|29|72|798.27|1152.29|

The gate on CPUs 16–19 (gate2) failed test-serial-rx at generation
66 with 62,612,683 ticks against the strict 62,500,000 limit.

A full retry with taskset -c 0,2,4,6,8,10,12,14 make gate
QEMU_TEST_TIMEOUT=300 passed 47 board checks, including two-guest
routing and durable reconciliation (gate3 and vnet.tar.gz). Both
attempts used the same guest timing limits. The retry does not
resolve the deadline failures. All results here are emulator evidence.

# Scheduling during paired trace publication

[Acceptance](../../acceptance.md#scheduler-observations-during-trace-pressure-492)
· [Issue 492](https://github.com/jordanhubbard/agentos/issues/492)
· [Earlier timing breakdown](../trace-phases/README.md)

## Scheduler events

The [test patch](probe.patch) brackets each of the two individual
requests and each of the two batches with a pair of AArch64 HINTs.
The [host plugin](probe.c) counts entries at four [PCs](symbols.txt)
in the [pinned kernel](kernel.sha256) between markers. The user-mode
producer never receives a scheduling capability or a kernel trace.
CSV columns give the interval type, tcbReleaseEnqueue, idle WFI,
c_handle_interrupt and endTimeslice counts, in execution order.
The plugin observes no register values, thread identities or buffers.
Its address matches are diagnostic and could be spoofed by an untrusted
image. Use only in a disposable private emulator. A plugin runs inside
QEMU with its host process rights.

All three boots passed the existing protocol checks. The [replay
test](../../../../xtask/tests/trace_scheduler.rs) joins execution order
to serial fields using generation parity. It requires the exact number
and type of intervals, bounded drain times and the counts below. Long
means at least 1,562,500 ticks at 62.5 MHz, half the 50 ms period.

|Boot and evidence|Long individual plain / traced|Long batches plain / traced|Short individual with enqueue plain / traced|
|---|---:|---:|---:|
|[1](1.txt) · [events](1.csv)|5 / 7|100 / 100|15 / 14|
|[2](2.txt) · [events](2.csv)|3 / 2|100 / 100|35 / 28|
|[3](3.txt) · [events](3.csv)|2 / 4|98 / 100|34 / 19|

All 23 long individual requests and 598 long batches coincided with
all four kernel paths. One of the two short batches also included
a release enqueue. A release event is insufficient to infer a long
wait. The counts are system wide and events immediately outside the
timed region can fall between markers. WFI counts do not measure
idle duration. QEMU instrumentation and output flushes perturb
timing, including the first boot's 101 ms plain batch median.
Use the [uninstrumented campaigns](../trace-paired/README.md) for cost.

## Reproduce the diagnostic

Use a disposable clone of 0680deddd6, the [lab environment](../../runbook.md)
and [qualification lock](../../dec23/guest-disk/qualification.lock) as
Cargo.lock. Use the evidence directory from this revision for PROOF.
The Linux host has QEMU 10.2.1 with plugins, GLib development headers,
a C compiler and pkg-config. The build verifies the
[upstream header](https://github.com/qemu/qemu/blob/v10.2.1/include/qemu/qemu-plugin.h)
and the SDK kernel. Altering the header failed the build as expected.
The plugin from Make matched the probe used in all three trials byte for byte.

```sh
set -eu
export SCHED_WORK=$(mktemp -d /var/tmp/scheduler.XXXXXX)
curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$SCHED_WORK/qemu-plugin.h"
# Run this build in the checkout containing the new Make target.
make qualification-trace-scheduler-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
# In the disposable baseline clone with the same SDK and environment
cd "$BASELINE"
git apply "$PROOF/probe.patch"
for i in 1 2 3
do
    export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"
    timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/$i.log" 2>&1
    test "$(wc -l <"$AOS_SCHED_OUT")" = 400
done
```

[Image hashes](build.sha256) identify the observed build and
[log hashes](logs.sha256) identify the complete logs behind the extracts.
Run `cargo test --locked --offline -p xtask --test trace_scheduler`
in the current checkout to verify the archived observations.
To analyze the three new runs, return to the current checkout with the
same SCHED_WORK and run `make qualification-trace-scheduler-replay`.
It creates [scheduler.json](scheduler.json) exclusively. The replay
refused a duplicate event stream and a swapped interval type.

## Refill capacity experiment

The seL4 [sporadic scheduling implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/sporadic.c#L214-L241)
can merge a refill into a delayed tail when the queue fills.
We tested whether spending the same CPU allowance in fewer fragments
improves paired cost. Reduced capacity can also delay progress.
These are disposable test configurations. No change applies to installed
images or to the control campaign.

Use a second disposable baseline checkout. Apply [the root build
flag](paired-root.patch) to expose the paired configuration in root.
Then apply [two](2.patch) or [eight](8.patch) extra slots, or neither
for maximum. A 1,024-byte scheduling context with a 128-byte core
and 16-byte refills allows 56 extra slots. All three participants keep
2 ms per 50 ms, the same context size, priorities and authority.
No QEMU plugin or HINT patch belongs in this checkout.

```sh
set -eu
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/paired-root.patch"
for slots in 2 8 max
do
    if test "$slots" != max
    then git apply "$PROOF/$slots.patch"
    fi
    for i in 1 2 3
    do
        timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/$slots-$i.log" 2>&1
    done
    if test "$slots" != max
    then git apply -R "$PROOF/$slots.patch"
    fi
done
```

All nine boots passed the functional checks, with the following cost
passes out of three. [Measurements and hashes](pilots.jsonl) retain the
plain and traced distributions, per-boot misses and image identity.
The runs used the same host as the long soak and overlapped other
compilation and QEMU work. The groups ran sequentially, so load and
ordering can confound comparisons.

|Extra refills|Individual|Batch|Combined|All limits|Worst request to drain|
|---|---:|---:|---:|---:|---:|
|2|2|2|2|2|410.560 ms|
|8|2|3|3|2|249.404 ms|
|56|1|2|2|0|352.282 ms|

Two slots produced a particularly large individual p99 change in the
first boot, from 22,276 to 2,483,292 ticks. Eight slots missed the
individual median rate limit in boot one (8.15% loss). Neither reduced
profile advanced to 30 boots. Retain the existing configuration. The
observations justify checking which participant exhausts its budget
before changing allocations. No gate threshold or deadline changed.

## Regression scope

[45 board verdicts](gate.txt) came from a successful `make gate`
on a separate copy of 0680deddd6 with the diagnostic build target and
initial archived replay tests. The gate did not apply the disposable
image patches or exercise the later ownership arbiter changes. The
final replay target and its added negative cases ran separately.

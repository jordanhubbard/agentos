# Requester budget at accepted IPC and return

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Pilots](criteria.txt) · [Diagnostic criteria](probe-criteria.txt) ·
[Replay](replay.log.gz)

Base 5dae9a46. Arm virt, QEMU 10.2.1, single Cortex-A57 TCG vCPU,
2 GiB, Microkit 2.3.1-agentos-e60776ac-cr2 release on shared
i9-14900KF Linux. The [previous sample](../trace-resident/README.md)
found 23 long direct IPC intervals with requester queue entries. It
did not say when queueing occurred relative to the actual reply or
how much time remained at final Call acceptance after retries.

## Decision

Keep the ordinary 2 ms per 50 ms, 56 extra refills per role.
[Wide](wide.patch.gz) changes only the pressure requester to 8 ms
per 200 ms with 56 extra refills. [Scaled](scaled.patch.gz) adds
3 KiB for a 4 KiB requester scheduling context and 248 extra refills.
All keep 4% nominal CPU per role. Larger bursts can also mean longer
stalls. Priority, status frames, pressure, authority, one-second
cutoff and trace semantics are unchanged. Each new schedule reports
the three budget and period pairs followed by priorities in the
existing post-bind record. The preceding line gives counts and flags.

All nine uninstrumented boots passed functional checks. No boot
met every cost limit. Scaled met the direct limits in three of three
but the batch p99 missed twice and median rate missed twice. Each
cell gives median rate loss / p99 increase in percent from guest
counter ticks. Limits remain strictly below 5 / 10.

|Launch|Direct|Batch|Combined|
|---|---|---|---|
|[normal-1](normal-1.log.gz)|12.91 / 3.97|47.24 / 50.03|25.43 / 50.58|
|[normal-2](normal-2.log.gz)|2.49 / 0.6|2.93 / 25.4|2.98 / 25.37|
|[normal-3](normal-3.log.gz)|8.21 / 2.4|2.18 / 41.4|4.83 / 41.39|
|[wide-1](wide-1.log.gz)|7.51 / -93.78|11.5 / 47.65|14.34 / 46.99|
|[wide-2](wide-2.log.gz)|0.63 / 4.62|2.33 / 46|2.47 / 20.25|
|[wide-3](wide-3.log.gz)|-14.37 / -4.7|31.68 / 68.14|31.7 / 68.07|
|[scaled-1](scaled-1.log.gz)|-1.94 / -1.08|0.83 / 25.3|0.59 / 25.07|
|[scaled-2](scaled-2.log.gz)|-3.72 / 2.49|40.53 / 48.23|46.97 / 45.34|
|[scaled-3](scaled-3.log.gz)|-3.96 / -0.27|32.47 / 1.5|31.99 / 1.43|

## Instrumented comparison

Nine separate boots. Each row summarizes 600 direct STATUS windows.
Retry counts are calls with at least one retry. Long means 25 ms or
longer. A long IPC interval can span several shorter components.

|Profile|Calls retried|Long retry span|Long middle|Long return|Long IPC|Any queue after transfer|
|---|---:|---:|---:|---:|---:|---:|
|Normal|112|15|3|9|29|39|
|Wide|64|10|1|6|19|28|
|Scaled|101|9|2|6|17|25|

The [observer](probe.c) preserves the [prior 20 CSV fields](../trace-resident/README.md).
Fields 21–22 are the head refill and consumed ticks at the final
accepted requester comparison. Fields 23–25 count requester entries
into the release queue before acceptance, from acceptance to the
matched transfer, and from transfer to the end marker. They sum to
field 5. The marker is at the pinned transfer instruction before the
entire kernel reply path completes. The final queue bin includes
time after user return until the direct end marker.

The [reader](../../../../xtask/src/qualification/trace_admission.rs)
checks the final remaining ticks against the kernel minimum of 1250,
consistency with the first comparison on single attempts, queue sums
and both elapsed guest intervals. It verifies the new receipts before
normalizing only those lines for the existing schedule, authority
and pressure checks. An earlier [partial replay](partial.log.gz)
rejected missing observer inputs.

|Head minus consumed at accepted Call|Calls|Long returns|Long returns with queue after transfer|
|---|---:|---:|---:|
|20 to under 40 µs|259|12|12|
|40 to under 80 µs|294|8|8|
|At least 80 µs|1247|1|1|

All 21 long returns coincided with a queue entry after the matching
transfer. Twenty occurred with fewer than 5000 head ticks remaining.
This head is only the current refill, not a measurement of all pending
budget. Queue entries indicate coincidence, not the duration of a
particular wait. The host callbacks also perturb execution. These
measurements justify testing a wider simulator admission margin.
They do not qualify another scheduling profile.

## Reproduction

Use `make qualification-trace-admission-replay` on this revision.
For new measurements use three private trees at the base revision.
Leave normal unchanged. For wide and scaled apply the respective
patch with `gzip -dc "$PROOF/$profile.patch.gz" | patch -p1`.
Set PROOF to this evidence directory and export SCHED_WORK pointing
at a fresh directory with the [pinned header](../../dec24/trace-scheduler/README.md).
For each series run normal-1, wide-1, scaled-1, scaled-2, normal-2,
wide-2, wide-3, scaled-3, normal-3 in that order. Set tag to the run
name. Run each command in the matching tree.

    base="$SCHED_WORK/$tag"
    export AOS_SCHED_OUT="$base.csv"
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$base.log" 2>&1 || rc=$?
    echo "$rc" >"$base.rc"
    gzip -nc "$base.log" >"$base.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$base.sha256"
    test "$rc" = 0

For the second series apply the marker patch below once in each
already prepared tree. Build the probe once. Export both settings
for all launches. Prefix each tag with observe- before setting base.

    gzip -dc "$PROOF/../trace-resident/observer.patch.gz" | patch -p1
    make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN
    export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" AOS_LAB_RAM=lazy

Run the replay target with SCHED_WORK still exported from the updated
tree. The [earlier residency replay](regression.log.gz) also matched.

The same target checks [nine rebuilt kernel pilots](wcet/README.md).
For new captures also populate SCHED_WORK/wcet as described there.
The [altered queue](queued.log.gz) and [mislabeled scale](scale.log.gz)
negative replays both failed. For the first, change the last field
of the first observe-normal-1.csv row to 4294967295 in a private
copy. For the second, restore that file and substitute scale 2 in
wcet/4.json. Run the replay target against each copy.

[Cargo tests](final-xtask.log.gz) passed 592, ignored 17. The
dedicated admission and residency replays invoke ignored tests
explicitly. [make test-host](final-host.log.gz) passed with optional
RemoteOS SDL skipped. The OS gate was not rerun for the host-only
changes. No modified image was promoted into the ordinary campaign.

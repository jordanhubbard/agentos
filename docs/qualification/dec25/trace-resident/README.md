# Host RAM allocation and seL4 direct IPC delays

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay](replay.log.gz)

**Keep default RAM allocation.** None of three preallocated launches
passed every cost. All six matched boots passed functional checks.
Only one of the 26 long IPC intervals on separate instrumented boots
coincided with a host page fault on the vCPU thread.

## Matched pilots

Base 7465f9f8, QEMU 10.2.1 Arm virt, one Cortex-A57 TCG vCPU, 2 GiB,
Microkit 2.3.1-agentos-e60776ac-cr2 release, shared Linux i9-14900KF.
The [first pilots](unmatched.jsonl) used separate build directories
with [preallocation](pre.patch.gz) or default backing. All six
completed and missed costs. Both loader and system image hashes
differed between profiles. Discard that comparison. The second
experiment uses a single build location with a runtime switch.
All six share both hashes. No probe was attached.

Median rate loss / p99 increase, percent. Each scope must stay below
5 / 10. The pressure image still uses 100 generations, the full serial
frames, the original deadline and 2 ms per 50 ms for each role.

|Launch|Direct|Batch|Combined|
|---|---|---|---|
|[lazy 1](matched-lazy-1.log.gz)|6.10 / 5.96|14.18 / 48.98|13.24 / 49.02|
|[pre 1](matched-pre-1.log.gz)|6.80 / 4.07|1.16 / 19.08|1.34 / 20.85|
|[pre 2](matched-pre-2.log.gz)|2.28 / −0.57|1.83 / 19.59|1.78 / 19.54|
|[lazy 2](matched-lazy-2.log.gz)|28.84 / 4.97|3.18 / 48.62|18.26 / 41.66|
|[lazy 3](matched-lazy-3.log.gz)|−11.17 / −1.86|2.73 / 0.25|2.93 / 0.31|
|[pre 3](matched-pre-3.log.gz)|−14.69 / 7.03|48.53 / 2.86|48.46 / 2.91|

## Direct observation

A separate six boots shared another loader and image pair. The
[observer](probe.c) extends the [service budget
probe](../../dec24/trace-service-budget/README.md). The first 15
CSV fields keep the verified transfer layout. The next four give
vCPU thread minor faults, major faults, voluntary and involuntary
context switches during the direct window from Linux getrusage.
Field 20 counts intervening replies from serial to a different
recipient after Call acceptance and before the matched transfer.
Service queue counts span the window. Reply checks and retries
describe only the matched reply. The middle interval retains other
client time. No message data, absolute times or addresses in CSV.

The [reader](../../../../xtask/src/qualification/trace_residency.rs)
reconciles five spans to the direct IPC interval, then checks all six
against the total. It checks order, schedule, status, pressure, authority,
reported costs and image consistency. Long means at least 1,562,500
guest ticks (25 ms), a diagnostic cutoff. Of 1,200 direct observations,
26 had long IPC. Six plain and 13 traced occurred with default backing,
two plain and five traced with preallocation. Classification uses the
first long component of IPC. The older phases vector independently
classifies full durations including work after return.

|Long IPC component|Calls|Requester queued|Driver queued|Other reply|Fault|
|---|---:|---:|---:|---:|---:|
|Call retries|14|14|0|0|1|
|Accepted Call to first check of matched ReplyRecv|3|0|3|3|0|
|Accepted ReplyRecv to requester timestamp|9|9|0|0|0|

All three middle delays occurred during generation one. The observer
does not identify other clients. All 26 long windows included a voluntary
host switch. So did many short windows. There were no major faults.
Counter changes cannot apportion time or establish causality. Callbacks
perturb execution and exclude other host threads. No physical or
aggregate cost inference follows. The main remaining delay in this
experiment coincided with requester queueing, including after an
accepted reply.

## Failures and checks

The [initial observer](first.c.gz) assumed the next driver reply
would always belong to the requester. It [stopped](first.stderr)
before completing a row. [Additional checks](second.c.gz) ran two
boots then [identified another recipient](second.stderr) in window 1.
Those runs are separate from the six complete captures. The revised
probe keeps checking until the correct transfer and requires it before
the end marker. Four intervening replies were observed. The
[linked parent](parent.dis.gz) supplies end, elapsed and return
registers at the marker. Only use this privileged observer with the
pinned disposable test image.

An [incomplete replay](partial.log.gz) failed on missing observer inputs.
The ordinary reader now excludes any launcher line marked
`[xtask:test] lab `, including the RAM mode. This cannot detect a
launcher hiding the change. [Replaying](offline.log.gz) the prior
[30 ordinary boots](../trace-refill-balance/series) reproduced timing
and auxiliary reports excluding result and replay metadata and still
failed costs. No target change or new 30-boot claim.

## Reproduction

Run `make qualification-trace-residency-replay` on this revision.
To acquire new evidence, use two disposable copies of 7465f9f8. Set
PROOF to this directory's absolute path and SCHED_WORK to a new
absolute directory shared by the two acquisitions. Supply the
[pinned header](../../dec24/trace-scheduler/README.md) in SCHED_WORK.
Export both variables. Use group=matched for the first tree and
group=observe for the other. Run each sequence serially. Other jobs
including host checks shared the machine.

    if test "$group" = observe
    then
        gzip -dc "$PROOF/observer.patch.gz" | patch -p1
        make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN
        export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
    else
        gzip -dc "$PROOF/matched.patch.gz" | patch -p1
    fi
    for id in lazy-1 pre-1 pre-2 lazy-2 lazy-3 pre-3
    do
        base="$SCHED_WORK/$group-$id"
        export AOS_LAB_RAM="${id%-*}" AOS_SCHED_OUT="$base.csv"
        rc=0
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$base.log" 2>&1 || rc=$?
        echo "$rc" >"$base.rc"
        gzip -nc "$base.log" >"$base.log.gz"
        test "$rc" = 0 || exit 1
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$base.sha256"
    done

Repeat the replay target on this revision with SCHED_WORK exported.

On the updated host reader, [cargo test --offline --locked -p xtask](final-xtask.log.gz)
passed 591 tests with 16 ignored. The dedicated replay above invokes
the ignored residency test explicitly. [make test-host](final-host.log.gz)
passed with optional RemoteOS SDL skipped. The OS gate was not rerun
for this host-only change.

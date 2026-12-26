# Repeated seL4 handler entries during serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Rust replay](../../../../xtask/src/qualification/trace_syscalls.rs)

## Measurement boundary

The [previous counter measurements](../trace-roundtrip/README.md)
place most of the time in long calls on either side of service work.
These additional QEMU observers measure host CLOCK_MONOTONIC between
instruction callbacks, including preemption, idle and the observer
itself. Do not combine their durations with guest ticks. Long here
means at least 25 ms of host wall time between the two requester
markers surrounding one batch status call. All observations are
single-vCPU Cortex-A57 TCG with the release SDK v0.8.0 Arm virt kernel.
No hardware or formal result follows.

The [first patch](observer.patch) uses [root markers](bind.patch) and
the [existing release queue probe](../trace-wait/README.md) to follow
enqueue, wake, switch and idle. It also records Call and ReplyRecv
handler entry and kernel ERET instructions. Multiple handler entries
in one window are ambiguous. Earlier counts of windows with extra
events cannot establish which thread generated them.

The [second probe](roles.patch) reads x7 and x6 immediately after the
pinned kernel loads ksCurThread in the Call and ReplyRecv handlers.
It associates returns with the target TCB in x0 on the generic restore
path and x19 on the two fast restore paths. See [addresses and
versions](sites.txt). Only role numbers and times leave the observer.
Root identifies requester 1, serial 2 and collector 3. Other threads
share 4. Zero marks an event without role attribution. The trusted
QEMU plugin has administrative access. Use a credential-free disposable
lab. The probe adds no runtime grants or serial payload fields.

The replay orders these seven intervals for long calls. Each boundary
refers to instruction entry. A repeated handler entry need not mean
that an application request was delivered more than once.

1. Start marker to first requester Call entry.
2. First to last requester Call entry.
3. Last requester Call entry to first serial ERET after it.
4. That ERET to first serial ReplyRecv entry.
5. First to last serial ReplyRecv entry.
6. Last serial ReplyRecv entry to first requester ERET after it.
7. That ERET to the requester's return marker.

For untagged data only one Call and one ReplyRecv are allowed for
this breakdown. An intervening ERET need not resume the expected role,
so use tagged data for attribution. The longest fully matched release
wait is counted separately if at least 25 ms. A wait can overlap any
of the seven intervals and cannot be added to them.

## Longer requester reservation

[The burst trial](burst.patch) doubles only the requester reservation
to 4 ms every 100 ms. This keeps a nominal 4% share but allows longer
uninterrupted work and longer waits. The trial changes the expected
schedule receipt to the new exact values. Serial and collector retain
2 ms per 50 ms. The release verifier rejects this profile. No observer
or extra counter reads run in these three boots.

All three boots passed protocol checks and the one-second deadline.
None passed all cost checks. [Raw costs](data.jsonl) use the guest
counter. Each cell gives median rate loss / p99 increase in percent.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[1](burst-1.log.gz)|2.20 / 148.27|15.78 / 85.00|12.44 / 85.07|
|[2](burst-2.log.gz)|1.28 / 4.60|1.52 / 29.86|1.21 / 29.85|
|[3](burst-3.log.gz)|2.19 / −30.14|11.84 / 57.41|13.77 / 53.23|

Retain the original scheduler. No 30-boot candidate or aggregate
performance claim follows from these trials.

## Results

Each row covers 12,800 windows. The last four columns count long
windows. Wait columns identify the role with the longest matched wait.
[Full counts](summary.json) include the dominant interval histogram in
the order above. For the untagged observations 478/559 legacy, 270/294
compact and 24/132 caller-funded long windows were ambiguous.

|Tagged recording|Long|Requester wait|Serial wait|Repeated Call|Repeated ReplyRecv|
|---|---:|---:|---:|---:|---:|
|[same-legacy](same-legacy.csv.gz)|295|274|21|249|18|
|[same-compact](same-compact.csv.gz)|244|240|4|227|3|
|[same-passive](same-passive.csv.gz)|139|64|75|0|0|
|[role-legacy](role-legacy.csv.gz)|328|309|19|271|13|
|[large-compact](large-compact.csv.gz)|304|298|6|276|4|
|[role-passive](role-passive.csv.gz)|235|118|117|0|0|

In the same-image active runs, the span from first to last requester
Call entry dominated 236/295 and 224/244 long windows. That span
includes time off CPU. In same-passive, the serial return to ReplyRecv
span dominated 75 and the final requester interval dominated 64.
Eliminating repeated entries alone therefore leaves long waits.
These observations establish neither a kernel defect nor the cause of
the difference in tracing cost.

The [initial comparison](mismatch.log) failed image identity across
two build directories despite matching tracked inputs. Only same-*
matches both loader and board hashes of its untagged counterpart.
Keep the second build separate. Its [compact recording](role-compact.log.gz)
ended with Make status 2 and QEMU status 81. [Line 166](role-compact.stderr)
rejects a full 512-event buffer in the patched probe. Replay rejects
the partial CSV. [Retry](large-compact.log.gz) used 32,768 slots and
the same two image digests as the failed run.

## Reproduction

Use disposable checkouts of e79abe7ff0 with the [paired setup](../trace-paired/README.md#procedures),
[Cargo.lock](../trace-capacity/qualification.lock), SDK and
[pinned plugin header](../trace-scheduler/header.sha256). Set PROOF to
this absolute evidence directory. Set SCHED_WORK to a fresh workspace
with qemu-plugin.h per probe and export SEL4_SDK and SCHED_WORK.
See [sites](sites.txt) before using these addresses. Different kernel
builds require rechecking every register and instruction.

```sh
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_PAIRED AOS_TRACE_BATCH AOS_SCHED_PROBE AOS_SCHED_OUT
# In separate clean trees with PROBE set to observer or roles
git apply "$PROOF/$PROBE.patch"
make -f mk/qualification.mk qualification-trace-wait-probe
# For the large roles retry only
make -f mk/qualification.mk qualification-trace-wait-batch-probe
```

For each PROFILE in legacy, compact and passive apply these two patches
once in a separate clean guest build tree. Run the last three lines
first for observer and then roles with their corresponding SCHED_WORK
and unique NAME. Keep compiled images in place. For the independent
roles runs use CPUs 20-23 in the second tree.

```sh
git apply "$PROOF/$PROFILE.patch"
git apply "$PROOF/bind.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
export AOS_SCHED_OUT="$SCHED_WORK/$NAME.csv"
timeout -k 20 540 taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300
```

For the reservation experiment start clean with the same variables
unset. Apply only burst.patch and run the last command three times on
CPUs 4-7. Capture stdout, stderr, exit status and CSV when enabled.
See base.gz, role.gz and burst.gz for source manifests. The matching
.log.gz and .rc files retain output and status per boot.

On the current revision run
`cargo test --locked --offline -p xtask --lib trace_series::calls::syscalls`
with the pinned lockfile to replay stored evidence. New boots need new
counts. The exact summary assertion protects the archived observations.

[make test-host](host.log.gz) passed. [Full xtask regression](xtask.log.gz) passed 498 with 10 ignored on [these sources](host.gz). No production OS changes or new OS gate claim.

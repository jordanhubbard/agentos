# Requester budget at serial IPC entry

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source IDs](base.gz) ·
[Replay](../../../../xtask/src/qualification/trace_budget.rs)

## What the kernel observed

The earlier [wait analysis](../trace-preempt/README.md) identified
requester release waits. It could not say whether a request was
already short of time at kernel entry. With the original refill settings,
105 of 600 instrumented direct calls retried. Seven of those lasted
at least 25 ms. After [limiting only the requester](requester.patch)
to zero **extra** refills, 7 of 600 retried and all seven lasted at
least 25 ms. Reducing retries mostly removed short waits. It did
little for the number of long waits in these recordings.

|Log and registers|Calls retried|Long among retried|Long without retry|
|---|---:|---:|---:|
|[Original 1](entry-1.log.gz) [CSV](entry-1.csv)|38|2|1|
|[Original 2](entry-2.log.gz) [CSV](entry-2.csv)|37|3|1|
|[Original 3](entry-3.log.gz) [CSV](entry-3.csv)|30|2|0|
|[Limited 1](recheck-1.log.gz) [CSV](recheck-1.csv)|1|1|0|
|[Limited 2](recheck-2.log.gz) [CSV](recheck-2.csv)|2|2|0|
|[Limited 3](recheck-3.log.gz) [CSV](recheck-3.csv)|4|4|0|

Each boot contains 200 direct calls. All six passed the functional
checks. Original 1 window 41 had 32,386 ticks remaining and no
requester queue entry. Original 2 window 1 had 7,549 ticks remaining
and a requester queue entry. Neither needed a retry of the Call.
The probe cannot attribute the entire interval to kernel scheduling.
Host delays, service scheduling and observer overhead remain possible.
The 25 ms cutoff is diagnostic only.

## Register interpretation

Use the [pinned release ELF](../trace-scheduler/kernel.sha256) and
[disassembly](kernel.txt). See seL4's [refill model](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/include/kernel/sporadic.h)
and [syscall implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/api/syscall.c).
The [private patch](markers.patch) brackets requester setup and each
direct measurement. The [plugin](probe.c) matches x0 and x1 during
schedContext_bindTCB to the scheduling context and TCB. It checks
x7 after the current thread load in c_handle_fastpath_call and x5
and the syscall number at the slow path comparison. It counts
tcbReleaseEnqueue for that TCB only. No kernel address is exported.

At 0xffc001f2dc the kernel compares consumed ticks in x2 with the head
refill amount in x3. It branches to chargeBudget on overrun or fewer
than 1,250 ticks left (20 microseconds at 62.5 MHz). The probe verifies
the actual branch on every attempt, requires a nonzero domain remainder
and one accepted dispatch per window. These are head refill values at
the comparison after kernel entry. They do not give total time across
all pending refills. No claim about another kernel binary follows.

Each CSV row records ordinal, first head, first consumed ticks, attempts,
charge branches and requester release entries. [Recomputed bins](bins.jsonl)
give six counts each for plain then traced. The pairs are no retry
and no queue, no retry with queue, then retry. Each pair gives short
then long counts. The original workload runs traced first in odd
generations and plain first in even ones. Plugin events perturb timing.
Only uninstrumented pilots below assess performance.

## Pilots without markers or plugin

Each endpoint and the collector retained 2 ms per 50 ms and the
original priorities. Serial and collector retained 56 extra refills.
The private launcher checks the altered schedule receipt. Normal
qualification rejects that schedule. Cells give median rate loss /
p99 increase in percent from [guest measurements](data.jsonl).

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[single-1](single-1.log.gz)|7.40 / 39.61|2.38 / -0.15|2.40 / -2.03|
|[single-2](single-2.log.gz)|11.93 / 112.28|0.25 / 4.68|0.28 / 4.70|
|[single-3](single-3.log.gz)|1.93 / 42496.95|0.45 / 1.81|0.51 / 1.82|

All three passed function, authority, saturation, recovery and deadline
checks. All met batch and combined costs. None met direct p99. The first
two also missed the direct rate limit. Keep the ordinary scheduler,
the direct requirement and the 30-boot gate. Fewer short retries alone
cannot justify adopting the change.

## Reproduction

Use a private Linux checkout of 413517e3 with the [paired lab](../trace-paired/README.md#procedures),
SDK 0.8.0 release, QEMU 10.2.1 Arm virt TCG, one Cortex-A57 and CPUs
4–7. Use [the pinned header](../trace-scheduler/README.md) in a fresh
private SCHED_WORK. Set PROOF to this evidence directory on the later
revision. The observer runs with full host emulator authority. Use
only disposable guests. The Make rule verifies kernel and header hashes.

```sh
set -eu
export SCHED_WORK
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c"
git apply "$PROOF/markers.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for profile in entry recheck single
do
    case "$profile" in
        recheck)
            git apply -R "$PROOF/markers.patch"
            git apply "$PROOF/requester.patch"
            git apply "$PROOF/markers.patch" ;;
        single)
            git apply -R "$PROOF/markers.patch"
            unset AOS_SCHED_PROBE AOS_SCHED_OUT ;;
    esac
    for i in 1 2 3
    do
        id="$profile-$i"
        if test "$profile" != single; then export AOS_SCHED_OUT="$SCHED_WORK/$id.csv"; fi
        rc=0
        timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
        echo "$rc" >"$id.rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    done
done
git apply -R "$PROOF/requester.patch"
```

On the evidence revision run
`cargo test --locked --offline -p xtask --lib trace_series::calls::budget`.
The [tests](replay.log) join 1,200 observations to actual guest timings,
check one image per group, schedule markers, outcomes, diagnostic
exclusion and timing summaries. Boundary cases check the exact 1,250
tick minimum, subtraction underflow, malformed and missing rows.

[make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 523 tests with ten ignored on the [host sources](host.gz).

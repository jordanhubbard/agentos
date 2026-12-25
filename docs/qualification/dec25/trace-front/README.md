# Pool exhaustion and the next serial Call

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Reader](../../../../xtask/src/qualification/trace_pressure_entry.rs)

## Decision

Keep the existing allocation order. All three reservation-first pilots
passed the protocol but only the second met all cost limits. Each cell
shows median rate loss / p99 increase in percent. Limits remain
strictly below 5 / 10. No observer ran during these three boots.

|Pilot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|−0.81 / 1021.38|1.62 / 1.34|2.69 / 41.83|
|[2](paired-2.log.gz)|3.96 / −97.64|−0.22 / −0.74|−0.98 / −0.63|
|[3](paired-3.log.gz)|−1.61 / −2.23|−0.04 / 32.10|−0.13 / 31.38|

## Setup budget results

Six additional instrumented boots completed 100 generations each.
Setup runs through the start of the first timed Call. It includes
creation, pressure checks, preemption and first-generation probes.
The group interval is part of setup. The two retry counts are
numbers of calls that retried at least once, by position within a
generation. They are independent of the alternating trace order.

|Log and counters|Setup ticks|Group ticks|Group comparisons|First / second retries|
|---|---:|---:|---:|---:|
|[Original 1](base-1.log.gz) [CSV](base-1.csv.gz)|577856127|545931|123|18 / 21|
|[Original 2](base-2.log.gz) [CSV](base-2.csv.gz)|423725343|429406|136|15 / 25|
|[Original 3](base-3.log.gz) [CSV](base-3.csv.gz)|394376181|5930894|136|16 / 18|
|[Early 1](early-1.log.gz) [CSV](early-1.csv.gz)|777510145|621975944|3815|21 / 15|
|[Early 2](early-2.log.gz) [CSV](early-2.csv.gz)|564271052|424921417|3595|19 / 26|
|[Early 3](early-3.log.gz) [CSV](early-3.csv.gz)|422585784|341061575|3168|12 / 25|

The group took at least 25 ms in 2/300 original generations and
261/300 early generations. It was the first retype in the latter.
The first timed Call retried 49 versus 52 times. After excluding each
boot's first generation, the final allocation check and first timed
Call had equal head amounts and nondecreasing use in 293/297 original
and 297/297 early pairs. Of these, 47 and 52 crossed below the minimum
budget. None of the original first-call retry intervals reached 25 ms,
while four second-call intervals did. With early allocation, three
first-call and two second-call retry intervals reached that mark.
These measurements support a budget shortfall at IPC entry but do
not isolate child creation as the cause of long waits. Host load and
observer effects prevent a controlled hardware timing comparison.

[Archived replay](replay.log) checks all 1,200 direct calls and
rejects invalid setup order and impossible accepted budgets.
[External replay](new.log) reproduced the rows. The [batch](batch-budget.log),
[final reply](batch-end.log) and [donor](donor.log) Make replays passed.

## Experiment

The original parent builds and starts the child, allocates 60
untyped chunks of 16 KiB and requires the next allocation to fail.
The [candidate](front.patch) reserves the 60 chunks in the same
1 MiB pool before provisioning the child in the remaining 64 KiB.
The child still runs before the final single-chunk refusal and the
timed serial calls. Both variants require the same 61st destination
slot to be empty and test for seL4_NotEnoughMemory, then revoke the
pool after the pressure run and check both ends of the allocation.
The order changes which physical portion of the pool backs the child
and which retype first encounters the reused pool. It also changes
when child activity overlaps with parent work. No extra wait, new
resource grant, clock adjustment or notification was introduced.

The [probe](probe.c) extends the [matched direct IPC observation](../../dec24/trace-service-budget/README.md).
The [original](base.patch) and [reservation-first](early.patch)
instrumented programs mark generation entry after initializing the
ledger, the group retype and the final single-object attempt.
Register x9 holds the guest counter at HINTs 102 through 106.
HINTs 96–101 retain the direct measurement and binding roles. At
the end of a direct call x8, x25 and x26 hold the end, elapsed and
return samples. The plugin checks requester and serial identities
and ordered time bounds. Its kernel and header are pinned in
[build.log](build.log). Keep this privileged observer confined to
disposable VMs. Its callbacks and extra reads can change scheduling.

The first 15 CSV columns retain the direct IPC format. Odd rows
append generation setup ticks through first timed Call start,
then six values each for the group and refusal. These are offset
from generation entry, duration, requester budget comparisons,
comparisons short of budget, last refill head amount and last
consumption reading. The [kernel comparison](../../dec24/trace-budget/kernel.txt)
requires 1,250 ticks left for dispatch. It can execute multiple
times within one Retype. Elapsed ticks include scheduling. A short
budget is different from the deliberate memory allocation refusal.

Compare the final accepted check before refusal with the first
direct Call check. Exclude generation one for this comparison
because channel opening and negative probes intervene. Count a
crossing only for equal head amounts and nondecreasing consumption,
with less than 1,250 ticks left on Call. Equal amounts cannot
establish refill identity. This comparison alone cannot establish
the CPU time spent on a particular operation.

## Reproduction

Use a disposable checkout of 4901bd9b with the [paired setup](../../dec24/trace-paired/README.md)
and [pinned plugin header](../../dec24/trace-scheduler/README.md).
Export SEL4_SDK, a fresh private absolute SCHED_WORK containing
qemu-plugin.h and PROOF pointing to this evidence. Arm virt, one
Cortex-A57, QEMU 10.2.1 TCG, Microkit 2.3.1-agentos-e60776ac-cr2,
62.5 MHz counter. [Pilot sources](pilot.gz) list the actual object IDs.

```sh
set -eu
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN
for run in paired-1 paired-2 paired-3 base-1 early-1 early-2 base-2 base-3 early-3; do
    id="$SCHED_WORK/$run"
    case "$run" in
        paired-*) patch=front ;;
        *) patch=${run%-*}
           export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" AOS_SCHED_OUT="$id.csv" ;;
    esac
    git apply "$PROOF/$patch.patch"
    rc=0
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    gzip -nc "$id.log" >"$id.log.gz"
    if test -f "$id.csv"; then gzip -nc "$id.csv" >"$id.csv.gz"; fi
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    git apply -R "$PROOF/$patch.patch"
    test "$rc" = 0
done
```

The original three pilot launches kept front.patch applied between
boots. Run the following on the clean reader revision. Set SCHED_WORK
to the completed captures or this receipt for replay.

```sh
make qualification-trace-pressure-entry-replay
cargo test --locked --offline -p xtask --lib pressure_entry_replay -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

On the [retained sources](host.gz), [make test-host](host.log.gz)
passed. [xtask](xtask.log.gz) passed 540 tests with 14 ignored.
The four external replay tests ran separately through Make.

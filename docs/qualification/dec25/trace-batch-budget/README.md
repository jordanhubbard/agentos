# Matched serial transfers inside 64-call batches

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_batch_budget.rs)

## Results

All six instrumented boots passed functional checks. Each profile
covered 38,400 matched transfers across 600 batches. The [reader](replay.log)
reconciled all 1,200 windows exactly and rejected the lab marker for
ordinary timing qualification. No production schedule change follows.

|Profile and mode|Calls with requester retry|Calls with service retry|Batches with a long interval|Long intervals in phases 1–5|
|---|---:|---:|---:|---|
|Original plain|1,722|204|206/300|87, 264, 34, 50, 1|
|Original traced|2,009|67|219/300|108, 301, 12, 20, 32|
|Limited plain|218|91|204/300|61, 214, 29, 70, 1|
|Limited traced|222|40|220/300|82, 218, 19, 32, 34|

Long means at least 25 ms for one interval, independent of the
release limits. Multiple long intervals can occur in a batch.
Reducing requester refills cut calls with requester retries from
3,731 to 440. Long requester retries fell from 565 to 432, while
long service retries rose from 70 to 102. Batches with any long
interval changed from 425 to 424. The [direct call observation](../../dec24/trace-budget/README.md)
that fewer retries need not eliminate long waits extends to this
sample of batches.

The gap before the next Call comparison is also significant. All
195 long gaps on the original schedule and 142 of 143 with limited
refills coincided with a requester queue entry in the same call
record. All 46 and 48 long middle intervals respectively coincided
with a service queue entry. The last phase showed a distinct
asymmetry. Across both profiles 66 traced batches and two plain
batches spent at least 25 ms there. Separating the scheduling delay
from publication and collector work in that interval requires
additional timing boundaries. Keep the ordinary cost gate open.

|Profile|Boot 1|Boot 2|Boot 3|
|---|---|---|---|
|Original|[Log](batch-1.log.gz) [CSV](batch-1.csv.gz)|[Log](batch-2.log.gz) [CSV](batch-2.csv.gz)|[Log](batch-3.log.gz) [CSV](batch-3.csv.gz)|
|Limited|[Log](limited-1.log.gz) [CSV](limited-1.csv.gz)|[Log](limited-2.log.gz) [CSV](limited-2.csv.gz)|[Log](limited-3.log.gz) [CSV](limited-3.csv.gz)|


## What the observer measures

The [previous probe](../../dec24/trace-service-budget/README.md)
identified transfers in single requests. The [batch probe](probe.c)
uses the same pinned MCS register sites for both TCB and scheduling
context bindings, budget comparisons and [reply transfer](../../dec24/trace-service-budget/transfer.txt).
The [private changes](markers.patch) expose the existing [start and
end samples](parent.txt) through x9 at HINT 96 and 97. Counter frequency
is 62.5 MHz. For each window the observer checks 64 accepted requester
Calls, 64 accepted serial ReplyRecv operations and matching source and
destination TCBs. The kernel comparison uses a 1,250 tick minimum.
The reader independently checks first-attempt budget against retry
counts and sums five intervals back to the guest's own batch duration.

1. From batch start or the previous accepted reply comparison to the first Call comparison.
2. First through accepted Call comparison, including any retries.
3. Accepted Call comparison through first ReplyRecv comparison.
4. First through accepted ReplyRecv comparison, including any retries.
5. Last accepted ReplyRecv comparison to batch end. This includes reply completion, final validation and any publication, notification and drain wait.

CSV call rows begin with window (1–200), call (1–64) and interval 1.
Each side then contributes first head amount, consumption, attempt
count, release queue entries and retry duration. Requester precedes
serial. Interval 3 ends the row. A row with call 0 closes the window
with interval 5. Queue entries are counted since the previous transfer
or window start. A queue entry accompanying a long interval cannot
establish its exact position within the call. Retry spans include time
off CPU, host delays and observer execution. The plugin has full VM
authority. Keep its register diagnostics outside tenant access. Neither
conditions nor timings qualify ordinary performance.

## Reproduction

Use [Arm paired setup](../../dec24/trace-paired/README.md) in a
disposable checkout of 033f108c with [pinned plugin header and kernel](../../dec24/trace-scheduler/README.md).
Use QEMU 10.2.1 TCG on one Cortex-A57. Export SEL4_SDK and an absolute
private SCHED_WORK containing qemu-plugin.h. Set PROOF to the absolute
directory of this receipt. The [original](pilot.gz) and [limited](limited.gz)
source lists record Git object IDs on top of that checkout. Each
configuration retains 2 ms per 50 ms for each of requester, serial and
collector, priorities 150/225/235, full pool pressure and the original
one-second deadlines. The [limited change](../../dec24/trace-budget/requester.patch)
sets only the requester extra refill count to zero.

```sh
set -eu
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c"
git apply "$PROOF/markers.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for profile in batch limited; do
  if test "$profile" = limited; then
    git apply "$PROOF/../../dec24/trace-budget/requester.patch"
  fi
  for n in 1 2 3; do
    id="$SCHED_WORK/$profile-$n"
    export AOS_SCHED_OUT="$id.csv"
    rc=0
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    gzip -nc "$id.log" >"$id.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    gzip -nc "$id.csv" >"$id.csv.gz"
    test "$rc" = 0
  done
done
```

Use the clean reader revision for these checks. The probe build target
performs the kernel and header checks and writes SCHED_WORK/probe.so.
Run it only when that output is unused. External replay reads batch-1
through batch-3 and limited-1 through limited-3 in SCHED_WORK, each
with .log.gz, .csv.gz and .rc. It reports two objects per boot, plain
then traced. Each p99 breakdown selects the second-largest batch with
ties in generation order. This ordering is diagnostic only.

```sh
make qualification-trace-batch-budget-probe
make qualification-trace-batch-budget-replay
cargo test --locked --offline -p xtask --lib matched_batch_transfers -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

The [first host run](initial/host.log.gz) stopped on Rust module
ordering. After formatting, [make test-host](host.log.gz) passed
and [xtask](xtask.log.gz) passed 537 tests with 11 ignored on the
[reader sources](host.gz). The ignored external replay ran separately
through [Make](new.log) and reproduced all archived totals from
copies in a private directory. Removing the final CSV row from
batch-1 [failed as expected](short.log). The [Make probe build](rebuild.log)
matched the [original plugin](plugin.sha256) byte for byte.

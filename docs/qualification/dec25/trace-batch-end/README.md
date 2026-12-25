# After the last serial reply

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Preflight](criteria.txt) · [Reader](../../../../xtask/src/qualification/trace_batch_end.rs)

## Decision and evidence

Keep the original 56 extra refills on each scheduling context.
The [pilot](serial.patch) set the serial service alone to zero
extra refills while keeping all three reservations at 2 ms every
50 ms. Pressure, permissions, one-second deadlines, priority order,
and interleaving were unchanged.

For each instrumented profile there were 300 plain and 300 traced
batches. Only one plain interval exceeded 25 ms, during reply return
in the limited profile. The following counts cover traced batches.
The last two columns distinguish a serial release queue entry during
Signal from one during the subsequent tail wait.

|Profile|Long reply|Long validation|Long append|Long Signal|Long tail|Serial queued during Signal then long tail|Serial queued during long tail|
|---|---:|---:|---:|---:|---:|---:|---:|
|Original|0|0|1|3|20|20|18|
|Serial limited|0|0|0|1|33|33|0|

Across both profiles 53 of the 56 traced batches with a serial
release entry during Signal had a long subsequent tail wait. None
of the remaining 544 did. Every long tail included a requester
release entry. None included a collector entry. Counting entries
only during tail polling would miss the association entirely on
the limited profile. This is an observed association. The observer
changes timing and a release can occur while another thread runs.

|Profile|Boot 1|Boot 2|Boot 3|
|---|---|---|---|
|Original|[Log](end-1.log.gz) [CSV](end-1.csv.gz)|[Log](end-2.log.gz) [CSV](end-2.csv.gz)|[Log](end-3.log.gz) [CSV](end-3.csv.gz)|
|Serial limited|[Log](low-1.log.gz) [CSV](low-1.csv.gz)|[Log](low-2.log.gz) [CSV](low-2.csv.gz)|[Log](low-3.log.gz) [CSV](low-3.csv.gz)|

All nine boots passed functional checks. The following three
serial-limited pilots ran without any diagnostic marker or observer
and still failed at least one scope each. Values are median rate
loss / p99 increase in percent. Limits remain strictly below 5 / 10.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](paired-1.log.gz)|4.49 / −0.40|47.53 / −0.38|47.48 / −0.14|
|[2](paired-2.log.gz)|9.10 / 49.99|1.51 / 0.38|1.55 / 0.41|
|[3](paired-3.log.gz)|12.51 / 44.28|0.69 / 0.40|1.60 / 0.34|

[Replay](replay.log) matched all six diagnostic boots and three
pilot timing reports. [External capture replay](new.log) produced
the same output rows. The [earlier batch replay](prior.log) passed.

## What is timed

The [earlier comparison](../trace-batch-budget/README.md) put 66
long traced intervals between the final accepted ReplyRecv comparison
and batch completion. The [observer extension](end.patch) retains
the original 64 transfer checks and also matches the log collector
TCB at binding. In the [linked caller](parent.txt) the last call
returns to user space before HINT 104. Two added clock reads separate
return from validation. The final three samples use the existing
timestamps for publication, Signal return and batch end. A long
interval means at least 1,562,500 ticks (25 ms). All measured time
includes interruptions, emulator stalls and observer overhead.

The observer writes each original transfer row unchanged. The
closing row starts with window, zero and total final interval. Five
groups follow. Each has elapsed ticks and release queue entry counts
for requester, serial and collector since the preceding marker.

1. Final accepted service comparison through requester return.
2. Reply validation and loop completion.
3. Append and signal accounting through the pre-Signal clock read.
4. Signal, which may include preemption and time running the collector.
5. Tail observation including any yields.

In plain batches the third group measures the final clock check
and the last two groups are all zero. The reader includes the check
in the last bin for plain windows. It checks ordering, exact sums,
schedule receipts, timing uniqueness, common images within each
profile, pressure, authority and reported measurements. Negative
cases alter a tick and inject a spurious plain wake. Queue counts
cover marker boundaries, not exact kernel residence time. Entries
between a clock read and its marker can land on the preceding side.
The plugin has full emulator authority. Only disposable isolated VMs
are suitable. No tenant gets scheduler data or additional capabilities.

## Reproduction

In a disposable checkout of bb09dec5 use the [paired setup](../../dec24/trace-paired/README.md)
with the [pinned header and kernel](../../dec24/trace-scheduler/README.md).
Set PROOF to the absolute path of this evidence and export an absolute
private SCHED_WORK with qemu-plugin.h. Arm virt TCG, one Cortex-A57,
Microkit 2.3.1-agentos-e60776ac-cr2, QEMU 10.2.1, 62.5 MHz clock.
Use a fresh directory for each campaign. A failed run should retain
the console, return code and any partial CSV. The [diagnostic](pilot.gz),
[serial-limited](low.gz) and [unobserved pilot](paired.gz) manifests
record the actual source object IDs.

```sh
set -eu
git apply "$PROOF/end.patch"
make qualification-trace-batch-budget-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for profile in end low paired; do
  if test "$profile" = low; then git apply "$PROOF/serial.patch"; fi
  if test "$profile" = paired; then
    git apply -R "$PROOF/end.patch"
    unset AOS_SCHED_PROBE AOS_SCHED_OUT
  fi
  for n in 1 2 3; do
    id="$SCHED_WORK/$profile-$n"
    if test "$profile" != paired; then export AOS_SCHED_OUT="$id.csv"; fi
    rc=0
    timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
    echo "$rc" >"$id.rc"
    gzip -nc "$id.log" >"$id.log.gz"
    if test -f "$id.csv"; then gzip -nc "$id.csv" >"$id.csv.gz"; fi
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    test "$rc" = 0
  done
done
```

On the clean reader revision, run the following. Set SCHED_WORK
to the archived evidence directory for a replay or to a fresh
campaign directory after the capture sequence above.

```sh
make qualification-trace-batch-end-replay
SCHED_WORK="$PROOF/../trace-batch-budget" make qualification-trace-batch-budget-replay
cargo test --locked --offline -p xtask --lib matched_batch_end -- --nocapture
taskset -c 24-31 make test-host
taskset -c 24-31 cargo test --locked --offline -p xtask
```

On the [retained sources](host.gz), [make test-host](host.log.gz)
passed and [xtask](xtask.log.gz) passed 538 tests with 12 ignored.
Both external replay tests ran separately through Make.

# Release waits during serial IPC

[Criteria](../../acceptance.md#release-queue-residence-during-individual-ipc-492) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Host authority](../../../TCB.md#test-only-scheduler-attribution)

The [median study](../trace-median/README.md) found two copy-only
tail misses with more than 2.82 million ticks through IPC return.
The [original scheduler probe](../trace-identity/README.md) counted
release queue entries, including many short ones. Here we match
enqueue to wake and record serial dispatch relative to IPC return.
The diagnostic uses a single AArch64 TCG vCPU on a private Linux
host running the separate soak. The plugin can change scheduling
and elapsed time. No cost or hardware qualification follows.

## What is observed

The [lab patch](markers.patch) marks the start of the direct call,
the point after its return timestamp and the point after the final
timestamp. [Root binding markers](../trace-identity/bind.patch)
identify three TCBs in the [host plugin](probe.c). It samples x1
at schedContext_bindTCB and x0 at entry to tcbReleaseEnqueue, at
awaken's call to tcbReleaseRemove and at switchToThread. It also
counts entry to idle WFI. The [instruction listing](entry.txt)
is specific to the [kernel](../trace-scheduler/kernel.sha256).
See [thread.c](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/thread.c#L728-L751)
for release dequeue. Each observation is a callback at instruction
entry. Dispatch to a thread does not imply that it has completed work.

Each CSV row contains the one-based request number, event, role and
nanoseconds since the start marker measured with host CLOCK_MONOTONIC.
Role 0 means a marker or idle event, 1 the requester, 2 serial, 3 the
collector and 4 any other thread. Never match different role-4 events
as one identity. We only pair a known role's enqueue and wake in the
same window. An unmatched serial wake may follow a pre-window enqueue.
The requester must be running at each marker. Buffer capacity is 512
events per request. Overflow fails the run. Host timestamps include
preemption of QEMU. The guest counter measures different boundaries.
Never subtract a host duration from guest ticks.

## Findings

The [reader](../../../../xtask/tests/trace_wait.rs) maps alternating
execution order to generation and mode. Each of 600 windows included
dispatch to serial and back to the requester before return. A long
request means at least 1,562,500 guest ticks at 62.5 MHz. A long wait
means at least 25,000,000 host ns between matching enqueue and wake.
The [report](report.json) lists both modes in each boot, all long
intervals and the exact direct p99 samples.

|Serial and callbacks|Long plain|Long traced|Long requester wait|Long serial wait|Long collector wait|
|---|---:|---:|---:|---:|---:|
|[1](1.txt) · [events](1.csv)|1|5|6|0|0|
|[2](2.txt) · [events](2.csv)|3|2|4|1|0|
|[3](3.txt) · [events](3.csv)|4|2|3|3|0|

All 17 long intervals contained idle entry and a long wait before
the return marker. Six requester waits ended before first dispatch
to serial. Seven other requester waits ended later. For example,
in boot 1 request 180 the requester waited 44.10 ms before serial
dispatch. In boot 2 request 167 the serial thread waited 48.16 ms
after first dispatch. Both roles can delay calls under pressure.
Idle entry alone gives no duration. These observations cannot
attribute a delay to tracing or identify a unique causal mechanism.

## Reproduce the queue observations

Use the [paired environment](../trace-paired/README.md#procedures)
at 323c388453 with the December 23 qualification lock in a disposable
checkout. Set PROOF to this archive, SCHED_WORK to an empty private
directory containing only the [pinned plugin header](../trace-scheduler/header.sha256)
and SEL4_SDK to the four-board SDK. Build the probe in the current
checkout. Set BASELINE to the disposable checkout. The plugin has
host process authority. Keep the lab separate from sensitive workloads.

```sh
set -eu
ulimit -c 0
export SCHED_WORK SEL4_SDK
make qualification-trace-wait-probe
(
  cd "$BASELINE"
  git apply "$PROOF/markers.patch" "$PROOF/../trace-scheduler/paired-root.patch" \
    "$PROOF/../trace-identity/bind.patch"
  sha256sum -c "$PROOF/code.sha256"
  export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
  for i in 1 2 3
  do
    export AOS_SCHED_OUT="$SCHED_WORK/$i.csv"
    timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$SCHED_WORK/$i.log" 2>&1
    test "$(grep -c ',finish,' "$SCHED_WORK/$i.csv")" = 200
    sha256sum _build/qemu_virt_aarch64/agentos.img
  done
)
make qualification-trace-wait-replay
cargo test --locked --offline -p xtask --test trace_wait
```

[Capture digests](capture.sha256) include full logs, CSVs, plugin
and common image. The checked-in transcripts start at the serial
header and end at PASS. The Rust test replays the archived observations
and checks rejections of altered markers, role, order, time, dispatch,
wake pairing and p99 identity. The Make replay command reads the three
full log and CSV pairs and creates report.json exclusively in SCHED_WORK.
It rejects duplicate inputs. Matching the host stream to a boot depends
on the trusted harness writing each pair together. Neither stream
authenticates the other.

## Scheduling trial

After the diagnostic, remove the plugin and all markers. In a second
clean disposable checkout at the same base revision, apply only
[the sporadic requester change](sporadic.patch). It sets
seL4_SchedContext_Sporadic for the paired requester while leaving
both service scheduling contexts alone. The [SDK kernel source](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/include/kernel/sporadic.h)
distinguishes the sporadic and constant-bandwidth rules for delaying
available refills. See also the [unblock check](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/sporadic.c#L357-L379).
The budget, period and maximum extra refill count stay unchanged.
This changes scheduling behavior even though the nominal share stays 4%.

A [first attempt](no-marker.patch) used the root's early UART helper
after direct access had ended. The [transcript](sporadic/no-marker.txt)
passed functional checks but had no configuration marker. Exclude its
[timing observations](sporadic/no-marker-costs.txt). The corrected
[build](sporadic/flags.txt) increments a private counter only after
successful configuration and reports it through the serial service
after measurement. Require exactly one marker per boot.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH AOS_TRACE_PAIRED
git apply "$PROOF/sporadic.patch"
sha256sum -c "$PROOF/sporadic/code.sha256"
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  test "$(grep -c 'paired requester sporadic SC configured' "$i.log")" = 1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep ' timing {' "$i.log"
done
```

|Serial|Costs|Individual rate loss|Individual p99 increase|Batch rate loss|Combined rate loss|Verdict|
|---|---|---:|---:|---:|---:|---|
|[1](sporadic/1.txt)|[1](sporadic/1.json)|7.49%|480.52%|5.36%|21.36%|Miss|
|[2](sporadic/2.txt)|[2](sporadic/2.json)|−10.40%|8.90%|2.96%|3.02%|Pass|
|[3](sporadic/3.txt)|[3](sporadic/3.json)|3.91%|1375.18%|35.49%|20.40%|Miss|

All three corrected boots used the [same image](sporadic/image.sha256)
and passed ordering, service semantics, loss, recovery and one-second
checks. Only the second met every cost limit. Keep the original
scheduling policy. The experiment cannot show that changing just the
requester protects serial response latency. No default target change.

The [host and policy checks](host.txt) and [xtask tests](xtask.txt)
passed. The ignored new-capture replay was also run explicitly.
The [replay checks](replay.txt) matched the report and refused
both a duplicate event stream and an existing output. The earlier
[default gate](../trace-rank/gate.txt) covers neither lab patch.

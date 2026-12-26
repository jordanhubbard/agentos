# Sharing a log notification (#492)

## Boundary and protocol

The [control](../../trace-batch.md) signals after each direct reply and
again after the batch. Its direct measurement includes the signal.
The new opt-in AArch64 image publishes the individual decision to its own
SPSC ring immediately and signals once after publishing the next 64
outcomes. It checks exactly 100 such notifications over 100 generations.
Ring consumption must complete within one second of the individual request.
Other producers can wake the collector earlier. The measurement ends when
the parent observes consumption of both records.

This works for a finite producer that always issues the next batch.
A stopped producer could leave the first entry without a wakeup. The
experiment does not change notification policy for arbitrary producers.
There is no new endpoint, grant, reader or device mapping. The serial
sink is trusted and the producer still supplies potentially false data.
The existing collector checks its own immutable identity configuration,
tags each line and reports loss. These tests do not authenticate the
contents or guarantee permanent retention.

[Fixed-length append](../../../../platform/include/platform/log_ring.h)
uses a contiguous copy when the supplied length fits the first span.
On wrap or shortage it copies the available prefix and counts a partial
record once. The [host tests](../../../../tests/platform/test_log_ring.c)
compare the complete page against the bytewise model over all 4,080
positions, including wrap, exhausted space, invalid cursors and counter
rollover. The [host benchmark](append.jsonl) rotates a counter, a string
append and a fixed append. The median totals for 100,000 iterations
were 22,820, 874,927 and 211,825 ns respectively. These 16-byte writes
have an immediate local consumer. They exclude notification, scheduling
and UART costs.

## Interpreting the measurements

The [parent](../../../../tests/child-spawn/parent_pd.c) and
[reader](../../../../xtask/src/cmd_test.rs) use the 62.5 MHz guest
counter on QEMU 10.2.1 TCG virt, a single Cortex-A57 vCPU and 2 GiB.
Each generation exhausts its private pool. Both traced and plain sides
check the same service replies. Request order alternates by generation.

* Publication includes the direct request, reply validation and record
  append. This is shorter in scope than the original direct measurement.
* The traced batch pays for all 64 calls, 64 recorded outcomes including
  four denials, append, signal and waiting for consumption. The batch
  control does the same calls and checks with tracing off.
* Combined cost adds the two traced durations within each generation
  before computing percentiles, and does the same for both plain
  durations. It covers 65 requests per side. It excludes interleaved
  controls and scheduling outside the timed regions.
* Drain time includes the entire interval from traced request start
  through batch consumption, including interleaved controls. Its maximum
  and p99 are reported independently. The host requires the exact
  alternating peer and batch lines, ordered decisions and final markers.
  Completion does not measure delivery beyond the serial service.

[Campaign validation](../../../../xtask/src/qualification/trace_series.rs)
requires every boot to meet both original thresholds for each measured
cost. Median reciprocal throughput loss must be below 5%, and p99
increase below 10%. A negative delta can result from scheduler timing.
No waits or outliers were subtracted. [Negative replay](refusals.json)
used one real paired boot followed by a control boot, duplicate,
deadline-length and impossibly short drain times, then missing files.
Only the first was accepted.

## Procedures

Use the [lab setup](../../runbook.md) in separate local checkouts with
the December 23 guest-disk qualification lockfile. The control ran on
608a9ac032 with logical CPUs 20–23. The paired run used CPUs 24–27
on the same i9-14900KF. Each ran sequentially internally. Campaigns,
other QEMU jobs, compilation and the separate endurance test overlapped.
The CPU sets and background work make this an observational comparison.
The [target hashes](target.sha256) also cover the gate and isolation
builds. [Final hashes](sources.sha256) include two later host-only test
changes. Unset trace overrides before starting.

```sh
make test-log-ring-host
taskset -c 18 make qualification-log-cost
make test-trace-batch
make test-trace-paired
taskset -c 20-23 make qualification-trace-series
taskset -c 24-27 make qualification-trace-paired
make test-log-rings test-log-isolation test-log-collector-fault
cargo test --locked --offline -p xtask
make test-host policy-check
make gate
```

Run each line independently. A cost failure returns nonzero even with
complete functional checks. The printed evidence directory contains
timings.json, events.jsonl and the raw logs and exit status files.
Replay with AOS_TRACE_REPLAY set to the absolute directory and the
matching qualification target. Preserve every failure. [Host results](host.txt)
and [five isolation and fault probes](isolation.txt) cover malformed
input, unconfirmed serial messages, unauthorized reads or writes and
collector failure, including 32 rejected writes with retained data.

## Additional experiments

[Individual observations](pilots.jsonl) used CPUs 16–19. Change only
AOS_CHILD_SERVICE_BUDGET_US and AOS_CHILD_SERVICE_PERIOD_US in the
[contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
in a disposable checkout. Rebuild root and run make test-trace-paired
three times per pair, in order 500/12500, 1000/25000 and 2000/50000
microseconds. Each gives 4% to each of the three participants.
[Contract and image hashes](pilot-images.txt) identify the builds.
All nine completed. The shortest period missed combined throughput in
all three boots. The middle and original periods respectively met all
cost limits in one boot each.

A [disposable collector patch](packet.patch) instead used 2000/50000
and packed short tagged lines from one producer into one serial request,
flushing on size or drain completion. In a clean copy apply it with
git apply, run make test-integration and repeat the paired command
three times. The real dispatcher test used one request for two lines,
preserved both labels and counted both on a truncated acknowledgement.
All three boots passed functionally. Two missed combined p99 and none
met every cost limit. The patch is retained for reproduction only.

## Results and decision

Both 30-boot campaigns passed all functional checks. Both failed the
M3 performance gate. The table reports medians of the 30 per-boot
statistics, rounded to two decimals. The pass count requires both
limits on a given boot. A median across boots is not a pass criterion.

|Profile and interval|Median rate loss|Median p99 increase|Boots within both limits|
|---|---:|---:|---:|
|Control direct through notification|75.16%|8.18%|0/30|
|Control 64-call batch|0.81%|0.03%|24/30|
|Paired individual publication only|3.69%|0.66%|15/30|
|Paired 64-call batch including shared drain|1.86%|2.13%|12/30|
|Paired combined 65-call cost|2.06%|0.60%|15/30|

Only **6/30** paired boots met all three sets of limits. The median
per-boot p99 from request to observed drain was 252.744 ms, with a
worst individual interval of 947.918 ms. The single publication result
does not establish cheaper delivery. The following batch absorbs the
shared wakeup, and fewer batches met the thresholds than in the
control. Retain both experimental modes and keep ordinary clients on
their existing path. [#492](https://github.com/jordanhubbard/agentos/issues/492)
remains open.

The [control samples](control.json) and [paired samples](paired.json)
include SHA-256 of each original boot log. [Control replay](control-replay.json)
and [paired replay](paired-replay.json) each reproduced the corresponding
sample arrays exactly using the updated reader. Both [control](control-result.json)
and [paired](paired-result.json) commands returned Make exit 2.
The [separate gate](gate.txt) passed 25 AArch64, 10 generic x86 and
10 RISC-V checks. Host tests and policy checks passed. The xtask main
suite passed 390 tests with one ignored.

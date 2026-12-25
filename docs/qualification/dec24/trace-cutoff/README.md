# End-to-end drain cutoff and scheduling evidence · #492

## Finding and correction

The [previous paired run](../trace-images/README.md) measured the final
deadline from the traced direct call, but the loop waiting for the
collector started another second at the batch. On even generations a
plain 64-call batch can already have consumed much of the second.
This delayed failure when the collector was stalled. The elapsed
verdict already rejected late completion.

The [requester](../../../../tests/child-spawn/parent_pd.c) now stops
yielding at the first expired poll measured from the original direct
call. A late empty ring still fails. There is no promise of a wakeup
at exactly one second. Scheduling delays and synchronous IPC can cross
the deadline. The change bounds the decision to yield again, without
cancelling an in-flight service operation. Unpaired batches retain their
own deadline.

Only failures print the new [cutoff row](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h).
It reports generation, ticks from batch start to the pre-signal sample,
ticks until the post-signal sample, yields and elapsed ticks at an
expired poll, or zero for no such poll. The two clock reads and yield
accounting stay inside measured costs. Signal time can include other
threads. The [reader](../../../../xtask/src/qualification/trace_series.rs)
checks the order, generation, durations and expired poll against the
existing failure, including the launcher's verdict. Unattributable
failures remain failures. Older logs still replay without the new row.

A [separate dispatch trial](../trace-priority/README.md) exposed stale
Arm image metadata. The two entries now agree with the actual
descriptor. The root task reports the three priorities only after
successful scheduling configuration and binding with the required
refills. The pressure launcher requires exactly that receipt. Series
replay keeps historical scheduling information but also requires
priority evidence on every boot before qualification. This checks
startup at the trusted root, without measuring later scheduling changes.

## Faults and controls

On Linux with QEMU 10.2.1 Arm virt TCG, SDK 0.8.0 release and Rust
1.98.0, use a fresh disposable source tree per variant. Apply one
patch with git apply before the paired command, or neither for the
ordinary pilot. The [recipe](../trace-images/README.md) includes
offline replay. Use bound/series as the archive for this campaign.

```
make test-trace-paired QEMU_TEST_TIMEOUT=300
make test-trace-batch QEMU_TEST_TIMEOUT=300
make test-trace-adjacent QEMU_TEST_TIMEOUT=300
make test-serial-rx QEMU_TEST_TIMEOUT=300
make test-host
cargo test --locked --offline -p xtask
make gate QEMU_TEST_TIMEOUT=300
make qualification-trace-paired
```

[withheld.patch](withheld.patch) suppresses the generation 2 wake.
The initial [capture](withheld.log.gz) used 56,346,127 batch ticks
and 62,574,211 total ticks. The final [capture](bound/withheld.log.gz)
used 61,299,723 batch ticks and 62,503,373 total ticks. In both the
expired poll preceded a full batch second at 62.5 MHz. Both correctly
failed. [wrong.patch](bound/wrong.patch) changes only the descriptor
priority from 225 to 224. The [boot](bound/wrong.log.gz) completed 100
ordered batches but failed the binding check. Neither injection is
included in the fresh campaign.

Top-level logs and source manifests document the intermediate deadline
change before the priority correction. The bound directory contains
the final checks. Manifest files are compressed Git blob and path lists
for tracked build inputs before any named injection. Standalone probes
used CPUs 12-15, pilot and series 28-31, final gate 4-11 and intermediate
gate 20-27 in separate trees. Host checks passed. The final Rust run
passed 486 tests with 10 ignored. Pilot, batch-only, adjacent and RX
passed functional checks. These results alone give no performance pass.

## Final paired series

[Result](bound/series/result.json) failed. Both ordinary regression
gates exited zero with 47 QEMU board checks each. The final gate
skipped RemoteOS SDL because its optional binary was unavailable.
[All 30 image pairs](bound/series/images.json) matched. 27 completed
the protocol with scheduling, [authority and pressure](bound/series/authority.json)
verified. Seven passed every cost limit. [Offline replay](bound/series/offline.json)
matched the [live measurements](bound/series/timings.json) except for
the replay flag. Image and authority reports matched byte for byte.

[Misses](bound/summary.json) below count only the 27 completed boots.
A boot may miss both limits. The thresholds remain strictly below
5% median rate loss and 10% p99 latency increase.

|Mode|Both pass|Median miss|p99 miss|Both miss|
|---|---:|---:|---:|---:|
|Direct publication|13|10|6|2|
|Batch|20|1|7|1|
|Combined|19|1|7|0|

For all six direct tail misses the traced p99 request spent 2,724,948
to 2,901,467 ticks inside the serial call, with 255 to 350 ticks in
validation and publication. This includes scheduling and does not
isolate kernel time or explain the median misses.

|Boot|Generation|Ticks elapsed before Signal|Signal|After Signal|Total|
|---|---:|---:|---:|---:|---:|
|27|92|62,600,785|213,051|153|62,813,989|
|28|72|94,019,975|30,707|101|94,050,783|
|29|26|65,454,151|22,251|83|65,476,485|

The pre-signal column sums before_batch and before_signal in the
failure report. All three exceeded 62,500,000 ticks before the wake,
with zero drain yields. Each was an even generation with a plain batch
between the traced direct call and traced batch. No further reduction
in post-signal waiting alone would have rescued any of these three.
Investigate time inside both sets of synchronous status calls under
pressure. Preserve all decisions, alternating order and elapsed limits.

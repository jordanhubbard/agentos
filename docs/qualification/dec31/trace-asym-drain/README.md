# Timing the collector after Signal returns

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Revision](base) · [Order](order) ·
[Environment](versions) · [Serial captures](paired/)

In the [previous instrumented runs](../trace-asymmetric/) the batch
misses disappeared when we subtracted all elapsed time between Signal
return and batch finish. This probe divides that interval on the
same Arm guest clock. Both schedules keep independent active scheduling
contexts, identical IRQ startup, priorities 150/225/235 and 56 extra
refills. Stock gives each role 2 ms per 50 ms. Asym gives the requester
4 ms per 100 ms and serial 1 ms per 25 ms. Both keep the collector at
2 ms per 50 ms.

## Reproduction

Use the [previous launch setup](../trace-asymmetric/#reproduction)
and this directory as e. These launches use the same parent lab
revision as that experiment. Follow this directory's order. Use
[trial](trial.patch.gz) alone for asym and [probe](probe.patch.gz)
alone for stock. Both are diagnostic. Run
`make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300` under the same
timeout and taskset. Reverse each patch after its boot. For restored
run `test-trace-paired` without a patch. Preserve n.log.gz, n.rc
and n.sha256 in the paired subdirectory of a fresh SCHED_WORK.
On this branch run the first command with that output or unset
SCHED_WORK for the committed captures. Use the original evidence
paths for the other replay targets.

```sh
make GUEST_OS=none qualification-trace-asym-drain-replay
unset SCHED_WORK
make GUEST_OS=none qualification-trace-ready-drain-replay
make GUEST_OS=none qualification-trace-asymmetric-replay
taskset -c 20-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Measurement boundary

The [collector technique](../../dec30/trace-ready-drain/) writes
timestamps into 56 already consumed bytes in the parent's ring before
releasing its tail. No additional mapping is required. These stamps
reveal collector timing to the producer and assume cooperative lab
participants. Do not ship this diagnostic. The parent reads the
stamps after observing consumption and recording its finish time.
Both arms still exercise the same STATUS calls, four denials per
batch, original one-second deadline and pressure checks.

[Replay](../../../../xtask/src/qualification/trace_ready_drain.rs)
clips every collector interval to the requester's return-to-finish
window. This includes the queue observation. A 75-byte snapshot has
one batch WRITE. A 94-byte snapshot has the 19-byte direct record first
and the batch second. A separate direct write before the batch snapshot
is outside these brackets. The two WRITE intersections must sum to
the WRITE column. Every row must conserve elapsed ticks. The sum across
all four columns and 100 generations must agree with the slice reader.
A WRITE bracket covers preparation and synchronous output including
any blocking or preemption. After-stamp time includes diagnostic stores,
tail release and arbitrary scheduling delays. These are elapsed times.
The stamps cannot establish the exact instant of release, CPU time
or the cause of a delay.

## Results

All six diagnostic QEMU boots completed 100 generations. The seventh
boot restored the [stock image](paired/restored.sha256) and passed
the paired protocol. [Replay](replay.gz) accepted all seven. Across
300 generations per schedule, 47 asym waits and five stock waits
lasted at least 25 ms from Signal return. All 52 had data pending
at the queue observation. No return-to-finish window overlapped time
before the collector scan.

Each row sums 100 generations in 62.5 MHz ticks. Pairs counts 94-byte
snapshots. Long counts waits of at least 1,562,500 ticks. The last
column reports both strict batch limits met (Y) or missed (N) in
six separate calculations, in order. First use observed samples,
then separately subtract direct WRITE, batch WRITE, both WRITEs,
time after the final stamp, or the full return-to-finish interval.
Each calculation reranks all traced samples against unchanged plain
samples. Only the first letter describes actual batch performance.

| Run | Pairs | Long | Direct WRITE | Batch WRITE | Other scan | After stamp | Batch checks |
|---|---:|---:|---:|---:|---:|---:|---|
| asym-1 | 99 | 20 | 21397327 | 56861109 | 15433 | 36686797 | NNNNNY |
| asym-2 | 100 | 15 | 10400873 | 24783343 | 10272 | 51773641 | NNNNYY |
| asym-3 | 100 | 12 | 7209611 | 28216861 | 8130 | 35381569 | NNYYYY |
| stock-1 | 100 | 1 | 0 | 3005483 | 197 | 56012 | YYYYYY |
| stock-2 | 100 | 0 | 0 | 0 | 0 | 28427 | YYYYYY |
| stock-3 | 100 | 4 | 2899267 | 8865216 | 4583 | 93897 | YYYYYY |

Even eliminating both WRITE overlaps leaves two asym misses at fixed
timings. Removing only time after the stamp also leaves a miss.
Dropping the full window would erase all three misses but includes
required work. A different implementation could change scheduling.
These observations give little reason to pursue write combining alone
on this schedule. Keep the production schedule. The instrumentation
itself may change timing and none of these boots contributes to the
30-boot qualification of direct, batch and combined costs.

## Regression evidence

[Host tests](latest.gz) passed (683 passed, 173 ignored in the xtask
library). The [original drain](legacy.gz) and [prior asymmetric](asymmetric.gz)
replays passed. The new replay rejects changed generation numbers in
both queue and collector rows and checks exclusion after stripping
diagnostic labels. For two additional negative tests, copy the asym-1
triplet into a fresh SCHED_WORK/paired directory. Populate asym-2 under
that name using the [stock-1 triplet](final-swapped.gz) or another
[copy of asym-1](final-repeated.gz). Make exited 2 in each case at
the image check and duplicate timing check respectively.

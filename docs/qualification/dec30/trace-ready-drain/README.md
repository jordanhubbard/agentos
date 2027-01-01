# Locating elapsed time around trace notification

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Tools and hardware](versions)

[The previous runs](../trace-ready-spans/) found two long notification
tails with empty queues on resumption. This diagnostic tests where such
time can fall. Measurements in new boots cannot reconstruct the older
events. The active56 and irq8 arms retain the previous checked root
OPEN and differ in both requester refill capacity and interrupt binding.

## Boundaries

The [control patch](active56.patch.gz) and [IRQ patch](irq8.patch.gz)
extend the per-call probes using the [earlier collector
technique](../../dec25/trace-release/). Collector stamps are confined
to a private diagnostic image. They apply only to a matching producer
and a fresh uninterrupted 75 or 94 byte snapshot. The collector
samples the shared Arm counter before scanning, before and after
each record output, and after the last record. It writes the six
timestamps and snapshot size into 56 already consumed bytes of
that producer's ring before releasing the tail. The parent reads
them only after observing completion and ending the timed batch.
The 75-byte case is one record with an absent second bracket.
The 94-byte case includes both the 19-byte direct record and batch.
No extra mapping, capability or log reader is created. This diagnostic
exposes collector timing to the producer and is excluded from
production. Measurements assume cooperative participants.

[The reader](../../../../xtask/src/qualification/trace_ready_drain.rs)
checks the original per-call and lifetime evidence, then intersects
timestamps from the same generation. Each matrix in the JSON has
three rows and four columns in 62.5 MHz ticks.

| Parent interval | Start | End |
|---|---|---|
| Notification | Before Signal | First return sample |
| Observation | Return sample | After reading occupancy |
| Final wait | After reading occupancy | Batch finish |

Column order is time before the first scan sample, inside either
record output bracket, other time within the scan, and time after the
final collector sample. Each row sums exactly to its parent interval.
The last column includes stamp copying, publishing the tail and delays
until the parent runs. Output brackets include formatting, synchronous
serial IPC and any interruptions. All are elapsed times including possible
host descheduling. Neither service CPU cost nor runnable wait can be
deduced from these timestamps alone. A direct record consumed separately
before the batch is outside the batch snapshot.

## Reproduction

Follow the [collection procedure](../trace-ready-spans/#reproduction)
at [base](base) with D pointing here, the patches in this directory
and [this order](order). Use test-trace-slices on the six diagnostics
and test-trace-paired for the unpatched final launch. On this branch run

```sh
make GUEST_OS=none qualification-trace-ready-drain-replay
make GUEST_OS=none qualification-trace-ready-spans-replay qualification-trace-ready-irq-replay qualification-trace-irq-eight-replay qualification-trace-irq-turn-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

[Replay](replay.gz) validated the six exact launcher refusals, 600
generations, 76,800 STATUS intervals and the successful stock launch.
[Host](host-final.gz) passed with 665 xtask library tests and 150
ignored. The [four regression replays](regression-final.gz) passed.
Initial host and regression logs precede the exploratory pre-scan
calculation added after observing long intervals before the scan.

Batch p99 in ticks, rank 99 of 100. The three subtraction columns
remove only overlap with Signal through finish. Each removes one
column of the matrix at a time and reranks the 100 adjusted batches
against the full original plain samples. The final column goes further
and retains only the elapsed STATUS wrappers in each traced batch.

| Boot | Plain | Traced | Minus pre-scan | Minus writes | Minus post-sample | STATUS only |
|---|---:|---:|---:|---:|---:|---:|
| active56-1 | 6200363 | 6071076 | 6069466 | 6056298 | 6070198 | 6044609 |
| active56-2 | 6255461 | 8817230 | 8807037 | 8803381 | 8816181 | 8783023 |
| active56-3 | 5352782 | 6005160 | 6001792 | 5962660 | 6001852 | 5930332 |
| irq8-1 | 6233144 | 9394370 | 9392088 | 9379933 | 9393365 | 9366042 |
| irq8-2 | 6145916 | 6203719 | 6201901 | 6190261 | 6202939 | 6180184 |
| irq8-3 | 3370400 | 9369343 | 6435308 | 9358188 | 9364538 | 6383596 |

Seven intervals from notification through finish lasted at least 25 ms.
The longest column was pre-scan in active56-2 generation 27,
active56-3 generations 19 and 21 and irq8-3 generation 1. Record
output dominated active56-1 generation 8 and active56-3 generation 1.
Time after the last collector sample dominated active56-1 generation
100, with two yields and 2,799,594 ticks in that column. The latter
sample preceded copying the timestamps and releasing the tail.

Only irq8-3 had a long interval at the observed batch p99. Its first
generation had just the 75-byte batch pending at notification.
Removing 2,934,035 pre-scan ticks still leaves a reranked 6,435,308
ticks against 3,370,400 plain. **All four measured batch p99 misses
remain misses even with STATUS time alone.** At these fixed timings
optimizing only notification or collector output cannot meet the
strict 10% increase limit. The earlier series had different rank
behavior, so changing service scheduling requires fresh measurements.
Prioritize repeated STATUS latency before another collector change.

Only active56-1 and irq8-2 met all six costs. Neither schedule advances.
These patches change no shipped target, and the production reader
rejects their images and marker. No OS gate or release claim.

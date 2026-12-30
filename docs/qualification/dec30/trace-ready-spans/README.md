# Per-call timing during paired serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch order](order) · [Tools](versions)

[The preceding experiment](../trace-ready-irq/) missed batch p99 in
all three irq8 runs despite good direct costs. Here the same two
endpoints of that experiment, active56 and irq8, include the existing
slice probes plus full STATUS intervals and queue occupancy. Root
opens its slot before any experimental binding. As before, parent
startup is asynchronous. The control and variant differ in **both**
refill count and IRQ binding. This comparison cannot isolate either
factor. All artifacts are diagnostic.

## Measurement contract

Each boot has 100 generations with plain and traced batches of
64 synchronous STATUS calls. Each group of 16 has one denial. The
only new data in the timed loop are local stores of measured wrapper
durations and three acquire-based reads of the producer's own queue.
The parent emits the rows after measurement. The added instrumentation
and memory footprint may alter scheduling. Wrapper durations include
time off CPU, server execution and IPC. They do not measure kernel CPU
consumption alone.

[Replay](../../../../xtask/src/qualification/trace_ready_spans.rs)
binds the call order to each generation and arm, checks every group
against the enclosing interval and reconstructs both classes' sums,
maxima and counts at or above 25 ms. It checks that at most 19 bytes
remain before the 75-byte append, publication adds at most that many
bytes and occupancy cannot grow across notification. Empty after
return does not imply immediate delivery or persistent storage.
Mutations change the generation, arm, occupancy and a single duration.
Production qualification rejects both image digests and the new rows.

## Reproduction

Use the [same isolated clone procedure](../trace-irq-eight/#reproduction)
at [base](base), setting D to this archive and following [order](order).
Substitute the following command for the six patched boots. Retain
test-trace-paired for unpatched stock.

```sh
timeout -k 10 580 taskset -c 8,10,12,14 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300
```

Run archive checks on the reader branch with

```sh
make GUEST_OS=none qualification-trace-ready-spans-replay
make GUEST_OS=none qualification-trace-ready-irq-replay qualification-trace-irq-eight-replay qualification-trace-irq-turn-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

[Replay](replay.gz) validated six expected refill refusals, 76,800
STATUS intervals and a successful paired stock restoration. Each
column is an independent rank 99 of 100 in 62.5 MHz guest ticks.
The control is always the full plain batch. The last two columns
hold measured intervals fixed, removing first the post-group tail
(append, notification and subsequent drain check), then all time
outside the 64 STATUS wrappers on the traced side.

| Boot | Plain | Traced | Without tail | STATUS only |
|---|---:|---:|---:|---:|
| active56-1 | 9160479 | 9074631 | 9053380 | 6310192 |
| active56-2 | 6309083 | 6284369 | 6091059 | 6082008 |
| active56-3 | 6187449 | 9286480 | 9195362 | 8871843 |
| irq8-1 | 9409121 | 12300593 | 9386418 | 9381718 |
| irq8-2 | 6242443 | 6522165 | 6334677 | 6325218 |
| irq8-3 | 6183546 | 8090155 | 6244464 | 6236730 |

* In irq8-1 and irq8-3 the measured batch p99 missed the strict 10%
  limit and the reranked no-tail values fell below it. At those
  observed ranks, generations 45 and 22, the interval from just before
  Signal to the next timestamp was 6,350,038 and 1,721,580 ticks.
  Both queue snapshots following that timestamp were empty. Generation
  45 still spent 2,768,041 ticks from the timestamp to finish. This
  interval includes the occupancy probe itself. It cannot be attributed
  solely to waiting on a nonempty ring.
* In active56-3 even removing all time outside the STATUS wrappers
  leaves p99 above the limit. The original rank had 94 bytes pending
  on resumption. Removing its drain delay alone misses other slow
  generations. Optimizing only the collector tail cannot cover this
  capture at fixed call times.
* Across all 600 traced batches the queue was empty on resumption
  590 times. Of the ten others, nine had 94 bytes and one had 75.
  These observations do not identify the cause of preemption. A
  scheduling change could also change call durations. No adjusted
  result counts as a pass. Direct costs also missed in irq8-3.

The diagnostic turn-calls row has 19 decimal fields including identifiers,
exceeding the stock helper comment's eight-field example. Even at ten
digits per field it fits within the 256-byte write limit. The stock
helper is unchanged.

[Final host checks](host-final.gz) passed with 664 xtask library tests
and 149 ignored. [Regression replays](regression-final.gz) passed.
Earlier host and regression logs precede the extra quarter counts,
queue mutation and tail calculation. No runtime change or OS gate claim.

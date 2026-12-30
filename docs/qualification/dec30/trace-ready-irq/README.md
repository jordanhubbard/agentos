# Bind the serial interrupt budget after a successful OPEN

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch order](order) · [Toolchain](versions)

The [first experiment](../trace-irq-eight/) bound the serial scheduling
context before starting its thread. These four diagnostic images move
root's OPEN request ahead of the wait for the terminal fault-handler
installation. All four validate the reply opcode, payload length, status
and slot range. Root retains that same slot for its later diagnostics.
Only the two IRQ arms bind the serial scheduling context to its sole
interrupt notification after the successful reply. The configuration
receipt is emitted later, alongside the original refill evidence.
See the [control](active56.patch.gz) and [combined](irq8.patch.gz) patches.

This establishes the service processed an OPEN before the binding.
The parent and root have no new synchronization barrier. The receipt
does not establish whether the parent ran before the binding or which
scheduling context paid for each request. The OPEN may change slot
allocation and startup timing. Compare within this series only.
The [allocator](../../../../services/serial-mux/serial_pd.c) uses the first
free slot. The [parent](../../../../tests/child-spawn/parent_pd.c)
checks that its slot is nonzero and STATUS on slot zero is denied.
Root may now have acquired slot zero before the collector. This evidence
supports the denial, without identifying the owner as the collector.
The elapsed column covers the 100 measured child lifetimes, including
admission, probes and teardown. It excludes root initialization. CPU
budgets remain 2 ms per 50 ms for all three services with zero flags
and 56 extra refills except the parent in active8 and irq8, which has
eight. The eight-word STATUS contract and pressure workload are unchanged.

## Reproduction

Use [the same collection procedure](../trace-irq-eight/#reproduction)
with D pointing here. The [base](base) is the same clean checkout.
Use this branch for the evidence reader.

```sh
make GUEST_OS=none qualification-trace-ready-irq-replay
make GUEST_OS=none qualification-trace-ready-irq-screen
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none qualification-trace-irq-eight-replay qualification-trace-irq-turn-replay qualification-trace-carry-replay qualification-trace-bounded-replay test-trace-yield-words qualification-trace-yield-words-replay
```

All four lab images carry an additional schedule receipt. Replay requires
the exact launcher refusal, a matching direct timing report and complete
guest records for the batch and combined metrics. It challenges missing
and swapped OPEN markers and rejects all four digests in ordinary
qualification. The separate screen requires a changed schedule to pass
all six limits with no lifetime regression in **every** round.

## Results

[Replay](replay.gz) passed for all 12 refused lab launches and the
successful unpatched stock restoration. The [screen](screen.gz) failed
with exit 2. Only active8 in round two met all costs and lifetime
together. The irq8 arm met both direct limits in all three rounds
but **failed batch p99 every time**. Its third lifetime also exceeded
control by 3.965 s. No variant advances to a 30-boot run. Keep the
production scheduler and [prior failure](../../dec29/trace-bounded/).
The data cannot assign these differences to the IRQ binding alone.

Elapsed seconds use 62.5 MHz guest ticks. Cost pairs are median rate loss
and p99 latency growth in percent, rounded after testing strict limits
of 5% and 10%. Negative values are improvements. Rate loss uses
1 − baseline median duration / traced median duration and can fall
below −100% when throughput more than doubles.

| Arm and round | Elapsed | Direct | Batch | Combined |
|---|---:|---:|---:|---:|
| active56-1 | 15.696 | 2.32 / -4.4 | -491.38 / 64.79 | -104.1 / 64.69 |
| active8-1 | 15.09 | 1.03 / 93.39 | 85.04 / 33.96 | 83.65 / 32.48 |
| irq56-1 | 12.123 | 4.67 / 152.78 | 0.92 / 194.98 | 0.92 / 194.63 |
| irq8-1 | 15.119 | 0.68 / -99.18 | 1.05 / 34.63 | 0.88 / 22.8 |
| active56-2 | 12.758 | 6.6 / -92.08 | 32.51 / -34.32 | 37.46 / -34.36 |
| active8-2 | 11.129 | 3 / -54.07 | -142.45 / -21.51 | -133.64 / -21.51 |
| irq56-2 | 12.107 | -0.61 / 34.17 | 3.05 / 98.18 | 2.95 / 68.08 |
| irq8-2 | 11.607 | -0.53 / -0.01 | 0.94 / 69.97 | 0.95 / 0.7 |
| active56-3 | 13.217 | 2.82 / -68.18 | 74.97 / -0.84 | 75.03 / -0.65 |
| active8-3 | 16.652 | 4.91 / -14.59 | 2.63 / 53.78 | 2.28 / 53.73 |
| irq56-3 | 19.006 | 0.06 / 11.87 | 1.42 / 35.61 | 1.45 / 39.52 |
| irq8-3 | 17.181 | 3.8 / 1.23 | 1.41 / 52.01 | 1.38 / 51.69 |

[Host](host.gz) passed with 664 xtask library tests and 148 ignored.
[Previous replays and writer regressions](regression.gz) passed.
No deployed OS change, full gate, physical hardware or release claim.

# How much of the FIFO batch tail remains inside STATUS?

All six observed p99 misses persist when we keep only elapsed STATUS
intervals in the traced batches. In these captures, reducing the cost
of publishing and draining the trace alone cannot meet the target if
the STATUS intervals stay fixed. The result points to the timing of
the synchronous exchanges, including rescheduling during calls.

We replayed the six [slices](../trace-fifo-slices/) and six
[grouped drain](../trace-fifo-drain/) captures from QEMU Arm virt.
These are different instrumented boots, including when names match.
[Criteria](criteria.txt) were recorded before replay. In each column
the two counts are boots missing the median rate loss limit of 5%
and boots missing the p99 latency increase limit of 10%. Both limits
are strict. Each suite has six boots.

| Traced batch duration used for ranking | Slices median / p99 | Drain median / p99 |
|---|---:|---:|
| Observed | 1 / 2 | 3 / 4 |
| Only time inside all 64 STATUS calls | 0 / 2 | 0 / 4 |
| Observed minus the longest single call | 0 / 2 | 0 / 1 |
| Observed minus all four denial calls | 0 / 2 | 3 / 4 |
| Only permitted call time minus the longest permitted call | 0 / 0 | 0 / 0 |

The last row is exploratory. It keeps 59 measured intervals from each
64-call sample. It removes everything else, including all denials,
and cannot isolate the effect of just one stall. In particular the
third row shows three boots where even deleting the entire longest
call from every traced batch would leave a p99 miss. Keep all 64 calls,
their authorization checks and the original accounting in live tests.

The shared [reader](../../../../xtask/src/qualification/trace_frame_phases.rs)
reranks all 100 traced samples per boot for each row, always against
that boot's full plain batches. [Rank 99](ranks.txt) lists suite, boot,
plain ticks and the five traced columns in table order at 62.5 MHz.
An independent sort of batch-ticks and call-slices matched all 72
values. Both replay paths also agree on observed and Signal-through-end
subtraction for all six grouped drain boots. The counter includes
instrumentation, host delays and scheduling. These subtractions cannot
predict what a different execution would cost or establish service CPU
time. The strict 30-boot gate in [#492](https://github.com/jordanhubbard/agentos/issues/492)
remains open.

## Reproduction

From a Git archive with cached Rust dependencies, generate the ignored
lockfile first. Use the three replay targets individually. FIFO_STATUS
contains the new rows. No new QEMU launches or target changes are involved.

    cargo generate-lockfile --offline
    make GUEST_OS=none qualification-trace-fifo-slices-replay
    make GUEST_OS=none qualification-trace-fifo-drain-replay
    make GUEST_OS=none qualification-trace-frame-phases-replay
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

Host tests passed with 773 passed and 222 ignored in the large Rust suite.
The [fresh archive slices](clean-fifo-slices.gz), [drain](clean-fifo-drain.gz)
and [frame regression](clean-frame-phases.gz) runs returned zero and
reproduced the working tree's FIFO_STATUS, FIFO_SLICES, FIFO_DRAIN
and FRAME_PHASES rows byte for byte.

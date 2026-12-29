# How much can a single slow STATUS call explain?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) · [Criteria](criteria.txt) · [Inputs](versions) · [Launch order](launches) · [Captures](paired/)

## Evidence check

The previous reader accepted two peak calls of
1.6 and 1.8 million ticks when only one of the four groups could hold
either and that group lasted 3.2 million ticks. It could fit two
threshold calls at 1,562,500 ticks each. [Failing test](before.gz)
shows the old behavior with the [test patch](before.patch.gz) applied at the base revision.

The [reader](../../../../xtask/src/trace_slices.rs) now assigns each
peak to one of four groups and enumerates feasible slow-call counts
per group. Each has 15 allowed calls and one denial. Each class sum
must cover its lower bounds with at least one tick per wrapper.
For fixed counts and peak locations, the remaining ticks can be
distributed between classes up to their individual spare capacities
and the shared spare time in each group. There are two classes, so
checking both individual capacities and their union suffices. The
independent integer split test compares 6,120 two-group cases for
one- and two-tick calls and for exact threshold calls. This checks
consistency. It cannot authenticate timestamps.

## Sensitivity

The [offline calculation](../../../../xtask/src/qualification/trace_release.rs)
shortens one traced wrapper in each generation to one tick. It tries
the maximum allowed call, maximum denial, and whichever took longer.
A fourth scenario shortens one of each. The reader reranks whole
batches and combined samples while preserving the plain control,
generation pairing, publication, signal, drain and direct times.
The minimum savings limit is the smallest integer S such that removing
up to S ticks from the longest wrapper per traced batch, leaving at
least one tick, would meet both batch and combined gates. Zero means
those gates already passed. Null means even the full reduction falls
short. Direct costs are unchanged. Scheduling effects and the cost
of measuring each wrapper remain in the data. The hypothetical
reductions cannot be credited as performance gains.

## Result

**Keep the ordinary image and leave #492 open.** The [ordinary boot](paired/stock.log.gz)
passed the protocol and missed direct p99. Median rate loss / p99 increase
was 2.92% / 272.74% direct, 2.05% / 0.66% batch and 1.92% / 0.58%
combined. Direct traced p99 was 262,243 ticks against 70,355 plain.
The traced IPC interval alone had p99 of 232,150 ticks. Even zero
post-return work would miss the original limit at those IPC timings.

All three fresh diagnostic boots completed all generations. Values
below are p99 increases in percent, with a strict limit below 10%.
The two floor columns shorten the longest traced call to one tick.
The final column uses both median rate loss below 5% and p99 increase
below 10% for both batch and combined. Each tick is 16 ns.

| Boot | Batch | Combined | Batch floor | Combined floor | Minimum S in ticks |
|---|---:|---:|---:|---:|---:|
| Fresh 1 | 29.0 | 47.3 | 1.9 | 2.2 | 4,664,498 |
| Fresh 2 | 26.1 | 26.1 | 2.8 | 2.8 | 1,961,845 |
| Fresh 3 | 26.4 | 52.6 | 1.5 | 27.8 | No solution |
| Archived 1 | 1.6 | 1.9 | −17.9 | −17.9 | 0 |
| Archived 2 | 22.9 | 22.4 | −1.1 | −1.5 | 1,628,808 |
| Archived 3 | −0.2 | −0.5 | −19.9 | −20.1 | 0 |

On fresh boot 3 even reducing the longest allowance and the longest
denial to one tick each left combined p99 up 26.8%. On fresh boots
1 and 2 the single-call changes would require up to 74.63 and
31.39 ms respectively. This supports examining delays spanning
multiple IPCs, including scheduling, before changing encoding.
The captures do not establish the reason for a delay. No performance
change or 30-boot qualification is claimed.

## Repeat

Use the [Arm trace setup](../trace-call-spans/) and the recorded SDK.
Run three test-trace-slices launches and one test-trace-paired in that
order. Use a private output directory for new captures. Save each
Make exit status, compressed stdout and stderr and image digest as
in the linked procedure. The pinned diagnostic and ordinary images
are distinct. Tests use one emulated Arm virt CPU and no guest OS.

```sh
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-slices QEMU_TEST_TIMEOUT=300
timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-trace-span-fit-replay
make -j1 GUEST_OS=none qualification-trace-call-spans-replay qualification-trace-request40-replay qualification-trace-wake-bounds-replay qualification-trace-phase-replay policy-check
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[Fresh replay](replay.gz), [historical regressions](history.gz),
[host tests](host.gz), policy and formatting passed. The [library run](library.gz)
passed 651 tests with 105 ignored. Replay success checks the evidence
including the cost misses. The board configuration and PD code are unchanged.

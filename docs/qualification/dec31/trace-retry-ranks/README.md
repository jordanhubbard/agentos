# Guest budget retries and paired batch costs

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Parent](base) · [Input hashes](inputs.sha256) ·
[Reader](../../../../xtask/src/qualification/trace_retry_ranks.rs)

The [inline trial](../trace-inline/) left two boots with seven traced
batches above the p99 ceiling. Their ordinary transcripts cannot tell
which calls retried. Use independent instrumented captures to test
how much of the measured cost difference can lie in retries. These
are different schedules and images. No causal attribution to those
ordinary boots or new QEMU run is claimed.

## Inputs and checks

Replay all nine diagnostic boots and three stock restorations across
[serial20](../trace-budget-edges/), [ratio](../trace-refill-pair/) and
[serial10](../trace-serial10/). All use the grouped collector, active
4/100 ms requester and 2/50 ms collector. Serial gets 0.8/20 ms
except for 0.4/10 ms in serial10. Extra refills are 56 per role
except 18 requester and two serial in ratio. See the source studies
for the pinned observer and seL4 kernel, clocks and launch commands.

The reader keeps the original image, transcript, pressure, schedule,
queue, admission, transfer and generation checks. Across 900 generations
it checks 115200 synchronous batch STATUS calls, equally divided
between traced and plain. Each includes a requester Call and serial
ReplyRecv. The four bad slots per batch are application denials.
Kernel budget refusal is a separate event.

For each syscall start an interval at its first refused check R.
End it at the next budget decision R or admission A. From there count
subsequent intervals through admission separately. An admitted first
attempt contributes zero. The kernel samples must lie in order within
the corresponding guest request or reply interval. Each role's
sequence and per-arm counts of calls, retried calls and refusals
must agree with the independent duration bins. The elapsed ticks
include rescheduling and other work between checks. They are neither
exclusive CPU time nor the host release-queue residence measurements.

## Results

[Machine-readable results](ranks.json) use 62.5 MHz guest ticks.
For each selection below, subtract the selected interval sum within
each generation from the traced batch alone (optimistic) or from each
arm using its own measured spans (symmetric). Keep at least one tick.
Direct samples remain fixed. Sum direct and batch by generation for
the combined scope. Rerank all 100 observations per arm at the
original strict median rate loss below 5% and p99 growth below 10%.
Counts are boots meeting both limits for **both** batch and combined.
No original diagnostic boot passed both scopes. The direct gate
is separate and these models never qualify a boot.

| Intervals | Plain seconds | Traced seconds | Optimistic / 9 | Symmetric / 9 |
| --- | ---: | ---: | ---: | ---: |
| Call first | 19.708 | 17.493 | 1 | 0 |
| Call later | 1.029 | 0.816 | 1 | 1 |
| Call all | 20.738 | 18.309 | 1 | 0 |
| ReplyRecv first | 10.849 | 11.833 | 5 | 0 |
| ReplyRecv later | 2.600 | 3.783 | 2 | 0 |
| ReplyRecv all | 13.449 | 15.616 | 8 | 0 |
| Both first | 30.557 | 29.326 | 7 | 0 |
| Both later | 3.629 | 4.599 | 2 | 1 |
| Both all | 34.187 | 33.925 | 9 | 0 |

The single symmetric pass for later retries was ratio edge2 in both
rows. A large total over nine boots does not establish a rank effect.
Eliminating all measured retry intervals on both sides still misses
at least one limit on every boot. The strong traced-only result for
ReplyRecv depends on holding the control unchanged.

## What remains after the 64th decision?

After the initial comparison, repeat the calculation for the measured
append, signal and wait intervals. The append window begins at the
last decision sample. Signal ends at the first sample after resumption.
Wait covers the remainder through the final tail check. These elapsed
intervals include preemption and can include collector work. They do
not measure collector CPU. Each traced batch must retain positive
decision time after all selected spans are removed.

The table gives the smallest uniform savings cap in ms allowing both
batch and combined to pass after rounding for display. In each generation
subtract the lesser of that cap and the three post-decision intervals
combined from the traced sample. The four columns differ in which
retry intervals were first removed from **both** arms. A dash means
that even removing the entire final interval cannot recover the costs.

| Profile | Boot | Original | Call removed | ReplyRecv removed | Both removed |
| --- | ---: | ---: | ---: | ---: | ---: |
| serial20 | 1 | 38.88 | — | 40.09 | — |
| serial20 | 2 | 40.47 | — | 60.40 | 52.68 |
| serial20 | 3 | — | — | — | — |
| ratio | 1 | — | 26.34 | — | 34.02 |
| ratio | 2 | 0.01 | 10.26 | — | — |
| ratio | 3 | — | — | — | — |
| serial10 | 1 | — | — | 17.59 | 48.04 |
| serial10 | 2 | 16.26 | 15.49 | — | — |
| serial10 | 3 | — | — | 45.00 | — |

Only four original boots are within reach of a final-phase-only
change. Even after removing both endpoints' retry time symmetrically,
only three are within reach. Each reachable boot in that last column requires
both signal and wait to be eligible for reduction. This makes the
remaining 64-call decision loop worth investigating, including time
outside the checked syscall retries. Changing a real schedule can
alter subsequent delays and reorder samples. The results describe
these frozen measurements only.

## Reading the evidence

In [ranks.json](ranks.json), observed, optimistic, symmetric and
minimum_caps use batch then combined order. Ticks and max_ticks use
plain then traced order. Values under post are the joint minimum caps
in ticks for each eligible subset. Null means unreachable and zero
means the starting costs pass. The root post field uses the original
measurements. Endpoint post fields first remove all corresponding
retry spans symmetrically. The [initial calculation](initial.gz)
matches the [final replay](replay.gz) after excluding the new post
fields.

The [first build](pilot.gz) failed because the class range was
consumed by the first endpoint. Cloning that range fixed the build.
The [first host run](initial-host.gz) passed the initial model.
The follow-up [unit test](host-before.gz) and [archive replay](replay-before.gz)
caught a faulty check that required zero savings even when full
removal could turn a miss into a pass. A finite cap now checks
against the full-removal verdict and a zero cap checks against the
starting verdict. [Final host tests](host.gz) passed with 709 focused
tests and 191 ignored. Six [earlier replays](regress.gz) passed.
Three private copies rejected [an out-of-phase tick](reversed.gz),
[a refusal with admissible budget](wrong-budget.gz) and [reuse of
edge1 as edge2](reused.gz). No target change or OS gate.

## Reproduction

From the reporting checkout with the pinned offline dependencies
and jq installed, run the following. SCHED_WORK can also point to
a private copy of the three study directories for negative checks.

```sh
set -eu
unset SCHED_WORK
e=docs/qualification/dec31/trace-retry-ranks
sha256sum -c "$e/inputs.sha256"
d=$(mktemp -d)
make GUEST_OS=none qualification-trace-retry-ranks-replay >"$d/log"
sed -n 's/^RETRY_RANKS //p' "$d/log" | jq -S . >"$d/ranks.json"
cmp "$e/ranks.json" "$d/ranks.json"
make GUEST_OS=none qualification-trace-status-edges-replay \
    qualification-trace-queue-edges-replay qualification-trace-budget-edges-replay \
    qualification-trace-refill-pair-replay qualification-trace-serial10-replay \
    qualification-trace-inline-replay
make -j4 test-host BUILD_TMP_DIR="$d/host"
```

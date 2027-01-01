# Full STATUS frames with grouped trace output

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Predeclared checks](criteria.txt) · [Lab](base) · [Reporting parent](reader) ·
[Versions](versions) · [Launch order](order) · [Receipts](paired/)

The [37 ms grouped trial](../trace-group37/) missed its direct p99
threshold in all three runs before trace publication. Grouping alone
met all six costs on [two earlier boots](../trace-group/) but zero
in the later rotation. The [register path](../trace-status-frame/)
met all six on one of three. This test measures whether the two
changes work together with stock CPU reservations. Every timed image
uses active scheduling at 2 ms per 50 ms per role with 56 extra
refills, zero flags and priorities 150/225/235.

* frame uses CallWithMRs and ReplyRecvWithMRs for STATUS. Keep four
  register words and four IPC buffer words, the current badge and
  slot checks, the full reply validation and ordinary IRQ handling.
* group uses the collector lookahead for two tagged records when the
  remaining ring data and output space permit. The timed workload
  does not count actual coalescing events.
* framegroup composes those patches without other changes. The trial
  reader checks the same requester and serial service ELF digests as
  frame and the same collector digest as group. Group uses the stock
  requester and serial service. Frame uses the stock drain.

Each generation alternates the plain and traced order and includes
a direct call and 64 batch decisions per arm including four denials.
The group notification and drain are charged to the traced batch.
All 100 generations, exhausted-pool checks, loss and recovery and
the original one-second delivery deadline still apply. Cost comparisons
use the plain arm from the same boot. Timing is elapsed guest counter
time under Arm virt QEMU TCG, including scheduling and host delays.
Host checks ran on different CPUs during part of this experiment.
No exclusive host or physical hardware inference.

## Repeat

Use the [private lab setup](../trace-asymmetric/) with the recorded
base and SDK. Run from the reporting checkout. Set lab to the clean,
isolated launch clone. The Make target locks the lab, temporarily
applies each private patch, reverses it and ends on a stock rebuild.
Verify the state after any interruption. A different path or toolchain
can produce different hashes. Do not substitute new pins into old runs.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    unset SCHED_WORK FRAME_GROUP_SCREEN
    test -f Cargo.lock || cargo generate-lockfile --offline
    make GUEST_OS=none test-trace-frame-group qualification-trace-frame-group-replay
    make GUEST_OS=none qualification-trace-frame-group-screen
    make GUEST_OS=none qualification-trace-status-chain-replay qualification-trace-status-frame-replay qualification-trace-status-scalar-replay qualification-trace-pair-words-replay qualification-trace-group-replay qualification-trace-group37-replay
    make GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

For a new rotation with an absent output path use

    out="$(mktemp -d)/live"
    taskset -c 8,10,12,14 make GUEST_OS=none qualification-trace-frame-group-live TRACE_FRAME_LAB="$lab" SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-frame-group-replay SCHED_WORK="$out"
    make GUEST_OS=none qualification-trace-frame-group-screen SCHED_WORK="$out"

## Timings

**Keep the production paths unchanged.** One joint boot passed all six
limits. Neither component alone passed all six in any of its three
boots. Each cell below shows median throughput loss / p99 latency
increase in percent. Negative favors tracing. Decisions use strict
limits below 5 and 10 before rounding. See [full costs](costs.jsonl).

| Run | Direct | Batch | Combined |
|---|---:|---:|---:|
| framegroup-1 | 1.65 / −78.43 | 30.21 / 44.09 | 27.69 / 43.98 |
| frame-1 | 0.33 / 4364.70 | 3.82 / 20.72 | 3.85 / 20.56 |
| group-1 | 1.50 / 1615.90 | 2.44 / 1.53 | 4.56 / 0.96 |
| frame-2 | −1.11 / −97.79 | 89.53 / 66.91 | 89.28 / 65.63 |
| group-2 | 12.00 / 1699.55 | 3.23 / 75.10 | 6.45 / 75.10 |
| framegroup-2 | −1.08 / 4.88 | 2.25 / 37.33 | 1.77 / 38.19 |
| group-3 | −4.62 / −43.53 | 5.90 / 23.92 | 5.70 / 18.31 |
| framegroup-3 | 4.04 / −78.72 | 0.32 / −20.17 | −0.32 / −20.10 |
| frame-3 | 3.59 / 205.72 | −3.80 / 91.38 | −3.78 / 91.09 |

Direct limits held in the three joint runs. The first missed both
batch and combined limits. The second missed both tail limits.
The variation between controls precludes a causal performance claim.
No 30-boot qualification follows from this screen.

For framegroup-1 the combined latency ceiling was crossed in four
generations. In all four the batch alone exceeded that ceiling.
For framegroup-2 four of five crossings had the same property. Holding
observed intervals fixed, even removing the whole direct interval cannot
repair the combined p99 in either run. The next investigation should
separate batch IPC time from waiting for trace drain in this joint build.
The current timings do not assign the excess to a particular service.

[Replay](replay.gz) passed and [strict screen](screen.gz) returned
Make status 2 for the two misses. All nine paired boots and the RX
pressure boot passed protocol checks. Wrong baud and nonzero denial
tail injections failed with the required distinct verdicts. The
[restored image digest](restored.sha256) matched stock and the lab
worktree was clean. [Component](component.gz), [earlier replays](prior.gz),
[final regressions](regress.gz) and [host tests](host.gz) passed with
720 focused tests and 197 ignored. The [guards](guards.gz) reject reused
control data, order and component substitutions, and private images
masquerading as normal runs. The [experimental implementation](trial.patch.gz)
and its [fault](fault.patch.gz) and [residue](dirty.patch.gz) variants
remain compressed lab inputs. The reporting changes do not enable
these paths in production.

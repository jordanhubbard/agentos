# Which measured intervals could cover direct tracing misses?

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Results](ranks.json) ·
[Reader](../../../../xtask/src/qualification/trace_direct_cost.rs)

**Optimizing publication alone cannot explain nine of the fifteen
direct misses in this dataset.** Keep the production path unchanged.
The earlier [position analysis](../trace-position-phases/) measured
first versus second IPC. This analysis compares traced versus plain
**total** direct time including post-return work. It reuses the same
30 instrumented Arm QEMU boots, 100 generations each, with 6,000
calls. The boots span five archives and multiple schedules. No new
guest ran and these measurements cannot qualify the 30-pair campaign.
The [failed baseline](../../dec29/trace-bounded/) still stands.

## Fixed-sample sensitivity

Fifteen boots already met both direct limits. For each remaining
boot, keep the plain arm fixed and ask how much shorter the selected
elapsed intervals would have to be in **every traced sample**, at
a common fractional reduction. Every row below is a separate
calculation on the same fifteen boots. Counts overlap.

| Traced intervals reduced | Reachable | Still outside at 100% | Required range among reachable |
|---|---:|---:|---:|
| Post-IPC validation and publication | 6 | 9 | 7.98–98.91% |
| Serial entry to pre-reply | 6 | 9 | 6.70–94.96% |
| Call and ReplyRecv retries | 11 | 4 | 6.25–98.16% |
| Dispatch | 9 | 6 | 1.02–71.26% |
| Resume | 10 | 5 | 1.18–78.89% |
| Dispatch and resume | 10 | 5 | 0.56–35.58% |
| Dispatch, resume and post-IPC | 10 | 5 | 0.54–33.80% |
| Dispatch, resume and retries | 14 | 1 | 0.56–97.29% |

[Per-boot JSON](ranks.json) gives the sum of ranks 50 and 51 and
rank 99 for each original arm in 62.5 MHz ticks. Each intervention
field gives minimum basis points, zero for an original direct pass
and null for unreachable. Round saved ticks down after adding the
selected disjoint spans. Keep at least one tick and sort all 100
again. Increasing savings cannot increase any order statistic.
Binary search finds the first reduction meeting both strict inequalities
in [criteria](criteria.txt). Unit tests include equality, ties at the
median, a change of tail identity and savings requiring exactly 100%.

This is deliberately optimistic for a traced-only speedup. A service
or scheduler change can affect plain calls too, change other intervals
and reorder events. Each span measures elapsed time including possible
interrupt, preemption and emulator delay. It cannot assign CPU cost.
No inference about batch, combined time or physical hardware follows.

## Residual tail

A [follow-up](residual.txt) retained every crossing after removing
dispatch, resume and both retries. The phases array follows the
[original order](../../../../xtask/src/qualification/trace_position_phases.rs)
from preparation through decode. Post-IPC time is separate.

In [kernel-clock](../../dec28/trace-kernel-clock/), eight-1 has plain
p99 145,958 ticks, hence a strict maximum of 160,553 ticks at rank 99.
One traced observation may exceed that maximum. Two remain.

| Generation | Residual ticks | Of which syscall return through decode | Post-IPC |
|---|---:|---:|---:|
| 1 | 1,599,779 | 1,577,871 | 6,102 |
| 50 | 223,983 | 221,919 | 393 |

Both crossings occur without either budget retry. Future scheduling
probes should cover the requester between the return stamp and end
of decode as well as blocked IPC. Treating this time as pure decoder
work would overstate the case for rewriting the decoder.

## Replay

Run from this checkout with the cached dependencies and [toolchain](versions).

    sha256sum -c docs/qualification/dec31/trace-position-phases/csv.sha256
    make GUEST_OS=none qualification-trace-position-phases-replay
    make GUEST_OS=none qualification-trace-{kernel-clock,dual-eight,retry-clock,request20,all-wakes}-replay
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[Input hashes](inputs), [combined replay](replay.gz), [five separate
replays](regressions.gz) and [host suite](host.gz) passed. The focused
host result was 676 passed and 162 ignored. Exit codes accompany logs.
[First compile](extract.gz) needed an explicit integer type. The
[initial extraction](initial.gz) and [residual extraction](residual.gz)
rejected the empty and then superseded reference respectively. The
final replay requires the complete pinned JSON and previous position
summary. The input manifest and capture uniqueness checks remain in force.

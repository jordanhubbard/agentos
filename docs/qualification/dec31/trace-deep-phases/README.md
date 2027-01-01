# How much batch delay can the final phases explain?

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Order](order) · [Launch revision](base) ·
[Reader parent](reader) · [Toolchain](versions)

Two [ordinary grouped boots](../trace-deep-group/) needed changes
in at least seven batches under a hypothetical 50 ms savings limit
per batch. This diagnostic asks whether the measured intervals after
the 64th decision are long enough to cover both batch and combined
cost misses. It cannot identify where the uninstrumented boots
spent time. Capturing the intervals changes code and may change
scheduling. No diagnostic boot can count toward qualification.

## Method

Use the same requester ELF with original (deep) or paired (deepgroup)
collector. All launches keep the deeper 4 / 100 ms requester and
2 / 50 ms service and collector except restored stock. Under exhaustion
both arms run one direct call and 64 batch calls including four
denials per generation. The guest measures time at 62.5 MHz.
The three intervals run from the last decision sample to Signal entry,
from entry to the first sample on resume, and from resume through
the final tail check. These elapsed intervals include preemption and
host delays. They do not isolate the CPU cost of any operation.

For each subset, add its disjoint durations in each generation.
At cap C subtract the smaller of that sum and C from the traced batch
and from that generation's combined time. Keep plain and direct
samples fixed. Independently sort each resulting 100-sample series.
Use the original strict median rate loss below 5% and p99 growth
below 10%. Increasing C cannot increase any rank. Binary search gives
the first passing integer cap per scope and the larger finite cap
satisfies both. Zero means both already passed. Null means that
even removing all measured time in those intervals cannot make both
pass. A finite cap describes an optimistic bound, with no claim that
the time is removable or that direct costs passed.

## Reproduction

Follow the [isolated Arm QEMU procedure](../trace-asymmetric/#reproduction)
using the revisions above and the recorded order. Use test-trace-slices
for both experimental profiles. Apply the [requester patch](../trace-request-depth/deep.patch.gz)
alone for deep and the [joint patch](../trace-deep-group/trial.patch.gz)
for deepgroup. Reverse after each boot. Finish with an unpatched
test-trace-paired launch. Save each log, exit code and image digest as
in that procedure, plus the link receipt before rebuilding.

```sh
sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain}.elf >"$SCHED_WORK/paired/$n.elf"
```

Use llvm-objdump -d on child_spawn_parent.elf for each first build.
Unset SCHED_WORK for the archived results or point it to new evidence
with matching identities. Run from this checkout.

```sh
make GUEST_OS=none qualification-trace-deep-phases-replay
cargo test --locked --offline -p xtask --lib phase_caps_match_exhaustive_strict_ranks
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

The first two columns after the boot name give observed median rate
loss / p99 growth in percent. Remaining columns give the least cap in
ticks to meet both scopes with the indicated credit. A dash is null.
Signal includes the interval until the caller resumes. Wait starts
at that sample and includes the final check.

| Boot | Batch | Combined | Append | Signal | Wait | Signal + wait | All three |
|---|---:|---:|---:|---:|---:|---:|---:|
| deep-1 | -222.54 / 51.72 | -239.9 / 51.53 | — | — | 2609508 | 2609508 | 2609508 |
| deep-2 | 74.27 / -31.03 | 73.67 / -31.02 | — | — | — | — | — |
| deep-3 | 6.72 / 46.47 | 7.2 / 46.51 | — | — | — | — | — |
| deepgroup-1 | -23.78 / 31.7 | -23.09 / 31.68 | — | — | 2719390 | 2719390 | 2719390 |
| deepgroup-2 | 12.96 / 1.99 | 18.47 / -25.83 | — | — | — | — | — |
| deepgroup-3 | 86.16 / 30.35 | 86.14 / 30.89 | — | — | — | — | — |

In deep-1 and deepgroup-1 the wait alone has enough elapsed time
at caps of 41.75 and 43.51 ms respectively. Deep-1 still fails the
direct scope. Even deleting all three intervals leaves batch median
rate losses of 64.53%, 8.06% and 86.04% in deep-2, deepgroup-2 and
deepgroup-3. Deep-3 retains 12.29% batch p99 growth.

The [replay](replay.gz) counts STATUS elapsed intervals of at least
25 ms. Across 36,000 permitted and 2,400 denied calls per arm, plain
has 309 and 17 long calls respectively, traced has 310 and 19. The
similar totals do not establish equal timing at the median or p99.
The next comparison should examine how long calls cluster within
generations and how their positions affect ranks. Another change
confined to final publication cannot close four frozen measurements.

## Validation

All six diagnostics and restored stock [passed protocol](paired/).
The requester disassemblies match. [Host checks](host.gz) passed
with 689 focused tests and 180 ignored. The [unit check](unit.gz)
compared the search with integer enumeration over caps 0 through 14
on synthetic rank cases. [Regressions](regress.gz) replayed deep-group,
asymmetric, wake-bounds, call-spans and request40. In fresh copies of
paired under SCHED_WORK, replacing deep-2 with deep-1 failed on
[duplicate timing](duplicate.gz). Changing the first deepgroup-1
Signal row to `signal-slices 1 2 1` failed on [invalid timing](malformed.gz).
No production changes, new OS gate, physical result or promotion.

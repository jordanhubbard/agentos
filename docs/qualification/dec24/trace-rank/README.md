# Which request sets the direct trace p99?

[Criteria](../../acceptance.md#direct-p99-phase-attribution-492) ·
[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[In-place batch experiment](../trace-span/README.md)

The maximum can fall in a different generation and a different phase
from the p99 observation. The paired [requester](../../../../tests/child-spawn/parent_pd.c)
now retains two samples per mode, ranked by total elapsed ticks with
earlier generations winning ties. With exactly 100 samples the second
entry sets p99. The [contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
defines the serial prefix. Only paired images emit both ranks.

No new reads of the 62.5 MHz clock, capabilities, shared memory
mappings or wakeups are required. Updating the extra samples occurs
after the measured call and can still perturb later scheduling.
The requester prints them after all 100 generations. The traced
individual includes validation and publication. Notification and
waiting for drain remain in the batch. The IPC interval includes
suspension, server work and return. Neither interval measures CPU
time. A delay inside the IPC interval alone cannot identify the
responsible thread or exclude interference from earlier tracing.

The [host](../../../../xtask/src/cmd_test.rs) verifies the two phase
sums against their exact ranks and generations for each mode and
requires zero notification time. A new paired boot must include
both rows. Legacy archives retain their original peak-only reports
on offline replay. The measured cost and deadline limits are unchanged.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) with
the December 23 qualification lock. Start in a private Linux clone.
The soak, compilation and some regression checks overlapped these boots.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_PAIRED AOS_TRACE_BATCH
cargo test --locked --offline -p xtask direct_p99
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 24-27 make test-trace-paired QEMU_TEST_TIMEOUT=240 >"$i.log" 2>&1
  sha256sum _build/qemu_virt_aarch64/agentos.img
  grep -E '^peer-p99-phases | timing \{' "$i.log"
done
```

[First three source hashes](code.sha256) identify the initial
diagnostic run. The [final reader](final.sha256) factors the live
profile check into its own function and adds negative tests. Both
use the same target sources. See [xtask results](xtask.txt).

## Initial diagnostics

Each cell gives ticks for the status request through return and the
subsequent validation and publication interval. Notification is shared
with the batch. The direct baseline includes validation without publication.

|Serial|Measurements|Plain generation|Plain IPC + validation|Traced generation|Traced IPC + validation and publication|Direct rate loss|
|---|---|---:|---:|---:|---:|---:|
|[1](1.txt)|[1](1.json)|90|2,858,552 + 69|35|2,596,995 + 238|6.23%|
|[2](2.txt)|[2](2.json)|2|2,917,199 + 47|72|183,611 + 309|3.95%|
|[3](3.txt)|[3](3.json)|3|2,885,258 + 60|59|2,729,147 + 298|2.59%|

All three boots met the protocol, deadline, batch and combined limits.
Boot one missed the individual rate target. The unusually large
difference between plain and traced IPC on boot two cautions against
inferring a speedup. These observations do not measure publication
at the median. Keep the three pilots separate from the campaign.

## Full diagnostic campaign

Using the original writer and periods, run
`taskset -c 24-27 make qualification-trace-paired` with the same
environment as above. This [run](series/result.json) took 1,037.903 s
and returned Make exit 2. All 30 boots passed functional and deadline
checks. Every boot must meet both cost limits in each mode. Only 9 did.
The [per-boot reports](series/timings.json) retain every miss.

|Interval|Boots passing both limits|
|---|---:|
|Individual request through publication|11/30|
|Batch through observed consumption|25/30|
|Combined timed work|24/30|

The [independent check](../../../../xtask/tests/trace_rank.rs)
verifies raw log digests and exit codes, recomputes both p99 identities,
matches the reported phases, and [counts misses](attribution.txt).
Fourteen boots missed individual rate, nine missed individual p99
and four missed both. In seven of those nine latency misses, elapsed
time through IPC alone reached 110% of plain p99 on that observation.
This does not predict the rank after changing the system. In boots
[13](series/13.log) and [26](series/26.log) the long interval followed
IPC return, lasting 2,995,518 and 2,557,700 ticks respectively.
A scheduling interruption between reads can appear in either interval.
The direct rate misses need observations near the median. Optimizing
the copy alone cannot explain all nine tail misses.

The campaign used the [final reader and target](final.sha256).
[Additional inputs](build.sha256) list tracked implementation changes
since 23197e076a in the private build checkout. The [host suite](test-host.txt)
and [45 default QEMU checks](gate.txt) passed in a separate checkout.
The default gate does not enforce the trace cost target.

### Replay without QEMU

Use the same Cargo.lock as above and run from the repository root.

```sh
cargo test --locked --offline -p xtask --test trace_rank -- --nocapture
AOS_TRACE_REPLAY="$PWD/docs/qualification/dec24/trace-rank/series" make qualification-trace-paired
```

The first command checks the evidence. The second must still fail
the cost gate. The [replay summary](replay.json) reproduced the same
counts and all 30 sample objects matched. The final reader also
reproduced the [prior paired](paired-replay.json) and
[prior control](control-replay.json) campaign summaries and every
sample in the [original archive](../trace-paired/README.md).

The [binding-aware reader](../trace-asym/README.md#verifying-the-pressure-schedule)
now reports the missing profile receipt first on this archive.
It preserves the cost misses. Comparing all 30 sample objects with
only the new schedule_verified field removed reproduced every value.

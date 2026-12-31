# Where the first direct serial call spends extra time

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Inputs](csv.sha256) · [Replay](combined.gz) ·
[Expected summary](summary.json)

The [order reversal](../trace-invert/) found a higher first-call
median already at IPC return. This separate analysis reuses the
earlier paired requester, kernel and serial service timestamps.
It covers 6,000 direct calls in 3,000 generations across 30 archived
instrumented QEMU boots. No new VM ran for this comparison.

**The largest median difference is after the accepted Call budget
check and before the serial service records entry.** This holds in
all 30 boots, including when both calls completed without a budget
retry. The interval includes kernel dispatch, any wait to run and
the service's return from receive. It does not measure pure kernel
CPU time. The elapsed difference persists on odd and even generations.

## Matched observations

For each generation subtract the second elapsed interval from the
first. Positive means the first was slower. The counts below sum
pairs. Each range spans the smallest through largest **per-boot
median difference**, in ticks at 62.5 MHz. Per-boot medians of paired
differences can differ from differences of marginal medians.

| Pairs | First slower / total | IPC | Dispatch | Service | Resume | Omit dispatch and resume |
|---|---:|---:|---:|---:|---:|---:|
| All | 2516 / 3000 | 1395–3035 | 741–1754 | 13.5–182 | 387.5–852.5 | 5–343.5 |
| Neither retried | 2249 / 2335 | 1457–3067 | 816–1864.5 | −3–188.5 | 403.5–859 | 56–362.5 |
| Neither retried, odd | 1135 / 1173 | 1413–3256 | 809–1760.5 | −7.5–188.5 | 427–1075 | 70–357.5 |
| Neither retried, even | 1114 / 1162 | 1430–3439.5 | 794–2061 | 2.5–184.5 | 387–1100.5 | 40–402 |

On odd generations the traced call ran first. On even ones it ran
second. A retry means either a requester Call or a serial ReplyRecv
budget retry. Only the first call retried in 202 pairs, only the
second in 374, and both in 89. The no-retry subset is descriptive.
It can still include interrupt, scheduling and host delays.

The [reader](../../../../xtask/src/qualification/trace_position_phases.rs)
checks that nine disjoint spans reconstruct direct time through IPC
return, excluding subsequent validation and publication. They are
request preparation, time to first Call check, Call retry, dispatch,
service, time to first ReplyRecv check, ReplyRecv retry, resume and
reply decode. Service spans the service entry to its pre-reply stamp.
Resume spans accepted ReplyRecv check through user return. The reader
subtracts each omitted span from both calls before differencing and
sorting. Omitting service alone leaves 1344.5–3013.5 ticks in the full
set. Omitting both dispatch and resume leaves 5–343.5. Neither
subtraction predicts a scheduler change or a real achievable saving.

These results prioritize the two IPC handoffs over more STATUS handler
edits for the first-call effect. They cannot distinguish emulation
overhead from a scheduling or address-space effect. The observer can
perturb these intervals. Earlier [long Call retries](../../dec28/trace-kernel-clock/)
remain relevant to p99. Different schedules and probes cannot form
a single 30-boot campaign. All prior misses stand.

## Reproduce

Use this checkout with the Linux Rust dependencies already cached.
The [reader parent](reader-base) and archives retain the original
build and probe context. Run from the repository root.

    make GUEST_OS=none qualification-trace-position-phases-replay
    sha256sum -c docs/qualification/dec31/trace-position-phases/csv.sha256
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The aggregate replay checks the exact CSV paths and digests, uniqueness
of all 30 captures across archives, original boot checks, pair order,
phase sums and the independently tabulated summary. The POSITION_PHASES
lines include the CSV digest since boot names recur. The clean, odd
and even keys in summary.json all exclude pairs with any retry.
The individual [targets](targets) cover
[kernel](../../dec28/trace-kernel-clock/),
[dual](../../dec28/trace-dual-eight/),
[retry](../../dec28/trace-retry-clock/),
[short requester](../../dec28/trace-request20/) and
[all wakes](../../dec28/trace-all-wakes/).
The two empty CSVs from failed early kernel probe development remain
in the [original record](../../dec28/trace-kernel-clock/README.md).
They have no matched calls and are outside the five six-boot sets.

[Host checks](host-final.gz) passed with 675 focused tests and 160
ignored. Negative tests cover missing calls, wrong generation or arm,
a changed resume interval, signed ties and empty subsets.
[Seven replays](groups-final.gz) passed, including the previous
order and short-period comparisons. Sorting the POSITION_PHASES
lines gave identical reports for all 30 boots in the five individual
archive runs and the aggregate replay.

    e=docs/qualification/dec31/trace-position-phases
    taskset -c 24-27 make -k GUEST_OS=none $(cat "$e/targets") qualification-trace-invert-replay qualification-trace-short-pair-replay

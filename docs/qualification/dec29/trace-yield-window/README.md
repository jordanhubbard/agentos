# Serial RX deadlines with grouped calls and child Yield

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Launches](launches) · [Reader](../../../../xtask/src/qualification/trace_rx_space.rs)

## Two different failures in the existing gate

The previous [gate and isolated retry](../cm5-native-transfer/#os-regression-gate)
used the original interleaved order. Every even generation places
64 untraced calls between the traced direct call and the traced batch.
Both failures occurred on even generations, with zero wait-loop yields.

| Capture | Generation | Host inputs | Signal start | Signal return | End |
|---|---:|---:|---:|---:|---:|
| Gate | 76 | 2 | 59,687,300 | 62,690,679 | 62,705,203 |
| Retry | 22 | 1 | 66,202,626 | 69,283,872 | 69,285,469 |

Times are guest ticks from the start of the traced direct call. The
limit is strictly below 62,500,000. The first run expired during the
notification syscall interval. The retry had already crossed the limit
before it started. An interval includes any time descheduled.

Replay checks the original launcher verdict, guest counters, ordered
decision records and host injection count. The host sends on batches
10 and 50. The guest verifies the first payload after batch 40. The
test rejects swapped expiry boundaries, altered counters and images,
missing or additional input and an inconsistent launcher report.
The successful alternate-affinity retry also goes through the original
interleaved verifier. All three remain separate from the new boots.

## Experiment

Both new images use the [existing contiguous order](../../dec28/trace-rx-adjacent/).
The 65 plain calls stay together, as do the 65 traced calls. Each arm
goes first 50 times. Timing covers each full window and also the
individual segments. Traced elapsed time must match the drain counter.
The [trial patch](candidate.patch.gz) changes two things together.
After signalling once, the child repeatedly yields on generations
1–100. The single producer checks room for the 19-byte direct and
75-byte batch records together. It still publishes each separately,
falls back to independent appends on wrap or insufficient space and
issues one wake. See the [writer](../../dec28/trace-pair-space/pair_space.h).
The reader can observe unpublished bytes and must follow the release
cursor. Child cooperation cannot enforce a CPU bound on a hostile task.

One AArch64 virt TCG vCPU runs the seL4 release kernel. The host was
shared. Some host tests ran on separate CPUs during acquisition.
These observations cannot isolate either patch component's effect.
The window sum tracks the two observed disjoint intervals. It excludes
time between arms. Adding the even generation's plain batch to the
traced window is a sensitivity check only. Changing order also changes
scheduling.

## Results

Keep the original writer and interleaved gate. All six regular RX
boots met the functional deadline. Every candidate and control missed
at least one cost limit. Cells show median rate loss / p99 latency
increase in percent against the same boot's plain calls. Limits are
strictly below 5 / 10. The sum adds the measured components and the
window includes intervening setup. Maximum traced drain is in ms.

| Boot | Direct | Batch | Sum | Window | Max drain |
|---|---:|---:|---:|---:|---:|
| [stock-1](stock-1.log.gz) | 6.03 / 1.29 | 33.83 / 38.58 | 33.70 / 37.62 | 33.70 / 37.61 | 650.87 |
| [yw-1](yw-1.log.gz) | 12.09 / −0.97 | 46.17 / 19.68 | 46.04 / 5.81 | 46.06 / 5.81 | 570.64 |
| [yw-2](yw-2.log.gz) | 28.97 / 4.32 | 2.93 / −0.37 | 3.57 / −0.39 | 3.42 / −0.39 | 494.38 |
| [stock-2](stock-2.log.gz) | 16.45 / 107.04 | −23.84 / 9.01 | −47.60 / 9.59 | −47.61 / 9.59 | 700.91 |
| [stock-3](stock-3.log.gz) | 11.76 / 17.39 | 24.71 / 40.03 | 24.66 / 38.49 | 15.09 / 38.48 | 757.08 |
| [yw-3](yw-3.log.gz) | 7.75 / 2.80 | 39.07 / 49.90 | 38.89 / 61.48 | 38.88 / 61.48 | 648.20 |
| [yw-pressure](yw-pressure.log.gz) | −16.72 / 17.74 | 24.61 / −29.01 | 24.74 / −41.99 | 24.74 / −41.99 | 651.22 |
| [stock-pressure](stock-pressure.log.gz) | −1.06 / −49.92 | −4.23 / −16.38 | −48.58 / −15.04 | −48.58 / −15.04 | 601.33 |

All eight boots passed the workload checks, including 40 bursts of
1,024 bytes on the two pressure boots. Only stock-pressure met all
cost limits. The [six ordinary runs](ordinary.gz) showed a direct
rate miss even through IPC return on yw-1, yw-2 and stock-2, compared
with each boot's full plain median. Removing publication time alone
cannot fix those recorded medians. On yw-3 the miss appeared after
return. Its traced window plus the plain batch at generation 54
was 62,526,156 ticks. On stock-3 at generation 76 the corresponding
sum was 62,857,572. Neither sum is a deadline violation in grouped
order. The two windows have separate deadlines.

[All-capture replay](replay.gz) passed. The [cost screen](screen.gz)
failed for all four candidates. [Host tests](host.gz) passed with
657 focused library passes and 131 ignored. The experiment was reversed.
No RX evidence counts toward the ordinary 30-boot campaign. No new
full gate was run for this host verifier. The prior failed gate stands.

## Reproduction

Use a clean disposable checkout and the [paired setup](../../dec24/trace-paired/#procedures)
with the SDK in versions. The reader pins the captured image hashes.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
proof=docs/qualification/dec29/trace-yield-window
scratch=$(mktemp -d)
w=$(mktemp -d)
gzip -dc "$proof/candidate.patch.gz" >"$scratch/candidate.patch"
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH SCHED_WORK
active=no
restore_yield_window() {
 if test "$active" = yes;then git apply -R "$scratch/candidate.patch"; active=no;fi
}
trap restore_yield_window EXIT
for n in stock-1 yw-1 yw-2 stock-2 stock-3 yw-3 yw-pressure stock-pressure; do
 case "$n" in yw-1|yw-3) git apply "$scratch/candidate.patch";active=yes;;stock-2|stock-pressure) restore_yield_window;;esac
 target=test-serial-rx-adjacent
 case "$n" in *pressure) target=test-serial-rx-pressure-adjacent;;esac
 echo "$n $(date -u)" >>"$w/launches"
 rc=0;timeout -k 10 550 taskset -c 24,26,28,30 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$scratch/$n.log" 2>&1 || rc=$?
 echo "$rc" >"$w/$n.rc";gzip -nc "$scratch/$n.log" >"$w/$n.log.gz"
 echo "$n $rc";grep -E 'trace-images-v2|^FAIL \[' "$scratch/$n.log"|cut -c1-180 || true
done
make GUEST_OS=none qualification-trace-yield-window-replay SCHED_WORK="$w"
make GUEST_OS=none qualification-trace-yield-window-screen SCHED_WORK="$w"
```

Replay checks evidence integrity. The separate screen also requires
all candidate cost limits on every candidate boot. The interleaved
controls always come from the original committed gate logs.

```sh
make GUEST_OS=none CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all' test-log-ring-host test-trace-pair-space
make GUEST_OS=none qualification-trace-rx-space-replay qualification-trace-rx-adjacent-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
```

The [sanitized writer tests](ring.gz) covered all 4,080 offsets, eight
capacities and 50,000 concurrent paired publications. [Older RX
replays](legacy.gz) passed. A [duplicate challenge](duplicate.gz)
substituted both stock-1 files for stock-2 in a scratch copy and
reran the replay target. It rejected the identical guest series.

# Short serial periods with limited refill capacity

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launches](order) · [Versions](versions)

The [retry clock](../../dec28/trace-retry-clock/) recorded fewer failed
Call budget checks in three boots with eight extra refills at both
endpoints. Some waits for eligibility remained long. The
[short pair](../trace-short-pair/) comparison shortened both periods
with full refill capacity. This trial crosses these changes on one
source base. Each endpoint uses a separate active scheduling context.
Budgets scale with the period to retain a nominal 4% reservation.

| Build | Requester and serial budget / period | Extra refills at each |
|---|---|---:|
| Stock | 2 / 50 ms | 56 |
| [dual8](dual8.patch.gz) | 2 / 50 ms | 8 |
| [shortpair](shortpair.patch.gz) | 1 / 25 ms | 56 |
| [short8](short8.patch.gz) | 1 / 25 ms | 8 |

The collector keeps 2 / 50 ms and 56 extra refills. All flags remain
zero. Priorities are 150, 225 and 235 for requester, serial and collector.
The private root checks the arguments of successful SC configurations
against the roles before reporting binding. No change to IRQ binding,
kernel, STATUS, log transport, time source, loss accounting, authority,
one-second deadline or paired order. No host plugin observes these runs.

## Results

**Reject short8.** All twelve paired QEMU boots passed protocol checks.
Only stock-1 met all six cost limits. The separate short8 RX pressure
boot and restored stock boot passed. Keep production unchanged and the
[30-boot requirement](../../dec29/trace-bounded/) open.

Each cost cell shows median rate loss / p99 latency increase in percent.
Negative values favor tracing. The last two columns show batch medians.

| Boot | Direct | Batch | Combined | Plain ms | Traced ms |
|---|---:|---:|---:|---:|---:|
| stock-1 | -0.17 / -92.01 | 2.74 / 0.09 | 2.71 / 0.14 | 46.044 | 47.339 |
| stock-2 | -2.61 / 704.43 | -0.05 / 21.74 | -0.66 / 23.26 | 44.875 | 44.855 |
| stock-3 | 4.6 / 7880.9 | 1.04 / 0.54 | 1.98 / 0.52 | 45.981 | 46.464 |
| dual8-1 | 10.56 / 2358.14 | 5.54 / 33.7 | 5.53 / 33.83 | 44.533 | 47.145 |
| dual8-2 | 8.67 / 116.6 | -30.16 / 0.66 | -4.33 / 2.41 | 34.213 | 26.285 |
| dual8-3 | 8.06 / -86.45 | -5.51 / 0.45 | -5.56 / 0.45 | 45.611 | 43.228 |
| shortpair-1 | -5.15 / -1.55 | 6.33 / 82.12 | 23.38 / 55.38 | 25.176 | 26.876 |
| shortpair-2 | 5.91 / -0.37 | 35.99 / 11.75 | 35.96 / 0.22 | 25.224 | 39.404 |
| shortpair-3 | 2.05 / 6.37 | 8.75 / 22.68 | 10.73 / 22.74 | 25.197 | 27.613 |
| short8-1 | 8.62 / 32.42 | 48.43 / 29.07 | 48.61 / 41.48 | 25.231 | 48.928 |
| short8-2 | 1.61 / -96.71 | 48.08 / -11.85 | 48.05 / 19.91 | 25.308 | 48.744 |
| short8-3 | 2.15 / -4.34 | 7.5 / 29.28 | 7.59 / 41.96 | 25.243 | 27.291 |

Direct STATUS IPC counts across 300 samples per arm per build follow.
The 50 ms column is included in the 25 ms count. Individual calls
within the batch are outside this measurement.

| Build | Plain ≥25 ms | Plain ≥50 ms | Traced ≥25 ms | Traced ≥50 ms |
|---|---:|---:|---:|---:|
| stock | 5 | 0 | 6 | 0 |
| dual8 | 4 | 0 | 7 | 0 |
| shortpair | 2 | 0 | 0 | 0 |
| short8 | 0 | 0 | 1 | 1 |

Few long direct calls coexisted with poor batch throughput. In the
[exploratory split](batch-criteria.txt), 47, 37 and 34 of the 100
pairs per short8 boot crossed from below 37.5 ms plain to at least
37.5 ms traced. The reverse counts were 7, 7 and 11. Traced totals
above or at the split were 64, 58 and 48. This helps explain why the
third median remained low. Elapsed intervals alone cannot identify
scheduler events or establish causation.

[Replay](replay.gz) passed. The [screen](screen.gz) correctly exited
2 with “short8 passed 0 of 3 paired cost checks”. Substituting short8-1
for dual8-1 and duplicating stock-1 as stock-2 were both rejected
([image](swapped.gz), [timing](duplicate.gz)). The [69 archived targets](final-archive.gz)
and [host tests](host.gz) passed, including 682 passed and 167 ignored
in the xtask library. This diagnostic makes no physical timing claim.

## Reproduce

Use a fresh disposable checkout of [base](base) with the pinned vendor
revisions, both SDK variables set to the recorded SDK, offline Cargo,
TMPDIR=/var/tmp, and no trace overrides. Use the same lab path for
image pin comparisons. Set e to the absolute archive directory.
From the lab run each line of the recorded order exactly once.

    out=$(mktemp -d)
    mkdir "$out/paired"
    while read -r n stamp; do
        v=${n%-*}
        t=test-trace-paired
        case "$v" in
            stock|restored) v= ;;
            rx) v=short8; t=test-serial-rx-pressure ;;
        esac
        git diff --exit-code || exit 1
        if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply - || exit 1; fi
        f="$out/paired/$n"
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
        if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -R - || exit 1; fi
        git diff --exit-code || exit 1
        echo "$rc" >"$f.rc"
        gzip -nk "$f.log"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
    done <"$e/order"

From the evidence checkout with the [reader](../../../../xtask/src/qualification/trace_short_refill.rs)
use SCHED_WORK="$out" for a fresh run or unset it to check these captures.

    make GUEST_OS=none qualification-trace-short-refill-replay
    make GUEST_OS=none qualification-trace-short-refill-screen
    cargo test --offline --locked -p xtask --lib short_refill_binding
    taskset -c 24-27 make -k GUEST_OS=none $(grep -vx qualification-trace-batch-budget-replay "$e/regressions")
    taskset -c 24-27 make GUEST_OS=none qualification-trace-batch-budget-replay SCHED_WORK="$PWD/docs/qualification/dec25/trace-batch-budget"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

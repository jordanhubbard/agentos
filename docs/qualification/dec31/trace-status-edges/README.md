# Where batch STATUS calls spend elapsed time

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Launch revision](base) · [Toolchain](versions)

The [serial20 trial](../trace-serial20/) shifted many batch peaks into
15–25 ms without lowering total STATUS time. This diagnostic keeps its
4/100 ms requester, 0.8/20 ms serial and 2/50 ms grouped collector on one
Arm virt TCG vCPU. All three active contexts retain 56 extra refills.
Both arms run under pool exhaustion with unchanged request and reply
frames, slot checks, ordered decisions, single notification and one
second through drain.

The [lab patch](trial.patch.gz) marks four guest counter readings in x9
with Arm hints 96–99. The [host plugin](probe.c) records the counter,
CLOCK_MONOTONIC and vCPU thread CPU clock at each hint. The windows are

1. Requester entry to serial STATUS branch, including header checks.
2. STATUS branch through reply encoding, including authorization.
3. Encoded reply through ReplyRecv and requester validation to return.

Each includes scheduling and instrumentation. The middle interval
excludes initial decoding. A host thread can run the kernel, other PDs
or QEMU itself. Host wall minus CPU includes blocked and descheduled
time and sampling skew. These measurements cannot assign CPU time to
a PD or distinguish waiting for replenishment from other delays.
Markers identify instructions by encoding alone. Use only with these
private disposable guests. No application data or message registers
are read. See [requester](child_spawn_parent.asm.gz) and
[service](serial_pd.asm.gz) disassembly.

Each compressed rows file has a one-based sequence then four triples
of counter ticks, wall ns and CPU ns. Replay checks all 12,800 calls
per boot in alternating order against the serial sums, peaks and
counts at 25 ms for each of 100 generations, two arms and separate
60 allowed and four denied decisions. Counts are for batch calls only.
The largest phase wins each call, with ties going to the earliest.

## Results

Across [three boots](paired/), counts below give calls dominated by
request / handler / return. The interval is the entire caller duration.

| Arm | Under 15 ms | 15 to under 25 ms | At least 25 ms |
|---|---:|---:|---:|
| Plain | 11283 / 6 / 7458 | 285 / 6 / 138 | 19 / 0 / 5 |
| Traced | 11411 / 10 / 7346 | 273 / 10 / 132 | 9 / 0 / 9 |

Of 415 traced calls in the middle band, the handler dominated only
10. It occupied 11,305,278 of 461,829,160 guest ticks (2.45%).
The vCPU thread accumulated 1.009 s CPU over 7.370 s host wall
in these calls (13.69%). For the 429 plain calls in the same band
the handler occupied 1.43% of guest ticks and CPU/wall was 13.59%.
Both arms show substantial intervals outside execution of that thread.

All three diagnostic boots passed protocol but missed the cost limits.
Values are median rate loss / p99 latency increase in percent.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| edge1 | 2.47 / 1981.43 | 44.10 / 6.30 | 42.34 / 6.44 |
| edge2 | 12.36 / 10.47 | 21.69 / 38.46 | 14.46 / 38.45 |
| edge3 | 1.21 / -21.62 | 38.20 / -26.74 | 37.31 / -26.73 |

An exploratory [replay](replay-final.gz) gives each traced batch up to
a uniform cap in savings, limited by its observed time in a selected
phase across all calls or the full duration of calls in the middle band.
It keeps at least one batch tick, holds direct and plain measurements
fixed and reranks all 100 observations. Minimum cap in guest ticks for
both batch and combined costs strictly below 5% rate loss and 10% p99
growth follows. A dash means even removing all eligible time fails.

| Boot | Request | Handler | Return | 15 to under 25 ms | All calls |
|---|---:|---:|---:|---:|---:|
| edge1 | 1071866 | — | — | 1032945 | 1020499 |
| edge2 | — | — | — | — | 1899517 |
| edge3 | 830577 | — | — | 901731 | 826417 |

A handler-only speedup has little support here. The second boot also
rules out an explanation confined to the middle band under this model.
Look at thread blocking and scheduling on both sides of IPC before
changing serial code. Changing execution could move delays or alter
the control costs. No counterfactual earns a pass.

## Reproduction

Use the [isolated lab setup](../trace-asymmetric/#reproduction) and
pinned [versions](versions). From the submitted checkout, set lab to
the clean launch clone at base. Compile the observer on little-endian
Linux with GLib and the pinned QEMU 10.2.1 header. Use fresh directories.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
e=$PWD/docs/qualification/dec31/trace-status-edges
d=$(mktemp -d)
mkdir "$d/paired"
curl -fsSL https://raw.githubusercontent.com/qemu/qemu/v10.2.1/include/qemu/qemu-plugin.h -o "$d/qemu-plugin.h"
make GUEST_OS=none qualification-trace-status-edges-probe SCHED_WORK="$d"
(
    cd "$lab"
    test "$(git rev-parse HEAD)" = "$(cat "$e/base")"
    test -z "$(git status --porcelain)"
    gzip -dc "$e/trial.patch.gz" | git apply -
    for n in edge1 edge2 edge3 restored; do
        f="$d/paired/$n"
        target=test-trace-slices
        if test "$n" = restored; then
            gzip -dc "$e/trial.patch.gz" | git apply -R -
            test -z "$(git status --porcelain)"
            unset AOS_SCHED_PROBE AOS_INTERVAL_OUT
            target=test-trace-paired
        else
            export AOS_SCHED_PROBE="$d/edges.so" AOS_INTERVAL_OUT="$f.rows"
        fi
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
        echo "$rc" >"$f.rc"
        gzip -n "$f.log"
        test "$rc" = 0 || exit "$rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
        if test "$n" != restored; then gzip -n "$f.rows"; fi
    done
)
make GUEST_OS=none qualification-trace-status-edges-replay SCHED_WORK="$d"
unset SCHED_WORK
make GUEST_OS=none qualification-trace-status-edges-replay qualification-trace-serial20-replay
cargo test --locked --offline -p xtask --lib private_period_image
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

If interrupted, reverse the private patch in that clone before reuse.
The restored stock launch passed protocol and missed cost. The image
[guard](guard.gz) rejects relabelling the instrumented image as stock.
In separate copies of paired, replacing edge1 rows by edge2, raising
the first guest stamp above the second, or dropping the final row
each failed replay with Make status 2 ([swap](swap.gz),
[reversal](reversal.gz), [short](short.gz)). The [serial20 regression](regress.gz)
passed. The initial replay and host run precede the exploratory cap
calculation. No production image change, OS gate claim, hardware
qualification or replacement for the uninstrumented 30-boot campaign.

Final [host tests](host-final.gz) passed with 692 focused tests and 182 ignored.

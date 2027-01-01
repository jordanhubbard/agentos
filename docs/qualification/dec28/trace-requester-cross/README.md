# Shorter requester period with eight extra refills

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Revision and tools](versions) ·
[Launch order](launches) · [Raw receipts](paired/)

The [40 ms requester](../trace-request40/) saw improved direct tail
latencies. [Fewer refill records](../trace-kernel-clock/) reduced retries
in a separate instrumented sample. This [trial](cross.patch.gz) combines
the two changes in the pressure image. It keeps the requester at 4% CPU
with 1,600 µs per 40,000 µs and eight extra refill records. Serial and
collector each retain 2,000 µs per 50,000 µs and 56 extra records.
Priorities remain 150/225/235. Receipts follow successful bindings.
No kernel change, new capability, service change or larger budget.

On a shared Linux host each Arm virt QEMU runs one Cortex-A57 TCG CPU.
Each ordinary boot measures 100 alternating generations at 62.5 MHz.
Each arm contains one direct STATUS call and 64 calls in a batch under
pool exhaustion. The same eight-word validation and ordered decisions
apply. A traced generation uses one notification, and its one-second
deadline includes any plain work between the direct and batch records.
Elapsed ticks include descheduling. These runs cannot establish physical
latency or isolate the effect of host load.

## Replay

    make GUEST_OS=none qualification-trace-requester-cross-replay
    make GUEST_OS=none qualification-trace-requester-cross-screen

Replay checks the pinned loader and images, exact schedule, pressure,
authority, decisions, recovery, timing ranks, distinct captures, RX and
stock restoration. It also challenges the combined schedule as stock,
40 ms alone and eight records alone. The separate screen additionally
requires all three ordinary candidates to pass every cost limit.
Neither command can qualify a 30-boot series.

## Repeat on QEMU

Use a clean disposable checkout at the revision in versions, initialized
submodules and the indicated SDK in MICROKIT_SDK and SEL4_SDK. Copy this
directory outside the checkout and set DATA to that absolute directory.
Use available host CPUs if the recorded affinity is unavailable. Image
hashes may change on a different build host. The saved replay checks
the archived builds only.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_BATCH SCHED_WORK
scratch=$(mktemp -d)
w="$scratch/run"
mkdir -p "$w/paired"
cp "$DATA/order.txt" "$w/"
patch="$scratch/cross.patch"
gzip -dc "$DATA/cross.patch.gz" > "$patch"
active=stock
restore_trace_schedule() {
    if test "$active" != stock; then
        git apply -R "$patch"
        active=stock
    fi
}
trap restore_trace_schedule EXIT
for n in $(cat "$w/order.txt"); do
    p=${n%%-*}
    if test "$n" = restore; then p=stock; fi
    if test "$p" != "$active"; then
        restore_trace_schedule
        if test "$p" = cross; then
            git apply "$patch"
            active=cross
        fi
    fi
    target=test-trace-paired
    case "$n" in *-rx) target=test-serial-rx-pressure ;; esac
    echo "$n $(date -u +%FT%TZ)" | tee -a "$w/launches"
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$scratch/$n.log" 2>&1 || rc=$?
    echo "$rc" >"$w/paired/$n.rc"
    gzip -nc "$scratch/$n.log" >"$w/paired/$n.log.gz"
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$w/paired/$n.sha256"
    if ! grep -q '100 ordered batches' "$scratch/$n.log" && test "$rc" != 0; then exit "$rc"; fi
done
```

## Decision

Keep stock. The [replay](replay.gz) passed and the
[performance screen](screen.gz) correctly failed with zero of three.
No new 30-boot series was started. All six ordinary boots passed the
protocol and deadline checks. The separate RX image passed the timing
limits and checked 41,608 bytes, 1,300 rejections and four TX checkpoints.
RX cannot replace an ordinary sample. Restoration reproduced stock-1
byte for byte by SHA-256 and passed functional checks.

Each scope gives median rate loss / p99 increase in percent. Negative
values favor tracing. The strict limits are 5% and 10% respectively.
The [cost extract](costs.jsonl) preserves unrounded launcher ratios.
Decisions use guest tick ranks.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| stock-1 | 0.41 / -67.06 | 5.43 / 22.96 | 5.28 / 22.85 | 355.65 |
| cross-1 | 22.09 / -44.05 | 22.6 / -0.24 | 21.72 / 6.48 | 511.34 |
| cross-2 | 20.85 / -47.57 | 38.64 / 34.42 | 37.7 / 34.3 | 502.72 |
| stock-2 | 6.09 / -0.58 | 2.16 / 24.12 | 2.78 / 24.02 | 447.55 |
| stock-3 | 8.83 / 1120.31 | 1.31 / 23.76 | 1.88 / 2.53 | 447.36 |
| cross-3 | 5.41 / 15.35 | 26.44 / 27.7 | 21.73 / 26.44 | 380.71 |
| cross-rx | 1.94 / -22.97 | -9.03 / -39.87 | -17.2 / -39.9 | 373.23 |
| restore | -16.56 / 2.36 | 3.04 / 27.58 | 3.44 / 25.78 | 400.33 |

In every candidate boot even cutting direct elapsed time back to IPC
return leaves a failure. DIRECT_BUDGET reports rate margins of −939
and −685 ticks for the first two boots and a latency margin of −83,349
ticks for the third. In cross-2, saving up to 50 ms from every traced
batch also fails to bring batch or combined ranks within limits.
These are bounds with other measured intervals held fixed. They cannot
predict a rescheduled workload or attribute the time to the collector.
Further work must address delays within the IPC interval.

[Negative replays](negative.txt) on separate copies of cross-1 replaced
the 40 ms schedule with stock, restored the 56-record count alone or
substituted cross-2. Each failed validation. The [history checks](history.gz)
replayed the separate 40 ms, kernel clock and collector refill trials.
The [library suite](lib.gz) passed 645 tests with 95 ignored. See also
[host results](host.gz). Matching rc files preserve exit statuses.

    make GUEST_OS=none qualification-trace-request40-replay qualification-trace-kernel-clock-replay qualification-trace-collector-refills-replay
    cargo test --locked --offline -p xtask --lib
    cargo fmt -p xtask -- --check
    make test-host BUILD_TMP_DIR="$(mktemp -d)"

# Matching kernel budget checks to serial requests

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Build inputs](versions) · [Order](order.txt) ·
[Transcripts and counters](paired/) · [Reader](../../../../xtask/src/qualification/trace_kernel_clock.rs)

## Keep the existing schedule

None of the six ordinary boots passed all cost limits. Reducing the
requester refill count lowered the observed retry count in a separate
instrumented sample. All three uninstrumented candidates still missed
both batch and combined limits. The controls also varied considerably.
Keep #492 open and skip promotion to the 30-boot trial.

Each pair shows median rate loss and p99 latency increase in percent
against that boot's baseline. Negative values mean improvement. Each
scope requires less than 5% loss and less than 10% increase.
See [raw costs](costs.jsonl) and [replay](final.gz).

| Boot in execution order | Direct | Batch | Combined |
| --- | ---: | ---: | ---: |
| stock-1 | 10.84 / 14.57 | 1.41 / −0.07 | 1.58 / −0.04 |
| refill8-1 | 5.04 / 10.20 | 57.02 / 46.18 | 55.98 / 46.06 |
| refill8-2 | −44.40 / 11.73 | 29.71 / 46.69 | 30.15 / 48.60 |
| stock-2 | 5.95 / −98.04 | 77.01 / 3.00 | −4.71 / 2.89 |
| stock-3 | 2.42 / −11.93 | 8.91 / 2.70 | 8.21 / 45.78 |
| refill8-3 | 3.03 / −76.77 | 28.27 / 34.67 | 13.89 / 34.71 |

## What delayed delivery

The [previous clock experiment](../trace-service-clock/) observed long
intervals after both the requester and service had read their clocks.
The new QEMU TCG observer records seL4's budget comparisons inside the
same calls. It preserves requester and service identity across retries.
Each row below covers 200 direct calls on one Arm virt boot. A retry
counts once per affected call. Long means at least 25 ms of guest
elapsed time. The 25 ms diagnostic cutoff does not change any limit.

| Boot | Call retried | ReplyRecv retried | Long delivery | Long Call retry | Long dispatch | Long resume |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| joint-1 | 38 | 0 | 5 | 3 | 2 | 1 |
| joint-2 | 21 | 1 | 5 | 5 | 0 | 1 |
| joint-3 | 31 | 0 | 4 | 4 | 0 | 3 |
| eight-1 | 8 | 0 | 2 | 2 | 0 | 1 |
| eight-2 | 14 | 1 | 3 | 1 | 2 | 0 |
| eight-3 | 12 | 0 | 3 | 3 | 0 | 3 |

On stock settings, 12 of 14 long deliveries spent at least 25 ms
between the first and accepted Call checks. Every such retry window
contained a requester release-queue entry before Call acceptance.
The other two long deliveries were first-generation requests on joint-1.
Between Call acceptance and the service timestamp, that interval can
include work for other clients. The observer saw replies to other
clients in both windows, without identifying their payloads.

The [second configuration](eight.patch.gz) reduced requester extra
refills from 56 to eight. seL4 adds [two minimum records](../../../../vendor/sel4/include/object/structures.h)
to the [extra count](../../../../vendor/sel4/src/object/schedcontrol.c).
The scheduling context allocation, priorities, flags, service and
collector refill counts and all three 2 ms per 50 ms reservations
stayed fixed. Across the three subsequent boots, Call retries affected
34 of 600 requests, down from 90 of 600. Six of eight long deliveries
included a long Call retry with requester queue activity. The other two
were first-generation requests on eight-2. Both recorded service queue
activity before the matching reply transfer. All nine long resumes
across the six boots recorded requester queue activity after transfer.

[Detailed observations](results.jsonl) include the long windows. Queue
events establish co-occurrence in the indicated interval. They cannot
assign the entire delay to a refill. Preemption, the observer itself,
TCG and other jobs on this shared host can influence the elapsed times.
No timing from these six images enters the ordinary cost gate.

## Observer failures and data contract

The observer extends the [verified recipient probe](../../dec24/trace-service-budget/probe.c).
The [first attempt](initial.patch) required every serial reply during
a direct call to be for the requester. It [failed](paired/budget-1.stderr).
The [second](recipient.patch) allowed unrelated replies before Call
acceptance and after the measured transfer. It too [failed](paired/matched-1.stderr).
Both exits produced empty CSV files. They are retained separately.

The [final probe](probe.patch) discards an unrelated accepted reply's
budget sample and continues waiting for the measured recipient. It
retains queue observations. Each window must have exactly one matching
transfer and the accepted service checks must fall inside the requester's
and service's own intervals. The observer reads privileged guest registers
and runs with full emulator authority. Use only on private disposable
test images. No scheduling capability is granted to either endpoint.
No pointer, identity register or IPC payload is written to the CSV.

CSV columns use decimal ticks at 62.5 MHz and one-based ordinals.

| Columns | Contents |
| --- | --- |
| 1 | Direct request ordinal in execution order |
| 2–6, 7–11 | Requester then service first refill amount, consumed ticks, attempts, total queue entries and elapsed ticks between first and accepted checks |
| 12 | Accepted Call check through first matching ReplyRecv check |
| 13–16 | First and accepted Call, first and accepted ReplyRecv counters |
| 17–19, 20–22 | Requester then service queue entries before accepted Call, from acceptance to matching reply transfer, and from transfer through the end marker |
| 23 | Other serial reply transfers observed anywhere in the window |

Dispatch ends at the service's first timestamp after receive. Resume
starts at the accepted ReplyRecv comparison and ends just after the
requester's seL4_Call returns. The host validates the 1,250 tick
minimum and the budget head against the pinned kernel and 125,000
tick reservation. It checks all 30 cross-boot CSV swaps fail. The
regular regression also moves a whole kernel interval beyond the user
reply while preserving the differences, alters counts, overflows a
queue sum and removes a request. Digests detect accidental changes.
The host controls both transcripts and checksums.

## Reproduction

[Host tests](host.gz) and [xtask tests](xtask.gz) passed. The main
xtask suite ran 630 tests and ignored 74. The replay target runs the
archived experiment separately.

In the clean export, [starting with Cargo --locked](clean.gz) failed
because the export lacked a lockfile. Running Make first generated it
offline and [prior replays passed](clean-offline.gz). The [SDK-free
replay](clean-final.gz) reproduced every KERNEL_CLOCK and PILOT row
byte for byte. Replay success means the reader validated the evidence,
including the failed cost thresholds.

For the [offline replay](final.gz) use a clean stock tree. Leave
SCHED_WORK unset. The current sample checks need a C toolchain and
populated Cargo cache. No kernel SDK or plugin is required.

```sh
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
unset SCHED_WORK AOS_SCHED_PROBE AOS_SCHED_OUT
make GUEST_OS=none qualification-trace-kernel-clock-replay
make GUEST_OS=none qualification-trace-service-clock-replay
cargo test --locked --offline -p xtask
make test-host
```

For acquisition, use a disposable initialized checkout with the
[Arm environment](../../runbook.md), the SDK named in versions and
the [QEMU header](../../dec24/trace-scheduler/README.md) in a new
private directory. QEMU 10.2.1 emulates one Cortex-A57 on virt under
TCG. The observer is specific to the pinned ELF instructions. The
[build](rebuild.log) checks the header and kernel hashes. No change
to the kernel is required. The host CPU list refers to this shared
lab host. Some build and test work ran on separate cores during
acquisition.

```sh
set -eu
proof=docs/qualification/dec28/trace-kernel-clock
export SCHED_WORK=$(mktemp -d)
export SEL4_SDK="$MICROKIT_SDK"
cp "$QEMU_HEADER" "$SCHED_WORK/qemu-plugin.h"
make GUEST_OS=none qualification-trace-kernel-clock-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
gzip -dc "$proof/run.patch.gz" > "$SCHED_WORK/run.patch"
gzip -dc "$proof/eight.patch.gz" > "$SCHED_WORK/eight.patch"
git apply "$SCHED_WORK/run.patch"
for group in joint eight
do
    if test "$group" = eight
    then
        git apply "$SCHED_WORK/eight.patch"
    fi
    for n in 1 2 3
    do
        stem="$SCHED_WORK/$group-$n"
        export AOS_SCHED_OUT="$stem.csv"
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired \
            QEMU_TEST_TIMEOUT=300 >"$stem.log" 2>&1
        test "$(wc -l < "$stem.csv")" -eq 200
    done
done
git apply -R "$SCHED_WORK/run.patch"
git apply -R "$SCHED_WORK/eight.patch"
unset AOS_SCHED_PROBE AOS_SCHED_OUT
for name in stock-1 refill8-1 refill8-2 stock-2 stock-3 refill8-3
do
    case "$name" in
        refill8-1|refill8-3) git apply "$SCHED_WORK/eight.patch" ;;
        stock-2) git apply -R "$SCHED_WORK/eight.patch" ;;
    esac
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired \
        QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$name.log" 2>&1
done
git apply -R "$SCHED_WORK/eight.patch"
unset SCHED_WORK
```

Use fresh paths for every run. The plugin opens CSV output exclusively.
If a run stops, retain its output and reverse only the applied patches
in the disposable checkout. Replay verifies archived measurements.
Durations, retries and queue counts vary between boots.

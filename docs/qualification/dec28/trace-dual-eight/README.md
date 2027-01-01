# Requester and serial refill limits under STATUS pressure

Keep the stock schedule. None of the six ordinary paired boots met all
six cost limits. All six passed functional checks. The separate dual8
sustained RX boot also passed functional checks and missed cost limits.
These are exploratory runs for [#492](https://github.com/jordanhubbard/agentos/issues/492).
They cannot qualify a change or establish a hardware timing bound.

The [requester-only experiment](../trace-kernel-clock/) saw fewer Call
retries with eight extra refills. This trial also limits the serial
service to eight. The collector keeps 56. See [criteria](criteria.txt),
[temporary changes](dual.patch.gz), [versions](versions) and [launches](launches).
The kernel, active IRQ, priorities 150/225/235, 2 ms per 50 ms and
eight-word workload are unchanged.

## Ordinary boots in launch order

Each cell gives median rate loss and p99 latency increase in percent.
Negative values indicate improvement. Each pair must be below 5 and 10
respectively. The last column gives maximum drain time in milliseconds.

| Boot | Direct | Batch | Combined | Drain |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | −23.54 / 1.60 | 47.07 / 24.62 | 47.95 / 24.53 | 350.24 |
| dual8-1 | −2.79 / 4050.68 | 4.56 / 2.31 | 4.81 / 2.29 | 356.26 |
| dual8-2 | 2.75 / −3.65 | 32.55 / 24.93 | 40.52 / 22.12 | 310.06 |
| stock-2 | 24.21 / 1.48 | 0.31 / −2.04 | 1.04 / −1.99 | 351.46 |
| stock-3 | −20.02 / 4.43 | 47.56 / 1.65 | 48.33 / −14.03 | 401.32 |
| dual8-3 | 10.50 / 9.61 | −0.26 / 24.44 | 0.14 / 24.81 | 354.12 |
| rx (separate) | 0.57 / 14708.04 | 4.99 / −54.77 | 6.35 / −43.86 | 405.16 |

## Separate diagnostic boots

Each row covers 200 direct calls. Counts are affected calls. Long
intervals span at least 25 ms on the guest clock.

| Boot | Call retry | ReplyRecv retry | Long delivery | Long retry | Long dispatch | Long resume |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| base-1 | 21 | 0 | 1 | 1 | 0 | 0 |
| base-2 | 29 | 0 | 8 | 8 | 0 | 1 |
| base-3 | 28 | 1 | 3 | 3 | 0 | 1 |
| trial-1 | 12 | 0 | 5 | 5 | 0 | 2 |
| trial-2 | 10 | 0 | 4 | 4 | 0 | 0 |
| trial-3 | 17 | 0 | 8 | 5 | 2 | 1 |

Retried calls fell from 78 to 39 per 600, while long deliveries rose
from 12 to 17. Counting retries alone would have favored an unsuccessful
change. Long retry windows accounted for 14 of the 17 long deliveries
in the trial. Investigate time spent queued during those retries before
changing refill counts again. These small samples include TCG, host
scheduling and observer effects. They do not establish causation.

The privileged host plugin sees scheduler state in a disposable VM.
No guest or service gains that access. The [plugin build](plugin.log)
checked the kernel and header. [Replay](replay.gz) checks image identity,
the exact refill and binding records, CSV digests and correspondence
with user timestamps. It rejects all 30 mismatched boot pairings and
keeps diagnostic images out of ordinary cost evidence. The [failing
test](before.gz) shows why replay now checks for conflicting scheduling
records containing extra spaces or tabs even alongside a valid record.

## Reproduction

[Host tests](host.gz), [xtask](xtask.gz) (633 passed and 82 ignored
in the library suite), formatting and [earlier replays and policy](archive.gz)
passed. Both 30-boot archives still fail M3 cost as expected. A
[clean export without the SDK](clean.gz) reproduced all 12 KERNEL_CLOCK
and PILOT lines byte for byte. A [final stock boot](restore.gz) outside
the trial matched the original image SHA-256 and passed functional
checks. It missed cost limits again, with direct p99 up 205.70% and
combined rate loss of 13.71%. No full OS gate or physical tests ran.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make test-host
make GUEST_OS=none qualification-trace-kernel-clock-replay qualification-trace-service-clock-replay \
    qualification-trace-pair-span-replay qualification-trace-rx-space-replay \
    qualification-trace-call-series-replay qualification-trace-span-call-series-replay policy-check
```

Run `make GUEST_OS=none qualification-trace-dual-eight-replay` with
SCHED_WORK unset for offline verification with cached dependencies.
A successful replay confirms the measurements, including threshold
misses. See [the captured runs](paired/).

For fresh measurements use a disposable checkout at the commit in
[versions](versions). Save this evidence directory's absolute path
as DATA before switching. Follow the [Arm setup](../../runbook.md)
and [observer prerequisites](../trace-kernel-clock/#reproduction)
for MICROKIT_SDK and QEMU_HEADER. Adapt host affinity if necessary.
Use a new directory for each acquisition. On interruption keep the
logs and reverse only applied patches in the disposable checkout.

```sh
set -eu
export SCHED_WORK=$(mktemp -d)
export SEL4_SDK="$MICROKIT_SDK"
unset AOS_SCHED_PROBE AOS_SCHED_OUT
cp "$QEMU_HEADER" "$SCHED_WORK/qemu-plugin.h"
gzip -dc "$DATA/dual.patch.gz" > "$SCHED_WORK/dual.patch"
gzip -dc docs/qualification/dec28/trace-kernel-clock/run.patch.gz > "$SCHED_WORK/run.patch"
for order in order probe-order
do
    if test "$order" = probe-order
    then
        make GUEST_OS=none qualification-trace-kernel-clock-probe
        git apply "$SCHED_WORK/run.patch"
        export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
    fi
    for n in $(cat "$DATA/$order.txt")
    do
        case "$n" in
            dual8-1|dual8-3|trial-1|trial-3) git apply "$SCHED_WORK/dual.patch" ;;
            stock-2|base-2) git apply -R "$SCHED_WORK/dual.patch" ;;
        esac
        if test "$order" = probe-order
        then
            export AOS_SCHED_OUT="$SCHED_WORK/$n.csv"
        fi
        target=test-trace-paired
        if test "$n" = rx; then target=test-serial-rx-pressure; fi
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" \
            QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$n.log" 2>&1
    done
    git apply -R "$SCHED_WORK/dual.patch"
done
git apply -R "$SCHED_WORK/run.patch"
unset AOS_SCHED_PROBE AOS_SCHED_OUT SCHED_WORK
git diff --exit-code
```

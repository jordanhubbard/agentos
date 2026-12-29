# A 20 ms requester period under serial pressure

Keep stock. All six ordinary Arm virt boots passed the 100-generation
protocol checks. Only stock-3 met every cost limit. The candidate
therefore fails the [screen](criteria.txt) for a 30-boot campaign.
[#492](https://github.com/jordanhubbard/agentos/issues/492) remains open.

The [wake measurements](../trace-retry-clock/) found substantial delay
before the next eligible refill. The [40 ms requester](../trace-request40/)
reduced p99 in three boots but missed throughput limits. The
[20 ms trial](request.patch.gz) changes just the requester from
2,000 µs per 50 ms to 800 µs per 20 ms. Serial and collector keep
2,000 µs per 50 ms. Each role retains 4% CPU, 56 extra refills and
its existing priority. This differs from [shortening both ends](../../dec24/trace-dual/).

## Ordinary measurements

The cells give median rate loss / p99 increase in percent relative
to the plain samples within one boot. Negative values favor tracing.
All three scopes must be strictly below 5% / 10%. Maximum drain time
in milliseconds includes intervening control work and has a separate
one-second limit. See [versions](versions), [launches](launches) and
[logs, hashes and exit codes](paired/).

| Boot | Direct | 64 calls | Combined | Max drain |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | 21.13 / −0.26 | 47.10 / 23.46 | 47.06 / 23.44 | 394.52 |
| req20-1 | 49.48 / −3.17 | −3.06 / 16.08 | −9.46 / 13.97 | 663.25 |
| req20-2 | 1.47 / 12.52 | 5.77 / −13.26 | 4.16 / −13.16 | 616.77 |
| stock-2 | −2.31 / 32.47 | 73.79 / 2.18 | 73.74 / 3.65 | 93.09 |
| stock-3 | 0.61 / −11.60 | −62.65 / 0.10 | −30.19 / 0.10 | 91.38 |
| req20-3 | 20.37 / −3.40 | 25.17 / 0.09 | 26.07 / −4.04 | 741.92 |
| req20 RX (separate) | 13.55 / −1.31 | 17.51 / −12.64 | 30.16 / −14.13 | 869.88 |

The separate RX boot checked 41,608 bytes, 1,300 rejections and four TX
checkpoints. It missed all three median rate limits. Large variation
among stock runs is another reason to avoid attributing these costs
to the period alone. These boots ran serially on a shared host with
other CPU activity including builds on different cores.

## Diagnostic measurements

Each boot contributed 200 direct calls, half plain and half traced.
The [retry observer](../trace-retry-clock/) records failed requester
budget comparisons up to the accepted Call. A long window spans at
least 25 ms. Eligibility time sums the waits until the first due
refill on each failed check. Total retry time includes wake lag
and any later delays until the next check. Both columns are guest
ticks at 62.5 MHz. All 466 failed checks had at least one wake.

| Boot | Calls retried | Failed checks | Long windows | Extra wakes | To eligibility | Total retry |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| base-1 | 35 | 57 | 4 | 2 | 11144152 | 11353488 |
| base-2 | 27 | 44 | 4 | 1 | 11508553 | 11842585 |
| base-3 | 26 | 36 | 3 | 2 | 8800756 | 9149678 |
| short-1 | 53 | 102 | 0 | 14 | 16317778 | 18439644 |
| short-2 | 75 | 130 | 0 | 9 | 15853528 | 17513771 |
| short-3 | 52 | 97 | 0 | 17 | 14457568 | 17608843 |

All 11 long windows in the stock sample included at least 25 ms
of eligibility delay. Shortening the period removed these long
windows in the sample. It also increased the number of retried
calls from 88 to 180 of 600 and total retry time from 517.53 ms to
857.00 ms. Plain calls accounted for 47 and 89 retries respectively
and traced calls for 41 and 91. The instrumentation and TCG host
affect elapsed time. This comparison neither establishes causality
nor enters the ordinary cost decision.

Replay checks the identity and binding of each image before using
the 50,000 tick requester refill limit on short boots. Serial retains
the stock 125,000 tick limit. It rejects mismatched streams, wrong
roles, a one-microsecond period change and a stock-sized refill on
the shortened reservation. The first refill amount alone cannot
prove a scheduling profile.

## Reproduction

[Host tests](host.gz), formatting and [xtask](xtask.gz) passed. The
library suite passed 636 tests and ignored 84. [Earlier replays](legacy.gz)
passed all 44 targets. The [SDK-free export](clean.gz) reproduced the
checkout's 26 retry, kernel clock, pilot and pilot rank rows byte for
byte. The [checkout replay](replay.gz) also matched both prior 30-boot
cost failures. The [restored stock boot](restore.gz) passed protocol
checks with the original SHA-256. Batch and combined rate loss were
76.54% and 73.48% on that additional boot outside the trial.
No physical test or full OS gate ran.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make test-host
make GUEST_OS=none qualification-trace-request40-replay qualification-trace-retry-clock-replay \
    qualification-trace-call-series-replay qualification-trace-span-call-series-replay policy-check
```

With cached Cargo dependencies and SCHED_WORK unset, run

```sh
make GUEST_OS=none qualification-trace-request20-replay
```

PILOT_COSTS counts ordinary boots that met all six limits. A passing
replay means that the evidence is internally consistent. RETRY_TOTALS
shows both arms of each diagnostic boot including subthreshold delays.
Each serial log and its corresponding kernel stream come from the
same trusted host. The observer has access to registers inside this
disposable QEMU instance. It exports counts and timestamps. Neither
guest code nor the collector receives that privilege.

For a fresh acquisition, use a disposable initialized checkout, the
[Arm setup](../../runbook.md) and the [pinned observer prerequisites](../trace-retry-clock/).
Use the SDK in [versions](versions) and set QEMU_HEADER to the pinned
qemu-plugin.h. Choose available CPUs for affinity on another host.
The command sequence below uses a private output directory, preserves
logs and exit codes and reverses applied patches on normal or error
exit. On external termination check the disposable tree before reuse.
Fresh timings will differ.

```sh
(
set -eu
umask 077
git diff --exit-code
git diff --cached --exit-code
unset AOS_SCHED_PROBE AOS_SCHED_OUT AOS_TRACE_ICOUNT AOS_TRACE_REPLAY
export SCHED_WORK=$(mktemp -d)
echo "$SCHED_WORK"
export SEL4_SDK="$MICROKIT_SDK"
cp "$QEMU_HEADER" "$SCHED_WORK/qemu-plugin.h"
make GUEST_OS=none qualification-trace-retry-clock-probe
data=docs/qualification/dec28
gzip -dc "$data/trace-kernel-clock/run.patch.gz" > "$SCHED_WORK/run.patch"
gzip -dc "$data/trace-request20/request.patch.gz" > "$SCHED_WORK/q.patch"
candidate=0
probe=0
cleanup_request20() {
    if test "$candidate" = 1; then git apply -R "$SCHED_WORK/q.patch"; fi
    if test "$probe" = 1; then git apply -R "$SCHED_WORK/run.patch"; fi
}
trap cleanup_request20 EXIT
for n in $(cat "$data/trace-request20/order.txt")
do
    case "$n" in
        req20-1|req20-3|short-1|short-3)
            git apply "$SCHED_WORK/q.patch"
            candidate=1 ;;
        stock-2|base-2)
            git apply -R "$SCHED_WORK/q.patch"
            candidate=0 ;;
        base-1)
            git apply -R "$SCHED_WORK/q.patch"
            candidate=0
            git apply "$SCHED_WORK/run.patch"
            probe=1
            export AOS_SCHED_PROBE="$SCHED_WORK/probe.so" ;;
    esac
    if test "$probe" = 1; then export AOS_SCHED_OUT="$SCHED_WORK/$n.csv"; fi
    target=test-trace-paired
    if test "$n" = rx; then target=test-serial-rx-pressure; fi
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" \
        QEMU_TEST_TIMEOUT=300 > "$SCHED_WORK/$n.log" 2>&1 || rc=$?
    echo "$rc" > "$SCHED_WORK/$n.rc"
    test "$rc" = 0
    if test "$probe" = 1; then test "$(wc -l < "$AOS_SCHED_OUT")" = 200; fi
done
)
git diff --exit-code
```

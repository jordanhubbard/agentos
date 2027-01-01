# Requester refill eligibility during serial Call retries

The first refill deadline accounts for at least 25 ms in 17 of the
20 long retry windows. All three remaining windows include a second
wake within one budget attempt. A long delay after the first wake
therefore cannot be attributed to dispatch alone. A useful next
experiment would shorten the longest wait to the next eligible
refill while retaining the 4% CPU cap and checking the cost of more
frequent releases.

These are six fresh QEMU Arm virt diagnostic boots for
[#492](https://github.com/jordanhubbard/agentos/issues/492).
The [earlier dual8 run](../trace-dual-eight/) counted enqueues but
did not capture eligibility. Its timing results stand separately.
No cost qualification, physical timing or scheduler change follows
from these measurements.

## Results

Each row covers 200 direct calls. Base uses stock refills and trial
uses eight extra refills on the requester and serial service. A
long retry spans at least 25 ms from first to accepted budget check.
The last three columns sum only long retries, in guest counter ticks
at 62.5 MHz. Due time includes the first eligibility wait on each
failed check in a retried call.

| Boot | Retried calls | Failed checks | Extra wakes | Long (traced) | To due | Wake lag | After wake |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| base-1 | 26 | 59 | 8 | 8 (5) | 14007075 | 78059 | 8822226 |
| base-2 | 20 | 27 | 0 | 2 (0) | 5087842 | 13945 | 8208 |
| base-3 | 23 | 25 | 2 | 2 (0) | 5760116 | 20488 | 158717 |
| trial-1 | 13 | 20 | 0 | 5 (2) | 13827587 | 41415 | 64502 |
| trial-2 | 10 | 11 | 0 | 2 (1) | 4234932 | 7438 | 7202 |
| trial-3 | 12 | 14 | 2 | 1 (0) | 2523643 | 6414 | 230671 |

All 156 failed checks had a matching wake. The three exceptions
to the long eligibility pattern occurred in base-1 at traced
generations 36 and 90 and plain generation 57. Across long windows,
45,441,195 of 54,900,480 ticks (82.8%) preceded first eligibility.
See [criteria](criteria.txt), [versions](versions), [launch sequence](launches)
and [raw records](paired/).

## What the observer measures

The [pinned Arm kernel](awaken.txt) compares x1 (next eligible
refill) with x3 (kernel time) on both paths into the release removal
at 0xffc0018be4. The private TCG plugin checks the requester TCB in
x0 and its scheduling context in x2. Only counts and times leave the
observer. No pointers, payloads or new service access are exposed.
The host controls both streams and their digests.

The first 23 columns follow the [budget probe](../trace-kernel-clock/).
Each failed requester budget check adds five fields in execution order
giving its timestamp, enqueue count, wake count, first due timestamp
and first wake clock. The next check ends the interval. The final
interval ends at the accepted check. An enqueue before the first check
is outside these intervals. The probe fails closed above 256 failed
checks in a call.

Each interval covers time until eligibility (zero for a past due time),
time from eligibility within the interval to the first wake, and time
from there to the next comparison. Additional wakeups are counted.
Their intervals stay in the last component. A check with no enqueue
and no wake contributes only unclassified time. These clocks cannot
give exact queue residence or isolate host descheduling. Kernel time
is sampled by the scheduler. TCG, the observer and other jobs affect
the result.

## Reproduction

The [SDK-free export](clean.gz) and [checkout replay](replay.gz)
produced identical RETRY_CLOCK rows. The checkout also passed
the prior two clock replays, policy, formatting, [host tests](host.gz)
and [xtask](xtask.gz) with 634 library tests passed and 83 ignored.
The broader [export run](offline.gz) had six missing Git repository
errors and eleven poisoned lock failures. Use a Git checkout for
the full suite.

The [restored stock boot](restore.gz) matched the original image digest
and passed functional checks. Direct, batch and combined median rate
losses were 4.44%, −68.03% and −60.44%. Corresponding p99 increases
were 4.49%, 1.35% and 2.62%. This one passing stock run does not
qualify a 30-boot campaign. No physical tests or full OS gate ran.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make test-host
make GUEST_OS=none qualification-trace-retry-clock-replay qualification-trace-kernel-clock-replay qualification-trace-dual-eight-replay policy-check
```

Run `make GUEST_OS=none qualification-trace-retry-clock-replay` with
SCHED_WORK unset for archived evidence. Each RETRY_CLOCK row lists
every retried call. The underlying KERNEL_CLOCK records remain
available. Replay checks 200 calls per boot, both scheduling profiles,
all 30 cross-boot substitutions, and conservation of retry ticks.
The [unit tests](prepare.gz) include missing, reversed, truncated and
overlapping intervals, extra wakes and counter inconsistencies.

For fresh captures use a disposable initialized checkout and the
[Arm environment](../../runbook.md) with the [same SDK, QEMU header
and host affinity](../trace-dual-eight/#reproduction). Set QEMU_HEADER
to the pinned header's path. Preserve logs on failure and reverse
only applied patches in that checkout. The instrumented builds use
the previous trial's exact patches. No seL4 kernel changes are needed.

```sh
set -eu
export SCHED_WORK=$(mktemp -d)
export SEL4_SDK="$MICROKIT_SDK"
cp "$QEMU_HEADER" "$SCHED_WORK/qemu-plugin.h"
make GUEST_OS=none qualification-trace-retry-clock-probe
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
data=docs/qualification/dec28
gzip -dc "$data/trace-kernel-clock/run.patch.gz" > "$SCHED_WORK/run.patch"
gzip -dc "$data/trace-dual-eight/dual.patch.gz" > "$SCHED_WORK/dual.patch"
git apply "$SCHED_WORK/run.patch"
for n in $(cat "$data/trace-dual-eight/probe-order.txt")
do
    case "$n" in
        trial-1|trial-3) git apply "$SCHED_WORK/dual.patch" ;;
        base-2) git apply -R "$SCHED_WORK/dual.patch" ;;
    esac
    export AOS_SCHED_OUT="$SCHED_WORK/$n.csv"
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired \
        QEMU_TEST_TIMEOUT=300 >"$SCHED_WORK/$n.log" 2>&1
    test "$(wc -l < "$AOS_SCHED_OUT")" -eq 200
done
git apply -R "$SCHED_WORK/dual.patch"
git apply -R "$SCHED_WORK/run.patch"
unset AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
git diff --exit-code
```

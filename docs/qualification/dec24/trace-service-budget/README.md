# Direct Call and serial ReplyRecv budgets

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source IDs](base.gz) ·
[Host trust](../../../TCB.md#test-only-scheduler-attribution)

## First six boots

The [previous observer](../trace-budget/README.md) saw requester retries
but could not measure service retries. The [new observer](probe.c) also
identifies serial's scheduling context and checks both syscall paths.
Each boot contains 200 direct requests. The original schedule gives the
requester, service and collector 56 extra refills each. The reduced
schedule changes the requester alone to zero extra refills. The three
reservations remain 2 ms every 50 ms.

|Boot and counters|Retried Call|Retried ReplyRecv|Long during Call retries|Long between accepted Call and first reply check|Long outside those kernel checks|
|---|---:|---:|---:|---:|---:|
|[Normal 1](normal-1.log.gz) [CSV](normal-1.csv)|35|0|1|0|1|
|[Normal 2](normal-2.log.gz) [CSV](normal-2.csv)|35|0|3|0|1|
|[Normal 3](normal-3.log.gz) [CSV](normal-3.csv)|42|0|3|0|0|
|[Reduced 1](reduced-1.log.gz) [CSV](reduced-1.csv)|2|0|2|0|1|
|[Reduced 2](reduced-2.log.gz) [CSV](reduced-2.csv)|2|0|2|0|0|
|[Reduced 3](reduced-3.log.gz) [CSV](reduced-3.csv)|2|0|2|1|5|

Long means at least 25 ms. No change to the release threshold.
The only long middle interval was reduced 3 window 199. It lasted
3,150,037 ticks and coincided with a serial release entry. Its first
reply check saw only 8,418 ticks consumed and succeeded without retry.
The other 1,199 intervals had exactly as many ticks between those checks
as were charged at the first reply comparison. The observer takes the
first serial ReplyRecv after an accepted requester Call in these six
boots. It does not independently establish that reply's recipient.
The second experiment below adds that check.

## How to read the measurements

The [markers](markers.patch) identify two bindings and the original
direct measurement boundaries. The observer checks both TCB and
scheduling context identities. It checks x7 on Call and x6 on
[ReplyRecv](reply.txt), and the corresponding syscall numbers −1 and −2.
At the [kernel comparison](../trace-budget/kernel.txt) x4 still holds
CNTPCT_EL0 from 0xffc001f298. The observer checks the subsequent charge
or dispatch branch on each attempt, using the pinned 1,250 tick minimum.
Differences of these counter samples include interrupts and time off CPU.
No absolute counter, pointer or IPC payload is exported.

CSV fields start with the ordinal. For each endpoint in order (caller,
service), the next five fields are first head refill ticks, consumed
ticks, attempts, queue entries and elapsed ticks from first to accepted
check. Field 12 measures from accepted Call to first ReplyRecv check.
The initial six boots combine the two outside intervals into one
residual by subtracting the three measured spans from the guest total.

For the extended runs the observer checks x0 and x19 at
[doReplyTransfer+0x30](transfer.txt) against the service and requester.
At the [parent end marker](parent.txt) x8, x25 and x26 contain the end
counter, elapsed ticks and return counter respectively. Fields 13–15
are start to first Call check, accepted ReplyRecv check to user return,
and user return through end. The last includes validation and any
publication. All six spans must sum exactly to the serial duration.

[Replay](../../../../xtask/src/qualification/trace_budget.rs) checks
distinct measurements, image identity, endpoint limits, schedule
receipts and chronological joins. [Counts](spans.json) start with
calls with retries on each endpoint, windows with queue entries on each,
number of differing service charges and maximum middle interval.
The next seven bins count long calls by the first long span in order
of fields 6, 12, 11, 13, 14, 15 and finally no individual long span.
For the initial runs bin 13 denotes the whole residual.

## Matched transfers on the original schedule

All 600 extended windows had a matching service-to-requester transfer,
with exact phase sums. A separate comparison matched all [12 guest
phase reports](tails.txt) for the slowest and second slowest of each
mode. For generation g and mode m, use one-based row
`2*g - 1 + (g+m)%2`. The guest IPC duration equals the sum of fields
6, 11, 12, 13 and 14. The producer duration equals field 15.

|Log and counters|Retried Call|Long in Call retries|Long after user return|
|---|---:|---:|---:|
|[Verified 1](verified-1.log.gz) [CSV](verified-1.csv)|34|2|0|
|[Verified 2](verified-2.log.gz) [CSV](verified-2.csv)|36|5|1|
|[Verified 3](verified-3.log.gz) [CSV](verified-3.csv)|40|2|0|

No ReplyRecv retried. No serial release entry occurred in the extended
windows. Nine of ten long calls spent at least 25 ms retrying Call.
The exception is verified 2 window 200, traced generation 100. The
guest reported 127,203 ticks through user return and 3,012,627 ticks
after return (48.20 ms). A requester release entry occurred somewhere
in that window. The observer cannot tell whether it occurred during
the append itself. The largest interval between accepted Call and
first reply check was 24,826 ticks (0.40 ms rounded).

All nine boots passed functional checks. Keep the service schedule
unchanged. The dominant measured delay on matching transfers lies on
the requester side. Observer overhead, workload and clock variability
limit generalization. No instrumented run qualifies costs.

## Reproduction

Use a private Linux checkout of 97f8be7a with [the paired setup](../trace-paired/README.md#procedures),
the [pinned header](../trace-scheduler/README.md), SDK 0.8.0 release,
QEMU 10.2.1 Arm virt TCG, one Cortex-A57 and CPUs 4–7. Set PROOF to
this evidence directory on the later revision. Use a fresh private
SCHED_WORK containing qemu-plugin.h. These host plugins execute with
emulator authority. Use only disposable images. Check the kernel,
caller disassembly and source identities before using hard-coded PCs.

```sh
set -eu
export SCHED_WORK
cp "$PROOF/probe.c" "$SCHED_WORK/"
(cd "$SCHED_WORK" && git apply --no-index -R "$PROOF/verify.patch")
make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$SCHED_WORK/probe.c"
git apply "$PROOF/markers.patch"
export AOS_SCHED_PROBE="$SCHED_WORK/probe.so"
for profile in normal reduced verified
do
    case "$profile" in
        reduced) git apply "$PROOF/../trace-budget/requester.patch" ;;
        verified)
            git apply -R "$PROOF/../trace-budget/requester.patch"
            make qualification-trace-wait-probe TRACE_PROBE_SOURCE="$PROOF/probe.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN ;;
    esac
    for i in 1 2 3
    do
        id="$profile-$i"
        export AOS_SCHED_OUT="$SCHED_WORK/$id.csv"
        rc=0
        timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
        echo "$rc" >"$id.rc"
        sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
    done
done
git apply -R "$PROOF/markers.patch"
```

[Plugin identities](plugins.sha256) distinguish the initial build and
the extended build made in a separate directory. On the evidence
revision run `cargo test --locked --offline -p xtask --lib trace_series::calls::budget`
to replay the archived data and clock boundary tests.

[Replay tests](replay.log) passed. [make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 525 tests with ten ignored on the [host sources](host.gz).

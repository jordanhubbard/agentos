# Shared STATUS call under paired serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions and image](versions.txt) ·
[Live output](live.log) · [Replay](replay.log)

**Keep stock.** The [pilot](../../dec27/trace-call/) passed two of
three candidate boots. In this separate [series](series/timings.json)
only boots 1, 3 and 13 passed every cost threshold. The
[qualification failed](series/result.json) after 1,541.071 seconds.
No launch was removed or repeated. The experimental patch was reverted.

The candidate uses one non-inlined STATUS exchange for both measured
loops. Each boot ran 100 generations, with a plain and traced direct
call and two 64-call batches per generation. All 390,000 measured
requests ran on one emulated AArch64 CPU per boot. All 30 launches
passed [pressure and authority](series/authority.json), ordered serial
decisions, overflow and recovery, [image and scheduling checks](series/images.json)
and [launcher consistency](series/summaries.json). The maximum
direct-through-drain time was 40,760,430 ticks at 62.5 MHz, or
652.17 ms against a one-second limit.

## Cost verdict

Each boot compares its own traced and plain arms. Rate loss must be
below 5% and p99 latency increase below 10%. The first two numeric
columns are medians of the 30 per-boot comparisons. The gate uses
unrounded integer tick comparisons for each boot. Misses can overlap.

| Scope | Rate loss | p99 increase | Rate misses | p99 misses | Pass both |
|---|---:|---:|---:|---:|---:|
| Direct | 1.17% | 0.76% | 9 | 1 | 20 |
| Batch | 25.73% | 17.54% | 18 | 16 | 7 |
| Combined | 30.22% | 19.13% | 20 | 17 | 5 |

Seven of nine direct rate misses and the single direct p99 miss
already exceeded the limit [at IPC return](series/before-publication.json).
With the measured IPC and batch intervals fixed, even removing all
[direct work after return](series/post-return.json) adds zero passing
boots. Capping [direct IPC alone](series/ipc-ceiling.json) could bring
at most four more boots into range under the same fixed observations.

Batch timing warrants investigation first. In 13 of 18 rate misses the
traced batch median exceeded its paired plain median by 45 to 55 ms,
near one 50 ms reservation period. The elapsed counters include time
descheduled. They cannot establish the cause, attribute that delay to
the collector or predict how another schedule would behave. The pilot
and this campaign have separate launches. These are QEMU results with
no physical performance or isolation claim.

## Reproduction

Use the [lab setup](../../runbook.md) and a clean checkout at the
[recorded base](versions.txt). Keep the same build directory and
run the campaign without other local test jobs. The live Make exit
was 2. The original status files and compressed logs are in
[series](series/). The launcher records a separate evidence directory
for every campaign.

    set -eu
    unset AOS_TRACE_REPLAY
    patch=docs/qualification/dec27/trace-call/call.patch.gz
    gzip -dc "$patch" | git apply
    rc=0
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired || rc=$?
    sha256sum _build/qemu_virt_aarch64/agentos.img
    gzip -dc "$patch" | git apply -R
    echo "$rc"

From the revision containing this directory, run the archived check.

    make GUEST_OS=none qualification-trace-call-series-replay
    make GUEST_OS=none policy-check
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"

Replay requires the specific M3 cost failure and compares reports
byte for byte except for the elapsed run time and replay flag. It
checks consistency of trusted lab records. It cannot authenticate
the host. The [policy check](policy.gz) and [host suite](host.gz)
run on the stock requester.

To repeat the negative tests, copy the series directory separately
for each mutation and pass TRACE_CALL_SERIES with the absolute copy
path to the replay target. Changing the first verified flag in
authority.json to false [failed comparison](reject-identity.log).
Changing batch_pass from 7 to 30 in timings.json also
[failed comparison](reject-timing.log). Changing 30.rc to 1
[failed on functional completeness](reject-status.log).
